//+------------------------------------------------------------------+
//| CleanReplayHelper.mq5                                            |
//| Zero-buffer Chart Helper Indicator                               |
//| - Forwards matched CHARTEVENT_KEYDOWN hotkeys to Bridge EA       |
//| - Reads hotkeys.json on init & CR_EVT_RELOAD_HOTKEYS             |
//| - Ignores keystrokes while editing OBJ_EDIT / OBJ_TEXT           |
//| - Zero #import / DLL calls. Zero OrderSend.                      |
//+------------------------------------------------------------------+
#property copyright "CleanReplay"
#property version   "2.00"
#property indicator_chart_window
#property indicator_plots   0

#include <CleanReplay\CleanReplayIpc.mqh>

input long InpBridgeChartId = 0;

CrHotkeyBinding g_bindings[];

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
   if(low == "space" || low == " ") return "Space";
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
   if(StringFind(low, "f") == 0 && StringLen(low) <= 3)
   {
      string up = trimmed;
      StringToUpper(up);
      return up;
   }
   return trimmed;
}

int OnInit()
{
   CrLoadHotkeys(g_bindings);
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
            packed |= (((long)(i & 0xFF)) << 24);
            string meta = StringFormat("%I64d|%s", ChartID(), g_bindings[i].commandId);
            EventChartCustom(InpBridgeChartId, CR_EVT_KEY, packed, 0.0, meta);
            return;
         }
      }
   }
}
//+------------------------------------------------------------------+
