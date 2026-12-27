//+------------------------------------------------------------------+
//| CleanReplayHelper.mq5                                            |
//| Zero-buffer Chart Helper Indicator                               |
//| - Forwards matched CHARTEVENT_KEYDOWN hotkeys & chart telemetry  |
//|   (viewport, click, drag/edit/delete of CR_PLG_* lines) to EA    |
//| - Reads hotkeys.json on init & CR_EVT_RELOAD_HOTKEYS             |
//| - Ignores keystrokes while editing OBJ_EDIT / OBJ_TEXT           |
//| - Zero #import / DLL calls. Zero OrderSend.                      |
//+------------------------------------------------------------------+
#property copyright "CleanReplay"
#property version   "3.00"
#property indicator_chart_window
#property indicator_plots   0

#include <CleanReplay\CleanReplayIpc.mqh>

input long InpBridgeChartId = 0;

CrHotkeyBinding g_bindings[];
ulong           g_last_hover_ms    = 0;
ulong           g_last_viewport_ms = 0;

bool CrIsKeyPressed(const ENUM_TERMINAL_INFO_INTEGER keyProp)
{
   long st = TerminalInfoInteger(keyProp);
   return (st < 0 || (st & 0x8000) != 0);
}

bool CrIsEditingChartText(const long cid)
{
   int total = ObjectsTotal(cid, -1, -1);
   for(int i = 0; i < total; i++)
   {
      string name = ObjectName(cid, i, -1, -1);
      ENUM_OBJECT t = (ENUM_OBJECT)ObjectGetInteger(cid, name, OBJPROP_TYPE);
      if(t == OBJ_EDIT || t == OBJ_TEXT)
      {
         if(ObjectGetInteger(cid, name, OBJPROP_SELECTED) != 0)
            return true;
      }
   }
   return false;
}

string CrNormalizeKeyName(const string k)
{
   if(k == " ")
      return "Space";
   string trimmed = k;
   StringTrimLeft(trimmed);
   StringTrimRight(trimmed);
   if(StringLen(trimmed) == 1)
   {
      StringToUpper(trimmed);
      return trimmed;
   }
   string low = trimmed;
   StringToLower(low);
   if(low == "space") return "Space";
   if(low == "enter" || low == "return") return "Enter";
   if(low == "escape" || low == "esc") return "Escape";
   if(low == "tab") return "Tab";
   if(low == "backspace") return "Backspace";
   if(low == "delete" || low == "del") return "Delete";
   if(low == "insert" || low == "ins") return "Insert";
   if(low == "arrowleft" || low == "left") return "ArrowLeft";
   if(low == "arrowup" || low == "up") return "ArrowUp";
   if(low == "arrowright" || low == "right") return "ArrowRight";
   if(low == "arrowdown" || low == "down") return "ArrowDown";
   if(StringFind(low, "f") == 0 && StringLen(low) >= 2 && StringLen(low) <= 3)
   {
      bool allDigits = true;
      for(int j = 1; j < StringLen(low); j++)
      {
         ushort ch = StringGetCharacter(low, j);
         if(ch < '0' || ch > '9') { allDigits = false; break; }
      }
      if(allDigits)
      {
         string up = trimmed;
         StringToUpper(up);
         return up;
      }
   }
   return trimmed;
}

int OnInit()
{
   IndicatorSetString(INDICATOR_SHORTNAME, StringFormat("CleanReplayHelper[%I64d]", InpBridgeChartId));
   CrLoadHotkeys(g_bindings);
   ChartSetInteger(ChartID(), CHART_EVENT_OBJECT_DELETE, true);
   ChartSetInteger(ChartID(), CHART_EVENT_MOUSE_MOVE, true);
   if(InpBridgeChartId > 0)
      EventChartCustom(InpBridgeChartId, CR_EVT_CHART_VIEWPORT, ChartID(), 0.0, "init");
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
   return(rates_total);
}

void OnChartEvent(const int id,
                  const long &lparam,
                  const double &dparam,
                  const string &sparam)
{
   if(id == CHARTEVENT_CUSTOM + CR_EVT_RELOAD_HOTKEYS)
   {
      CrLoadHotkeys(g_bindings);
      return;
   }

   if(InpBridgeChartId > 0)
   {
      if(id == CHARTEVENT_CHART_CHANGE)
      {
         ulong nowMs = GetTickCount64();
         if(nowMs - g_last_viewport_ms >= 120)
         {
            g_last_viewport_ms = nowMs;
            EventChartCustom(InpBridgeChartId, CR_EVT_CHART_VIEWPORT, ChartID(), 0.0, "change");
         }
         return;
      }
      if(id == CHARTEVENT_CLICK)
      {
         int cx = (int)lparam;
         int cy = (int)dparam;
         int sub = 0;
         datetime dt = 0;
         double pr = 0.0;
         // Do NOT abort when ChartXYToTimePrice fails — screen-space HUD hitboxes still need (cx, cy)!
         bool ok = ChartXYToTimePrice(ChartID(), cx, cy, sub, dt, pr);
         if(!ok) { dt = 0; pr = 0.0; }
         string meta = StringFormat("%I64d|click|%d|%d|%I64d", ChartID(), cx, cy, (long)dt);
         EventChartCustom(InpBridgeChartId, CR_EVT_POINTER, 0, pr, meta);
         return;
      }
      if(id == CHARTEVENT_OBJECT_CLICK && StringFind(sparam, "CR_HUD_") == 0)
      {
         // OBJ_BITMAP_LABEL clicks fire CHARTEVENT_OBJECT_CLICK and suppress CHARTEVENT_CLICK in MT5
         int cx = (int)lparam;
         int cy = (int)dparam;
         string meta = StringFormat("%I64d|click|%d|%d|0", ChartID(), cx, cy);
         EventChartCustom(InpBridgeChartId, CR_EVT_POINTER, 0, 0.0, meta);
         return;
      }
      if(id == CHARTEVENT_MOUSE_MOVE)
      {
         ulong nowMs = GetTickCount64();
         // Only emit throttled hover/move when left mouse button is held or every 250ms to prevent NTFS mailbox flood
         bool dragging = ((StringToInteger(sparam) & 1) != 0);
         ulong minGap = dragging ? 100 : 250;
         if(nowMs - g_last_hover_ms >= minGap)
         {
            g_last_hover_ms = nowMs;
            int cx = (int)lparam;
            int cy = (int)dparam;
            int sub = 0;
            datetime dt = 0;
            double pr = 0.0;
            if(!ChartXYToTimePrice(ChartID(), cx, cy, sub, dt, pr))
               return;
            string meta = StringFormat("%I64d|hover|%d|%d|%I64d", ChartID(), cx, cy, (long)dt);
            EventChartCustom(InpBridgeChartId, CR_EVT_POINTER, 0, pr, meta);
         }
         return;
      }
      if((id == CHARTEVENT_OBJECT_DRAG || id == CHARTEVENT_OBJECT_ENDEDIT || id == CHARTEVENT_OBJECT_DELETE) &&
         StringFind(sparam, CR_PLG_PREFIX) == 0)
      {
         // Compact payload strictly <= 63 chars for MQL5 EventChartCustom sparam cap:
         // lparam = t1 (epoch sec), dparam = price, sparam = "<D|E|X>|<name without CR_PLG_>"
         string kindCh = (id == CHARTEVENT_OBJECT_DELETE) ? "X"
                       : (id == CHARTEVENT_OBJECT_ENDEDIT) ? "E" : "D";
         long t1 = (id == CHARTEVENT_OBJECT_DELETE) ? ChartID() : (long)ObjectGetInteger(ChartID(), sparam, OBJPROP_TIME, 0);
         double p1 = (id == CHARTEVENT_OBJECT_DELETE) ? 0.0 : ObjectGetDouble(ChartID(), sparam, OBJPROP_PRICE, 0);
         string tail = StringSubstr(sparam, StringLen(CR_PLG_PREFIX)); // <= 56 chars
         EventChartCustom(InpBridgeChartId, CR_EVT_OBJECT_CHANGED, t1, p1, kindCh + "|" + tail);
         return;
      }
   }

   if(id == CHARTEVENT_KEYDOWN)
   {
      if(InpBridgeChartId <= 0)
         return;

      bool ctrl  = CrIsKeyPressed(TERMINAL_KEYSTATE_CONTROL);
      bool shift = CrIsKeyPressed(TERMINAL_KEYSTATE_SHIFT);
      bool alt   = CrIsKeyPressed(TERMINAL_KEYSTATE_MENU);

      if(!ctrl && !alt && CrIsEditingChartText(ChartID()))
         return;

      int vk = (int)(lparam & 0xFFFF);
      string keyName = CrVkToKeyName(vk);
      if(StringLen(keyName) == 0)
         return;

      int count = ArraySize(g_bindings);
      for(int i = 0; i < count; i++)
      {
         string targetKey = CrNormalizeKeyName(g_bindings[i].key);
         if(targetKey == keyName &&
            g_bindings[i].ctrl == ctrl &&
            g_bindings[i].shift == shift &&
            g_bindings[i].alt == alt)
         {
            long packed = (long)(vk & 0xFFFF);
            if(ctrl)  packed |= 0x10000;
            if(shift) packed |= 0x20000;
            if(alt)   packed |= 0x40000;
            packed |= (((long)(i & 0xFFFF)) << 24);
            string meta = StringFormat("%I64d|%s", ChartID(), g_bindings[i].commandId);
            if(StringLen(meta) > 63)
               meta = StringFormat("H|%I64X|%08X", ChartID(), CrCrc32String(g_bindings[i].commandId));
            EventChartCustom(InpBridgeChartId, CR_EVT_KEY, packed, 0.0, meta);
            return;
         }
      }
   }
}
//+------------------------------------------------------------------+
