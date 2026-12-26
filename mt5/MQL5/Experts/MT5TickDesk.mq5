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
   int curBars = Bars(sym, PERIOD_M1);
   if(outExpectedBars > 0 && curBars < outExpectedBars)
   {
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
            CrEnsureHelperAttached(g_pending_tpl[i].chart_id, sym, tf);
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
      SymbolSelect(sym, true);
      g_active_symbol = sym;
      g_active_point = point;
      if(sym != g_cur_bar_symbol)
         CrResetM1Accumulator(sym);

      string ackP = StringFormat("{\"symbol\":\"%s\",\"created\":%s,\"digits\":%I64d}",
                                 CrJsonEscape(sym), created ? "true" : "false", digits);
      CrLogBridge("INFO", StringFormat("init_symbol sym=%s created=%s digits=%I64d point=%.8f", sym, created ? "true" : "false", digits, point));
      CrEmitEvt(cmdSeq, "ack", ackP);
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
         removed += CrClearNamespace(g_charts[i].chart_id, ns);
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
      CrEmitEvt(cmdSeq, "template_ready", StringFormat("{\"chart_id\":%I64d,\"tpl_file\":\"%s\"}", cid, CrJsonEscape(tplFile)));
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
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"chart_id\":%I64d,\"helper_attached\":%s}", cid, helperOk ? "true" : "false"));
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
      CrEmitEvt(cmdSeq, "screenshot_ready", StringFormat("{\"chart_id\":%I64d,\"out_file\":\"%s\"}", cid, CrJsonEscape(outFile)));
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
   // controls InpAppExePath or the directory; EnableAutoLaunch defaults to false.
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
   }
}
//+------------------------------------------------------------------+

