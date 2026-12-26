//+------------------------------------------------------------------+
//| CleanReplayBridge.mq5                                            |
//| Thin Controller EA (Zero OrderSend; optional shell32.dll ONLY    |
//| for auto-launching CleanReplay.exe when Allow DLL imports is ON) |
//| Attaches to 1 idle chart tab; owns Common\Files\CleanReplay\     |
//+------------------------------------------------------------------+
#property copyright "CleanReplay"
#property version   "2.00"
#property strict

#include <CleanReplay\CleanReplayIpc.mqh>

#import "shell32.dll"
int ShellExecuteW(long hwnd, string operation, string file, string parameters, string directory, int showCmd);
#import

input bool   EnableAutoLaunch = true;  // Auto-launch CleanReplay.exe when EA starts (requires Allow DLL imports)
input string InpAppExePath    = "";    // Optional explicit path to cleanreplay.exe (overrides install_path.txt)

struct CrManagedChart
{
   long            chart_id;
   string          symbol;
   ENUM_TIMEFRAMES tf;
};

CrManagedChart  g_charts[];
CrHotkeyBinding g_hotkeys[];
long            g_last_cmd_seq      = 0;
long            g_evt_seq           = 0;
string          g_active_symbol     = "";
long            g_last_time_msc     = 0;
int             g_timer_ms          = 200;
ulong           g_last_batch_ms     = 0;
ulong           g_last_heartbeat_ms = 0;

//+------------------------------------------------------------------+
//| Manage tracked replay charts                                     |
//+------------------------------------------------------------------+
void CrPruneClosedCharts()
{
   int n = ArraySize(g_charts);
   int writeIdx = 0;
   for(int i = 0; i < n; i++)
   {
      string sym = ChartSymbol(g_charts[i].chart_id);
      if(StringLen(sym) > 0)
      {
         g_charts[writeIdx] = g_charts[i];
         writeIdx++;
      }
   }
   if(writeIdx != n)
      ArrayResize(g_charts, writeIdx);
}

void CrTrackChart(const long cid, const string sym, const ENUM_TIMEFRAMES tf)
{
   CrPruneClosedCharts();
   int n = ArraySize(g_charts);
   for(int i = 0; i < n; i++)
   {
      if(g_charts[i].chart_id == cid)
      {
         g_charts[i].symbol = sym;
         g_charts[i].tf = tf;
         return;
      }
   }
   ArrayResize(g_charts, n + 1);
   g_charts[n].chart_id = cid;
   g_charts[n].symbol = sym;
   g_charts[n].tf = tf;
}

long CrGetDefaultReplayChartId()
{
   CrPruneClosedCharts();
   if(ArraySize(g_charts) > 0)
      return g_charts[0].chart_id;
   return 0;
}

bool CrIsHelperAttached(const long cid)
{
   int total = ChartIndicatorsTotal(cid, 0);
   for(int i = 0; i < total; i++)
   {
      string name = ChartIndicatorName(cid, 0, i);
      if(StringFind(name, "CleanReplayHelper") >= 0)
         return true;
   }
   return false;
}

bool CrEnsureHelperAttached(const long cid, const string sym, const ENUM_TIMEFRAMES tf)
{
   if(CrIsHelperAttached(cid))
      return true;

   int handle = iCustom(sym, tf, "CleanReplay\\CleanReplayHelper", (long)ChartID());
   if(handle == INVALID_HANDLE)
      return false;

   bool added = ChartIndicatorAdd(cid, 0, handle);
   IndicatorRelease(handle);
   return added;
}

bool CrApplyTemplateToChart(const long cid, const string tplInput, string &outErr)
{
   outErr = "";
   string commonTpl;
   if(!CrNormalizeRelPath(tplInput, "templates", commonTpl))
   {
      outErr = "invalid template path";
      return false;
   }

   string localTmp = "cr_tmp_apply.tpl";
   if(!CrCopyCommonToLocal(commonTpl, localTmp))
   {
      outErr = "failed reading template from Common\\Files";
      return false;
   }

   bool applied = ChartApplyTemplate(cid, "\\Files\\" + localTmp);
   if(!applied)
   {
      int err = GetLastError();
      FileDelete(localTmp);
      outErr = StringFormat("ChartApplyTemplate failed err=%d", err);
      return false;
   }

   // ChartApplyTemplate executes asynchronously on the chart thread and strips indicators;
   // flush chart queue before deleting temp file and re-attaching CleanReplayHelper.
   ChartRedraw(cid);
   Sleep(300);
   FileDelete(localTmp);

   string sym = ChartSymbol(cid);
   ENUM_TIMEFRAMES tf = ChartPeriod(cid);
   if(StringLen(sym) > 0)
      CrEnsureHelperAttached(cid, sym, tf);
   return true;
}

//+------------------------------------------------------------------+
//| Heartbeat state.json (every 250 ms)                              |
//+------------------------------------------------------------------+
void CrWriteHeartbeat()
{
   CrPruneClosedCharts();
   int m1Bars = 0;
   if(StringLen(g_active_symbol) > 0)
      m1Bars = Bars(g_active_symbol, PERIOD_M1);

   string chartIdsJson = "[";
   int n = ArraySize(g_charts);
   for(int i = 0; i < n; i++)
   {
      if(i > 0) chartIdsJson += ",";
      chartIdsJson += StringFormat("%I64d", g_charts[i].chart_id);
   }
   chartIdsJson += "]";

   string mode = (g_timer_ms <= 20) ? "playing" : "idle";
   string json = "{";
   json += StringFormat("\"protocol\":%d,", CR_IPC_PROTOCOL);
   json += StringFormat("\"ts_utc_ms\":%I64d,", CrNowUtcMs());
   json += StringFormat("\"symbol\":\"%s\",", CrJsonEscape(g_active_symbol));
   json += "\"chart_ids\":" + chartIdsJson + ",";
   json += StringFormat("\"last_time_msc\":%I64d,", g_last_time_msc);
   json += StringFormat("\"m1_bars\":%d,", m1Bars);
   json += StringFormat("\"active_timer_ms\":%d,", g_timer_ms);
   json += StringFormat("\"active_mode\":\"%s\",", mode);
   json += StringFormat("\"build\":%d,", (int)TerminalInfoInteger(TERMINAL_BUILD));
   json += StringFormat("\"bridge_chart_id\":%I64d", ChartID());
   json += "}";

   CrWriteFileAtomicUtf8(CR_STATE_FILE, json);
   g_last_heartbeat_ms = GetTickCount64();
}

void CrSetTimerCadence(const int ms)
{
   if(g_timer_ms != ms)
   {
      g_timer_ms = ms;
      EventSetMillisecondTimer(g_timer_ms);
   }
}

void CrEmitError(const long cmdSeq, const string action, const int errCode, const string msg, const long batchSeq = -1)
{
   string payload = "{";
   payload += StringFormat("\"action\":\"%s\",", CrJsonEscape(action));
   payload += StringFormat("\"err_code\":%d,", errCode);
   payload += StringFormat("\"message\":\"%s\"", CrJsonEscape(msg));
   if(batchSeq >= 0)
      payload += StringFormat(",\"batch_seq\":%I64d", batchSeq);
   payload += "}";
   CrWriteNextEvent(g_evt_seq, cmdSeq, "error", payload);
}

//+------------------------------------------------------------------+
//| Command Dispatcher                                               |
//+------------------------------------------------------------------+
void CrDispatchCommand(const string &cmdJson, const long cmdSeq)
{
   string action = "";
   if(!CrJsonGetString(cmdJson, "action", action, ""))
   {
      CrEmitError(cmdSeq, "unknown", -1, "missing action");
      return;
   }

   string payload = "{}";
   CrJsonGetObject(cmdJson, "payload", payload);

   if(action == "ping")
   {
      CrPruneClosedCharts();
      long utcOffset = (long)TimeCurrent() - (long)TimeGMT();
      string p = StringFormat("{\"build\":%d,\"chart_count\":%d,\"bridge_chart_id\":%I64d,\"utc_offset_sec\":%I64d}",
                              (int)TerminalInfoInteger(TERMINAL_BUILD),
                              ArraySize(g_charts),
                              ChartID(),
                              utcOffset);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", p);
      return;
   }

   if(action == "init_symbol")
   {
      string sym = "", group = "CleanReplay";
      long digits = 5, spreadMode = 0;
      double point = 0.0, tickSize = 0.0;
      if(!CrJsonGetString(payload, "symbol", sym, "") || StringLen(sym) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol");
         return;
      }
      CrJsonGetString(payload, "group", group, "CleanReplay");
      CrJsonGetLong(payload, "digits", digits, 5);
      string spreadModeStr = "";
      if(CrJsonGetString(payload, "spread_mode", spreadModeStr, ""))
      {
         StringTrimLeft(spreadModeStr);
         StringTrimRight(spreadModeStr);
         StringToLower(spreadModeStr);
         if(spreadModeStr == "float")
            spreadMode = 1;
         else if(spreadModeStr == "fixed")
            spreadMode = 0;
         else
            spreadMode = StringToInteger(spreadModeStr);
      }
      else
      {
         CrJsonGetLong(payload, "spread_mode", spreadMode, 0);
      }
      double defPoint = MathPow(10.0, -(double)digits);
      CrJsonGetDouble(payload, "point", point, defPoint);
      CrJsonGetDouble(payload, "tick_size", tickSize, point);

      bool created = false;
      if(!SymbolInfoInteger(sym, SYMBOL_CUSTOM))
         created = CustomSymbolCreate(sym, group);

      CustomSymbolSetInteger(sym, SYMBOL_DIGITS, (int)digits);
      CustomSymbolSetDouble(sym, SYMBOL_POINT, point);
      CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_SIZE, tickSize);
      CustomSymbolSetInteger(sym, SYMBOL_CHART_MODE, SYMBOL_CHART_MODE_BID);
      CustomSymbolSetInteger(sym, SYMBOL_SPREAD_FLOAT, (spreadMode > 0) ? 1 : 0);
      SymbolSelect(sym, true);
      g_active_symbol = sym;

      string ackP = StringFormat("{\"symbol\":\"%s\",\"created\":%s,\"digits\":%I64d}",
                                 CrJsonEscape(sym), created ? "true" : "false", digits);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", ackP);
      CrWriteHeartbeat();
      return;
   }

   if(action == "reset_symbol")
   {
      string sym = g_active_symbol;
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      if(StringLen(sym) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol");
         return;
      }
      int delT = CustomTicksDelete(sym, 0, LONG_MAX);
      int delR = CustomRatesDelete(sym, 0, LONG_MAX);
      g_last_time_msc = 0;
      string ackP = StringFormat("{\"symbol\":\"%s\",\"deleted_ticks\":%d,\"deleted_rates\":%d}",
                                 CrJsonEscape(sym), delT, delR);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", ackP);
      CrWriteHeartbeat();
      return;
   }

   if(action == "load_batch")
   {
      string sym = g_active_symbol, batchFile = "";
      long batchSeq = cmdSeq;
      bool bulk = false;
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      CrJsonGetString(payload, "batch_file", batchFile, "");
      CrJsonGetLong(payload, "seq", batchSeq, cmdSeq);
      CrJsonGetBool(payload, "bulk", bulk, false);

      if(StringLen(sym) == 0 || StringLen(batchFile) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol or batch_file", batchSeq);
         return;
      }

      string relBatch = "";
      if(!CrNormalizeRelPath(batchFile, "batches", relBatch))
      {
         CrEmitError(cmdSeq, action, -1, "invalid batch_file path", batchSeq);
         return;
      }

      MqlTick ticks[];
      uint count = 0;
      string batchErr = "";
      if(!CrReadVerifiedBatch(relBatch, ticks, count, batchErr))
      {
         CrEmitError(cmdSeq, action, -1, batchErr, batchSeq);
         return;
      }

      if(!bulk)
      {
         g_last_batch_ms = GetTickCount64();
         CrSetTimerCadence(16);
      }

      int added = 0;
      if(count > 0)
      {
         ResetLastError();
         added = CustomTicksAdd(sym, ticks);
         if(added < 0)
         {
            int mt5Err = GetLastError();
            CrEmitError(cmdSeq, action, mt5Err, StringFormat("CustomTicksAdd failed err=%d", mt5Err), batchSeq);
            return;
         }
         g_last_time_msc = ticks[(int)count - 1].time_msc;
      }
      FileDelete(relBatch, FILE_COMMON);
      g_active_symbol = sym;

      int m1Bars = Bars(sym, PERIOD_M1);
      string ackP = StringFormat("{\"symbol\":\"%s\",\"batch_seq\":%I64d,\"added\":%d,\"last_time_msc\":%I64d,\"m1_bars\":%d}",
                                 CrJsonEscape(sym), batchSeq, added, g_last_time_msc, m1Bars);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", ackP);
      return;
   }

   if(action == "open_chart")
   {
      string sym = g_active_symbol, tfStr = "M5", tplOpt = "";
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      CrJsonGetString(payload, "timeframe", tfStr, "M5");
      CrJsonGetString(payload, "template_opt", tplOpt, "");
      if(StringLen(sym) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol");
         return;
      }

      ENUM_TIMEFRAMES tf = CrParseTimeframe(tfStr);
      long cid = ChartOpen(sym, tf);
      if(cid <= 0)
      {
         int err = GetLastError();
         CrEmitError(cmdSeq, action, err, StringFormat("ChartOpen failed err=%d", err));
         return;
      }

      if(StringLen(tplOpt) > 0)
      {
         string tplErr = "";
         CrApplyTemplateToChart(cid, tplOpt, tplErr);
      }

      bool helperOk = CrEnsureHelperAttached(cid, sym, tf);
      ChartSetInteger(cid, CHART_SHIFT, true);
      ChartSetInteger(cid, CHART_AUTOSCROLL, true);
      ChartRedraw(cid);
      CrTrackChart(cid, sym, tf);

      int m1Bars = Bars(sym, PERIOD_M1);
      string ackP = StringFormat("{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"helper_attached\":%s,\"m1_bars\":%d}",
                                 cid, CrJsonEscape(sym), CrTimeframeToStr(tf), helperOk ? "true" : "false", m1Bars);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", ackP);
      CrWriteHeartbeat();
      return;
   }

   if(action == "set_object")
   {
      CrPruneClosedCharts();
      string targetTf = "";
      CrJsonGetString(payload, "chart_tf", targetTf, "");
      int applied = 0;
      string lastErr = "";
      int n = ArraySize(g_charts);
      for(int i = 0; i < n; i++)
      {
         if(StringLen(targetTf) > 0 && CrTimeframeToStr(g_charts[i].tf) != targetTf)
            continue;
         if(CrApplySetObject(g_charts[i].chart_id, payload, lastErr))
            applied++;
      }
      if(n > 0 && applied == 0 && StringLen(lastErr) > 0)
      {
         CrEmitError(cmdSeq, action, -1, lastErr);
         return;
      }
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", StringFormat("{\"applied_charts\":%d}", applied));
      return;
   }

   if(action == "delete_object")
   {
      CrPruneClosedCharts();
      string ns = "", id = "";
      if(!CrJsonGetString(payload, "namespace", ns, "") || !CrJsonGetString(payload, "id", id, ""))
      {
         CrEmitError(cmdSeq, action, -1, "missing namespace or id");
         return;
      }
      int n = ArraySize(g_charts);
      for(int i = 0; i < n; i++)
         CrDeleteNamespacedObject(g_charts[i].chart_id, ns, id);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", StringFormat("{\"charts\":%d}", n));
      return;
   }

   if(action == "clear_namespace")
   {
      CrPruneClosedCharts();
      string ns = "";
      if(!CrJsonGetString(payload, "namespace", ns, "") || StringLen(ns) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing namespace");
         return;
      }
      int removed = 0;
      int n = ArraySize(g_charts);
      for(int i = 0; i < n; i++)
         removed += CrClearNamespace(g_charts[i].chart_id, ns);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", StringFormat("{\"removed_count\":%d}", removed));
      return;
   }

   if(action == "set_hotkeys")
   {
      string bindingsArr = "[]";
      if(!CrJsonGetArray(payload, "bindings", bindingsArr))
      {
         CrEmitError(cmdSeq, action, -1, "missing bindings array");
         return;
      }
      string hotkeysDoc = StringFormat("{\"protocol\":%d,\"bindings\":%s}", CR_IPC_PROTOCOL, bindingsArr);
      if(!CrWriteFileAtomicUtf8(CR_HOTKEYS_FILE, hotkeysDoc))
      {
         CrEmitError(cmdSeq, action, -1, "failed writing hotkeys.json");
         return;
      }
      CrLoadHotkeys(g_hotkeys);

      CrPruneClosedCharts();
      int n = ArraySize(g_charts);
      for(int i = 0; i < n; i++)
         EventChartCustom(g_charts[i].chart_id, CR_EVT_RELOAD_HOTKEYS, 0, 0.0, "");

      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", StringFormat("{\"bindings_count\":%d,\"notified_charts\":%d}", ArraySize(g_hotkeys), n));
      return;
   }

   if(action == "export_drawings")
   {
      CrPruneClosedCharts();
      long dumpSeq = cmdSeq;
      CrJsonGetLong(payload, "seq", dumpSeq, cmdSeq);
      string dumpFile = StringFormat("drawings/dump_%I64d.json", dumpSeq);
      CrJsonGetString(payload, "dump_file", dumpFile, dumpFile);

      string relDump = "";
      if(!CrNormalizeRelPath(dumpFile, "drawings", relDump))
      {
         CrEmitError(cmdSeq, action, -1, "invalid dump_file path");
         return;
      }

      string combined = "";
      int n = ArraySize(g_charts);
      for(int i = 0; i < n; i++)
      {
         string part = CrSerializeChartDrawingsArray(g_charts[i].chart_id);
         if(StringLen(part) > 0)
         {
            if(StringLen(combined) > 0) combined += ",";
            combined += part;
         }
      }

      string doc = "{";
      doc += StringFormat("\"protocol\":%d,", CR_IPC_PROTOCOL);
      doc += StringFormat("\"symbol\":\"%s\",", CrJsonEscape(g_active_symbol));
      doc += "\"drawings\":[" + combined + "]";
      doc += "}";

      if(!CrWriteFileAtomicUtf8(relDump, doc))
      {
         CrEmitError(cmdSeq, action, -1, "failed writing drawings dump");
         return;
      }
      CrWriteNextEvent(g_evt_seq, cmdSeq, "drawings_ready", StringFormat("{\"dump_file\":\"%s\"}", CrJsonEscape(dumpFile)));
      return;
   }

   if(action == "import_drawings")
   {
      CrPruneClosedCharts();
      string dumpFile = "";
      bool replaceAll = false;
      CrJsonGetString(payload, "dump_file", dumpFile, "");
      CrJsonGetBool(payload, "replace_all", replaceAll, false);

      string relDump = "";
      if(!CrNormalizeRelPath(dumpFile, "drawings", relDump))
      {
         CrEmitError(cmdSeq, action, -1, "invalid dump_file path");
         return;
      }

      string content = "";
      if(!CrReadFileUtf8(relDump, content) || !CrJsonValidate(content))
      {
         CrEmitError(cmdSeq, action, -1, "failed reading/parsing drawings dump");
         return;
      }

      string arrJson = "[]";
      if(!CrJsonGetArray(content, "drawings", arrJson))
      {
         CrEmitError(cmdSeq, action, -1, "missing drawings array");
         return;
      }
      string items[];
      if(!CrJsonSplitArray(arrJson, items))
      {
         CrEmitError(cmdSeq, action, -1, "invalid drawings array");
         return;
      }

      int restored = 0;
      int n = ArraySize(g_charts);
      for(int i = 0; i < n; i++)
         restored += CrRestoreDrawingItemsToChart(g_charts[i].chart_id, items, replaceAll);

      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", StringFormat("{\"restored_count\":%d}", restored));
      return;
   }

   if(action == "save_template")
   {
      long cid = 0;
      string tplFile = StringFormat("templates/tpl_%I64d.tpl", cmdSeq);
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetString(payload, "tpl_file", tplFile, tplFile);
      if(cid <= 0) cid = CrGetDefaultReplayChartId();
      if(cid <= 0)
      {
         CrEmitError(cmdSeq, action, -1, "no active replay chart");
         return;
      }

      string commonTpl = "";
      if(!CrNormalizeRelPath(tplFile, "templates", commonTpl))
      {
         CrEmitError(cmdSeq, action, -1, "invalid tpl_file path");
         return;
      }

      string localTmp = "cr_tmp_save.tpl";
      if(!ChartSaveTemplate(cid, "\\Files\\" + localTmp))
      {
         int err = GetLastError();
         CrEmitError(cmdSeq, action, err, StringFormat("ChartSaveTemplate failed err=%d", err));
         return;
      }
      bool copied = CrCopyLocalToCommon(localTmp, commonTpl);
      FileDelete(localTmp);
      if(!copied)
      {
         CrEmitError(cmdSeq, action, -1, "failed moving saved template to Common\\Files");
         return;
      }
      CrWriteNextEvent(g_evt_seq, cmdSeq, "template_ready", StringFormat("{\"chart_id\":%I64d,\"tpl_file\":\"%s\"}", cid, CrJsonEscape(tplFile)));
      return;
   }

   if(action == "apply_template")
   {
      long cid = 0;
      string tplFile = "";
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetString(payload, "tpl_file", tplFile, "");
      if(cid <= 0) cid = CrGetDefaultReplayChartId();
      if(cid <= 0)
      {
         CrEmitError(cmdSeq, action, -1, "no active replay chart");
         return;
      }

      string err = "";
      if(!CrApplyTemplateToChart(cid, tplFile, err))
      {
         CrEmitError(cmdSeq, action, -1, err);
         return;
      }
      bool helperOk = CrIsHelperAttached(cid);
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", StringFormat("{\"chart_id\":%I64d,\"helper_attached\":%s}", cid, helperOk ? "true" : "false"));
      return;
   }

   if(action == "capture_screenshot")
   {
      long cid = 0, w = 1280, h = 720;
      string outFile = StringFormat("screenshots/shot_%I64d.png", cmdSeq);
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetString(payload, "out_file", outFile, outFile);
      CrJsonGetLong(payload, "width", w, 1280);
      CrJsonGetLong(payload, "height", h, 720);
      if(cid <= 0) cid = CrGetDefaultReplayChartId();
      if(cid <= 0)
      {
         CrEmitError(cmdSeq, action, -1, "no active replay chart");
         return;
      }

      string commonOut = "";
      if(!CrNormalizeRelPath(outFile, "screenshots", commonOut))
      {
         CrEmitError(cmdSeq, action, -1, "invalid out_file path");
         return;
      }

      string localTmp = "cr_tmp_shot.png";
      if(!ChartScreenShot(cid, localTmp, (int)w, (int)h, ALIGN_RIGHT))
      {
         int err = GetLastError();
         CrEmitError(cmdSeq, action, err, StringFormat("ChartScreenShot failed err=%d", err));
         return;
      }
      bool copied = CrCopyLocalToCommon(localTmp, commonOut);
      FileDelete(localTmp);
      if(!copied)
      {
         CrEmitError(cmdSeq, action, -1, "failed moving screenshot to Common\\Files");
         return;
      }
      CrWriteNextEvent(g_evt_seq, cmdSeq, "screenshot_ready", StringFormat("{\"chart_id\":%I64d,\"out_file\":\"%s\"}", cid, CrJsonEscape(outFile)));
      return;
   }

   if(action == "shutdown")
   {
      bool closeCharts = false;
      CrJsonGetBool(payload, "close_charts", closeCharts, false);
      if(closeCharts)
      {
         CrPruneClosedCharts();
         int n = ArraySize(g_charts);
         for(int i = 0; i < n; i++)
            ChartClose(g_charts[i].chart_id);
         ArrayResize(g_charts, 0);
      }
      CrWriteNextEvent(g_evt_seq, cmdSeq, "ack", "{\"shutdown\":true}");
      CrWriteHeartbeat();
      return;
   }

   CrEmitError(cmdSeq, action, -1, "unsupported action: " + action);
}

//+------------------------------------------------------------------+
//| Optional Desktop Auto-Launch Helper                              |
//+------------------------------------------------------------------+
bool CrIsDesktopHeartbeatFresh()
{
   string json = "";
   if(!CrReadFileUtf8("CleanReplay\\desktop_state.json", json))
      return false;
   long tsMs = 0;
   if(!CrJsonGetLong(json, "ts_utc_ms", tsMs, 0) || tsMs <= 0)
      return false;
   long ageMs = CrNowUtcMs() - tsMs;
   return (ageMs >= -5000 && ageMs <= 5000);
}

string CrTrimExePath(string raw)
{
   if(StringLen(raw) >= 1 && StringGetCharacter(raw, 0) == 0xFEFF)
      raw = StringSubstr(raw, 1);
   StringTrimLeft(raw);
   StringTrimRight(raw);
   while(StringLen(raw) > 0)
   {
      ushort ch = StringGetCharacter(raw, StringLen(raw) - 1);
      if(ch == '\r' || ch == '\n' || ch == ' ' || ch == '\t')
         raw = StringSubstr(raw, 0, StringLen(raw) - 1);
      else
         break;
   }
   if(StringLen(raw) >= 2 && StringGetCharacter(raw, 0) == '"' && StringGetCharacter(raw, StringLen(raw) - 1) == '"')
      raw = StringSubstr(raw, 1, StringLen(raw) - 2);
   return raw;
}

string CrParentDir(const string fullPath)
{
   int p1 = -1;
   int len = StringLen(fullPath);
   for(int i = len - 1; i >= 0; i--)
   {
      ushort ch = StringGetCharacter(fullPath, i);
      if(ch == '\\' || ch == '/')
      {
         p1 = i;
         break;
      }
   }
   if(p1 <= 0) return "";
   return StringSubstr(fullPath, 0, p1);
}

void CrMaybeAutoLaunchDesktop()
{
   if(!EnableAutoLaunch)
      return;
   if(CrIsDesktopHeartbeatFresh())
   {
      Print("CleanReplayBridge: Desktop companion already running.");
      return;
   }
   string exePath = CrTrimExePath(InpAppExePath);
   if(StringLen(exePath) == 0)
   {
      string stored = "";
      if(CrReadFileUtf8("CleanReplay\\install_path.txt", stored))
         exePath = CrTrimExePath(stored);
   }
   if(StringLen(exePath) == 0)
   {
      Print("CleanReplayBridge: install_path.txt not found yet. Run the CleanReplay installer or set InpAppExePath.");
      return;
   }
   if(!MQLInfoInteger(MQL_DLLS_ALLOWED))
   {
      Print("CleanReplayBridge: Auto-launch skipped because 'Allow DLL imports' is disabled. Enable it in EA Common tab (or start ", exePath, " manually).");
      return;
   }
   string exeDir = CrParentDir(exePath);
   int rc = ShellExecuteW(0, "open", exePath, "", exeDir, 1);
   if(rc > 32)
      Print("CleanReplayBridge: Launched desktop companion: ", exePath);
   else
      Print("CleanReplayBridge: ShellExecuteW returned ", rc, " for ", exePath);
}

//+------------------------------------------------------------------+
//| EA Lifecycle                                                     |
//+------------------------------------------------------------------+
int OnInit()
{
   CrEnsureMailboxDirs();
   CrLoadHotkeys(g_hotkeys);
   g_last_cmd_seq = 0;
   g_evt_seq = 0;
   g_timer_ms = 200;
   CrWriteHeartbeat();
   CrMaybeAutoLaunchDesktop();
   EventSetMillisecondTimer(g_timer_ms);
   return(INIT_SUCCEEDED);
}

void OnDeinit(const int reason)
{
   EventKillTimer();
}

void OnTick()
{
   // Controller EA reacts on OnTimer / OnChartEvent only
}

void OnTimer()
{
   ulong nowMs = GetTickCount64();
   if(g_timer_ms <= 20 && (nowMs - g_last_batch_ms) >= 3000)
      CrSetTimerCadence(200);

   int processed = 0;
   while(processed < 16)
   {
      string cmdPath = "";
      long cmdSeq = -1;
      if(!CrFindNextCmdFile(g_last_cmd_seq, cmdPath, cmdSeq))
         break;

      string cmdJson = "";
      bool readOk = CrReadFileUtf8(cmdPath, cmdJson);
      FileDelete(cmdPath, FILE_COMMON);
      g_last_cmd_seq = cmdSeq;

      if(!readOk || !CrJsonValidate(cmdJson))
         CrEmitError(cmdSeq, "parse", -1, "invalid or unreadable command JSON");
      else
         CrDispatchCommand(cmdJson, cmdSeq);

      processed++;
   }

   if((GetTickCount64() - g_last_heartbeat_ms) >= 250)
      CrWriteHeartbeat();
}

void OnChartEvent(const int id,
                  const long &lparam,
                  const double &dparam,
                  const string &sparam)
{
   if(id == CHARTEVENT_CUSTOM + CR_EVT_KEY)
   {
      int vk = (int)(lparam & 0xFFFF);
      bool ctrl  = ((lparam & 0x10000) != 0);
      bool shift = ((lparam & 0x20000) != 0);
      bool alt   = ((lparam & 0x40000) != 0);
      int bindIdx = (int)((lparam >> 24) & 0xFF);

      string keyName = CrVkToKeyName(vk);
      string cmdId = sparam;
      if(bindIdx >= 0 && bindIdx < ArraySize(g_hotkeys) && StringLen(g_hotkeys[bindIdx].commandId) > 0)
         cmdId = g_hotkeys[bindIdx].commandId;

      long srcChartId = (long)dparam;
      string p = StringFormat("{\"key\":\"%s\",\"vk\":%d,\"ctrl\":%s,\"shift\":%s,\"alt\":%s,\"chart_id\":%I64d,\"commandId\":\"%s\"}",
                              CrJsonEscape(keyName), vk,
                              ctrl ? "true" : "false",
                              shift ? "true" : "false",
                              alt ? "true" : "false",
                              srcChartId,
                              CrJsonEscape(cmdId));
      CrWriteNextEvent(g_evt_seq, -1, "hotkey", p);
   }
}
//+------------------------------------------------------------------+
