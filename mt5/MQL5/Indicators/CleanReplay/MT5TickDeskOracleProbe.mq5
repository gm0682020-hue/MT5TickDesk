//+------------------------------------------------------------------+
//| MT5TickDeskOracleProbe.mq5                                       |
//| Zero-plot indicator counting prev_calculated == 0 full recalcs   |
//| for MT5TickDeskOracle.mq5 A/B testing (Items #9 & #10).          |
//| Zero #import / DLL calls. Zero OrderSend.                        |
//+------------------------------------------------------------------+
#property copyright "MT5TickDesk"
#property version   "1.00"
#property indicator_chart_window
#property indicator_plots   0

input string InpCounterName = "CR_ORACLE_FULL_RECALC";

int OnInit()
{
   IndicatorSetString(INDICATOR_SHORTNAME, InpCounterName);
   return(INIT_SUCCEEDED);
}

int OnCalculate(const int rates_total,
                const int prev_calculated,
                const datetime &time[],
                const double &open[],
                const double &high[],
                const double &low[],
                const double &close[],
                const long &tick_volume[],
                const long &volume[],
                const int &spread[])
{
   if(prev_calculated == 0)
   {
      string gv = StringFormat("%s_%I64d", InpCounterName, ChartID());
      double cur = GlobalVariableCheck(gv) ? GlobalVariableGet(gv) : 0.0;
      GlobalVariableSet(gv, cur + 1.0);
   }
   return(rates_total);
}
//+------------------------------------------------------------------+
