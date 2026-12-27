//+------------------------------------------------------------------+
//| MT5TickDesk.mq5                                            |
//| Thin Controller EA (Zero OrderSend; optional shell32.dll ONLY    |
//| for auto-launching MT5TickDesk when Allow DLL imports is ON) |
//| Attaches to 1 idle chart tab; owns Common\Files\CleanReplay\     |
//+------------------------------------------------------------------+
#property copyright "MT5TickDesk"
#property version   "3.00"
#property strict

#define CR_IS_EXPERT 1
#include <CleanReplay\CleanReplayIpc.mqh>

#define CR_LOG_FILE      "CleanReplay\\mt5_bridge.log"
#define CR_LOG_PREV_FILE "CleanReplay\\mt5_bridge.prev.log"
#define CR_EA_VERSION    "3.0.2"

#import "shell32.dll"
int ShellExecuteW(long hwnd, string operation, string file, string parameters, string directory, int showCmd);
#import

input bool   EnableAutoLaunch = true;  // Auto-launch standard %LOCALAPPDATA%\MT5TickDesk\cleanreplay.exe (or InpAppExePath) when Allow DLL imports is ON
input string InpAppExePath    = "";    // Optional explicit local path to cleanreplay.exe (UNC paths rejected; install_path.txt is ignored)
input bool   InpUseRatesSync  = false; // Default false: MT5 native tick-to-bar builder is single source of truth; toggle true only for A/B oracle test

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

struct CrPendingCmd
{
   long   seq;
   string rel_path;
};

struct CrSymbolSnapshot
{
   bool   valid;
   string group;
   long   digits;
   double point;
   double tick_size;
   double tick_value;
   double contract_size;
   double vol_min;
   double vol_max;
   double vol_step;
   long   stops_level;
   long   spread_float;
   long   chart_mode;
   long   calc_mode;
   string cur_base;
   string cur_profit;
   string cur_margin;
};

CrManagedChart     g_charts[];
CrPendingTplAttach g_pending_tpl[];
CrHotkeyBinding    g_hotkeys[];
long               g_last_cmd_seq           = 0;
long               g_unreadable_seq         = -1;
ulong              g_unreadable_first_ms    = 0;
long               g_evt_seq                = 0;
long               g_ea_instance_id         = 0;
ulong              g_current_epoch          = 0;
long               g_last_applied_batch_seq = 0;
string             g_last_applied_symbol    = "";
bool               g_ticks_dirty            = false;
string             g_active_symbol          = "";
double             g_active_point           = 0.0;
string             g_cur_bar_symbol         = "";
bool               g_has_cur_bar            = false;
MqlRates           g_cur_bar;
MqlRates           g_m1_history[];
long               g_last_time_msc          = 0;
int                g_timer_ms               = 200;
ulong              g_last_batch_ms          = 0;
ulong              g_last_heartbeat_ms      = 0;

void CrResetM1Accumulator(const string sym)
{
   g_cur_bar_symbol = sym;
   g_active_point = 0.0;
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
      static int s_evict_warn_count = 0;
      s_evict_warn_count++;
      string evMsg = StringFormat("CrSyncM1RatesFromTicks evicted %d oldest M1 bars (cap=100000, retained=%d, sym=%s)", drop, n, g_cur_bar_symbol);
      CrLogBridge("WARN", evMsg);
      if(s_evict_warn_count == 1 || (s_evict_warn_count % 10) == 0)
         CrEmitError(-1, "rates_sync_evict", 0, evMsg);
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
      if(ticks[(int)ti].ask > 0.0 && ticks[(int)ti].ask >= px)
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
   int h = FileOpen(CR_LOG_FILE, FILE_READ | FILE_WRITE | FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_BIN | FILE_COMMON);
   if(h == INVALID_HANDLE)
   {
      if(!FileIsExist(CR_LOG_FILE, FILE_COMMON))
         h = FileOpen(CR_LOG_FILE, FILE_WRITE | FILE_SHARE_READ | FILE_BIN | FILE_COMMON);
   }
   if(h == INVALID_HANDLE)
      return;

   ulong sz = FileSize(h);
   if(sz > 2097152) // rotate at 2 MiB
   {
      FileClose(h);
      FileDelete(CR_LOG_PREV_FILE, FILE_COMMON);
      FileMove(CR_LOG_FILE, FILE_COMMON, CR_LOG_PREV_FILE, FILE_COMMON | FILE_REWRITE);
      h = FileOpen(CR_LOG_FILE, FILE_WRITE | FILE_SHARE_READ | FILE_BIN | FILE_COMMON);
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
   long closedIds[];
   string closedSyms[];
   ENUM_TIMEFRAMES closedTfs[];
   for(int i = 0; i < n; i++)
   {
      string sym = ChartSymbol(g_charts[i].chart_id);
      if(StringLen(sym) > 0)
      {
         g_charts[writeIdx] = g_charts[i];
         writeIdx++;
      }
      else
      {
         int cn = ArraySize(closedIds);
         ArrayResize(closedIds, cn + 1);
         ArrayResize(closedSyms, cn + 1);
         ArrayResize(closedTfs, cn + 1);
         closedIds[cn] = g_charts[i].chart_id;
         closedSyms[cn] = g_charts[i].symbol;
         closedTfs[cn] = g_charts[i].tf;
      }
   }
   if(writeIdx != n)
   {
      ArrayResize(g_charts, writeIdx);
      for(int ci = 0; ci < ArraySize(closedIds); ci++)
      {
         CrEmitEvt(-1, "chart_lifecycle",
                   StringFormat("{\"chart_id\":%I64d,\"symbol\":\"%s\",\"timeframe\":\"%s\",\"event\":\"closed\"}",
                                closedIds[ci], CrJsonEscape(closedSyms[ci]), CrTimeframeToStr(closedTfs[ci])));
      }
      int kp = 0;
      for(int pi = 0; pi < ArraySize(g_pending_tpl); pi++)
      {
         if(StringLen(ChartSymbol(g_pending_tpl[pi].chart_id)) > 0)
            g_pending_tpl[kp++] = g_pending_tpl[pi];
         else
            FileDelete(g_pending_tpl[pi].local_tmp);
      }
      ArrayResize(g_pending_tpl, kp);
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
   string want = StringFormat("CleanReplayHelper[%I64d]", ChartID());
   int total = ChartIndicatorsTotal(cid, 0);
   for(int i = 0; i < total; i++)
   {
      string name = ChartIndicatorName(cid, 0, i);
      if(name == want)
         return true;
   }
   return false;
}

bool CrEnsureHelperAttached(const long cid, const string sym, const ENUM_TIMEFRAMES tf)
{
   if(CrIsHelperAttached(cid))
      return true;

   // Remove any stale helper pointing to a different bridge ChartID
   int total = ChartIndicatorsTotal(cid, 0);
   for(int i = total - 1; i >= 0; i--)
   {
      string name = ChartIndicatorName(cid, 0, i);
      if(StringFind(name, "CleanReplayHelper") >= 0)
         ChartIndicatorDelete(cid, 0, name);
   }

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
                                     g_pending_tpl[i].chart_id, CrJsonEscape(sym), CrTimeframeToStr(tf));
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
   json += StringFormat("\"current_epoch\":%I64u,", g_current_epoch);
   json += StringFormat("\"last_applied_batch_seq\":%I64d,", g_last_applied_batch_seq);
   json += StringFormat("\"ea_version\":\"%s\",", CR_EA_VERSION);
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

void CrEmitError(const long cmdSeq, const string action, const int errCode, const string msg, const long batchSeq = -1, const ulong epoch = 0, const int addedCount = -1)
{
   string payload = "{";
   payload += StringFormat("\"action\":\"%s\",", CrJsonEscape(action));
   payload += StringFormat("\"err_code\":%d,", errCode);
   payload += StringFormat("\"message\":\"%s\"", CrJsonEscape(msg));
   if(batchSeq >= 0)
      payload += StringFormat(",\"batch_seq\":%I64d", batchSeq);
   if(epoch > 0)
      payload += StringFormat(",\"epoch\":%I64u", epoch);
   if(addedCount >= 0)
      payload += StringFormat(",\"added_count\":%d", addedCount);
   payload += "}";
   CrEmitEvt(cmdSeq, "error", payload);
}

CrSymbolSnapshot CrSnapshotCustomSymbol(const string sym)
{
   CrSymbolSnapshot snap;
   snap.valid = false;
   if(StringLen(sym) == 0 || !SymbolInfoInteger(sym, SYMBOL_CUSTOM))
      return snap;
   snap.valid = true;
   string path = SymbolInfoString(sym, SYMBOL_PATH);
   snap.group = "CleanReplay";
   if(StringFind(path, "Custom\\") == 0)
   {
      string rest = StringSubstr(path, 7);
      string tail = "\\" + sym;
      int pos = StringLen(rest) - StringLen(tail);
      if(pos > 0 && StringSubstr(rest, pos) == tail)
         snap.group = StringSubstr(rest, 0, pos);
   }
   snap.digits        = SymbolInfoInteger(sym, SYMBOL_DIGITS);
   snap.point         = SymbolInfoDouble(sym, SYMBOL_POINT);
   snap.tick_size     = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
   snap.tick_value    = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_VALUE);
   snap.contract_size = SymbolInfoDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE);
   snap.vol_min       = SymbolInfoDouble(sym, SYMBOL_VOLUME_MIN);
   snap.vol_max       = SymbolInfoDouble(sym, SYMBOL_VOLUME_MAX);
   snap.vol_step      = SymbolInfoDouble(sym, SYMBOL_VOLUME_STEP);
   snap.stops_level   = SymbolInfoInteger(sym, SYMBOL_TRADE_STOPS_LEVEL);
   snap.spread_float  = SymbolInfoInteger(sym, SYMBOL_SPREAD_FLOAT);
   snap.chart_mode    = SymbolInfoInteger(sym, SYMBOL_CHART_MODE);
   snap.calc_mode     = SymbolInfoInteger(sym, SYMBOL_TRADE_CALC_MODE);
   snap.cur_base      = SymbolInfoString(sym, SYMBOL_CURRENCY_BASE);
   snap.cur_profit    = SymbolInfoString(sym, SYMBOL_CURRENCY_PROFIT);
   snap.cur_margin    = SymbolInfoString(sym, SYMBOL_CURRENCY_MARGIN);
   return snap;
}

bool CrApplySymbolSnapshot(const string sym, const CrSymbolSnapshot &snap)
{
   bool ok = true;
   ok &= CustomSymbolSetInteger(sym, SYMBOL_DIGITS, (int)snap.digits);
   if(snap.point > 0.0)         ok &= CustomSymbolSetDouble(sym, SYMBOL_POINT, snap.point);
   if(snap.tick_size > 0.0)     ok &= CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_SIZE, snap.tick_size);
   ok &= CustomSymbolSetInteger(sym, SYMBOL_CHART_MODE, (int)snap.chart_mode);
   ok &= CustomSymbolSetInteger(sym, SYMBOL_SPREAD_FLOAT, (int)snap.spread_float);
   if(snap.contract_size > 0.0) ok &= CustomSymbolSetDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE, snap.contract_size);
   if(snap.tick_value > 0.0)    ok &= CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_VALUE, snap.tick_value);
   if(snap.vol_min > 0.0)       ok &= CustomSymbolSetDouble(sym, SYMBOL_VOLUME_MIN, snap.vol_min);
   if(snap.vol_max > 0.0)       ok &= CustomSymbolSetDouble(sym, SYMBOL_VOLUME_MAX, snap.vol_max);
   if(snap.vol_step > 0.0)      ok &= CustomSymbolSetDouble(sym, SYMBOL_VOLUME_STEP, snap.vol_step);
   if(snap.stops_level >= 0)    ok &= CustomSymbolSetInteger(sym, SYMBOL_TRADE_STOPS_LEVEL, (int)snap.stops_level);
   if(snap.calc_mode >= 0)      ok &= CustomSymbolSetInteger(sym, SYMBOL_TRADE_CALC_MODE, (int)snap.calc_mode);
   if(StringLen(snap.cur_base) > 0)   ok &= CustomSymbolSetString(sym, SYMBOL_CURRENCY_BASE, snap.cur_base);
   if(StringLen(snap.cur_profit) > 0) ok &= CustomSymbolSetString(sym, SYMBOL_CURRENCY_PROFIT, snap.cur_profit);
   if(StringLen(snap.cur_margin) > 0) ok &= CustomSymbolSetString(sym, SYMBOL_CURRENCY_MARGIN, snap.cur_margin);
   return ok;
}

bool CrRebuildCustomSymbol(const string sym, string &outErr)
{
   outErr = "";
   CrSymbolSnapshot snap = CrSnapshotCustomSymbol(sym);
   if(!snap.valid)
   {
      outErr = "symbol is not a custom symbol";
      return false;
   }
   // Close charts bound to sym so MT5 releases the symbol handle before CustomSymbolDelete
   long cid = ChartFirst();
   while(cid >= 0)
   {
      long nextCid = ChartNext(cid);
      if(ChartSymbol(cid) == sym)
         ChartClose(cid);
      cid = nextCid;
   }
   SymbolSelect(sym, false);
   bool deleted = false;
   for(int attempt = 0; attempt < 10; attempt++)
   {
      ResetLastError();
      if(CustomSymbolDelete(sym))
      {
         deleted = true;
         break;
      }
      Sleep(50);
   }
   if(!deleted)
   {
      outErr = StringFormat("CustomSymbolDelete failed err=%d", GetLastError());
      return false;
   }
   ResetLastError();
   if(!CustomSymbolCreate(sym, snap.group))
   {
      outErr = StringFormat("CustomSymbolCreate failed err=%d", GetLastError());
      return false;
   }
   if(!CrApplySymbolSnapshot(sym, snap))
   {
      outErr = StringFormat("reapply symbol snapshot failed err=%d", GetLastError());
      return false;
   }
   if(!SymbolSelect(sym, true))
   {
      outErr = StringFormat("SymbolSelect failed err=%d", GetLastError());
      return false;
   }
   return true;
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
      bool wipeDetected = false;
      if(!SymbolInfoInteger(sym, SYMBOL_CUSTOM))
      {
         ResetLastError();
         created = CustomSymbolCreate(sym, group);
         if(!created)
         {
            int err = GetLastError();
            CrEmitError(cmdSeq, action, err, StringFormat("CustomSymbolCreate failed err=%d", err));
            return;
         }
         wipeDetected = true;
      }
      else
      {
         long oldDigits = SymbolInfoInteger(sym, SYMBOL_DIGITS);
         double oldPt = SymbolInfoDouble(sym, SYMBOL_POINT);
         double oldTs = SymbolInfoDouble(sym, SYMBOL_TRADE_TICK_SIZE);
         if(oldDigits != digits || MathAbs(oldPt - point) > 1e-12 || MathAbs(oldTs - tickSize) > 1e-12)
            wipeDetected = true;
      }

      bool ok = true;
      ResetLastError();
      ok &= CustomSymbolSetInteger(sym, SYMBOL_DIGITS, (int)digits);
      ok &= CustomSymbolSetDouble(sym, SYMBOL_POINT, point);
      ok &= CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_SIZE, tickSize);
      ok &= CustomSymbolSetInteger(sym, SYMBOL_CHART_MODE, SYMBOL_CHART_MODE_BID);
      ok &= CustomSymbolSetInteger(sym, SYMBOL_SPREAD_FLOAT, (spreadMode > 0) ? 1 : 0);
      double contractSize = 0.0, tickVal = 0.0, volMin = 0.0, volMax = 0.0, volStep = 0.0;
      long stopsLvl = 0, calcMode = -1;
      string curBase = "", curProfit = "", curMargin = "";
      CrJsonGetDouble(payload, "contract_size", contractSize, 0.0);
      CrJsonGetDouble(payload, "tick_value", tickVal, 0.0);
      CrJsonGetDouble(payload, "volume_min", volMin, 0.0);
      CrJsonGetDouble(payload, "volume_max", volMax, 0.0);
      CrJsonGetDouble(payload, "volume_step", volStep, 0.0);
      CrJsonGetLong(payload, "stops_level", stopsLvl, 0);
      CrJsonGetLong(payload, "calc_mode", calcMode, -1);
      CrJsonGetString(payload, "currency_base", curBase, "");
      CrJsonGetString(payload, "currency_profit", curProfit, "");
      CrJsonGetString(payload, "currency_margin", curMargin, "");
      if(contractSize > 0.0) ok &= CustomSymbolSetDouble(sym, SYMBOL_TRADE_CONTRACT_SIZE, contractSize);
      if(tickVal > 0.0)      ok &= CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_VALUE, tickVal);
      if(volMin > 0.0)       ok &= CustomSymbolSetDouble(sym, SYMBOL_VOLUME_MIN, volMin);
      if(volMax > 0.0)       ok &= CustomSymbolSetDouble(sym, SYMBOL_VOLUME_MAX, volMax);
      if(volStep > 0.0)      ok &= CustomSymbolSetDouble(sym, SYMBOL_VOLUME_STEP, volStep);
      if(stopsLvl >= 0)      ok &= CustomSymbolSetInteger(sym, SYMBOL_TRADE_STOPS_LEVEL, (int)stopsLvl);
      if(calcMode >= 0)      ok &= CustomSymbolSetInteger(sym, SYMBOL_TRADE_CALC_MODE, (int)calcMode);
      if(StringLen(curBase) > 0)   ok &= CustomSymbolSetString(sym, SYMBOL_CURRENCY_BASE, curBase);
      if(StringLen(curProfit) > 0) ok &= CustomSymbolSetString(sym, SYMBOL_CURRENCY_PROFIT, curProfit);
      if(StringLen(curMargin) > 0) ok &= CustomSymbolSetString(sym, SYMBOL_CURRENCY_MARGIN, curMargin);
      bool selOk = SymbolSelect(sym, true);
      if(!ok || !selOk)
      {
         int err = GetLastError();
         CrEmitError(cmdSeq, action, err, StringFormat("init_symbol property/select failed err=%d ok=%s sel=%s", err, ok ? "true" : "false", selOk ? "true" : "false"));
         return;
      }
      if(sym != g_active_symbol || wipeDetected)
      {
         g_last_time_msc = 0;
         g_last_applied_batch_seq = 0;
         g_last_applied_symbol = "";
         CrResetM1Accumulator(sym);
      }
      g_active_symbol = sym;
      g_active_point = point;

      string ackP = StringFormat("{\"symbol\":\"%s\",\"created\":%s,\"digits\":%I64d}",
                                 CrJsonEscape(sym), created ? "true" : "false", digits);
      CrLogBridge("INFO", StringFormat("init_symbol sym=%s created=%s digits=%I64d point=%.8f wipe=%s", sym, created ? "true" : "false", digits, point, wipeDetected ? "true" : "false"));
      CrEmitEvt(cmdSeq, "ack", ackP);
      CrEmitSymbolSpec(sym);
      CrEmitAccountInfo();
      CrWriteHeartbeat();
      return;
   }

   if(action == "reset_symbol")
   {
      string sym = g_active_symbol;
      long rawEpoch = 0;
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      CrJsonGetLong(payload, "epoch", rawEpoch, 0);
      ulong reqEpoch = (rawEpoch > 0) ? (ulong)rawEpoch : 0;
      if(StringLen(sym) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol", -1, reqEpoch);
         return;
      }
      if(!SymbolInfoInteger(sym, SYMBOL_CUSTOM))
      {
         CrEmitError(cmdSeq, action, -1, "reset_symbol requires a custom symbol", -1, reqEpoch);
         return;
      }
      if(reqEpoch > 0 && reqEpoch > g_current_epoch)
         g_current_epoch = reqEpoch;
      else if(reqEpoch == 0)
         g_current_epoch++;

      ResetLastError();
      int delT = CustomTicksDelete(sym, 0, LONG_MAX);
      int errT = (delT < 0) ? GetLastError() : 0;
      ResetLastError();
      int delR = CustomRatesDelete(sym, 0, D'3000.12.31 23:59:59');
      int errR = (delR < 0) ? GetLastError() : 0;
      MqlTick afterTick;
      long residualMs = 0;
      if(SymbolInfoTick(sym, afterTick))
         residualMs = afterTick.time_msc;

      bool rebuilt = false;
      if(delT < 0 || delR < 0 || residualMs > 0)
      {
         CrLogBridge("WARN", StringFormat("reset_symbol trying rebuild sym=%s delT=%d(err=%d) delR=%d(err=%d) residual_ms=%I64d",
                                          sym, delT, errT, delR, errR, residualMs));
         string rebuildErr = "";
         if(!CrRebuildCustomSymbol(sym, rebuildErr))
         {
            CrLogBridge("ERROR", StringFormat("reset_symbol rebuild failed sym=%s err=%s", sym, rebuildErr));
            CrEmitError(cmdSeq, action, GetLastError(), rebuildErr, -1, g_current_epoch);
            return;
         }
         rebuilt = true;
         residualMs = 0;
         if(SymbolInfoTick(sym, afterTick))
            residualMs = afterTick.time_msc;
         if(residualMs > 0)
         {
            CrEmitError(cmdSeq, action, -1, StringFormat("residual tick %I64d remained after rebuild", residualMs), -1, g_current_epoch);
            return;
         }
      }

      g_last_time_msc = 0;
      g_last_applied_batch_seq = 0;
      g_last_applied_symbol = "";
      CrResetM1Accumulator(sym);
      g_ticks_dirty = true;
      CrLogBridge("INFO", StringFormat("reset_symbol sym=%s epoch=%I64u del_ticks=%d del_rates=%d rebuilt=%s residual_tick_ms=%I64d",
                                       sym, g_current_epoch, delT, delR, rebuilt ? "true" : "false", residualMs));
      string ackP = StringFormat("{\"symbol\":\"%s\",\"epoch\":%I64u,\"deleted_ticks\":%d,\"deleted_rates\":%d,\"rebuilt\":%s,\"residual_tick_ms\":%I64d}",
                                 CrJsonEscape(sym), g_current_epoch, delT, delR, rebuilt ? "true" : "false", residualMs);
      CrEmitEvt(cmdSeq, "ack", ackP);
      CrWriteHeartbeat();
      return;
   }

   if(action == "load_rates")
   {
      string sym = g_active_symbol, ratesFile = "";
      long rawEpoch = 0;
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      CrJsonGetString(payload, "rates_file", ratesFile, "");
      CrJsonGetLong(payload, "epoch", rawEpoch, 0);
      ulong reqEpoch = (rawEpoch > 0) ? (ulong)rawEpoch : g_current_epoch;
      if(StringLen(sym) == 0 || StringLen(ratesFile) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol or rates_file", -1, reqEpoch);
         return;
      }
      if(reqEpoch > 0 && g_current_epoch > 0 && reqEpoch < g_current_epoch)
      {
         CrEmitError(cmdSeq, action, -1, "stale epoch on load_rates", -1, reqEpoch);
         return;
      }
      string relRates = "";
      if(!CrNormalizeRelPath(ratesFile, "batches", relRates))
      {
         CrEmitError(cmdSeq, action, -1, "invalid rates_file path", -1, reqEpoch);
         return;
      }
      MqlRates rates[];
      uint count = 0;
      string ratesErr = "";
      if(!CrReadVerifiedRates(relRates, rates, count, ratesErr))
      {
         CrEmitError(cmdSeq, action, -1, ratesErr, -1, reqEpoch);
         return;
      }
      int added = 0;
      if(count > 0)
      {
         SymbolSelect(sym, true);
         ResetLastError();
         added = CustomRatesReplace(sym, rates[0].time, rates[(int)count - 1].time, rates);
         if(added < 0)
         {
            int err = GetLastError();
            FileDelete(relRates, FILE_COMMON);
            CrEmitError(cmdSeq, action, err, StringFormat("CustomRatesReplace failed err=%d", err), -1, reqEpoch);
            return;
         }
         g_ticks_dirty = true;
      }
      FileDelete(relRates, FILE_COMMON);
      g_active_symbol = sym;
      int m1Bars = Bars(sym, PERIOD_M1);
      CrEmitEvt(cmdSeq, "ack", StringFormat("{\"symbol\":\"%s\",\"epoch\":%I64u,\"added\":%d,\"m1_bars\":%d}",
                                            CrJsonEscape(sym), reqEpoch, added, m1Bars));
      return;
   }

   if(action == "load_batch")
   {
      string sym = g_active_symbol, batchFile = "";
      long batchSeq = -1;
      long rawEpoch = 0;
      bool bulk = false;
      CrJsonGetString(payload, "symbol", sym, g_active_symbol);
      CrJsonGetString(payload, "batch_file", batchFile, "");
      bool hasSeq = CrJsonGetLong(payload, "seq", batchSeq, -1);
      CrJsonGetLong(payload, "epoch", rawEpoch, 0);
      CrJsonGetBool(payload, "bulk", bulk, false);
      ulong batchEpoch = (rawEpoch > 0) ? (ulong)rawEpoch : g_current_epoch;

      if(!hasSeq || batchSeq < 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing explicit batch seq", -1, batchEpoch);
         return;
      }
      if(StringLen(sym) == 0 || StringLen(batchFile) == 0)
      {
         CrEmitError(cmdSeq, action, -1, "missing symbol or batch_file", batchSeq, batchEpoch);
         return;
      }

      string relBatch = "";
      if(!CrNormalizeRelPath(batchFile, "batches", relBatch))
      {
         CrEmitError(cmdSeq, action, -1, "invalid batch_file path", batchSeq, batchEpoch);
         return;
      }

      // Law 3: Reject stale epoch & deduplicate (symbol, epoch, batch_seq)
      if(batchEpoch > 0 && g_current_epoch > 0 && batchEpoch < g_current_epoch)
      {
         FileDelete(relBatch, FILE_COMMON);
         CrEmitError(cmdSeq, action, -1, StringFormat("stale epoch %I64u < %I64u", batchEpoch, g_current_epoch), batchSeq, batchEpoch);
         return;
      }
      if(batchEpoch > g_current_epoch)
      {
         g_current_epoch = batchEpoch;
         g_last_applied_batch_seq = 0;
         g_last_applied_symbol = "";
      }
      if(sym == g_last_applied_symbol && batchEpoch == g_current_epoch && g_last_applied_batch_seq > 0 && batchSeq <= g_last_applied_batch_seq)
      {
         FileDelete(relBatch, FILE_COMMON);
         int m1Dup = Bars(sym, PERIOD_M1);
         string dupAck = StringFormat("{\"symbol\":\"%s\",\"epoch\":%I64u,\"batch_seq\":%I64d,\"added\":0,\"duplicate\":true,\"last_time_msc\":%I64d,\"m1_bars\":%d}",
                                      CrJsonEscape(sym), g_current_epoch, batchSeq, g_last_time_msc, m1Dup);
         CrEmitEvt(cmdSeq, "ack", dupAck);
         return;
      }

      MqlTick ticks[];
      uint count = 0;
      string batchErr = "";
      if(!CrReadVerifiedBatch(relBatch, ticks, count, batchErr))
      {
         FileDelete(relBatch, FILE_COMMON);
         CrEmitError(cmdSeq, action, -1, batchErr, batchSeq, g_current_epoch);
         return;
      }

      g_last_batch_ms = GetTickCount64();
      CrSetTimerCadence(16);

      int added = 0;
      if(count > 0)
      {
         SymbolSelect(sym, true);
         for(uint ti = 0; ti < count; ti++)
         {
            long expSec = ticks[(int)ti].time_msc / 1000;
            if(ticks[(int)ti].time != expSec)
               ticks[(int)ti].time = (datetime)expSec;
         }
         if(!bulk && g_last_time_msc > 0 && ticks[0].time_msc < g_last_time_msc)
         {
            string oooMsg = StringFormat("out_of_order sym=%s epoch=%I64u seq=%I64d first_ms=%I64d prev_last_ms=%I64d count=%u",
                                         sym, g_current_epoch, batchSeq, ticks[0].time_msc, g_last_time_msc, count);
            CrLogBridge("ERROR", oooMsg);
            FileDelete(relBatch, FILE_COMMON);
            CrEmitError(cmdSeq, action, 5310, oooMsg, batchSeq, g_current_epoch, 0);
            return;
         }
         ResetLastError();
         bool useReplace = bulk && (g_last_time_msc <= 0 || ticks[0].time_msc <= g_last_time_msc);
         if(useReplace)
            added = CustomTicksReplace(sym, ticks[0].time_msc, ticks[(int)count - 1].time_msc, ticks);
         else
            added = CustomTicksAdd(sym, ticks);
         if(added < 0)
         {
            int mt5Err = GetLastError();
            CrLogBridge("ERROR", StringFormat("%s failed sym=%s epoch=%I64u seq=%I64d err=%d count=%u first_ms=%I64d",
                                              useReplace ? "CustomTicksReplace" : "CustomTicksAdd",
                                              sym, g_current_epoch, batchSeq, mt5Err, count, ticks[0].time_msc));
            FileDelete(relBatch, FILE_COMMON);
            CrEmitError(cmdSeq, action, mt5Err, StringFormat("%s failed err=%d", useReplace ? "CustomTicksReplace" : "CustomTicksAdd", mt5Err), batchSeq, g_current_epoch, 0);
            return;
         }
         if(added == 0 || added < (int)count)
         {
            int mt5Err = GetLastError();
            CrLogBridge("ERROR", StringFormat("%s partial/zero sym=%s epoch=%I64u seq=%I64d added=%d/%u err=%d first_ms=%I64d last_ms=%I64d prev_ms=%I64d",
                                              useReplace ? "CustomTicksReplace" : "CustomTicksAdd",
                                              sym, g_current_epoch, batchSeq, added, count, mt5Err, ticks[0].time_msc, ticks[(int)count - 1].time_msc, g_last_time_msc));
            FileDelete(relBatch, FILE_COMMON);
            CrEmitError(cmdSeq, action, mt5Err,
                        StringFormat("%s partial/zero added=%d/%u err=%d", useReplace ? "CustomTicksReplace" : "CustomTicksAdd", added, count, mt5Err),
                        batchSeq, g_current_epoch, added);
            return;
         }
         if(ticks[(int)count - 1].time_msc > g_last_time_msc)
            g_last_time_msc = ticks[(int)count - 1].time_msc;
         if(InpUseRatesSync)
         {
            int expectedM1 = 0;
            CrSyncM1RatesFromTicks(sym, ticks, count, expectedM1);
         }
         g_ticks_dirty = true;
      }
      FileDelete(relBatch, FILE_COMMON);
      g_active_symbol = sym;
      g_last_applied_batch_seq = batchSeq;
      g_last_applied_symbol = sym;

      int m1Bars = Bars(sym, PERIOD_M1);
      string ackP = StringFormat("{\"symbol\":\"%s\",\"epoch\":%I64u,\"batch_seq\":%I64d,\"added\":%d,\"duplicate\":false,\"last_time_msc\":%I64d,\"m1_bars\":%d}",
                                 CrJsonEscape(sym), g_current_epoch, batchSeq, added, g_last_time_msc, m1Bars);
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
      if(StringLen(g_active_symbol) == 0)
         g_active_symbol = sym;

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

      static ulong s_tpl_save_seq = 0;
      s_tpl_save_seq++;
      string localTmp = StringFormat("cr_tmp_save_%I64d_%I64u.tpl", cid, s_tpl_save_seq);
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

      static ulong s_shot_seq = 0;
      s_shot_seq++;
      string localTmp = StringFormat("cr_tmp_shot_%I64d_%I64u.png", cid, s_shot_seq);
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
            // No active replay chart yet (e.g. WorkspaceHome before starting session):
            // acknowledge silently instead of spamming ERROR events.
            CrEmitEvt(cmdSeq, "ack", StringFormat("{\"namespace\":\"%s\",\"chart_id\":0,\"charts\":0,\"deferred\":true}", CrJsonEscape(ns)));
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
      for(int pi = 0; pi < ArraySize(g_pending_tpl); pi++)
         FileDelete(g_pending_tpl[pi].local_tmp);
      ArrayResize(g_pending_tpl, 0);
      if(closeCharts)
      {
         CrClearAllPluginScenes();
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
   string candidates[];
   int n = 0;

   // 1. Standard per-user AppData\Roaming\MetaQuotes\Terminal\Common -> AppData\Local\MT5TickDesk\cleanreplay.exe
   string suffix = "\\Roaming\\MetaQuotes\\Terminal\\Common";
   int pos = StringFind(common, suffix);
   if(pos > 0 && pos == StringLen(common) - StringLen(suffix))
   {
      ArrayResize(candidates, n + 1);
      candidates[n++] = StringSubstr(common, 0, pos) + "\\Local\\MT5TickDesk\\cleanreplay.exe";
   }

   // 2. Portable / custom terminal data path: derive C:\Users\<user>\AppData\Local\MT5TickDesk\cleanreplay.exe
   string dataPath = TerminalInfoString(TERMINAL_DATA_PATH);
   StringReplace(dataPath, "/", "\\");
   string usersMarker = "\\Users\\";
   int uPos = StringFind(common, usersMarker);
   if(uPos < 0)
      uPos = StringFind(dataPath, usersMarker);
   string refPath = (StringFind(common, usersMarker) >= 0) ? common : dataPath;
   if(uPos > 0)
   {
      int nameStart = uPos + StringLen(usersMarker);
      int nameEnd = StringFind(refPath, "\\", nameStart);
      if(nameEnd > nameStart)
      {
         string userRoot = StringSubstr(refPath, 0, nameEnd);
         ArrayResize(candidates, n + 1);
         candidates[n++] = userRoot + "\\AppData\\Local\\MT5TickDesk\\cleanreplay.exe";
      }
   }

   // 3. System-wide Program Files locations on the same drive
   string drivePrefix = (StringLen(common) >= 2 && StringGetCharacter(common, 1) == ':')
                        ? StringSubstr(common, 0, 2)
                        : "C:";
   ArrayResize(candidates, n + 2);
   candidates[n++] = drivePrefix + "\\Program Files\\MT5TickDesk\\cleanreplay.exe";
   candidates[n++] = drivePrefix + "\\Program Files (x86)\\MT5TickDesk\\cleanreplay.exe";

   for(int i = 0; i < n; i++)
   {
      if(CrIsSafeLocalDesktopExe(candidates[i]))
      {
         // Return the first matching candidate when the path actually exists or is the primary AppData path
         string parent = CrParentDir(candidates[i]);
         if(FileIsExist(candidates[i]) || (StringLen(parent) > 0 && i == 0))
            return candidates[i];
      }
   }
   return (n > 0) ? candidates[0] : "";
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
   return CrTimeframeToStr(tf);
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
   if(StringLen(ChartSymbol(cid)) == 0)
      return;
   int chartW = (int)ChartGetInteger(cid, CHART_WIDTH_IN_PIXELS);
   int chartH = (int)ChartGetInteger(cid, CHART_HEIGHT_IN_PIXELS);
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
            int hx = dx + anchorX;
            int hy = dy + anchorY;
            int hw = dw;
            int hh = dh;
            if(chartW > 0 && hx + hw > chartW) hw = chartW - hx;
            if(chartH > 0 && hy + hh > chartH) hh = chartH - hy;
            if(hw > 0 && hh > 0)
            {
               int hn = ArraySize(g_hitboxes);
               ArrayResize(g_hitboxes, hn + 1);
               g_hitboxes[hn].chart_id = cid;
               g_hitboxes[hn].ns = ns;
               g_hitboxes[hn].element_id = hitboxId;
               g_hitboxes[hn].x = hx;
               g_hitboxes[hn].y = hy;
               g_hitboxes[hn].w = hw;
               g_hitboxes[hn].h = hh;
            }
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

      if(ObjectFind(cid, objName) >= 0)
      {
         ENUM_OBJECT curType = (ENUM_OBJECT)ObjectGetInteger(cid, objName, OBJPROP_TYPE);
         if(curType != otype)
            ObjectDelete(cid, objName);
      }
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

   bool sceneOk = true;
   if(hasHud)
   {
      if(!ResourceCreate(resName, hudBuf, (uint)hudW, (uint)hudH, 0, 0, (uint)hudW, COLOR_FORMAT_ARGB_NORMALIZE))
      {
         CrLogBridge("ERROR", StringFormat("ResourceCreate failed for %s err=%d", resName, GetLastError()));
         sceneOk = false;
      }
      if(ObjectFind(cid, hudObj) < 0)
      {
         if(!ObjectCreate(cid, hudObj, OBJ_BITMAP_LABEL, 0, 0, 0))
         {
            CrLogBridge("ERROR", StringFormat("ObjectCreate failed for %s err=%d", hudObj, GetLastError()));
            sceneOk = false;
         }
      }
      ObjectSetInteger(cid, hudObj, OBJPROP_CORNER, CORNER_LEFT_UPPER);
      ObjectSetInteger(cid, hudObj, OBJPROP_XDISTANCE, anchorX);
      ObjectSetInteger(cid, hudObj, OBJPROP_YDISTANCE, anchorY);
      ObjectSetInteger(cid, hudObj, OBJPROP_BACK, false);
      ObjectSetInteger(cid, hudObj, OBJPROP_ZORDER, 1000);
      ObjectSetInteger(cid, hudObj, OBJPROP_SELECTABLE, false);
      ObjectSetInteger(cid, hudObj, OBJPROP_HIDDEN, true);
      if(!ObjectSetString(cid, hudObj, OBJPROP_BMPFILE, resName))
      {
         CrLogBridge("ERROR", StringFormat("OBJPROP_BMPFILE failed for %s err=%d", hudObj, GetLastError()));
         sceneOk = false;
      }
   }
   else
   {
      if(ObjectFind(cid, hudObj) >= 0) ObjectDelete(cid, hudObj);
      ResourceFree(resName);
   }
   // Commit cache ONLY after rendering succeeds (never poison cache on transient error)
   if(sceneOk)
   {
      if(cacheIdx < 0)
      {
         cacheIdx = ArraySize(g_scene_cache);
         ArrayResize(g_scene_cache, cacheIdx + 1);
         g_scene_cache[cacheIdx].chart_id = cid;
         g_scene_cache[cacheIdx].ns = ns;
      }
      g_scene_cache[cacheIdx].scene_hash = sceneHash;
      g_scene_cache[cacheIdx].gen_id = genId;
      g_scene_cache[cacheIdx].has_hud = hasHud;
   }
   ChartRedraw(cid);
}

string CrRuntimeStatePath()
{
   return StringFormat("%s\\ea_runtime_%I64d.json", CR_ROOT_DIR, ChartID());
}

string CrChartChangeGvName()
{
   return StringFormat("CR_TFCHG_%I64d", ChartID());
}

void CrSaveRuntimeState()
{
   string json = "{";
   json += StringFormat("\"instance_id\":%I64d,", g_ea_instance_id);
   json += StringFormat("\"last_cmd_seq\":%I64d,", g_last_cmd_seq);
   json += StringFormat("\"evt_seq\":%I64d,", g_evt_seq);
   json += StringFormat("\"current_epoch\":%I64u,", g_current_epoch);
   json += StringFormat("\"last_applied_batch_seq\":%I64d,", g_last_applied_batch_seq);
   json += StringFormat("\"last_applied_symbol\":\"%s\",", CrJsonEscape(g_last_applied_symbol));
   json += StringFormat("\"active_symbol\":\"%s\",", CrJsonEscape(g_active_symbol));
   json += StringFormat("\"last_time_msc\":%I64d,", g_last_time_msc);
   json += StringFormat("\"timer_ms\":%d", g_timer_ms);
   json += "}";
   CrWriteFileAtomicUtf8(CrRuntimeStatePath(), json);
}

bool CrRestoreRuntimeStateIfChartChange()
{
   string gv = CrChartChangeGvName();
   if(!GlobalVariableCheck(gv))
      return false;
   GlobalVariableDel(gv);
   string path = CrRuntimeStatePath();
   string json = "";
   bool ok = CrReadFileUtf8(path, json);
   FileDelete(path, FILE_COMMON);
   if(!ok || !CrJsonValidate(json))
      return false;

   long instId = 0, lastCmd = 0, evtSeq = 0, rawEpoch = 0, lastBatch = 0, lastMs = 0, timerMs = 200;
   string lastSym = "", activeSym = "";
   CrJsonGetLong(json, "instance_id", instId, 0);
   CrJsonGetLong(json, "last_cmd_seq", lastCmd, 0);
   CrJsonGetLong(json, "evt_seq", evtSeq, 0);
   CrJsonGetLong(json, "current_epoch", rawEpoch, 0);
   CrJsonGetLong(json, "last_applied_batch_seq", lastBatch, 0);
   CrJsonGetString(json, "last_applied_symbol", lastSym, "");
   CrJsonGetString(json, "active_symbol", activeSym, "");
   CrJsonGetLong(json, "last_time_msc", lastMs, 0);
   CrJsonGetLong(json, "timer_ms", timerMs, 200);
   if(instId <= 0)
      return false;

   g_ea_instance_id = instId;
   g_last_cmd_seq = lastCmd;
   long maxEvt = CrFindMaxEvtSeq();
   g_evt_seq = (evtSeq > maxEvt) ? evtSeq : maxEvt;
   g_current_epoch = (rawEpoch > 0) ? (ulong)rawEpoch : 0;
   g_last_applied_batch_seq = lastBatch;
   g_last_applied_symbol = lastSym;
   g_active_symbol = activeSym;
   g_last_time_msc = lastMs;
   g_timer_ms = (timerMs >= 16 && timerMs <= 2000) ? (int)timerMs : 200;
   return true;
}

void CrCollectPendingCmds(const long lastCmdSeq, CrPendingCmd &outCmds[])
{
   ArrayResize(outCmds, 0);
   string stale[];
   string fname = "";
   long search = FileFindFirst(CR_CMDS_DIR + "\\cmd_*.json", fname, FILE_COMMON);
   if(search == INVALID_HANDLE)
      return;

   do
   {
      long seq = -1;
      if(!CrParseCmdSeqFromName(fname, seq))
         continue;
      if(seq > lastCmdSeq)
      {
         int cn = ArraySize(outCmds);
         ArrayResize(outCmds, cn + 1, 32);
         outCmds[cn].seq = seq;
         outCmds[cn].rel_path = CR_CMDS_DIR + "\\" + fname;
      }
      else
      {
         int sn = ArraySize(stale);
         ArrayResize(stale, sn + 1, 32);
         stale[sn] = CR_CMDS_DIR + "\\" + fname;
      }
   }
   while(FileFindNext(search, fname));
   FileFindClose(search);

   // Delete stale files strictly AFTER FileFindClose
   for(int si = 0; si < ArraySize(stale); si++)
      FileDelete(stale[si], FILE_COMMON);

   // Insertion sort numerically by seq (single O(n) directory scan per OnTimer!)
   int n = ArraySize(outCmds);
   for(int i = 1; i < n; i++)
   {
      CrPendingCmd key = outCmds[i];
      int j = i - 1;
      while(j >= 0 && outCmds[j].seq > key.seq)
      {
         outCmds[j + 1] = outCmds[j];
         j--;
      }
      outCmds[j + 1] = key;
   }
}

int OnInit()
{
   CrEnsureMailboxDirs();
   CrLoadHotkeys(g_hotkeys);
   bool restored = CrRestoreRuntimeStateIfChartChange();
   if(!restored)
   {
      long prevInst = 0;
      string oldState = "";
      if(CrReadFileUtf8(CR_STATE_FILE, oldState) && CrJsonValidate(oldState))
         CrJsonGetLong(oldState, "ea_instance_id", prevInst, 0);
      long tsPart = CrNowUtcMs() & (long)0x0007FFFFFFFFFFFF;
      long tickPart = (long)(GetTickCount64() & 0x3FF);
      long chartPart = ChartID() & 0x3FF;
      long cand = (tsPart << 10) ^ tickPart ^ chartPart;
      if(cand <= 0) cand = CrNowUtcMs();
      if(cand == prevInst) cand++;
      g_ea_instance_id = cand;
      g_last_cmd_seq = 0;
      g_evt_seq = CrFindMaxEvtSeq();
      g_current_epoch = 0;
      g_last_applied_batch_seq = 0;
      g_last_applied_symbol = "";
      g_timer_ms = 200;
   }
   g_ticks_dirty = false;
   CrRecoverOpenReplayCharts();
   CrLogBridge("INFO", StringFormat("OnInit restored=%s ea_instance_id=%I64d active_sym=%s charts=%d build=%d use_rates_sync=%s",
                                    restored ? "true" : "false", g_ea_instance_id, g_active_symbol, ArraySize(g_charts),
                                    (int)TerminalInfoInteger(TERMINAL_BUILD), InpUseRatesSync ? "true" : "false"));
   CrWriteHeartbeat();
   CrEmitAccountInfo();
   if(StringLen(g_active_symbol) > 0) CrEmitSymbolSpec(g_active_symbol);
   if(!restored)
      CrMaybeAutoLaunchDesktop();
   EventSetMillisecondTimer(g_timer_ms);
   return(INIT_SUCCEEDED);
}

void OnDeinit(const int reason)
{
   if(reason == REASON_CHARTCHANGE)
   {
      CrSaveRuntimeState();
      GlobalVariableTemp(CrChartChangeGvName());
      GlobalVariableSet(CrChartChangeGvName(), 1.0);
   }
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

   // Law / Bug #12: single directory scan per OnTimer, sorted numerically by seq
   CrPendingCmd cmds[];
   CrCollectPendingCmds(g_last_cmd_seq, cmds);
   int processed = 0;
   int bulkProcessed = 0;
   int totalCmds = ArraySize(cmds);
   for(int ci = 0; ci < totalCmds && processed < 16 && bulkProcessed < 8; ci++)
   {
      string cmdPath = cmds[ci].rel_path;
      long cmdSeq = cmds[ci].seq;

      string cmdJson = "";
      bool readOk = CrReadFileUtf8(cmdPath, cmdJson);
      if(!readOk)
      {
         ulong curMs = GetTickCount64();
         if(g_unreadable_seq != cmdSeq)
         {
            g_unreadable_seq = cmdSeq;
            g_unreadable_first_ms = curMs;
            break; // time-based backoff (500ms) for antivirus/sharing locks
         }
         if(curMs - g_unreadable_first_ms < 500)
            break;
      }
      g_unreadable_seq = -1;
      g_unreadable_first_ms = 0;

      if(!readOk || !CrJsonValidate(cmdJson))
      {
         FileDelete(cmdPath, FILE_COMMON);
         g_last_cmd_seq = cmdSeq;
         CrEmitError(cmdSeq, "parse", -1, "invalid or unreadable command JSON");
      }
      else
      {
         string pObj = "{}";
         string actName = "";
         bool isBulk = false;
         bool isStaleBatch = false;
         CrJsonGetString(cmdJson, "action", actName, "");
         if(CrJsonGetObject(cmdJson, "payload", pObj))
         {
            CrJsonGetBool(pObj, "bulk", isBulk, false);
            if(actName == "load_batch")
            {
               long rawEp = 0;
               CrJsonGetLong(pObj, "epoch", rawEp, 0);
               if(rawEp > 0 && g_current_epoch > 0 && (ulong)rawEp < g_current_epoch)
               {
                  string staleFile = "";
                  string relStale = "";
                  CrJsonGetString(pObj, "batch_file", staleFile, "");
                  if(StringLen(staleFile) > 0 && CrNormalizeRelPath(staleFile, "batches", relStale))
                     FileDelete(relStale, FILE_COMMON);
                  isStaleBatch = true;
               }
            }
         }
         if(isStaleBatch)
         {
            FileDelete(cmdPath, FILE_COMMON);
            g_last_cmd_seq = cmdSeq;
            CrLogBridge("INFO", StringFormat("Skipped stale-epoch load_batch cmd_seq=%I64d (cur_epoch=%I64u)", cmdSeq, g_current_epoch));
            continue;
         }
         if(isBulk)
            bulkProcessed++;
         CrDispatchCommand(cmdJson, cmdSeq);
         FileDelete(cmdPath, FILE_COMMON);
         g_last_cmd_seq = cmdSeq;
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
      int bindIdx = (int)((lparam >> 24) & 0xFFFF);

      string keyName = CrVkToKeyName(vk);
      long srcChartId = (long)dparam;
      string cmdId = sparam;
      if(StringFind(sparam, "H|") == 0)
      {
         string hParts[];
         if(StringSplit(sparam, '|', hParts) >= 3)
            srcChartId = (long)StringToInteger(hParts[1]);
         cmdId = "";
      }
      else
      {
         int pipePos = StringFind(sparam, "|");
         if(pipePos > 0)
         {
            srcChartId = StringToInteger(StringSubstr(sparam, 0, pipePos));
            cmdId = StringSubstr(sparam, pipePos + 1);
         }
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
      if(StringLen(ChartSymbol(lparam)) == 0)
         return;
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

