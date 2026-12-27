//+------------------------------------------------------------------+
//| MT5TickDesk.mq5                                            |
//| Thin Controller EA (Zero OrderSend; optional shell32.dll ONLY    |
//| for auto-launching MT5TickDesk when Allow DLL imports is ON) |
//| Attaches to 1 idle chart tab; owns Common\Files\CleanReplay\     |
//+------------------------------------------------------------------+
#property copyright "MT5TickDesk"
#property version   "2.00"
#property strict

#define CR_IS_EXPERT 1
#include <CleanReplay\CleanReplayIpc.mqh>

#define CR_LOG_FILE      "CleanReplay\\mt5_bridge.log"
#define CR_LOG_PREV_FILE "CleanReplay\\mt5_bridge.prev.log"

#import "shell32.dll"
int ShellExecuteW(long hwnd, string operation, string file, string parameters, string directory, int showCmd);
#import

input bool   EnableAutoLaunch = true;  // Auto-launch standard %LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe (or InpAppExePath) when Allow DLL imports is ON
input string InpAppExePath    = "";    // Optional explicit local path to cleanreplay.exe (UNC paths rejected; install_path.txt is ignored)

struct CrManagedChart
{
   long            chart_id;
   string          symbol;
   ENUM_TIMEFRAMES tf;
};

struct CrPendingTplAttach
{
   long   chart_id;
   string local_tmp;
   ulong  ready_at_ms;
};

CrManagedChart     g_charts[];
CrPendingTplAttach g_pending_tpl[];
CrHotkeyBinding    g_hotkeys[];
long               g_last_cmd_seq      = 0;
long               g_unreadable_seq    = -1;
int                g_unreadable_tries  = 0;
long               g_evt_seq           = 0;
long            g_ea_instance_id    = 0;
bool            g_ticks_dirty       = false;
string          g_active_symbol     = "";
double          g_active_point      = 0.0;
string          g_cur_bar_symbol    = "";
bool            g_has_cur_bar       = false;
MqlRates        g_cur_bar;
MqlRates        g_m1_history[];
long            g_last_time_msc     = 0;
int             g_timer_ms          = 200;
ulong           g_last_batch_ms     = 0;
ulong           g_last_heartbeat_ms = 0;

void CrResetM1Accumulator(const string sym)
{
   g_cur_bar_symbol = sym;
   g_has_cur_bar = false;
   ArrayResize(g_m1_history, 0);
}

void CrPushM1HistoryBar(const MqlRates &bar)
{
   int n = ArraySize(g_m1_history);
   if(n > 0 && g_m1_history[n - 1].time == bar.time)
   {
      g_m1_history[n - 1] = bar;
      return;
   }
   if(n >= 100000)
   {
      // Keep bounded RAM (~6 MB max) while preserving latest 80,000 M1 bars (~55 days)
      int drop = 20000;
      for(int i = drop; i < n; i++)
         g_m1_history[i - drop] = g_m1_history[i];
      n -= drop;
      ArrayResize(g_m1_history, n);
   }
   ArrayResize(g_m1_history, n + 1, 256);
   g_m1_history[n] = bar;
}

void CrSyncM1RatesFromTicks(const string sym, const MqlTick &ticks[], const uint count, int &outExpectedBars)
{
   outExpectedBars = ArraySize(g_m1_history);
   if(count == 0)
      return;
   if(sym != g_cur_bar_symbol)
      CrResetM1Accumulator(sym);

   double pt = g_active_point;
   if(pt <= 0.0)
   {
      pt = SymbolInfoDouble(sym, SYMBOL_POINT);
      if(pt <= 0.0) pt = 0.00001;
      g_active_point = pt;
   }

   MqlRates batchRates[];
   int batchN = 0;
   ArrayResize(batchRates, 0, 256);

   for(uint ti = 0; ti < count; ti++)
   {
      double px = ticks[(int)ti].bid;
      if(px <= 0.0)
         continue;
      long barSec = (ticks[(int)ti].time_msc / 60000) * 60;
      datetime barTime = (datetime)barSec;
      int spPts = 0;
      if(ticks[(int)ti].ask >= px)
         spPts = (int)MathRound((ticks[(int)ti].ask - px) / pt);
      if(spPts < 0) spPts = 0;

      if(!g_has_cur_bar || barTime > g_cur_bar.time)
      {
         if(g_has_cur_bar)
         {
            CrPushM1HistoryBar(g_cur_bar);
            if(batchN == 0 || batchRates[batchN - 1].time != g_cur_bar.time)
            {
               ArrayResize(batchRates, batchN + 1, 256);
               batchRates[batchN] = g_cur_bar;
               batchN++;
            }
            else
            {
               batchRates[batchN - 1] = g_cur_bar;
            }
         }
         g_cur_bar.time        = barTime;
         g_cur_bar.open        = px;
         g_cur_bar.high        = px;
         g_cur_bar.low         = px;
         g_cur_bar.close       = px;
         g_cur_bar.tick_volume = 1;
         g_cur_bar.spread      = spPts;
         g_cur_bar.real_volume = 0;
         g_has_cur_bar         = true;
      }
      else if(barTime == g_cur_bar.time)
      {
         if(px > g_cur_bar.high) g_cur_bar.high = px;
         if(px < g_cur_bar.low)  g_cur_bar.low  = px;
         g_cur_bar.close = px;
         g_cur_bar.tick_volume++;
         if(spPts < g_cur_bar.spread) g_cur_bar.spread = spPts;
      }
      else
      {
         CrLogBridge("WARN", StringFormat("CrSyncM1RatesFromTicks skipped out-of-order tick sym=%s bar=%I64d cur=%I64d",
                                          sym, (long)barTime, (long)g_cur_bar.time));
      }
   }

   if(g_has_cur_bar)
   {
      CrPushM1HistoryBar(g_cur_bar);
      if(batchN == 0 || batchRates[batchN - 1].time != g_cur_bar.time)
      {
         ArrayResize(batchRates, batchN + 1, 256);
         batchRates[batchN] = g_cur_bar;
         batchN++;
      }
      else
      {
         batchRates[batchN - 1] = g_cur_bar;
      }
   }

   if(batchN > 0)
      CustomRatesUpdate(sym, batchRates);

   outExpectedBars = ArraySize(g_m1_history);
   static ulong s_last_heal_ms = 0;
   int curBars = Bars(sym, PERIOD_M1);
   ulong nowHeal = GetTickCount64();
   if(outExpectedBars > 0 && curBars > 0 && curBars < outExpectedBars && (nowHeal - s_last_heal_ms) >= 2000)
   {
      s_last_heal_ms = nowHeal;
      ResetLastError();
      int healed = CustomRatesUpdate(sym, g_m1_history);
      if(healed < 0)
         CrLogBridge("ERROR", StringFormat("CustomRatesUpdate heal failed sym=%s err=%d have=%d exp=%d", sym, GetLastError(), curBars, outExpectedBars));
      else
         CrLogBridge("WARN", StringFormat("CustomRatesUpdate healed sym=%s have=%d exp=%d updated=%d", sym, curBars, outExpectedBars, healed));
   }
}

bool CrEmitEvt(const long cmdSeq, const string eventName, const string payloadJson)
{
   return CrWriteNextEvent(g_evt_seq, cmdSeq, eventName, payloadJson, g_ea_instance_id);
}

void CrLogBridge(const string level, const string msg)
{
   int h = FileOpen(CR_LOG_FILE, FILE_READ | FILE_WRITE | FILE_BIN | FILE_COMMON);
   if(h == INVALID_HANDLE)
      h = FileOpen(CR_LOG_FILE, FILE_WRITE | FILE_BIN | FILE_COMMON);
   if(h == INVALID_HANDLE)
      return;

   ulong sz = FileSize(h);
   if(sz > 2097152) // rotate at 2 MiB
   {
      FileClose(h);
      FileDelete(CR_LOG_PREV_FILE, FILE_COMMON);
      FileMove(CR_LOG_FILE, FILE_COMMON, CR_LOG_PREV_FILE, FILE_COMMON | FILE_REWRITE);
      h = FileOpen(CR_LOG_FILE, FILE_WRITE | FILE_BIN | FILE_COMMON);
      if(h == INVALID_HANDLE)
         return;
   }
   FileSeek(h, 0, SEEK_END);

   MqlDateTime dt;
   TimeToStruct(TimeGMT(), dt);
   string ts = StringFormat("%04d-%02d-%02d %02d:%02d:%02d.%03d",
                            dt.year, dt.mon, dt.day, dt.hour, dt.min, dt.sec, (int)(GetTickCount64() % 1000));
   string line = ts + "|" + level + "|" + msg + "\n";
   uchar bytes[];
   int enc = StringToCharArray(line, bytes, 0, WHOLE_ARRAY, CP_UTF8);
   int wlen = (enc > 0 && bytes[enc - 1] == 0) ? (enc - 1) : enc;
   if(wlen > 0)
      FileWriteArray(h, bytes, 0, wlen);
   FileClose(h);
}

void CrHydrateM1FromSymbol(const string sym)
{
   CrResetM1Accumulator(sym);
   g_active_point = SymbolInfoDouble(sym, SYMBOL_POINT);
   if(g_active_point <= 0.0)
      g_active_point = 0.00001;
   MqlRates existing[];
   ArraySetAsSeries(existing, false);
   int copied = CopyRates(sym, PERIOD_M1, 0, 5000, existing);
   if(copied > 0)
   {
      for(int i = 0; i < copied; i++)
         CrPushM1HistoryBar(existing[i]);
      g_cur_bar = existing[copied - 1];
      g_has_cur_bar = true;
   }
}

void CrRecoverOpenReplayCharts()
{
   long cid = ChartFirst();
   while(cid >= 0)
   {
      string sym = ChartSymbol(cid);
      if(StringFind(sym, "RPL_") == 0)
      {
         ENUM_TIMEFRAMES tf = ChartPeriod(cid);
         CrTrackChart(cid, sym, tf);
         if(StringLen(g_active_symbol) == 0)
         {
            g_active_symbol = sym;
            CrHydrateM1FromSymbol(sym);
            MqlTick lastTick;
            if(SymbolInfoTick(sym, lastTick) && lastTick.time_msc > 0)
               g_last_time_msc = lastTick.time_msc;
         }
      }
      cid = ChartNext(cid);
   }
}

void CrRedrawSymbolCharts(const string sym)
{
   CrPruneClosedCharts();
   int n = ArraySize(g_charts);
   for(int i = 0; i < n; i++)
   {
      if(StringLen(sym) == 0 || g_charts[i].symbol == sym)
         ChartRedraw(g_charts[i].chart_id);
   }
}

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
   {
      ArrayResize(g_charts, writeIdx);
      int kh = 0;
      for(int hi = 0; hi < ArraySize(g_hitboxes); hi++)
      {
         if(StringLen(ChartSymbol(g_hitboxes[hi].chart_id)) > 0)
            g_hitboxes[kh++] = g_hitboxes[hi];
      }
      ArrayResize(g_hitboxes, kh);
      int ks = 0;
      for(int si = 0; si < ArraySize(g_scene_cache); si++)
      {
         if(StringLen(ChartSymbol(g_scene_cache[si].chart_id)) > 0)
            g_scene_cache[ks++] = g_scene_cache[si];
      }
      ArrayResize(g_scene_cache, ks);
   }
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

   static ulong s_tpl_seq = 0;
   s_tpl_seq++;
   string localTmp = StringFormat("cr_tmp_apply_%I64d_%I64u.tpl", cid, s_tpl_seq);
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
   // queue a non-blocking re-attach handled by OnTimer() instead of blocking Sleep(300).
   ChartRedraw(cid);
   int pn = ArraySize(g_pending_tpl);
   ArrayResize(g_pending_tpl, pn + 1);
   g_pending_tpl[pn].chart_id = cid;
   g_pending_tpl[pn].local_tmp = localTmp;
   g_pending_tpl[pn].ready_at_ms = GetTickCount64() + 350;
   return true;
}

void CrProcessPendingTemplateAttaches()
{
   int n = ArraySize(g_pending_tpl);
   if(n == 0) return;
   ulong nowMs = GetTickCount64();
   int writeIdx = 0;
   for(int i = 0; i < n; i++)
   {
      if(nowMs >= g_pending_tpl[i].ready_at_ms)
      {
         FileDelete(g_pending_tpl[i].local_tmp);
         string sym = ChartSymbol(g_pending_tpl[i].chart_id);
         ENUM_TIMEFRAMES tf = ChartPeriod(g_pending_tpl[i].chart_id);
         if(StringLen(sym) > 0)
         {
            CrEnsureHelperAttached(g_pending_tpl[i].chart_id, sym, tf);
            string tp = StringFormat("{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"event\":\"template_applied\"}",
                                     g_pending_tpl[i].chart_id, CrJsonEscape(sym), CrTfToString(tf));
            CrEmitEvt(-1, "chart_lifecycle", tp);
         }
      }
      else
      {
         g_pending_tpl[writeIdx] = g_pending_tpl[i];
         writeIdx++;
      }
   }
   if(writeIdx != n)
      ArrayResize(g_pending_tpl, writeIdx);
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
   json += StringFormat("\"ea_instance_id\":%I64d,", g_ea_instance_id);
   json += StringFormat("\"last_cmd_seq\":%I64d,", g_last_cmd_seq);
   json += StringFormat("\"last_evt_seq\":%I64d,", g_evt_seq);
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
   CrEmitEvt(cmdSeq, "error", payload);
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
      CrEmitEvt(cmdSeq, "ack", p);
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
      double contractSize = 0.0, tickVal = 0.0, volMin = 0.0, volMax = 0.0, volStep = 0.0;
      long stopsLvl = 0;
      CrJsonGetDouble(payload, "contract_size", contractSize, 0.0);
      CrJsonGetDouble(payload, "tick_value", tickVal, 0.0);
      CrJsonGetDouble(payload, "volume_min", volMin, 0.0);
      CrJsonGetDouble(payload, "volume_max", volMax, 0.0);
      CrJsonGetDouble(payload, "volume_step", volStep, 0.0);
      CrJsonGetLong(payload, "stops_level", stopsLvl, 0);
      if(contractSize > 0.0) CustomSymbolSetDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE, contractSize);
      if(tickVal > 0.0)      CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_VALUE, tickVal);
      if(volMin > 0.0)       CustomSymbolSetDouble(sym, SYMBOL_VOLUME_MIN, volMin);
      if(volMax > 0.0)       CustomSymbolSetDouble(sym, SYMBOL_VOLUME_MAX, volMax);
      if(volStep > 0.0)      CustomSymbolSetDouble(sym, SYMBOL_VOLUME_STEP, volStep);
      if(stopsLvl >= 0)      CustomSymbolSetInteger(sym, SYMBOL_TRADE_STOPS_LEVEL, (int)stopsLvl);
      SymbolSelect(sym, true);
      g_active_symbol = sym;
      g_active_point = point;
      if(sym != g_cur_bar_symbol)
         CrResetM1Accumulator(sym);

      string ackP = StringFormat("{\"symbol\":\"%s\",\"created\":%s,\"digits\":%I64d}",
                                 CrJsonEscape(sym), created ? "true" : "false", digits);
      CrLogBridge("INFO", StringFormat("init_symbol sym=%s created=%s digits=%I64d point=%.8f", sym, created ? "true" : "false", digits, point));
      CrEmitEvt(cmdSeq, "ack", ackP);
      CrEmitSymbolSpec(sym);
      CrEmitAccountInfo();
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
      CrResetM1Accumulator(sym);
      g_ticks_dirty = true;
      MqlTick afterTick;
      long residualMs = 0;
      if(SymbolInfoTick(sym, afterTick))
         residualMs = afterTick.time_msc;
      CrLogBridge(residualMs > 0 ? "WARN" : "INFO",
                  StringFormat("reset_symbol sym=%s del_ticks=%d del_rates=%d residual_tick_ms=%I64d", sym, delT, delR, residualMs));
      string ackP = StringFormat("{\"symbol\":\"%s\",\"deleted_ticks\":%d,\"deleted_rates\":%d}",
                                 CrJsonEscape(sym), delT, delR);
      CrEmitEvt(cmdSeq, "ack", ackP);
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

      g_last_batch_ms = GetTickCount64();
      CrSetTimerCadence(16);

      int added = 0;
      if(count > 0)
      {
         for(uint ti = 0; ti < count; ti++)
         {
            long expSec = ticks[(int)ti].time_msc / 1000;
            if(ticks[(int)ti].time != expSec)
               ticks[(int)ti].time = (datetime)expSec;
         }
         if(g_last_time_msc > 0 && ticks[0].time_msc < g_last_time_msc)
         {
            CrLogBridge("WARN", StringFormat("out_of_order_batch sym=%s seq=%I64d first_ms=%I64d last_ms=%I64d prev_last_ms=%I64d count=%u",
                                             sym, batchSeq, ticks[0].time_msc, ticks[(int)count - 1].time_msc, g_last_time_msc, count));
         }
         ResetLastError();
         added = CustomTicksAdd(sym, ticks);
         if(added < 0)
         {
            int mt5Err = GetLastError();
            CrLogBridge("ERROR", StringFormat("CustomTicksAdd failed sym=%s seq=%I64d err=%d count=%u first_ms=%I64d",
                                              sym, batchSeq, mt5Err, count, ticks[0].time_msc));
            FileDelete(relBatch, FILE_COMMON);
            CrEmitError(cmdSeq, action, mt5Err, StringFormat("CustomTicksAdd failed err=%d", mt5Err), batchSeq);
            return;
         }
         if(added < (int)count)
         {
            int mt5Err = GetLastError();
            CrLogBridge("WARN", StringFormat("CustomTicksAdd partial sym=%s seq=%I64d added=%d/%u err=%d first_ms=%I64d last_ms=%I64d prev_ms=%I64d",
                                             sym, batchSeq, added, count, mt5Err, ticks[0].time_msc, ticks[(int)count - 1].time_msc, g_last_time_msc));
            PrintFormat("MT5TickDesk: CustomTicksAdd added %d/%u ticks for %s (err=%d, first_ms=%I64d, last_ms=%I64d)",
                        added, count, sym, mt5Err, ticks[0].time_msc, ticks[(int)count - 1].time_msc);
         }
         if(added > 0)
         {
            int useCount = (added < (int)count) ? added : (int)count;
            if(ticks[useCount - 1].time_msc > g_last_time_msc)
               g_last_time_msc = ticks[useCount - 1].time_msc;
            int expectedM1 = 0;
            CrSyncM1RatesFromTicks(sym, ticks, (uint)useCount, expectedM1);
            g_ticks_dirty = true;
         }
      }
      FileDelete(relBatch, FILE_COMMON);
      g_active_symbol = sym;

      int m1Bars = Bars(sym, PERIOD_M1);
      string ackP = StringFormat("{\"symbol\":\"%s\",\"batch_seq\":%I64d,\"added\":%d,\"last_time_msc\":%I64d,\"m1_bars\":%d}",
                                 CrJsonEscape(sym), batchSeq, added, g_last_time_msc, m1Bars);
      CrEmitEvt(cmdSeq, "ack", ackP);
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
      CrPruneClosedCharts();
      long cid = 0;
      int existingN = ArraySize(g_charts);
      for(int i = 0; i < existingN; i++)
      {
         if(g_charts[i].symbol == sym && g_charts[i].tf == tf)
         {
            cid = g_charts[i].chart_id;
            break;
         }
      }
      if(cid <= 0)
         cid = ChartOpen(sym, tf);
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
      ChartSetInteger(cid, CHART_BRING_TO_TOP, true);
      ChartRedraw(cid);
      CrTrackChart(cid, sym, tf);

      int m1Bars = Bars(sym, PERIOD_M1);
      string ackP = StringFormat("{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"helper_attached\":%s,\"m1_bars\":%d}",
                                 cid, CrJsonEscape(sym), CrTimeframeToStr(tf), helperOk ? "true" : "false", m1Bars);
      CrEmitEvt(cmdSeq, "ack", ackP);
      CrEmitEvt(-1, "chart_lifecycle", StringFormat("{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"event\":\"opened\"}",
                                                    cid, CrJsonEscape(sym), CrTimeframeToStr(tf)));
      CrEmitChartViewport(cid);
      CrEmitSymbolSpec(sym);
      CrEmitAccountInfo();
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
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"applied_charts\":%d}", applied));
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
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"charts\":%d}", n));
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
      {
         removed += CrClearNamespace(g_charts[i].chart_id, ns);
         CrClearSceneForNamespace(g_charts[i].chart_id, ns);
      }
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"removed_count\":%d}", removed));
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

      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"bindings_count\":%d,\"notified_charts\":%d}", ArraySize(g_hotkeys), n));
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
      CrEmitEvt(cmdSeq, "drawings_ready", StringFormat("{\"dump_file\":\"%s\"}", CrJsonEscape(dumpFile)));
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

      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"restored_count\":%d}", restored));
      return;
   }

   if(action == "save_template")
   {
      long cid = 0;
      string targetTf = "";
      string tplFile = StringFormat("templates/tpl_%I64d.tpl", cmdSeq);
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetString(payload, "chart_tf", targetTf, "");
      CrJsonGetString(payload, "tpl_file", tplFile, tplFile);
      if(cid <= 0 && StringLen(targetTf) > 0)
      {
         ENUM_TIMEFRAMES wantTf = CrParseTimeframe(targetTf);
         for(int ci = 0; ci < ArraySize(g_charts); ci++)
         {
            if(g_charts[ci].tf == wantTf) { cid = g_charts[ci].chart_id; break; }
         }
      }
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
      CrEmitEvt(cmdSeq, "template_ready", StringFormat("{\"chart_id\":%I64d,\"tpl_file\":\"%s\"}", cid, CrJsonEscape(tplFile)));
      return;
   }

   if(action == "apply_template")
   {
      long cid = 0;
      string targetTf = "";
      string tplFile = "";
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetString(payload, "chart_tf", targetTf, "");
      CrJsonGetString(payload, "tpl_file", tplFile, "");
      if(cid <= 0 && StringLen(targetTf) > 0)
      {
         ENUM_TIMEFRAMES wantTf = CrParseTimeframe(targetTf);
         for(int ci = 0; ci < ArraySize(g_charts); ci++)
         {
            if(g_charts[ci].tf == wantTf) { cid = g_charts[ci].chart_id; break; }
         }
      }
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
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"chart_id\":%I64d,\"helper_attached\":%s}", cid, helperOk ? "true" : "false"));
      return;
   }

   if(action == "capture_screenshot")
   {
      long cid = 0, w = 0, h = 0;
      bool hideHud = false;
      string outFile = StringFormat("screenshots/shot_%I64d.png", cmdSeq);
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetString(payload, "out_file", outFile, outFile);
      CrJsonGetLong(payload, "width", w, 0);
      CrJsonGetLong(payload, "height", h, 0);
      CrJsonGetBool(payload, "hide_hud", hideHud, false);
      if(cid <= 0) cid = CrGetDefaultReplayChartId();
      if(cid <= 0)
      {
         CrEmitError(cmdSeq, action, -1, "no active replay chart");
         return;
      }
      if(w <= 0) w = ChartGetInteger(cid, CHART_WIDTH_IN_PIXELS);
      if(h <= 0) h = ChartGetInteger(cid, CHART_HEIGHT_IN_PIXELS);
      if(w < 100) w = 1280;
      if(h < 100) h = 720;

      string hiddenNames[];
      long hiddenTf[];
      if(hideHud)
      {
         int totalObj = ObjectsTotal(cid, -1, -1);
         for(int hi = 0; hi < totalObj; hi++)
         {
            string nm = ObjectName(cid, hi, -1, -1);
            if(StringFind(nm, "CR_HUD_") == 0)
            {
               int hn = ArraySize(hiddenNames);
               ArrayResize(hiddenNames, hn + 1);
               ArrayResize(hiddenTf, hn + 1);
               hiddenNames[hn] = nm;
               hiddenTf[hn] = ObjectGetInteger(cid, nm, OBJPROP_TIMEFRAMES);
               ObjectSetInteger(cid, nm, OBJPROP_TIMEFRAMES, OBJ_NO_PERIODS);
            }
         }
         if(ArraySize(hiddenNames) > 0)
         {
            ChartRedraw(cid);
            Sleep(25);
         }
      }

      string commonOut = "";
      if(!CrNormalizeRelPath(outFile, "screenshots", commonOut))
      {
         for(int hi = 0; hi < ArraySize(hiddenNames); hi++)
            ObjectSetInteger(cid, hiddenNames[hi], OBJPROP_TIMEFRAMES, hiddenTf[hi]);
         if(ArraySize(hiddenNames) > 0) ChartRedraw(cid);
         CrEmitError(cmdSeq, action, -1, "invalid out_file path");
         return;
      }

      string localTmp = "cr_tmp_shot.png";
      if(!ChartScreenShot(cid, localTmp, (int)w, (int)h, ALIGN_RIGHT))
      {
         int err = GetLastError();
         for(int hi = 0; hi < ArraySize(hiddenNames); hi++)
            ObjectSetInteger(cid, hiddenNames[hi], OBJPROP_TIMEFRAMES, hiddenTf[hi]);
         if(ArraySize(hiddenNames) > 0) ChartRedraw(cid);
         CrEmitError(cmdSeq, action, err, StringFormat("ChartScreenShot failed err=%d", err));
         return;
      }
      for(int hi = 0; hi < ArraySize(hiddenNames); hi++)
         ObjectSetInteger(cid, hiddenNames[hi], OBJPROP_TIMEFRAMES, hiddenTf[hi]);
      if(ArraySize(hiddenNames) > 0) ChartRedraw(cid);
      bool copied = CrCopyLocalToCommon(localTmp, commonOut);
      FileDelete(localTmp);
      if(!copied)
      {
         CrEmitError(cmdSeq, action, -1, "failed moving screenshot to Common\\Files");
         return;
      }
      CrEmitEvt(cmdSeq, "screenshot_ready", StringFormat("{\"chart_id\":%I64d,\"out_file\":\"%s\",\"width\":%I64d,\"height\":%I64d}", cid, CrJsonEscape(outFile), w, h));
      return;
   }

   if(action == "query_chart_state")
   {
      long cid = 0;
      CrJsonGetLong(payload, "chart_id", cid, 0);
      if(cid <= 0) cid = CrGetDefaultReplayChartId();
      if(cid > 0) CrEmitChartViewport(cid);
      CrEmitAccountInfo();
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"chart_id\":%I64d}", cid));
      return;
   }

   if(action == "query_symbol_spec")
   {
      string sym = g_active_symbol;
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      if(StringLen(sym) > 0) CrEmitSymbolSpec(sym);
      CrEmitAccountInfo();
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"symbol\":\"%s\"}", CrJsonEscape(sym)));
      return;
   }

   if(action == "clear_all_plugin_scenes")
   {
      CrClearAllPluginScenes();
      CrEmitEvt(cmdSeq, "ack", "{\"cleared\":true}");
      return;
   }

   if(action == "upload_sprite")
   {
      string spriteFile = "";
      string spriteId = "";
      CrJsonGetString(payload, "sprite_id", spriteId, "");
      CrJsonGetString(payload, "sprite_file", spriteFile, "");
      string rel = "";
      if(StringLen(spriteId) > 0 && CrNormalizeRelPath(spriteFile, "sprites", rel))
         CrEmitEvt(cmdSeq, "ack", StringFormat("{\"sprite_id\":\"%s\"}", CrJsonEscape(spriteId)));
      else
         CrEmitError(cmdSeq, action, -1, "invalid sprite_id or sprite_file");
      return;
   }

   if(action == "set_scene")
   {
      string ns = "";
      long cid = 0;
      long layerMask = 3;
      long sceneHash = 0;
      long genId = 0;
      CrJsonGetString(payload, "namespace", ns, "");
      CrJsonGetLong(payload, "chart_id", cid, 0);
      CrJsonGetLong(payload, "layer_mask", layerMask, 3);
      CrJsonGetLong(payload, "scene_hash", sceneHash, 0);
      CrJsonGetLong(payload, "generation_id", genId, 0);
      CrPruneClosedCharts();
      if(StringLen(ns) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing namespace");
         return;
      }
      string primArr = "[]";
      CrJsonGetArray(payload, "primitives", primArr);
      int appliedCharts = 0;
      if(cid > 0)
      {
         CrApplyScene(cid, ns, (uint)layerMask, sceneHash, genId, primArr);
         appliedCharts = 1;
      }
      else
      {
         for(int ci = 0; ci < ArraySize(g_charts); ci++)
         {
            CrApplyScene(g_charts[ci].chart_id, ns, (uint)layerMask, sceneHash, genId, primArr);
            appliedCharts++;
         }
         if(appliedCharts == 0)
         {
            CrEmitError(cmdSeq, action, -1, "no active replay chart");
            return;
         }
         cid = g_charts[0].chart_id;
      }
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"namespace\":\"%s\",\"chart_id\":%I64d,\"charts\":%d}", CrJsonEscape(ns), cid, appliedCharts));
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
      CrEmitEvt(cmdSeq, "ack", "{\"shutdown\":true}");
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

bool CrIsSafeLocalDesktopExe(const string exePath)
{
   int n = StringLen(exePath);
   if(n < 16) return false;
   // Reject UNC paths (\\server\share or //server/share) and traversal segments
   ushort c0 = StringGetCharacter(exePath, 0);
   ushort c1 = StringGetCharacter(exePath, 1);
   ushort c2 = StringGetCharacter(exePath, 2);
   if(c0 == '\\' || c0 == '/') return false;
   bool isAlpha = (c0 >= 'A' && c0 <= 'Z') || (c0 >= 'a' && c0 <= 'z');
   if(!isAlpha || c1 != ':' || (c2 != '\\' && c2 != '/')) return false;
   if(StringFind(exePath, "..") >= 0) return false;
   int lastSep = -1;
   for(int i = n - 1; i >= 0; i--)
   {
      ushort ch = StringGetCharacter(exePath, i);
      if(ch == '\\' || ch == '/') { lastSep = i; break; }
   }
   if(lastSep < 2) return false;
   string base = StringSubstr(exePath, lastSep + 1);
   StringToLower(base);
   // NOTE: Checking basename alone is NOT a full trust boundary if another process
   // controls InpAppExePath or the directory; EnableAutoLaunch defaults to true per user UX request
   // (only activates when user explicitly enables Allow DLL imports in MT5 Common tab).
   return (base == "cleanreplay.exe");
}

string CrDefaultPerUserDesktopExe()
{
   string common = TerminalInfoString(TERMINAL_COMMONDATA_PATH);
   StringReplace(common, "/", "\\");
   string suffix = "\\Roaming\\MetaQuotes\\Terminal\\Common";
   int pos = StringFind(common, suffix);
   if(pos > 0 && pos == StringLen(common) - StringLen(suffix))
      return StringSubstr(common, 0, pos) + "\\Local\\MT5TickDesk\\cleanreplay.exe";
   return "";
}

void CrMaybeAutoLaunchDesktop()
{
   if(!EnableAutoLaunch)
      return;
   if(CrIsDesktopHeartbeatFresh())
   {
      Print("MT5TickDesk: Desktop companion already running.");
      return;
   }
   string exePath = CrTrimExePath(InpAppExePath);
   if(StringLen(exePath) == 0)
      exePath = CrDefaultPerUserDesktopExe();
   if(StringLen(exePath) == 0)
   {
      Print("MT5TickDesk: Could not resolve default %LOCALAPPDATA%\\MT5TickDesk\\cleanreplay.exe path. Set InpAppExePath or start MT5TickDesk from Start Menu.");
      return;
   }
   if(!CrIsSafeLocalDesktopExe(exePath))
   {
      Print("MT5TickDesk: Auto-launch rejected unsafe path (must be a local drive path ending in cleanreplay.exe, no UNC or '..'): ", exePath);
      return;
   }
   if(!MQLInfoInteger(MQL_DLLS_ALLOWED))
   {
      Print("MT5TickDesk: Auto-launch skipped because 'Allow DLL imports' is disabled. Enable it in EA Common tab (or start ", exePath, " manually).");
      return;
   }
   string exeDir = CrParentDir(exePath);
   int rc = ShellExecuteW(0, "open", exePath, "", exeDir, 1);
   if(rc > 32)
      Print("MT5TickDesk: Launched desktop companion: ", exePath);
   else
      Print("MT5TickDesk: ShellExecuteW returned ", rc, " for ", exePath);
}

//+------------------------------------------------------------------+
//| EA Lifecycle                                                     |
//+------------------------------------------------------------------+
//+------------------------------------------------------------------+
//| Kernel v4 Telemetry + Single-Surface ARGB Scene Canvas           |
//+------------------------------------------------------------------+
struct CrHudHitbox
{
   long   chart_id;
   string ns;
   string element_id;
   int    x;
   int    y;
   int    w;
   int    h;
};

struct CrSceneCacheEntry
{
   long   chart_id;
   string ns;
   long   scene_hash;
   long   gen_id;
   bool   has_hud;
};

CrHudHitbox       g_hitboxes[];
CrSceneCacheEntry g_scene_cache[];
ulong             g_scroll_unlock_ms     = 0;
ulong             g_last_account_emit_ms = 0;

string CrTfToString(const ENUM_TIMEFRAMES tf)
{
   switch(tf)
   {
      case PERIOD_M1:  return "M1";
      case PERIOD_M5:  return "M5";
      case PERIOD_M15: return "M15";
      case PERIOD_M30: return "M30";
      case PERIOD_H1:  return "H1";
      case PERIOD_H4:  return "H4";
      case PERIOD_D1:  return "D1";
      case PERIOD_W1:  return "W1";
      case PERIOD_MN1: return "MN1";
      default:         return EnumToString(tf);
   }
}

void CrEmitChartViewport(const long cid)
{
   string sym = ChartSymbol(cid);
   if(StringLen(sym) == 0) return;
   ENUM_TIMEFRAMES tf = ChartPeriod(cid);
   int firstVis = (int)ChartGetInteger(cid, CHART_FIRST_VISIBLE_BAR);
   int visBars  = (int)ChartGetInteger(cid, CHART_VISIBLE_BARS);
   int rightIdx = firstVis - visBars + 1;
   if(rightIdx < 0) rightIdx = 0;
   long tLeft  = (long)iTime(sym, tf, firstVis);
   long tRight = (long)iTime(sym, tf, rightIdx);
   double pMin = ChartGetDouble(cid, CHART_PRICE_MIN);
   double pMax = ChartGetDouble(cid, CHART_PRICE_MAX);
   int wPx = (int)ChartGetInteger(cid, CHART_WIDTH_IN_PIXELS);
   int hPx = (int)ChartGetInteger(cid, CHART_HEIGHT_IN_PIXELS);
   int scale = (int)ChartGetInteger(cid, CHART_SCALE);
   double dpi = (double)TerminalInfoInteger(TERMINAL_SCREEN_DPI) / 96.0;
   if(dpi <= 0.0) dpi = 1.0;

   string p = StringFormat(
      "{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"first_visible_bar\":%d,\"visible_bars\":%d,\"time_left\":%I64d,\"time_right\":%I64d,\"price_min\":%.8f,\"price_max\":%.8f,\"width_px\":%d,\"height_px\":%d,\"chart_scale\":%d,\"dpi_scale\":%.2f}",
      cid, CrJsonEscape(sym), CrTfToString(tf), firstVis, visBars, tLeft, tRight, pMin, pMax, wPx, hPx, scale, dpi);
   CrEmitEvt(-1, "chart_viewport", p);
}

void CrEmitSymbolSpec(const string sym)
{
   if(StringLen(sym) == 0) return;
   int digits = (int)SymbolInfoInteger(sym, SYMBOL_DIGITS);
   double pt = SymbolInfoDouble(sym, SYMBOL_POINT);
   double tickSz = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   double tickVal = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_VALUE);
   double contract = SymbolInfoDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE);
   double vmin = SymbolInfoDouble(sym, SYMBOL_VOLUME_MIN);
   double vmax = SymbolInfoDouble(sym, SYMBOL_VOLUME_MAX);
   double vstep = SymbolInfoDouble(sym, SYMBOL_VOLUME_STEP);
   int stops = (int)SymbolInfoInteger(sym, SYMBOL_TRADE_STOPS_LEVEL);
   string p = StringFormat(
      "{\"symbol\":\"%s\",\"digits\":%d,\"point\":%.10f,\"tick_size\":%.10f,\"tick_value\":%.6f,\"contract_size\":%.4f,\"volume_min\":%.4f,\"volume_max\":%.4f,\"volume_step\":%.4f,\"stops_level\":%d}",
      CrJsonEscape(sym), digits, pt, tickSz, tickVal, contract, vmin, vmax, vstep, stops);
   CrEmitEvt(-1, "symbol_spec", p);
}

void CrEmitAccountInfo()
{
   long mode = AccountInfoInteger(ACCOUNT_TRADE_MODE);
   string modeStr = (mode == ACCOUNT_TRADE_MODE_DEMO) ? "demo"
                  : (mode == ACCOUNT_TRADE_MODE_CONTEST) ? "contest"
                  : (mode == ACCOUNT_TRADE_MODE_REAL) ? "real" : "unknown";
   string server = AccountInfoString(ACCOUNT_SERVER);
   string company = AccountInfoString(ACCOUNT_COMPANY);
   string currency = AccountInfoString(ACCOUNT_CURRENCY);
   double balance = AccountInfoDouble(ACCOUNT_BALANCE);
   long leverage = AccountInfoInteger(ACCOUNT_LEVERAGE);
   string p = StringFormat(
      "{\"trade_mode\":\"%s\",\"server\":\"%s\",\"company\":\"%s\",\"currency\":\"%s\",\"balance\":%.2f,\"leverage\":%I64d}",
      modeStr, CrJsonEscape(server), CrJsonEscape(company), CrJsonEscape(currency), balance, leverage);
   CrEmitEvt(-1, "account_info", p);
}

void CrClearSceneForNamespace(const long cid, const string ns)
{
   int keepH = 0;
   for(int i = 0; i < ArraySize(g_hitboxes); i++)
   {
      if(!(g_hitboxes[i].chart_id == cid && g_hitboxes[i].ns == ns))
         g_hitboxes[keepH++] = g_hitboxes[i];
   }
   ArrayResize(g_hitboxes, keepH);

   int keepS = 0;
   for(int i = 0; i < ArraySize(g_scene_cache); i++)
   {
      if(!(g_scene_cache[i].chart_id == cid && g_scene_cache[i].ns == ns))
         g_scene_cache[keepS++] = g_scene_cache[i];
   }
   ArrayResize(g_scene_cache, keepS);

   string nsTag = StringFormat("%08X", CrCrc32String(ns));
   string hudObj = StringFormat("CR_HUD_%I64d_%s", cid, nsTag);
   string resName = StringFormat("::cr_hud_%I64d_%s", cid, nsTag);
   if(ObjectFind(cid, hudObj) >= 0)
      ObjectDelete(cid, hudObj);
   ResourceFree(resName);
   ChartRedraw(cid);
}

void CrClearAllPluginScenes()
{
   ArrayResize(g_hitboxes, 0);
   ArrayResize(g_scene_cache, 0);
   long cid = ChartFirst();
   while(cid >= 0)
   {
      int total = ObjectsTotal(cid, -1, -1);
      for(int j = total - 1; j >= 0; j--)
      {
         string nm = ObjectName(cid, j, -1, -1);
         if(StringFind(nm, CR_PLG_PREFIX) == 0 || StringFind(nm, "CR_HUD_") == 0)
         {
            if(StringFind(nm, "CR_HUD_") == 0)
            {
               // Match exact casing created in CrApplyScene (::cr_hud_<cid>_<UPPER_HEX>)
               string resName = "::cr_hud_" + StringSubstr(nm, 7);
               ResourceFree(resName);
            }
            ObjectDelete(cid, nm);
         }
      }
      ChartRedraw(cid);
      cid = ChartNext(cid);
   }
}

void CrDrawFilledRectArgb(uint &buf[], const int bw, const int bh, const int rx, const int ry, const int rw, const int rh, const uint argb)
{
   int x0 = (rx < 0) ? 0 : rx;
   int y0 = (ry < 0) ? 0 : ry;
   int x1 = (rx + rw > bw) ? bw : (rx + rw);
   int y1 = (ry + rh > bh) ? bh : (ry + rh);
   for(int y = y0; y < y1; y++)
   {
      int row = y * bw;
      for(int x = x0; x < x1; x++)
         buf[row + x] = argb;
   }
}

void CrApplyScene(const long cid, const string ns, const uint layerMask, const long sceneHash, const long genId, const string primArrJson)
{
   string nsTag = StringFormat("%08X", CrCrc32String(ns));
   string hudObj = StringFormat("CR_HUD_%I64d_%s", cid, nsTag);
   string resName = StringFormat("::cr_hud_%I64d_%s", cid, nsTag);
   int cacheIdx = -1;
   for(int sc = 0; sc < ArraySize(g_scene_cache); sc++)
   {
      if(g_scene_cache[sc].chart_id == cid && g_scene_cache[sc].ns == ns)
      {
         cacheIdx = sc;
         if(genId > 0 && genId < g_scene_cache[sc].gen_id)
            return; // Ignore out-of-order older generation
         bool hudMissing = g_scene_cache[sc].has_hud && (ObjectFind(cid, hudObj) < 0);
         if(!hudMissing && sceneHash != 0 && g_scene_cache[sc].scene_hash == sceneHash)
            return;
         break;
      }
   }

   string items[];
   if(!CrJsonSplitArray(primArrJson, items))
      return; // Do NOT poison cache on parse failure

   if(cacheIdx < 0)
   {
      cacheIdx = ArraySize(g_scene_cache);
      ArrayResize(g_scene_cache, cacheIdx + 1);
      g_scene_cache[cacheIdx].chart_id = cid;
      g_scene_cache[cacheIdx].ns = ns;
      g_scene_cache[cacheIdx].has_hud = false;
   }
   g_scene_cache[cacheIdx].scene_hash = sceneHash;
   g_scene_cache[cacheIdx].gen_id = genId;

   double dpi = (double)TerminalInfoInteger(TERMINAL_SCREEN_DPI) / 96.0;
   if(dpi <= 0.0) dpi = 1.0;

   // Scope hitbox rebuild strictly to (cid, ns) so sibling plugins are never clobbered
   int keep = 0;
   for(int i = 0; i < ArraySize(g_hitboxes); i++)
   {
      if(!(g_hitboxes[i].chart_id == cid && g_hitboxes[i].ns == ns))
         g_hitboxes[keep++] = g_hitboxes[i];
   }
   ArrayResize(g_hitboxes, keep);

   // Dynamic canvas size from pill bounds
   int maxX = 220, maxY = 32;
   for(int i = 0; i < ArraySize(items); i++)
   {
      string pt = "";
      CrJsonGetString(items[i], "type", pt, "");
      if(pt == "pill" || pt == "hud_rect")
      {
         long lx = 0, ly = 0, lw = 80, lh = 28;
         CrJsonGetLong(items[i], "x", lx, 0);
         CrJsonGetLong(items[i], "y", ly, 0);
         CrJsonGetLong(items[i], "w", lw, 80);
         CrJsonGetLong(items[i], "h", lh, 28);
         if((int)(lx + lw + 4) > maxX) maxX = (int)(lx + lw + 4);
         if((int)(ly + lh + 4) > maxY) maxY = (int)(ly + lh + 4);
      }
   }
   int hudW = (int)MathRound(MathMin(maxX, 1200) * dpi);
   int hudH = (int)MathRound(MathMin(maxY, 400) * dpi);
   int anchorX = (int)MathRound(12 * dpi);
   int anchorY = (int)MathRound(28 * dpi);
   bool hasHud = false;
   uint hudBuf[];
   ArrayResize(hudBuf, hudW * hudH);
   ArrayInitialize(hudBuf, 0x00000000);
   // Positive pixel font height so DPI scaling is applied exactly once (negative = tenths of pt -> -10 was 1pt!)
   TextSetFont("Arial", (int)MathRound(11 * dpi), FW_BOLD);

   string keptNames[];
   for(int i = 0; i < ArraySize(items); i++)
   {
      string pType = "", pid = "", colorHex = "#171717", textStr = "", hitboxId = "";
      CrJsonGetString(items[i], "type", pType, "");
      CrJsonGetString(items[i], "id", pid, StringFormat("p%d", i));
      CrJsonGetString(items[i], "color", colorHex, "#171717");
      CrJsonGetString(items[i], "text", textStr, "");
      CrJsonGetString(items[i], "action_id", hitboxId, "");

      if(pType == "pill" || pType == "hud_rect")
      {
         if((layerMask & 2) == 0) continue;
         long lx = 0, ly = 0, lw = 80, lh = 28;
         CrJsonGetLong(items[i], "x", lx, 0);
         CrJsonGetLong(items[i], "y", ly, 0);
         CrJsonGetLong(items[i], "w", lw, 80);
         CrJsonGetLong(items[i], "h", lh, 28);
         color c = clrDimGray;
         CrParseColorHex(colorHex, c);
         uint argb = 0xE6000000 | (((uint)(c & 0xFF)) << 16) | ((uint)(c & 0xFF00)) | (((uint)(c & 0xFF0000)) >> 16);
         int dx = (int)MathRound(lx * dpi);
         int dy = (int)MathRound(ly * dpi);
         int dw = (int)MathRound(lw * dpi);
         int dh = (int)MathRound(lh * dpi);
         CrDrawFilledRectArgb(hudBuf, hudW, hudH, dx, dy, dw, dh, argb);
         if(StringLen(textStr) > 0)
            TextOut(textStr, dx + dw / 2, dy + dh / 2, TA_CENTER | TA_VCENTER, hudBuf, hudW, hudH, 0xFFFFFFFF, COLOR_FORMAT_ARGB_NORMALIZE);
         hasHud = true;
         if(StringLen(hitboxId) > 0)
         {
            int hn = ArraySize(g_hitboxes);
            ArrayResize(g_hitboxes, hn + 1);
            g_hitboxes[hn].chart_id = cid;
            g_hitboxes[hn].ns = ns;
            g_hitboxes[hn].element_id = hitboxId;
            g_hitboxes[hn].x = dx + anchorX;
            g_hitboxes[hn].y = dy + anchorY;
            g_hitboxes[hn].w = dw;
            g_hitboxes[hn].h = dh;
         }
         continue;
      }

      if((layerMask & 1) == 0) continue;
      string objName = CrMakePluginObjName(ns, pid);
      int kn = ArraySize(keptNames);
      ArrayResize(keptNames, kn + 1);
      keptNames[kn] = objName;

      long t1 = 0, t2 = 0, width = 1;
      double pr1 = 0.0, pr2 = 0.0;
      bool sel = false;
      CrJsonGetLong(items[i], "time_chart_sec", t1, 0);
      CrJsonGetLong(items[i], "time2_chart_sec", t2, t1);
      CrJsonGetDouble(items[i], "price", pr1, 0.0);
      CrJsonGetDouble(items[i], "price2", pr2, pr1);
      CrJsonGetLong(items[i], "width", width, 1);
      CrJsonGetBool(items[i], "selectable", sel, false);
      color clr = clrSteelBlue;
      CrParseColorHex(colorHex, clr);

      ENUM_OBJECT otype = OBJ_HLINE;
      if(pType == "arrow_buy")       otype = OBJ_ARROW_BUY;
      else if(pType == "arrow_sell") otype = OBJ_ARROW_SELL;
      else if(pType == "trend")      otype = OBJ_TREND;
      else if(pType == "vline")      otype = OBJ_VLINE;
      else if(pType == "hline")      otype = OBJ_HLINE;
      else continue;

      if(ObjectFind(cid, objName) < 0)
      {
         if(otype == OBJ_TREND)
            ObjectCreate(cid, objName, otype, 0, (datetime)t1, pr1, (datetime)t2, pr2);
         else
            ObjectCreate(cid, objName, otype, 0, (datetime)t1, pr1);
      }
      else
      {
         ObjectSetInteger(cid, objName, OBJPROP_TIME, 0, (datetime)t1);
         ObjectSetDouble(cid, objName, OBJPROP_PRICE, 0, pr1);
         if(otype == OBJ_TREND)
         {
            ObjectSetInteger(cid, objName, OBJPROP_TIME, 1, (datetime)t2);
            ObjectSetDouble(cid, objName, OBJPROP_PRICE, 1, pr2);
         }
      }
      ObjectSetInteger(cid, objName, OBJPROP_COLOR, clr);
      ObjectSetInteger(cid, objName, OBJPROP_WIDTH, (int)MathMax(1, MathMin(5, width)));
      ObjectSetInteger(cid, objName, OBJPROP_SELECTABLE, sel);
      ObjectSetInteger(cid, objName, OBJPROP_HIDDEN, true);
      ObjectSetInteger(cid, objName, OBJPROP_BACK, false);
      if(otype == OBJ_TREND)
      {
         ObjectSetInteger(cid, objName, OBJPROP_RAY_LEFT, false);
         ObjectSetInteger(cid, objName, OBJPROP_RAY_RIGHT, false);
      }
      if(StringLen(textStr) > 0)
         ObjectSetString(cid, objName, OBJPROP_TEXT, textStr);
   }

   // Diff & delete ghost world objects owned by this namespace that are no longer in primitives[]
   string nsPrefix = CrNamespacePrefix(ns);
   int totalObj = ObjectsTotal(cid, -1, -1);
   for(int oi = totalObj - 1; oi >= 0; oi--)
   {
      string nm = ObjectName(cid, oi, -1, -1);
      if(StringFind(nm, nsPrefix) != 0)
         continue;
      bool stillUsed = false;
      for(int ki = 0; ki < ArraySize(keptNames); ki++)
      {
         if(keptNames[ki] == nm) { stillUsed = true; break; }
      }
      if(!stillUsed)
         ObjectDelete(cid, nm);
   }

   g_scene_cache[cacheIdx].has_hud = hasHud;
   if(hasHud)
   {
      if(!ResourceCreate(resName, hudBuf, (uint)hudW, (uint)hudH, 0, 0, (uint)hudW, COLOR_FORMAT_ARGB_NORMALIZE))
         CrLogBridge("ERROR", StringFormat("ResourceCreate failed for %s err=%d", resName, GetLastError()));
      if(ObjectFind(cid, hudObj) < 0)
      {
         if(!ObjectCreate(cid, hudObj, OBJ_BITMAP_LABEL, 0, 0, 0))
            CrLogBridge("ERROR", StringFormat("ObjectCreate failed for %s err=%d", hudObj, GetLastError()));
      }
      ObjectSetInteger(cid, hudObj, OBJPROP_CORNER, CORNER_LEFT_UPPER);
      ObjectSetInteger(cid, hudObj, OBJPROP_XDISTANCE, anchorX);
      ObjectSetInteger(cid, hudObj, OBJPROP_YDISTANCE, anchorY);
      ObjectSetInteger(cid, hudObj, OBJPROP_BACK, false);
      ObjectSetInteger(cid, hudObj, OBJPROP_ZORDER, 1000);
      ObjectSetInteger(cid, hudObj, OBJPROP_SELECTABLE, false);
      ObjectSetInteger(cid, hudObj, OBJPROP_HIDDEN, true);
      if(!ObjectSetString(cid, hudObj, OBJPROP_BMPFILE, resName))
         CrLogBridge("ERROR", StringFormat("OBJPROP_BMPFILE failed for %s err=%d", hudObj, GetLastError()));
   }
   else
   {
      if(ObjectFind(cid, hudObj) >= 0) ObjectDelete(cid, hudObj);
      ResourceFree(resName);
   }
   ChartRedraw(cid);
}

int OnInit()
{
   CrEnsureMailboxDirs();
   CrLoadHotkeys(g_hotkeys);
   g_ea_instance_id = CrNowUtcMs() ^ (ChartID() & 0xFFFFF);
   if(g_ea_instance_id <= 0) g_ea_instance_id = 1;
   g_last_cmd_seq = 0;
   g_evt_seq = CrFindMaxEvtSeq();
   g_ticks_dirty = false;
   g_timer_ms = 200;
   CrRecoverOpenReplayCharts();
   CrLogBridge("INFO", StringFormat("OnInit ea_instance_id=%I64d active_sym=%s charts=%d build=%d", g_ea_instance_id, g_active_symbol, ArraySize(g_charts), (int)TerminalInfoInteger(TERMINAL_BUILD)));
   CrWriteHeartbeat();
   CrEmitAccountInfo();
   if(StringLen(g_active_symbol) > 0) CrEmitSymbolSpec(g_active_symbol);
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

   CrProcessPendingTemplateAttaches();

   // Safety watchdog: never let CHART_MOUSE_SCROLL stay disabled after interrupted drag
   if(g_scroll_unlock_ms > 0 && GetTickCount64() >= g_scroll_unlock_ms)
   {
      g_scroll_unlock_ms = 0;
      long defCid = CrGetDefaultReplayChartId();
      if(defCid > 0) ChartSetInteger(defCid, CHART_MOUSE_SCROLL, true);
   }

   int processed = 0;
   int bulkProcessed = 0;
   while(processed < 16 && bulkProcessed < 4)
   {
      string cmdPath = "";
      long cmdSeq = -1;
      if(!CrFindNextCmdFile(g_last_cmd_seq, cmdPath, cmdSeq))
         break;

      string cmdJson = "";
      bool readOk = CrReadFileUtf8(cmdPath, cmdJson);
      if(!readOk)
      {
         if(g_unreadable_seq != cmdSeq)
         {
            g_unreadable_seq = cmdSeq;
            g_unreadable_tries = 1;
            break; // retry on next timer tick before deleting
         }
         if(g_unreadable_tries < 3)
         {
            g_unreadable_tries++;
            break;
         }
      }
      g_unreadable_seq = -1;
      g_unreadable_tries = 0;
      FileDelete(cmdPath, FILE_COMMON);
      g_last_cmd_seq = cmdSeq;

      if(!readOk || !CrJsonValidate(cmdJson))
         CrEmitError(cmdSeq, "parse", -1, "invalid or unreadable command JSON");
      else
      {
         if(StringFind(cmdJson, "\"bulk\":true") >= 0)
            bulkProcessed++;
         CrDispatchCommand(cmdJson, cmdSeq);
      }

      processed++;
   }

   if(g_ticks_dirty)
   {
      CrRedrawSymbolCharts(g_active_symbol);
      g_ticks_dirty = false;
   }

   if((GetTickCount64() - g_last_heartbeat_ms) >= 250)
      CrWriteHeartbeat();

   // Periodically refresh account_info (5s) so mid-session Demo->Real switch always locks paper-trader
   if((GetTickCount64() - g_last_account_emit_ms) >= 5000)
   {
      g_last_account_emit_ms = GetTickCount64();
      CrEmitAccountInfo();
   }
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
      long srcChartId = (long)dparam;
      string cmdId = sparam;
      int pipePos = StringFind(sparam, "|");
      if(pipePos > 0)
      {
         srcChartId = StringToInteger(StringSubstr(sparam, 0, pipePos));
         cmdId = StringSubstr(sparam, pipePos + 1);
      }
      if(bindIdx >= 0 && bindIdx < ArraySize(g_hotkeys) && StringLen(g_hotkeys[bindIdx].commandId) > 0)
         cmdId = g_hotkeys[bindIdx].commandId;

      string p = StringFormat("{\"key\":\"%s\",\"vk\":%d,\"ctrl\":%s,\"shift\":%s,\"alt\":%s,\"chart_id\":%I64d,\"commandId\":\"%s\"}",
                              CrJsonEscape(keyName), vk,
                              ctrl ? "true" : "false",
                              shift ? "true" : "false",
                              alt ? "true" : "false",
                              srcChartId,
                              CrJsonEscape(cmdId));
      CrEmitEvt(-1, "hotkey", p);
      return;
   }

   if(id == CHARTEVENT_CUSTOM + CR_EVT_CHART_VIEWPORT)
   {
      ENUM_TIMEFRAMES curTf = ChartPeriod(lparam);
      for(int ci = 0; ci < ArraySize(g_charts); ci++)
      {
         if(g_charts[ci].chart_id == lparam && g_charts[ci].tf != curTf)
         {
            g_charts[ci].tf = curTf;
            CrEmitEvt(-1, "chart_lifecycle", StringFormat("{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"event\":\"tf_changed\"}",
                                                          lparam, CrJsonEscape(g_charts[ci].symbol), CrTfToString(curTf)));
            break;
         }
      }
      CrEmitChartViewport(lparam);
      return;
   }

   if(id == CHARTEVENT_CUSTOM + CR_EVT_POINTER)
   {
      string parts[];
      if(StringSplit(sparam, '|', parts) >= 5)
      {
         long srcCid = StringToInteger(parts[0]);
         string pKind = parts[1];
         int px = (int)StringToInteger(parts[2]);
         int py = (int)StringToInteger(parts[3]);
         long pt = StringToInteger(parts[4]);
         if(pKind == "click")
         {
            for(int i = 0; i < ArraySize(g_hitboxes); i++)
            {
               if(g_hitboxes[i].chart_id == srcCid &&
                  px >= g_hitboxes[i].x && px < g_hitboxes[i].x + g_hitboxes[i].w &&
                  py >= g_hitboxes[i].y && py < g_hitboxes[i].y + g_hitboxes[i].h)
               {
                  string ap = StringFormat("{\"chart_id\":%I64d,\"element_id\":\"%s\",\"x\":%d,\"y\":%d}",
                                           srcCid, CrJsonEscape(g_hitboxes[i].element_id), px, py);
                  CrEmitEvt(-1, "scene_action", ap);
                  return;
               }
            }
         }
         string pp = StringFormat("{\"chart_id\":%I64d,\"kind\":\"%s\",\"x\":%d,\"y\":%d,\"time_chart_sec\":%I64d,\"price\":%.8f}",
                                  srcCid, CrJsonEscape(pKind), px, py, pt, dparam);
         CrEmitEvt(-1, "pointer_event", pp);
      }
      return;
   }

   if(id == CHARTEVENT_CUSTOM + CR_EVT_OBJECT_CHANGED)
   {
      int pipePos = StringFind(sparam, "|");
      if(pipePos == 1)
      {
         string kindCh = StringSubstr(sparam, 0, 1);
         string change = (kindCh == "X") ? "deleted" : (kindCh == "E") ? "edited" : "drag_end";
         string objName = CR_PLG_PREFIX + StringSubstr(sparam, 2);
         long srcCid = (kindCh == "X" && lparam > 0) ? lparam : CrGetDefaultReplayChartId();
         long timeSec = (kindCh == "X") ? 0 : lparam;
         if(kindCh != "X")
         {
            for(int ci = 0; ci < ArraySize(g_charts); ci++)
            {
               if(ObjectFind(g_charts[ci].chart_id, objName) >= 0)
               {
                  srcCid = g_charts[ci].chart_id;
                  break;
               }
            }
         }
         string op = StringFormat("{\"chart_id\":%I64d,\"object_name\":\"%s\",\"change\":\"%s\",\"time_chart_sec\":%I64d,\"price\":%.8f}",
                                  srcCid, CrJsonEscape(objName), change, timeSec, dparam);
         CrEmitEvt(-1, "object_changed", op);
      }
      return;
   }
}
//+------------------------------------------------------------------+

