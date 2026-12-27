//+------------------------------------------------------------------+
//| MT5TickDeskOracle.mq5                                            |
//| Standalone runtime verification script for MT5TickDesk items     |
//| #9 (reset_symbol residual ticks) and #10 (dual bar builder A/B,  |
//| CopyTicksRange vs CopyRates M1/M5/H1, prev_calculated=0 count).  |
//| Writes Common\Files\CleanReplay\oracle\oracle_report.json & .csv |
//| Zero #import / DLL calls. Zero OrderSend.                        |
//+------------------------------------------------------------------+
#property copyright "MT5TickDesk"
#property version   "1.00"
#property script_show_inputs

#include <CleanReplay\CleanReplayIpc.mqh>

input string InpBaseSymbol        = "RPL_ORACLE";
input bool   InpTestResetResidual = true;
input bool   InpInjectDuplicate   = true;
input bool   InpRunRatesSyncAB    = true;
input int    InpMinutes           = 15;
input int    InpTicksPerMinute    = 8;

string CrSha256HexUtf8(const string text)
{
   uchar data[];
   int enc = StringToCharArray(text, data, 0, WHOLE_ARRAY, CP_UTF8);
   int len = (enc > 0 && data[enc - 1] == 0) ? (enc - 1) : enc;
   if(len <= 0)
      return "";
   ArrayResize(data, len);
   uchar key[];
   uchar hash[];
   if(CryptEncode(CRYPT_HASH_SHA256, data, key, hash) <= 0)
      return "";
   string out = "";
   for(int i = 0; i < ArraySize(hash); i++)
      out += StringFormat("%02x", (int)hash[i]);
   return out;
}

bool CrEnsureFreshOracleSymbol(const string sym, string &outErr)
{
   outErr = "";
   if(SymbolInfoInteger(sym, SYMBOL_CUSTOM))
   {
      long cid = ChartFirst();
      while(cid >= 0)
      {
         long nxt = ChartNext(cid);
         if(ChartSymbol(cid) == sym) ChartClose(cid);
         cid = nxt;
      }
      SymbolSelect(sym, false);
      bool delOk = false;
      for(int a = 0; a < 10; a++)
      {
         if(CustomSymbolDelete(sym)) { delOk = true; break; }
         Sleep(50);
      }
      if(!delOk)
      {
         outErr = StringFormat("CustomSymbolDelete(%s) failed err=%d", sym, GetLastError());
         return false;
      }
   }
   ResetLastError();
   if(!CustomSymbolCreate(sym, "CleanReplayOracle"))
   {
      outErr = StringFormat("CustomSymbolCreate(%s) failed err=%d", sym, GetLastError());
      return false;
   }
   CustomSymbolSetInteger(sym, SYMBOL_DIGITS, 5);
   CustomSymbolSetDouble(sym, SYMBOL_POINT, 0.00001);
   CustomSymbolSetDouble(sym, SYMBOL_TRADE_TICK_SIZE, 0.00001);
   CustomSymbolSetInteger(sym, SYMBOL_CHART_MODE, SYMBOL_CHART_MODE_BID);
   CustomSymbolSetInteger(sym, SYMBOL_SPREAD_FLOAT, 1);
   if(!SymbolSelect(sym, true))
   {
      outErr = StringFormat("SymbolSelect(%s) failed err=%d", sym, GetLastError());
      return false;
   }
   return true;
}

void CrBuildSyntheticTicks(const long startSec, const int minutes, const int ticksPerMin, MqlTick &outTicks[])
{
   int total = minutes * ticksPerMin;
   ArrayResize(outTicks, total);
   double base = 1.10000;
   int idx = 0;
   for(int m = 0; m < minutes; m++)
   {
      for(int k = 0; k < ticksPerMin; k++)
      {
         long sec = startSec + m * 60 + (k * 60) / ticksPerMin;
         int intraMs = (k * 1000) / ticksPerMin;
         double bid = NormalizeDouble(base + 0.00010 * MathSin((double)idx * 0.25) + 0.00002 * k, 5);
         double spread = 0.00008 + (double)(k % 3) * 0.00002;
         outTicks[idx].time        = (datetime)sec;
         outTicks[idx].time_msc    = sec * 1000 + intraMs;
         outTicks[idx].bid         = bid;
         outTicks[idx].ask         = NormalizeDouble(bid + spread, 5);
         outTicks[idx].last        = 0.0;
         outTicks[idx].volume      = 0;
         outTicks[idx].volume_real = 0.0;
         outTicks[idx].flags       = TICK_FLAG_BID | TICK_FLAG_ASK;
         idx++;
      }
   }
}

void CrRunMode(const string sym, const bool useRatesSync, const MqlTick &ticks[],
               int &outTickCount, int &outM1, int &outM5, int &outH1,
               int &outOhlcMismatch, int &outVolMismatch, int &outFullRecalcs,
               string &outErr)
{
   outTickCount = 0; outM1 = 0; outM5 = 0; outH1 = 0;
   outOhlcMismatch = 0; outVolMismatch = 0; outFullRecalcs = 0;
   outErr = "";

   if(!CrEnsureFreshOracleSymbol(sym, outErr))
      return;

   long cid = ChartOpen(sym, PERIOD_M1);
   string gvName = StringFormat("CR_ORACLE_FULL_RECALC_%I64d", cid);
   if(cid > 0)
   {
      GlobalVariableSet(gvName, 0.0);
      int ih = iCustom(sym, PERIOD_M1, "CleanReplay\\MT5TickDeskOracleProbe", "CR_ORACLE_FULL_RECALC");
      if(ih != INVALID_HANDLE)
      {
         ChartIndicatorAdd(cid, 0, ih);
         IndicatorRelease(ih);
      }
   }

   int total = ArraySize(ticks);
   int batchSize = 10;
   for(int off = 0; off < total; off += batchSize)
   {
      int cnt = MathMin(batchSize, total - off);
      MqlTick slice[];
      ArrayResize(slice, cnt);
      for(int j = 0; j < cnt; j++) slice[j] = ticks[off + j];

      int added = CustomTicksAdd(sym, slice);
      if(added != cnt)
      {
         outErr = StringFormat("CustomTicksAdd added=%d/%d err=%d", added, cnt, GetLastError());
         if(cid > 0) ChartClose(cid);
         return;
      }

      if(InpInjectDuplicate && off == batchSize)
      {
         int rep = CustomTicksReplace(sym, slice[0].time_msc, slice[cnt - 1].time_msc, slice);
         if(rep != cnt)
         {
            outErr = StringFormat("CustomTicksReplace dup check failed rep=%d/%d err=%d", rep, cnt, GetLastError());
            if(cid > 0) ChartClose(cid);
            return;
         }
      }

      if(useRatesSync)
      {
         MqlRates bars[];
         int bn = 0;
         for(int j = 0; j < cnt; j++)
         {
            datetime bt = (datetime)((slice[j].time_msc / 60000) * 60);
            int sp = (int)MathRound((slice[j].ask - slice[j].bid) / 0.00001);
            if(bn == 0 || bars[bn - 1].time != bt)
            {
               ArrayResize(bars, bn + 1);
               bars[bn].time = bt;
               bars[bn].open = slice[j].bid;
               bars[bn].high = slice[j].bid;
               bars[bn].low  = slice[j].bid;
               bars[bn].close = slice[j].bid;
               bars[bn].tick_volume = 1;
               bars[bn].spread = sp;
               bars[bn].real_volume = 0;
               bn++;
            }
            else
            {
               if(slice[j].bid > bars[bn - 1].high) bars[bn - 1].high = slice[j].bid;
               if(slice[j].bid < bars[bn - 1].low)  bars[bn - 1].low  = slice[j].bid;
               bars[bn - 1].close = slice[j].bid;
               bars[bn - 1].tick_volume++;
               if(sp < bars[bn - 1].spread) bars[bn - 1].spread = sp;
            }
         }
         if(bn > 0)
            CustomRatesUpdate(sym, bars);
      }
      if(cid > 0) ChartRedraw(cid);
      Sleep(15);
   }

   Sleep(300);
   MqlTick readTicks[];
   int gotTicks = CopyTicksRange(sym, readTicks, COPY_TICKS_ALL, ticks[0].time_msc, ticks[total - 1].time_msc);
   outTickCount = gotTicks;

   MqlRates m1[], m5[], h1[];
   ArraySetAsSeries(m1, false); ArraySetAsSeries(m5, false); ArraySetAsSeries(h1, false);
   outM1 = CopyRates(sym, PERIOD_M1, ticks[0].time, ticks[total - 1].time, m1);
   outM5 = CopyRates(sym, PERIOD_M5, ticks[0].time, ticks[total - 1].time, m5);
   outH1 = CopyRates(sym, PERIOD_H1, ticks[0].time, ticks[total - 1].time, h1);

   for(int i = 0; i < outM1; i++)
   {
      double expO = 0.0, expH = -1.0, expL = 1e18, expC = 0.0;
      long expV = 0;
      for(int t = 0; t < gotTicks; t++)
      {
         datetime bt = (datetime)((readTicks[t].time_msc / 60000) * 60);
         if(bt != m1[i].time) continue;
         if(expV == 0) expO = readTicks[t].bid;
         if(readTicks[t].bid > expH) expH = readTicks[t].bid;
         if(readTicks[t].bid < expL) expL = readTicks[t].bid;
         expC = readTicks[t].bid;
         expV++;
      }
      if(expV > 0)
      {
         if(MathAbs(m1[i].open - expO) > 1e-6 || MathAbs(m1[i].high - expH) > 1e-6 ||
            MathAbs(m1[i].low - expL) > 1e-6 || MathAbs(m1[i].close - expC) > 1e-6)
            outOhlcMismatch++;
         if(m1[i].tick_volume != expV)
            outVolMismatch++;
      }
   }

   if(cid > 0)
   {
      if(GlobalVariableCheck(gvName))
      {
         outFullRecalcs = (int)GlobalVariableGet(gvName);
         GlobalVariableDel(gvName);
      }
      ChartClose(cid);
   }
}

void OnStart()
{
   CrEnsureMailboxDirs();
   FolderCreate("CleanReplay\\oracle", FILE_COMMON);

   long startSec = (long)D'2025.01.06 08:00:00';
   MqlTick ticks[];
   CrBuildSyntheticTicks(startSec, MathMax(5, InpMinutes), MathMax(2, InpTicksPerMinute), ticks);

   // Test #9: delete residual tick behavior vs full symbol rebuild
   long residualAfterDelete = -1;
   long residualAfterRebuild = -1;
   int addOlderRc = 0;
   string resetErr = "";
   if(InpTestResetResidual)
   {
      string rSym = InpBaseSymbol + "_RST";
      if(CrEnsureFreshOracleSymbol(rSym, resetErr))
      {
         MqlTick futureTick[1];
         futureTick[0] = ticks[ArraySize(ticks) - 1];
         futureTick[0].time += 86400;
         futureTick[0].time_msc += 86400000;
         CustomTicksAdd(rSym, futureTick);
         CustomTicksDelete(rSym, 0, LONG_MAX);
         CustomRatesDelete(rSym, 0, D'3000.12.31 23:59:59');
         MqlTick probe;
         residualAfterDelete = SymbolInfoTick(rSym, probe) ? probe.time_msc : 0;
         if(CrEnsureFreshOracleSymbol(rSym, resetErr))
         {
            residualAfterRebuild = SymbolInfoTick(rSym, probe) ? probe.time_msc : 0;
            addOlderRc = CustomTicksAdd(rSym, ticks);
         }
         SymbolSelect(rSym, false);
         CustomSymbolDelete(rSym);
      }
   }

   // Test #10: Mode A (ticks-only, default InpUseRatesSync=false)
   string symA = InpBaseSymbol + "_A";
   int tA = 0, m1A = 0, m5A = 0, h1A = 0, ohlcA = 0, volA = 0, recalcA = 0;
   string errA = "";
   CrRunMode(symA, false, ticks, tA, m1A, m5A, h1A, ohlcA, volA, recalcA, errA);
   SymbolSelect(symA, false); CustomSymbolDelete(symA);

   // Test #10: Mode B (ticks+rates, InpUseRatesSync=true)
   string symB = InpBaseSymbol + "_B";
   int tB = 0, m1B = 0, m5B = 0, h1B = 0, ohlcB = 0, volB = 0, recalcB = 0;
   string errB = "";
   if(InpRunRatesSyncAB)
   {
      CrRunMode(symB, true, ticks, tB, m1B, m5B, h1B, ohlcB, volB, recalcB, errB);
      SymbolSelect(symB, false); CustomSymbolDelete(symB);
   }

   string csv = "mode,expected_ticks,read_ticks,m1_bars,m5_bars,h1_bars,ohlc_mismatch,vol_mismatch,full_recalcs,error\n";
   csv += StringFormat("ticks_only,%d,%d,%d,%d,%d,%d,%d,%d,\"%s\"\n",
                       ArraySize(ticks), tA, m1A, m5A, h1A, ohlcA, volA, recalcA, errA);
   if(InpRunRatesSyncAB)
      csv += StringFormat("ticks_plus_rates,%d,%d,%d,%d,%d,%d,%d,%d,\"%s\"\n",
                          ArraySize(ticks), tB, m1B, m5B, h1B, ohlcB, volB, recalcB, errB);
   string csvSha = CrSha256HexUtf8(csv);

   string json = "{";
   json += StringFormat("\"ts_utc_ms\":%I64d,", CrNowUtcMs());
   json += StringFormat("\"build\":%d,", (int)TerminalInfoInteger(TERMINAL_BUILD));
   json += StringFormat("\"expected_ticks\":%d,", ArraySize(ticks));
   json += StringFormat("\"reset_test\":{\"residual_after_delete_ms\":%I64d,\"residual_after_rebuild_ms\":%I64d,\"add_older_rc\":%d,\"error\":\"%s\"},",
                        residualAfterDelete, residualAfterRebuild, addOlderRc, CrJsonEscape(resetErr));
   json += StringFormat("\"ticks_only\":{\"read_ticks\":%d,\"m1\":%d,\"m5\":%d,\"h1\":%d,\"ohlc_mismatch\":%d,\"vol_mismatch\":%d,\"full_recalcs\":%d,\"error\":\"%s\"},",
                        tA, m1A, m5A, h1A, ohlcA, volA, recalcA, CrJsonEscape(errA));
   json += StringFormat("\"ticks_plus_rates\":{\"ran\":%s,\"read_ticks\":%d,\"m1\":%d,\"m5\":%d,\"h1\":%d,\"ohlc_mismatch\":%d,\"vol_mismatch\":%d,\"full_recalcs\":%d,\"error\":\"%s\"},",
                        InpRunRatesSyncAB ? "true" : "false", tB, m1B, m5B, h1B, ohlcB, volB, recalcB, CrJsonEscape(errB));
   json += StringFormat("\"csv_sha256\":\"%s\"", csvSha);
   json += "}";

   CrWriteFileAtomicUtf8("CleanReplay\\oracle\\oracle_report.csv", csv);
   CrWriteFileAtomicUtf8("CleanReplay\\oracle\\oracle_report.json", json);
   Print("MT5TickDeskOracle finished: ", json);
}
//+------------------------------------------------------------------+
