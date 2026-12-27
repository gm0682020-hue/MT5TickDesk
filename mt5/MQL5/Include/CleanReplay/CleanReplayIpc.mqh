//+------------------------------------------------------------------+
//| CleanReplayIpc.mqh                                               |
//| Thin MQL5 IPC, Atomic CP_UTF8 Mailbox, CRTB/CRC32 & Object Utils |
//| Zero #import / DLL calls. Zero OrderSend / Trade library.        |
//+------------------------------------------------------------------+
#ifndef CLEANREPLAY_IPC_MQH
#define CLEANREPLAY_IPC_MQH

#property copyright "CleanReplay"
#property version   "2.00"

#define CR_IPC_PROTOCOL          1
#define CR_ROOT_DIR              "CleanReplay"
#define CR_CMDS_DIR              "CleanReplay\\cmds"
#define CR_EVTS_DIR              "CleanReplay\\evts"
#define CR_BATCHES_DIR           "CleanReplay\\batches"
#define CR_DRAWINGS_DIR          "CleanReplay\\drawings"
#define CR_TEMPLATES_DIR         "CleanReplay\\templates"
#define CR_SCREENSHOTS_DIR       "CleanReplay\\screenshots"
#define CR_SPRITES_DIR           "CleanReplay\\sprites"
#define CR_STATE_FILE            "CleanReplay\\state.json"
#define CR_HOTKEYS_FILE          "CleanReplay\\hotkeys.json"

#define CR_PLG_PREFIX            "CR_PLG_"
#define CR_MRK_PREFIX            "CR_MRK_"

// EventChartCustom IDs (offset added to CHARTEVENT_CUSTOM by MT5)
#define CR_EVT_RELOAD_HOTKEYS    101
#define CR_EVT_KEY               102
#define CR_EVT_SYNC_OBJECTS      103
#define CR_EVT_CHART_VIEWPORT    104
#define CR_EVT_POINTER           105
#define CR_EVT_OBJECT_CHANGED    106
#define CR_EVT_CHART_LIFECYCLE   107

#define CR_JSON_MAX_DEPTH        16
#define CR_MQLTICK_WIRE_SIZE     60

struct CrHotkeyBinding
{
   string key;
   bool   ctrl;
   bool   shift;
   bool   alt;
   string commandId;
};

struct CrBatchHeader
{
   uint magic;
   uint version;
   uint count;
   uint crc32;
};

//+------------------------------------------------------------------+
//| Ensure CleanReplay Common\Files directory tree exists            |
//+------------------------------------------------------------------+
void CrEnsureMailboxDirs()
{
   FolderCreate(CR_ROOT_DIR, FILE_COMMON);
   FolderCreate(CR_CMDS_DIR, FILE_COMMON);
   FolderCreate(CR_EVTS_DIR, FILE_COMMON);
   FolderCreate(CR_BATCHES_DIR, FILE_COMMON);
   FolderCreate(CR_DRAWINGS_DIR, FILE_COMMON);
   FolderCreate(CR_TEMPLATES_DIR, FILE_COMMON);
   FolderCreate(CR_SCREENSHOTS_DIR, FILE_COMMON);
   FolderCreate(CR_SPRITES_DIR, FILE_COMMON);
}

//+------------------------------------------------------------------+
//| Monotonic UTC milliseconds timestamp                             |
//+------------------------------------------------------------------+
long CrNowUtcMs()
{
   static long s_last_sec = 0;
   static ulong s_sec_start_tick = 0;
   static long s_last_ms = 0;

   long sec = (long)TimeGMT();
   ulong tick = GetTickCount64();
   if(sec != s_last_sec)
   {
      s_last_sec = sec;
      s_sec_start_tick = tick;
   }
   long sub_ms = (long)(tick - s_sec_start_tick);
   if(sub_ms < 0) sub_ms = 0;
   if(sub_ms > 999) sub_ms = 999;
   long candidate = sec * 1000 + sub_ms;
   if(candidate <= s_last_ms)
      candidate = s_last_ms + 1;
   s_last_ms = candidate;
   return candidate;
}

bool CrFileMoveCommonRetry(const string src, const string dst)
{
   for(int attempt = 0; attempt < 5; attempt++)
   {
      ResetLastError();
      if(FileMove(src, FILE_COMMON, dst, FILE_COMMON | FILE_REWRITE))
         return true;
#ifdef CR_IS_EXPERT
      Sleep((uint)((attempt + 1) * 2)); // 2, 4, 6, 8, 10 ms matching Rust mailbox
#endif
   }
   return false;
}

//+------------------------------------------------------------------+
//| Normalize relative path safely under Common\Files\CleanReplay\   |
//+------------------------------------------------------------------+
bool CrNormalizeRelPath(const string rawInput, const string defaultSubdir, string &outCommonPath)
{
   string p = rawInput;
   StringReplace(p, "/", "\\");
   while(StringLen(p) > 0 && StringGetCharacter(p, 0) == '\\')
      p = StringSubstr(p, 1);

   if(StringLen(p) == 0)
      return false;
   if(StringFind(p, ":") >= 0)
      return false;
   for(int ci = 0; ci < StringLen(p); ci++)
   {
      if(StringGetCharacter(p, ci) < 0x20)
         return false;
   }

   string cleanPrefix = CR_ROOT_DIR + "\\";
   if(StringFind(p, cleanPrefix) == 0)
      p = StringSubstr(p, StringLen(cleanPrefix));

   if(StringLen(p) == 0)
      return false;

   string segs[];
   int segCount = StringSplit(p, '\\', segs);
   if(segCount <= 0)
      return false;
   for(int si = 0; si < segCount; si++)
   {
      if(StringLen(segs[si]) == 0 || segs[si] == "." || segs[si] == "..")
         return false;
   }

   if(StringLen(defaultSubdir) > 0)
   {
      string expectedPrefix = defaultSubdir + "\\";
      if(StringFind(p, expectedPrefix) == 0)
      {
         // Already under the required subdirectory
      }
      else if(segCount == 1)
      {
         p = expectedPrefix + p;
      }
      else
      {
         // Reject cross-subdirectory paths (e.g. sprites\x passed when batches expected)
         return false;
      }
   }

   outCommonPath = cleanPrefix + p;
   return true;
}

//+------------------------------------------------------------------+
//| Atomic UTF-8 file write (*.tmp -> FileClose -> FileMove REWRITE) |
//+------------------------------------------------------------------+
bool CrWriteFileAtomicUtf8(const string commonRelPath, const string content)
{
   static ulong s_tmp_seq = 0;
   s_tmp_seq++;
   string tmpPath = StringFormat("%s.%I64u_%I64u.tmp", commonRelPath, GetTickCount64(), s_tmp_seq);
   uchar bytes[];
   int encoded = StringToCharArray(content, bytes, 0, WHOLE_ARRAY, CP_UTF8);
   int writeLen = encoded;
   if(writeLen > 0 && bytes[writeLen - 1] == 0)
      writeLen--;

   int h = FileOpen(tmpPath, FILE_WRITE | FILE_BIN | FILE_COMMON);
   if(h == INVALID_HANDLE)
      return false;

   if(writeLen > 0)
   {
      uint written = FileWriteArray(h, bytes, 0, writeLen);
      if((int)written != writeLen)
      {
         FileClose(h);
         FileDelete(tmpPath, FILE_COMMON);
         return false;
      }
   }
   FileClose(h);

   if(!CrFileMoveCommonRetry(tmpPath, commonRelPath))
   {
      FileDelete(tmpPath, FILE_COMMON);
      return false;
   }
   return true;
}

//+------------------------------------------------------------------+
//| Read entire UTF-8 file cleanly (handles multiline & optional BOM)|
//+------------------------------------------------------------------+
bool CrReadFileUtf8(const string commonRelPath, string &outContent)
{
   outContent = "";
   int h = INVALID_HANDLE;
   for(int attempt = 0; attempt < 5; attempt++)
   {
      ResetLastError();
      h = FileOpen(commonRelPath, FILE_READ | FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_BIN | FILE_COMMON);
      if(h != INVALID_HANDLE)
         break;
#ifdef CR_IS_EXPERT
      Sleep(2);
#endif
   }
   if(h == INVALID_HANDLE)
      return false;

   int sz = (int)FileSize(h);
   if(sz <= 0)
   {
      FileClose(h);
      return (sz == 0);
   }

   uchar bytes[];
   ArrayResize(bytes, sz);
   uint got = FileReadArray(h, bytes, 0, sz);
   FileClose(h);
   if((int)got != sz)
      return false;

   int startIdx = 0;
   if(sz >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF)
      startIdx = 3;

   outContent = CharArrayToString(bytes, startIdx, sz - startIdx, CP_UTF8);
   return true;
}

//+------------------------------------------------------------------+
//| Binary file copy between local MQL5\Files and Common\Files       |
//+------------------------------------------------------------------+
bool CrCopyLocalToCommon(const string localFilesPath, const string commonRelPath)
{
   int hr = FileOpen(localFilesPath, FILE_READ | FILE_BIN);
   if(hr == INVALID_HANDLE)
      return false;

   int sz = (int)FileSize(hr);
   uchar buf[];
   if(sz > 0)
   {
      ArrayResize(buf, sz);
      uint got = FileReadArray(hr, buf, 0, sz);
      if((int)got != sz)
      {
         FileClose(hr);
         return false;
      }
   }
   FileClose(hr);

   static ulong s_copy_seq = 0;
   s_copy_seq++;
   string tmpPath = StringFormat("%s.%I64u_%I64u.tmp", commonRelPath, GetTickCount64(), s_copy_seq);
   int hw = FileOpen(tmpPath, FILE_WRITE | FILE_BIN | FILE_COMMON);
   if(hw == INVALID_HANDLE)
      return false;

   if(sz > 0)
   {
      uint put = FileWriteArray(hw, buf, 0, sz);
      if((int)put != sz)
      {
         FileClose(hw);
         FileDelete(tmpPath, FILE_COMMON);
         return false;
      }
   }
   FileClose(hw);

   if(!CrFileMoveCommonRetry(tmpPath, commonRelPath))
   {
      FileDelete(tmpPath, FILE_COMMON);
      return false;
   }
   return true;
}

bool CrCopyCommonToLocal(const string commonRelPath, const string localFilesPath)
{
   int hr = FileOpen(commonRelPath, FILE_READ | FILE_BIN | FILE_COMMON);
   if(hr == INVALID_HANDLE)
      return false;

   int sz = (int)FileSize(hr);
   uchar buf[];
   if(sz > 0)
   {
      ArrayResize(buf, sz);
      uint got = FileReadArray(hr, buf, 0, sz);
      if((int)got != sz)
      {
         FileClose(hr);
         return false;
      }
   }
   FileClose(hr);

   int hw = FileOpen(localFilesPath, FILE_WRITE | FILE_BIN);
   if(hw == INVALID_HANDLE)
      return false;

   if(sz > 0)
   {
      uint put = FileWriteArray(hw, buf, 0, sz);
      if((int)put != sz)
      {
         FileClose(hw);
         return false;
      }
   }
   FileClose(hw);
   return true;
}

//+------------------------------------------------------------------+
//| IEEE 802.3 CRC-32                                                |
//+------------------------------------------------------------------+
uint CrCrc32(const uchar &data[], int offset, int length)
{
   static bool s_init = false;
   static uint s_table[256];
   if(!s_init)
   {
      for(uint i = 0; i < 256; i++)
      {
         uint c = i;
         for(int k = 0; k < 8; k++)
         {
            if((c & 1) != 0)
               c = 0xEDB88320 ^ (c >> 1);
            else
               c = c >> 1;
         }
         s_table[i] = c;
      }
      s_init = true;
   }

   uint crc = 0xFFFFFFFF;
   int end = offset + length;
   for(int i = offset; i < end; i++)
   {
      uint idx = (crc ^ (uint)data[i]) & 0xFF;
      crc = s_table[idx] ^ (crc >> 8);
   }
   return crc ^ 0xFFFFFFFF;
}

uint CrReadU32LE(const uchar &buf[], int offset)
{
   return ((uint)buf[offset]) |
          (((uint)buf[offset + 1]) << 8) |
          (((uint)buf[offset + 2]) << 16) |
          (((uint)buf[offset + 3]) << 24);
}

void CrWriteU32LE(uchar &buf[], int offset, uint val)
{
   buf[offset]     = (uchar)(val & 0xFF);
   buf[offset + 1] = (uchar)((val >> 8) & 0xFF);
   buf[offset + 2] = (uchar)((val >> 16) & 0xFF);
   buf[offset + 3] = (uchar)((val >> 24) & 0xFF);
}

//+------------------------------------------------------------------+
//| Read and verify CRTB batch_<seq>.bin into MqlTick[] (60B)        |
//+------------------------------------------------------------------+
bool CrReadVerifiedBatch(const string commonRelPath, MqlTick &outTicks[], uint &outCount, string &outErr)
{
   outCount = 0;
   outErr = "";
   ArrayResize(outTicks, 0);

   if((int)sizeof(MqlTick) != CR_MQLTICK_WIRE_SIZE)
   {
      outErr = StringFormat("sizeof(MqlTick)=%d != 60", (int)sizeof(MqlTick));
      return false;
   }

   int h = INVALID_HANDLE;
   for(int attempt = 0; attempt < 5; attempt++)
   {
      ResetLastError();
      h = FileOpen(commonRelPath, FILE_READ | FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_BIN | FILE_COMMON);
      if(h != INVALID_HANDLE)
         break;
#ifdef CR_IS_EXPERT
      Sleep(2);
#endif
   }
   if(h == INVALID_HANDLE)
   {
      outErr = StringFormat("FileOpen failed err=%d", GetLastError());
      return false;
   }

   long fsize = (long)FileSize(h);
   if(fsize < 16)
   {
      FileClose(h);
      outErr = StringFormat("batch too small (%I64d bytes)", fsize);
      return false;
   }

   uchar hdr[16];
   uint gotHdr = FileReadArray(h, hdr, 0, 16);
   if(gotHdr != 16)
   {
      FileClose(h);
      outErr = "failed reading 16B CRTB header";
      return false;
   }

   if(hdr[0] != 'C' || hdr[1] != 'R' || hdr[2] != 'T' || hdr[3] != 'B')
   {
      FileClose(h);
      outErr = "invalid CRTB magic";
      return false;
   }

   uint version = CrReadU32LE(hdr, 4);
   uint count   = CrReadU32LE(hdr, 8);
   uint crcExp  = CrReadU32LE(hdr, 12);
   if(version != 1)
   {
      FileClose(h);
      outErr = StringFormat("unsupported CRTB version=%u", version);
      return false;
   }

   long expectedSize = 16 + (long)count * CR_MQLTICK_WIRE_SIZE;
   if(fsize != expectedSize)
   {
      FileClose(h);
      outErr = StringFormat("size mismatch file=%I64d expected=%I64d", fsize, expectedSize);
      return false;
   }

   if(count == 0)
   {
      FileClose(h);
      outCount = 0;
      return true;
   }
   if(count > 1000000)
   {
      FileClose(h);
      outErr = StringFormat("batch count %u exceeds 1,000,000 cap", count);
      return false;
   }

   int payloadBytes = (int)(count * CR_MQLTICK_WIRE_SIZE);
   uchar raw[];
   ArrayResize(raw, payloadBytes);
   uint gotRaw = FileReadArray(h, raw, 0, payloadBytes);
   FileClose(h);
   if((int)gotRaw != payloadBytes)
   {
      outErr = "short read on batch payload";
      return false;
   }

   uint crcGot = CrCrc32(raw, 0, payloadBytes);
   if(crcGot != crcExp)
   {
      outErr = StringFormat("CRC32 mismatch got=0x%08X exp=0x%08X", crcGot, crcExp);
      return false;
   }

   // Single-read decode directly from verified raw[] buffer (zero TOCTOU double-read)
   ArrayResize(outTicks, (int)count);
   for(uint ti = 0; ti < count; ti++)
   {
      int off = (int)(ti * CR_MQLTICK_WIRE_SIZE);
      long tSec = 0, tMsc = 0;
      ulong vol = 0;
      double bid = 0.0, ask = 0.0, last = 0.0, volReal = 0.0;
      uint fl = 0;
      struct _B8 { uchar b[8]; } b8;
      struct _B4 { uchar b[4]; } b4;
      ZeroMemory(b8);
      ZeroMemory(b4);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + k];
      tSec = (long)CrReadU64LE(b8.b, 0);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 8 + k];
      bid = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 16 + k];
      ask = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 24 + k];
      last = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 32 + k];
      vol = CrReadU64LE(b8.b, 0);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 40 + k];
      tMsc = (long)CrReadU64LE(b8.b, 0);
      for(int k = 0; k < 4; k++) b4.b[k] = raw[off + 48 + k];
      fl = CrReadU32LE(b4.b, 0);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 52 + k];
      volReal = CrBytesToDoubleLE(b8.b);

      if(tMsc <= 0)
      {
         outErr = StringFormat("invalid tick[%u] time_msc=%I64d <= 0", ti, tMsc);
         return false;
      }
      if(!MathIsValidNumber(bid) || !MathIsValidNumber(ask) || !MathIsValidNumber(last) || !MathIsValidNumber(volReal))
      {
         outErr = StringFormat("non-finite tick[%u] price/volume", ti);
         return false;
      }
      if(bid <= 0.0 || ask < bid)
      {
         outErr = StringFormat("invalid tick[%u] quote bid=%.10g ask=%.10g", ti, bid, ask);
         return false;
      }
      if(fl == 0)
      {
         outErr = StringFormat("invalid tick[%u] zero flags", ti);
         return false;
      }
      if(ti > 0 && tMsc < outTicks[(int)ti - 1].time_msc)
      {
         outErr = StringFormat("non-monotonic tick[%u] time_msc=%I64d < prev=%I64d", ti, tMsc, outTicks[(int)ti - 1].time_msc);
         return false;
      }

      outTicks[(int)ti].time        = (datetime)tSec;
      outTicks[(int)ti].bid         = bid;
      outTicks[(int)ti].ask         = ask;
      outTicks[(int)ti].last        = last;
      outTicks[(int)ti].volume      = vol;
      outTicks[(int)ti].time_msc    = tMsc;
      outTicks[(int)ti].flags       = fl;
      outTicks[(int)ti].volume_real = volReal;
   }

   outCount = count;
   return true;
}

//+------------------------------------------------------------------+
//| Read and verify CRRB rates_*.bin into MqlRates[] (60B)           |
//+------------------------------------------------------------------+
bool CrReadVerifiedRates(const string commonRelPath, MqlRates &outRates[], uint &outCount, string &outErr)
{
   outCount = 0;
   outErr = "";
   ArrayResize(outRates, 0);

   if((int)sizeof(MqlRates) != 60)
   {
      outErr = StringFormat("sizeof(MqlRates)=%d != 60", (int)sizeof(MqlRates));
      return false;
   }

   int h = INVALID_HANDLE;
   for(int attempt = 0; attempt < 5; attempt++)
   {
      ResetLastError();
      h = FileOpen(commonRelPath, FILE_READ | FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_BIN | FILE_COMMON);
      if(h != INVALID_HANDLE)
         break;
#ifdef CR_IS_EXPERT
      Sleep(2);
#endif
   }
   if(h == INVALID_HANDLE)
   {
      outErr = StringFormat("FileOpen failed err=%d", GetLastError());
      return false;
   }

   long fsize = (long)FileSize(h);
   if(fsize < 16)
   {
      FileClose(h);
      outErr = StringFormat("rates file too small (%I64d bytes)", fsize);
      return false;
   }

   uchar hdr[16];
   uint gotHdr = FileReadArray(h, hdr, 0, 16);
   if(gotHdr != 16 || hdr[0] != 'C' || hdr[1] != 'R' || hdr[2] != 'R' || hdr[3] != 'B')
   {
      FileClose(h);
      outErr = "invalid CRRB header";
      return false;
   }

   uint version = CrReadU32LE(hdr, 4);
   uint count   = CrReadU32LE(hdr, 8);
   uint crcExp  = CrReadU32LE(hdr, 12);
   if(version != 1)
   {
      FileClose(h);
      outErr = StringFormat("unsupported CRRB version=%u", version);
      return false;
   }
   if(count > 500000)
   {
      FileClose(h);
      outErr = StringFormat("rates count %u exceeds 500,000 cap", count);
      return false;
   }
   long expectedSize = 16 + (long)count * 60;
   if(fsize != expectedSize)
   {
      FileClose(h);
      outErr = StringFormat("rates size mismatch file=%I64d expected=%I64d", fsize, expectedSize);
      return false;
   }
   if(count == 0)
   {
      FileClose(h);
      return true;
   }

   int payloadBytes = (int)(count * 60);
   uchar raw[];
   ArrayResize(raw, payloadBytes);
   uint gotRaw = FileReadArray(h, raw, 0, payloadBytes);
   FileClose(h);
   if((int)gotRaw != payloadBytes)
   {
      outErr = "short read on rates payload";
      return false;
   }

   uint crcGot = CrCrc32(raw, 0, payloadBytes);
   if(crcGot != crcExp)
   {
      outErr = StringFormat("CRRB CRC32 mismatch got=0x%08X exp=0x%08X", crcGot, crcExp);
      return false;
   }

   ArrayResize(outRates, (int)count);
   for(uint ri = 0; ri < count; ri++)
   {
      int off = (int)(ri * 60);
      struct _B8 { uchar b[8]; } b8;
      struct _B4 { uchar b[4]; } b4;
      ZeroMemory(b8); ZeroMemory(b4);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + k];
      long rTime = (long)CrReadU64LE(b8.b, 0);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 8 + k];
      double rOpen = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 16 + k];
      double rHigh = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 24 + k];
      double rLow = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 32 + k];
      double rClose = CrBytesToDoubleLE(b8.b);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 40 + k];
      long rTickVol = (long)CrReadU64LE(b8.b, 0);
      for(int k = 0; k < 4; k++) b4.b[k] = raw[off + 48 + k];
      int rSpread = (int)CrReadU32LE(b4.b, 0);
      for(int k = 0; k < 8; k++) b8.b[k] = raw[off + 52 + k];
      long rRealVol = (long)CrReadU64LE(b8.b, 0);

      if(rTime <= 0 || !MathIsValidNumber(rOpen) || !MathIsValidNumber(rHigh) ||
         !MathIsValidNumber(rLow) || !MathIsValidNumber(rClose) ||
         rLow <= 0.0 || rHigh < rLow || rOpen > rHigh || rOpen < rLow || rClose > rHigh || rClose < rLow)
      {
         outErr = StringFormat("invalid rate bar[%u] time=%I64d", ri, rTime);
         ArrayResize(outRates, 0);
         return false;
      }
      if(ri > 0 && rTime <= (long)outRates[(int)ri - 1].time)
      {
         outErr = StringFormat("non-monotonic rate bar[%u] time=%I64d", ri, rTime);
         ArrayResize(outRates, 0);
         return false;
      }

      outRates[(int)ri].time        = (datetime)rTime;
      outRates[(int)ri].open        = rOpen;
      outRates[(int)ri].high        = rHigh;
      outRates[(int)ri].low         = rLow;
      outRates[(int)ri].close       = rClose;
      outRates[(int)ri].tick_volume = rTickVol;
      outRates[(int)ri].spread      = (rSpread < 0) ? 0 : rSpread;
      outRates[(int)ri].real_volume = rRealVol;
   }

   outCount = count;
   return true;
}

ulong CrReadU64LE(const uchar &b[], const int offset)
{
   ulong v = 0;
   for(int i = 7; i >= 0; i--)
      v = (v << 8) | (ulong)b[offset + i];
   return v;
}

double CrBytesToDoubleLE(const uchar &b[])
{
   union _D { uchar raw[8]; double val; } u;
   ZeroMemory(u);
   for(int i = 0; i < 8; i++) u.raw[i] = b[i];
   return u.val;
}

//+------------------------------------------------------------------+
//| Numbered Mailbox Queue Helpers (cmds/cmd_*.json & evts/evt_*.json|
//+------------------------------------------------------------------+
bool CrParseCmdSeqFromName(const string fname, long &outSeq)
{
   outSeq = -1;
   if(StringFind(fname, "cmd_") != 0)
      return false;
   int dotPos = StringFind(fname, ".json");
   if(dotPos <= 4 || dotPos != StringLen(fname) - 5)
      return false;

   string numStr = StringSubstr(fname, 4, dotPos - 4);
   if(StringLen(numStr) == 0)
      return false;
   for(int i = 0; i < StringLen(numStr); i++)
   {
      ushort ch = StringGetCharacter(numStr, i);
      if(ch < '0' || ch > '9')
         return false;
   }
   outSeq = StringToInteger(numStr);
   return (outSeq > 0);
}

bool CrFindNextCmdFile(const long lastCmdSeq, string &outRelPath, long &outSeq)
{
   outRelPath = "";
   outSeq = -1;

   string fname = "";
   long search = FileFindFirst(CR_CMDS_DIR + "\\cmd_*.json", fname, FILE_COMMON);
   if(search == INVALID_HANDLE)
      return false;

   long bestSeq = -1;
   string bestName = "";
   do
   {
      long seq = -1;
      if(CrParseCmdSeqFromName(fname, seq))
      {
         if(seq > lastCmdSeq)
         {
            if(bestSeq < 0 || seq < bestSeq)
            {
               bestSeq = seq;
               bestName = fname;
            }
         }
         else
         {
            // Stale already-processed command file
            FileDelete(CR_CMDS_DIR + "\\" + fname, FILE_COMMON);
         }
      }
   }
   while(FileFindNext(search, fname));
   FileFindClose(search);

   if(bestSeq > 0)
   {
      outSeq = bestSeq;
      outRelPath = CR_CMDS_DIR + "\\" + bestName;
      return true;
   }
   return false;
}

long CrFindMaxEvtSeq()
{
   string fname = "";
   long search = FileFindFirst(CR_EVTS_DIR + "\\evt_*.json", fname, FILE_COMMON);
   if(search == INVALID_HANDLE)
      return 0;

   long maxSeq = 0;
   do
   {
      if(StringFind(fname, "evt_") != 0)
         continue;
      int dotPos = StringFind(fname, ".json");
      if(dotPos <= 4 || dotPos != StringLen(fname) - 5)
         continue;
      string numStr = StringSubstr(fname, 4, dotPos - 4);
      bool allDigits = (StringLen(numStr) > 0);
      for(int i = 0; i < StringLen(numStr); i++)
      {
         ushort ch = StringGetCharacter(numStr, i);
         if(ch < '0' || ch > '9') { allDigits = false; break; }
      }
      if(!allDigits) continue;
      long seq = StringToInteger(numStr);
      if(seq > maxSeq) maxSeq = seq;
   }
   while(FileFindNext(search, fname));
   FileFindClose(search);
   return maxSeq;
}

//+------------------------------------------------------------------+
//| Bounded JSON Serializer & Recursive Parser                       |
//+------------------------------------------------------------------+
string CrJsonEscape(const string s)
{
   string out = "";
   int n = StringLen(s);
   for(int i = 0; i < n; i++)
   {
      ushort ch = StringGetCharacter(s, i);
      if(ch == '"')       out += "\\\"";
      else if(ch == '\\') out += "\\\\";
      else if(ch == 8)    out += "\\b";
      else if(ch == 12)   out += "\\f";
      else if(ch == '\n') out += "\\n";
      else if(ch == '\r') out += "\\r";
      else if(ch == '\t') out += "\\t";
      else if(ch < 0x20)  out += StringFormat("\\u%04X", (int)ch);
      else                out += ShortToString(ch);
   }
   return out;
}

bool CrWriteNextEvent(long &ioEvtSeq, const long ackCmdSeq, const string eventName, const string payloadJson, const long eaInstanceId = 0)
{
   if(ioEvtSeq < 0) ioEvtSeq = 0;
   long nextSeq = ioEvtSeq + 1;
   string payload = (StringLen(payloadJson) > 0) ? payloadJson : "{}";
   string json = "{";
   json += StringFormat("\"protocol\":%d,", CR_IPC_PROTOCOL);
   json += StringFormat("\"seq\":%I64d,", nextSeq);
   if(ackCmdSeq >= 0)
      json += StringFormat("\"ack_cmd_seq\":%I64d,", ackCmdSeq);
   if(eaInstanceId > 0)
      json += StringFormat("\"ea_instance_id\":%I64d,", eaInstanceId);
   json += StringFormat("\"ts_utc_ms\":%I64d,", CrNowUtcMs());
   json += StringFormat("\"event\":\"%s\",", CrJsonEscape(eventName));
   json += "\"payload\":" + payload;
   json += "}";

   string evtPath = StringFormat("%s\\evt_%I64d.json", CR_EVTS_DIR, nextSeq);
   if(!CrWriteFileAtomicUtf8(evtPath, json))
      return false;
   ioEvtSeq = nextSeq;
   return true;
}

void CrJsonSkipWs(const string &s, int &pos, const int len)
{
   while(pos < len)
   {
      ushort ch = StringGetCharacter(s, pos);
      if(ch == ' ' || ch == '\t' || ch == '\r' || ch == '\n')
         pos++;
      else
         break;
   }
}

int CrHexDigitVal(const ushort ch)
{
   if(ch >= '0' && ch <= '9') return (int)(ch - '0');
   if(ch >= 'a' && ch <= 'f') return (int)(ch - 'a' + 10);
   if(ch >= 'A' && ch <= 'F') return (int)(ch - 'A' + 10);
   return -1;
}

bool CrJsonParseString(const string &s, int &pos, const int len, string &out)
{
   out = "";
   if(pos >= len || StringGetCharacter(s, pos) != '"')
      return false;
   pos++;

   while(pos < len)
   {
      ushort ch = StringGetCharacter(s, pos);
      pos++;
      if(ch == '"')
         return true;
      if(ch == '\\')
      {
         if(pos >= len) return false;
         ushort esc = StringGetCharacter(s, pos);
         pos++;
         if(esc == '"' || esc == '\\' || esc == '/') out += ShortToString(esc);
         else if(esc == 'b') out += ShortToString(8);
         else if(esc == 'f') out += ShortToString(12);
         else if(esc == 'n') out += "\n";
         else if(esc == 'r') out += "\r";
         else if(esc == 't') out += "\t";
         else if(esc == 'u')
         {
            if(pos + 4 > len) return false;
            int d0 = CrHexDigitVal(StringGetCharacter(s, pos));
            int d1 = CrHexDigitVal(StringGetCharacter(s, pos + 1));
            int d2 = CrHexDigitVal(StringGetCharacter(s, pos + 2));
            int d3 = CrHexDigitVal(StringGetCharacter(s, pos + 3));
            if(d0 < 0 || d1 < 0 || d2 < 0 || d3 < 0) return false;
            ushort code = (ushort)((d0 << 12) | (d1 << 8) | (d2 << 4) | d3);
            out += ShortToString(code);
            pos += 4;
         }
         else
            return false;
      }
      else
      {
         if(ch < 0x20) return false;
         out += ShortToString(ch);
      }
   }
   return false;
}

bool CrJsonSkipValue(const string &s, int &pos, const int len, const int depth)
{
   if(depth > CR_JSON_MAX_DEPTH)
      return false;
   CrJsonSkipWs(s, pos, len);
   if(pos >= len)
      return false;

   ushort ch = StringGetCharacter(s, pos);
   if(ch == '"')
   {
      string tmp;
      return CrJsonParseString(s, pos, len, tmp);
   }
   if(ch == '{')
   {
      pos++;
      CrJsonSkipWs(s, pos, len);
      if(pos < len && StringGetCharacter(s, pos) == '}')
      {
         pos++;
         return true;
      }
      while(pos < len)
      {
         CrJsonSkipWs(s, pos, len);
         string k;
         if(!CrJsonParseString(s, pos, len, k)) return false;
         CrJsonSkipWs(s, pos, len);
         if(pos >= len || StringGetCharacter(s, pos) != ':') return false;
         pos++;
         if(!CrJsonSkipValue(s, pos, len, depth + 1)) return false;
         CrJsonSkipWs(s, pos, len);
         if(pos >= len) return false;
         ushort sep = StringGetCharacter(s, pos);
         pos++;
         if(sep == '}') return true;
         if(sep != ',') return false;
      }
      return false;
   }
   if(ch == '[')
   {
      pos++;
      CrJsonSkipWs(s, pos, len);
      if(pos < len && StringGetCharacter(s, pos) == ']')
      {
         pos++;
         return true;
      }
      while(pos < len)
      {
         if(!CrJsonSkipValue(s, pos, len, depth + 1)) return false;
         CrJsonSkipWs(s, pos, len);
         if(pos >= len) return false;
         ushort sep = StringGetCharacter(s, pos);
         pos++;
         if(sep == ']') return true;
         if(sep != ',') return false;
      }
      return false;
   }
   if(StringSubstr(s, pos, 4) == "true")  { pos += 4; return true; }
   if(StringSubstr(s, pos, 5) == "false") { pos += 5; return true; }
   if(StringSubstr(s, pos, 4) == "null")  { pos += 4; return true; }

   // Number
   int start = pos;
   if(ch == '-') pos++;
   bool hasDigits = false;
   while(pos < len)
   {
      ushort c = StringGetCharacter(s, pos);
      if(c >= '0' && c <= '9') { hasDigits = true; pos++; }
      else break;
   }
   if(!hasDigits) return false;
   if(pos < len && StringGetCharacter(s, pos) == '.')
   {
      pos++;
      bool fracDigits = false;
      while(pos < len)
      {
         ushort c = StringGetCharacter(s, pos);
         if(c >= '0' && c <= '9') { fracDigits = true; pos++; }
         else break;
      }
      if(!fracDigits) return false;
   }
   if(pos < len && (StringGetCharacter(s, pos) == 'e' || StringGetCharacter(s, pos) == 'E'))
   {
      pos++;
      if(pos < len && (StringGetCharacter(s, pos) == '+' || StringGetCharacter(s, pos) == '-'))
         pos++;
      bool expDigits = false;
      while(pos < len)
      {
         ushort c = StringGetCharacter(s, pos);
         if(c >= '0' && c <= '9') { expDigits = true; pos++; }
         else break;
      }
      if(!expDigits) return false;
   }
   return (pos > start);
}

bool CrJsonValidate(const string &s)
{
   int pos = 0;
   int len = StringLen(s);
   if(!CrJsonSkipValue(s, pos, len, 0))
      return false;
   CrJsonSkipWs(s, pos, len);
   return (pos == len);
}

bool CrJsonExtractRaw(const string &objJson, const string targetKey, string &rawOut)
{
   rawOut = "";
   int len = StringLen(objJson);
   int pos = 0;
   CrJsonSkipWs(objJson, pos, len);
   if(pos >= len || StringGetCharacter(objJson, pos) != '{')
      return false;
   pos++;
   CrJsonSkipWs(objJson, pos, len);
   if(pos < len && StringGetCharacter(objJson, pos) == '}')
      return false;

   while(pos < len)
   {
      CrJsonSkipWs(objJson, pos, len);
      string key;
      if(!CrJsonParseString(objJson, pos, len, key))
         return false;
      CrJsonSkipWs(objJson, pos, len);
      if(pos >= len || StringGetCharacter(objJson, pos) != ':')
         return false;
      pos++;
      CrJsonSkipWs(objJson, pos, len);
      int valStart = pos;
      if(!CrJsonSkipValue(objJson, pos, len, 1))
         return false;
      int valEnd = pos;
      if(key == targetKey)
      {
         rawOut = StringSubstr(objJson, valStart, valEnd - valStart);
         return true;
      }
      CrJsonSkipWs(objJson, pos, len);
      if(pos >= len) return false;
      ushort sep = StringGetCharacter(objJson, pos);
      pos++;
      if(sep == '}') return false;
      if(sep != ',') return false;
   }
   return false;
}

bool CrJsonGetString(const string &objJson, const string key, string &outVal, const string defVal = "")
{
   outVal = defVal;
   string raw;
   if(!CrJsonExtractRaw(objJson, key, raw))
      return false;
   if(raw == "null")
      return false;
   int p = 0;
   string parsed;
   if(!CrJsonParseString(raw, p, StringLen(raw), parsed))
      return false;
   outVal = parsed;
   return true;
}

bool CrJsonGetLong(const string &objJson, const string key, long &outVal, const long defVal = 0)
{
   outVal = defVal;
   string raw;
   if(!CrJsonExtractRaw(objJson, key, raw))
      return false;
   if(raw == "null" || StringLen(raw) == 0 || StringGetCharacter(raw, 0) == '"')
      return false;
   int start = 0;
   if(StringGetCharacter(raw, 0) == '-')
      start = 1;
   if(start >= StringLen(raw))
      return false;
   for(int i = start; i < StringLen(raw); i++)
   {
      ushort ch = StringGetCharacter(raw, i);
      if(ch < '0' || ch > '9')
         return false;
   }
   outVal = StringToInteger(raw);
   return true;
}

bool CrJsonGetDouble(const string &objJson, const string key, double &outVal, const double defVal = 0.0)
{
   outVal = defVal;
   string raw;
   if(!CrJsonExtractRaw(objJson, key, raw))
      return false;
   if(raw == "null" || StringGetCharacter(raw, 0) == '"')
      return false;
   outVal = StringToDouble(raw);
   return true;
}

bool CrJsonGetBool(const string &objJson, const string key, bool &outVal, const bool defVal = false)
{
   outVal = defVal;
   string raw;
   if(!CrJsonExtractRaw(objJson, key, raw))
      return false;
   if(raw == "true")  { outVal = true; return true; }
   if(raw == "false") { outVal = false; return true; }
   return false;
}

bool CrJsonGetObject(const string &objJson, const string key, string &outObj)
{
   outObj = "{}";
   string raw;
   if(!CrJsonExtractRaw(objJson, key, raw))
      return false;
   if(StringLen(raw) < 2 || StringGetCharacter(raw, 0) != '{')
      return false;
   outObj = raw;
   return true;
}

bool CrJsonGetArray(const string &objJson, const string key, string &outArr)
{
   outArr = "[]";
   string raw;
   if(!CrJsonExtractRaw(objJson, key, raw))
      return false;
   if(StringLen(raw) < 2 || StringGetCharacter(raw, 0) != '[')
      return false;
   outArr = raw;
   return true;
}

bool CrJsonSplitArray(const string &arrJson, string &items[])
{
   ArrayResize(items, 0);
   int len = StringLen(arrJson);
   int pos = 0;
   CrJsonSkipWs(arrJson, pos, len);
   if(pos >= len || StringGetCharacter(arrJson, pos) != '[')
      return false;
   pos++;
   CrJsonSkipWs(arrJson, pos, len);
   if(pos < len && StringGetCharacter(arrJson, pos) == ']')
      return true;

   while(pos < len)
   {
      CrJsonSkipWs(arrJson, pos, len);
      int start = pos;
      if(!CrJsonSkipValue(arrJson, pos, len, 1))
         return false;
      int end = pos;
      int idx = ArraySize(items);
      ArrayResize(items, idx + 1);
      items[idx] = StringSubstr(arrJson, start, end - start);

      CrJsonSkipWs(arrJson, pos, len);
      if(pos >= len) return false;
      ushort sep = StringGetCharacter(arrJson, pos);
      pos++;
      if(sep == ']') return true;
      if(sep != ',') return false;
   }
   return false;
}

//+------------------------------------------------------------------+
//| Color, Timeframe, Style & Hotkey Helpers                         |
//+------------------------------------------------------------------+
bool CrParseColorHex(const string hex, color &outClr)
{
   outClr = clrNONE;
   if(StringLen(hex) != 7 || StringGetCharacter(hex, 0) != '#')
      return false;
   int r0 = CrHexDigitVal(StringGetCharacter(hex, 1));
   int r1 = CrHexDigitVal(StringGetCharacter(hex, 2));
   int g0 = CrHexDigitVal(StringGetCharacter(hex, 3));
   int g1 = CrHexDigitVal(StringGetCharacter(hex, 4));
   int b0 = CrHexDigitVal(StringGetCharacter(hex, 5));
   int b1 = CrHexDigitVal(StringGetCharacter(hex, 6));
   if(r0 < 0 || r1 < 0 || g0 < 0 || g1 < 0 || b0 < 0 || b1 < 0)
      return false;
   int r = (r0 << 4) | r1;
   int g = (g0 << 4) | g1;
   int b = (b0 << 4) | b1;
   outClr = (color)((b << 16) | (g << 8) | r);
   return true;
}

string CrColorToHex(const color clr)
{
   uint c = (uint)clr;
   int r = (int)(c & 0xFF);
   int g = (int)((c >> 8) & 0xFF);
   int b = (int)((c >> 16) & 0xFF);
   return StringFormat("#%02X%02X%02X", r, g, b);
}

ENUM_LINE_STYLE CrParseLineStyle(const string styleStr)
{
   if(styleStr == "dash")    return STYLE_DASH;
   if(styleStr == "dot")     return STYLE_DOT;
   if(styleStr == "dashdot") return STYLE_DASHDOT;
   return STYLE_SOLID;
}

string CrLineStyleToStr(const ENUM_LINE_STYLE st)
{
   if(st == STYLE_DASH)       return "dash";
   if(st == STYLE_DOT)        return "dot";
   if(st == STYLE_DASHDOT)    return "dashdot";
   if(st == STYLE_DASHDOTDOT) return "dashdot";
   return "solid";
}

ENUM_TIMEFRAMES CrParseTimeframe(const string tfStr)
{
   string u = tfStr;
   StringToUpper(u);
   if(u == "M1")  return PERIOD_M1;
   if(u == "M2")  return PERIOD_M2;
   if(u == "M3")  return PERIOD_M3;
   if(u == "M4")  return PERIOD_M4;
   if(u == "M5")  return PERIOD_M5;
   if(u == "M6")  return PERIOD_M6;
   if(u == "M10") return PERIOD_M10;
   if(u == "M12") return PERIOD_M12;
   if(u == "M15") return PERIOD_M15;
   if(u == "M20") return PERIOD_M20;
   if(u == "M30") return PERIOD_M30;
   if(u == "H1")  return PERIOD_H1;
   if(u == "H2")  return PERIOD_H2;
   if(u == "H3")  return PERIOD_H3;
   if(u == "H4")  return PERIOD_H4;
   if(u == "H6")  return PERIOD_H6;
   if(u == "H8")  return PERIOD_H8;
   if(u == "H12") return PERIOD_H12;
   if(u == "D1")  return PERIOD_D1;
   if(u == "W1")  return PERIOD_W1;
   if(u == "MN1") return PERIOD_MN1;
   return PERIOD_M5;
}

string CrTimeframeToStr(const ENUM_TIMEFRAMES tf)
{
   switch(tf)
   {
      case PERIOD_M1:  return "M1";
      case PERIOD_M2:  return "M2";
      case PERIOD_M3:  return "M3";
      case PERIOD_M4:  return "M4";
      case PERIOD_M5:  return "M5";
      case PERIOD_M6:  return "M6";
      case PERIOD_M10: return "M10";
      case PERIOD_M12: return "M12";
      case PERIOD_M15: return "M15";
      case PERIOD_M20: return "M20";
      case PERIOD_M30: return "M30";
      case PERIOD_H1:  return "H1";
      case PERIOD_H2:  return "H2";
      case PERIOD_H3:  return "H3";
      case PERIOD_H4:  return "H4";
      case PERIOD_H6:  return "H6";
      case PERIOD_H8:  return "H8";
      case PERIOD_H12: return "H12";
      case PERIOD_D1:  return "D1";
      case PERIOD_W1:  return "W1";
      case PERIOD_MN1: return "MN1";
   }
   return "M5";
}

string CrVkToKeyName(const int vk)
{
   if(vk == 0x20) return "Space";
   if(vk == 0x0D) return "Enter";
   if(vk == 0x1B) return "Escape";
   if(vk == 0x09) return "Tab";
   if(vk == 0x08) return "Backspace";
   if(vk == 0x2E) return "Delete";
   if(vk == 0x2D) return "Insert";
   if(vk == 0x25) return "ArrowLeft";
   if(vk == 0x26) return "ArrowUp";
   if(vk == 0x27) return "ArrowRight";
   if(vk == 0x28) return "ArrowDown";
   if(vk >= 0x30 && vk <= 0x39) return ShortToString((ushort)vk);
   if(vk >= 0x41 && vk <= 0x5A) return ShortToString((ushort)vk);
   if(vk >= 0x70 && vk <= 0x7B) return StringFormat("F%d", vk - 0x70 + 1);
   if(vk == 0xBE) return ".";
   if(vk == 0xBC) return ",";
   if(vk == 0xBF) return "/";
   if(vk == 0xBA) return ";";
   if(vk == 0xBB) return "=";
   if(vk == 0xBD) return "-";
   if(vk == 0xDB) return "[";
   if(vk == 0xDD) return "]";
   if(vk == 0xDE) return "'";
   if(vk == 0xC0) return "`";
   return "";
}

bool CrLoadHotkeys(CrHotkeyBinding &outBindings[])
{
   string content;
   if(!CrReadFileUtf8(CR_HOTKEYS_FILE, content))
      return false;
   if(!CrJsonValidate(content))
      return false;

   string arrJson;
   if(!CrJsonGetArray(content, "bindings", arrJson))
      return false;

   string items[];
   if(!CrJsonSplitArray(arrJson, items))
      return false;

   CrHotkeyBinding parsed[];
   int count = ArraySize(items);
   for(int i = 0; i < count; i++)
   {
      CrHotkeyBinding b;
      b.ctrl = false; b.shift = false; b.alt = false;
      if(!CrJsonGetString(items[i], "key", b.key, "")) continue;
      if(!CrJsonGetString(items[i], "commandId", b.commandId, "")) continue;
      CrJsonGetBool(items[i], "ctrl", b.ctrl, false);
      CrJsonGetBool(items[i], "shift", b.shift, false);
      CrJsonGetBool(items[i], "alt", b.alt, false);

      int idx = ArraySize(parsed);
      ArrayResize(parsed, idx + 1);
      parsed[idx] = b;
   }
   int pn = ArraySize(parsed);
   ArrayResize(outBindings, pn);
   for(int i = 0; i < pn; i++)
      outBindings[i] = parsed[i];
   return true;
}

//+------------------------------------------------------------------+
//| Unified Namespaced Plugin Objects (CR_PLG_<crc32(ns)>_<id>)      |
//| Enforces MT5 63-char object name limit and prevents prefix bleed |
//+------------------------------------------------------------------+
uint CrCrc32String(const string s)
{
   uchar bytes[];
   int encoded = StringToCharArray(s, bytes, 0, WHOLE_ARRAY, CP_UTF8);
   int len = (encoded > 0 && bytes[encoded - 1] == 0) ? encoded - 1 : encoded;
   if(len <= 0)
      return 0;
   return CrCrc32(bytes, 0, len);
}

string CrNamespacePrefix(const string ns)
{
   return CR_PLG_PREFIX + StringFormat("%08X_", CrCrc32String(ns));
}

string CrMakePluginObjName(const string ns, const string id)
{
   string prefix = CrNamespacePrefix(ns); // fixed 16 chars: CR_PLG_XXXXXXXX_
   string full = prefix + id;
   if(StringLen(full) <= 63)
      return full;
   // Deterministic 63-char truncation with 8-hex CRC32 suffix of full id
   uint h = CrCrc32String(ns + "|" + id);
   int keep = 63 - StringLen(prefix) - 9; // "_" + 8 hex chars
   if(keep < 1) keep = 1;
   return prefix + StringSubstr(id, 0, keep) + StringFormat("_%08X", h);
}

bool CrIsPluginOrMarkerObj(const string objName)
{
   return (StringFind(objName, CR_PLG_PREFIX) == 0 ||
           StringFind(objName, CR_MRK_PREFIX) == 0);
}

bool CrApplySetObject(const long cid, const string payloadJson, string &outErr)
{
   outErr = "";
   string ns, id, typeStr, colorHex, styleStr, textStr;
   if(!CrJsonGetString(payloadJson, "namespace", ns, "") || StringLen(ns) == 0)
   {
      outErr = "missing namespace";
      return false;
   }
   if(!CrJsonGetString(payloadJson, "id", id, "") || StringLen(id) == 0)
   {
      outErr = "missing id";
      return false;
   }
   if(!CrJsonGetString(payloadJson, "type", typeStr, ""))
   {
      outErr = "missing type";
      return false;
   }
   if(!CrJsonGetString(payloadJson, "color", colorHex, ""))
   {
      outErr = "missing color";
      return false;
   }
   color clr = clrNONE;
   if(!CrParseColorHex(colorHex, clr))
   {
      outErr = "invalid color hex";
      return false;
   }

   long timeSec = 0, time2Sec = 0, width = 1;
   double price = 0.0, price2 = 0.0;
   bool hidden = true, selectable = false, back = true;
   CrJsonGetLong(payloadJson, "time_chart_sec", timeSec, 0);
   CrJsonGetDouble(payloadJson, "price", price, 0.0);
   CrJsonGetLong(payloadJson, "time2_chart_sec", time2Sec, timeSec);
   CrJsonGetDouble(payloadJson, "price2", price2, price);
   CrJsonGetString(payloadJson, "style", styleStr, "solid");
   CrJsonGetLong(payloadJson, "width", width, 1);
   CrJsonGetBool(payloadJson, "hidden", hidden, true);
   CrJsonGetBool(payloadJson, "selectable", selectable, false);
   CrJsonGetBool(payloadJson, "back", back, true);
   CrJsonGetString(payloadJson, "text", textStr, "");

   if(width < 1) width = 1;
   if(width > 5) width = 5;

   ENUM_OBJECT objType = OBJ_VLINE;
   if(typeStr == "vline")      objType = OBJ_VLINE;
   else if(typeStr == "hline") objType = OBJ_HLINE;
   else if(typeStr == "trend") objType = OBJ_TREND;
   else if(typeStr == "rect")  objType = OBJ_RECTANGLE;
   else if(typeStr == "text")  objType = OBJ_TEXT;
   else if(typeStr == "label") objType = OBJ_LABEL;
   else
   {
      outErr = "unsupported object type: " + typeStr;
      return false;
   }

   string objName = CrMakePluginObjName(ns, id);
   if(ObjectFind(cid, objName) >= 0)
      ObjectDelete(cid, objName);

   bool created = false;
   if(objType == OBJ_VLINE || objType == OBJ_HLINE || objType == OBJ_TEXT || objType == OBJ_LABEL)
      created = ObjectCreate(cid, objName, objType, 0, (datetime)timeSec, price);
   else
      created = ObjectCreate(cid, objName, objType, 0, (datetime)timeSec, price, (datetime)time2Sec, price2);

   if(!created)
   {
      outErr = StringFormat("ObjectCreate failed err=%d", GetLastError());
      return false;
   }

   ObjectSetInteger(cid, objName, OBJPROP_COLOR, clr);
   ObjectSetInteger(cid, objName, OBJPROP_STYLE, CrParseLineStyle(styleStr));
   ObjectSetInteger(cid, objName, OBJPROP_WIDTH, width);
   ObjectSetInteger(cid, objName, OBJPROP_HIDDEN, hidden);
   ObjectSetInteger(cid, objName, OBJPROP_SELECTABLE, selectable);
   ObjectSetInteger(cid, objName, OBJPROP_BACK, back);

   if(objType == OBJ_TREND)
   {
      ObjectSetInteger(cid, objName, OBJPROP_RAY_LEFT, false);
      ObjectSetInteger(cid, objName, OBJPROP_RAY_RIGHT, false);
   }
   if(objType == OBJ_RECTANGLE)
      ObjectSetInteger(cid, objName, OBJPROP_FILL, true);
   if(StringLen(textStr) > 0)
      ObjectSetString(cid, objName, OBJPROP_TEXT, textStr);

   ChartRedraw(cid);
   return true;
}

bool CrDeleteNamespacedObject(const long cid, const string ns, const string id)
{
   string objName = CrMakePluginObjName(ns, id);
   if(ObjectFind(cid, objName) >= 0)
   {
      bool ok = ObjectDelete(cid, objName);
      ChartRedraw(cid);
      return ok;
   }
   return true;
}

int CrClearNamespace(const long cid, const string ns)
{
   string prefix = CrNamespacePrefix(ns);
   string legacyPrefix = CR_PLG_PREFIX + ns + "_";
   int removed = 0;
   int total = ObjectsTotal(cid, -1, -1);
   for(int i = total - 1; i >= 0; i--)
   {
      string name = ObjectName(cid, i, -1, -1);
      if(StringFind(name, prefix) == 0 ||
         (StringLen(ns) >= 9 && StringFind(name, legacyPrefix) == 0 && StringGetCharacter(name, 15) != '_'))
      {
         if(ObjectDelete(cid, name))
            removed++;
      }
   }
   if(removed > 0)
      ChartRedraw(cid);
   return removed;
}

//+------------------------------------------------------------------+
//| Portable Drawing Export / Import (raw time_chart_sec anchors)    |
//+------------------------------------------------------------------+
bool CrIsExportableDrawingType(const ENUM_OBJECT t, string &outTypeStr, int &outAnchorCount)
{
   outAnchorCount = 1;
   switch(t)
   {
      case OBJ_HLINE:      outTypeStr = "hline";      outAnchorCount = 1; return true;
      case OBJ_VLINE:      outTypeStr = "vline";      outAnchorCount = 1; return true;
      case OBJ_TREND:      outTypeStr = "trend";      outAnchorCount = 2; return true;
      case OBJ_RECTANGLE:  outTypeStr = "rect";       outAnchorCount = 2; return true;
      case OBJ_TRIANGLE:   outTypeStr = "triangle";   outAnchorCount = 3; return true;
      case OBJ_FIBO:       outTypeStr = "fibo";       outAnchorCount = 2; return true;
      case OBJ_TEXT:       outTypeStr = "text";       outAnchorCount = 1; return true;
      case OBJ_LABEL:      outTypeStr = "label";      outAnchorCount = 0; return true;
      case OBJ_ARROW:      outTypeStr = "arrow";      outAnchorCount = 1; return true;
      case OBJ_ARROW_BUY:  outTypeStr = "arrow_buy";  outAnchorCount = 1; return true;
      case OBJ_ARROW_SELL: outTypeStr = "arrow_sell"; outAnchorCount = 1; return true;
   }
   return false;
}

bool CrParseDrawingType(const string typeStr, ENUM_OBJECT &outType, int &outAnchorCount)
{
   outAnchorCount = 1;
   if(typeStr == "hline")      { outType = OBJ_HLINE;      outAnchorCount = 1; return true; }
   if(typeStr == "vline")      { outType = OBJ_VLINE;      outAnchorCount = 1; return true; }
   if(typeStr == "trend")      { outType = OBJ_TREND;      outAnchorCount = 2; return true; }
   if(typeStr == "ray_right")  { outType = OBJ_TREND;      outAnchorCount = 2; return true; }
   if(typeStr == "rect")       { outType = OBJ_RECTANGLE;  outAnchorCount = 2; return true; }
   if(typeStr == "triangle")   { outType = OBJ_TRIANGLE;   outAnchorCount = 3; return true; }
   if(typeStr == "fibo")       { outType = OBJ_FIBO;       outAnchorCount = 2; return true; }
   if(typeStr == "text")       { outType = OBJ_TEXT;       outAnchorCount = 1; return true; }
   if(typeStr == "label")      { outType = OBJ_LABEL;      outAnchorCount = 0; return true; }
   if(typeStr == "arrow")      { outType = OBJ_ARROW;      outAnchorCount = 1; return true; }
   if(typeStr == "arrow_buy")  { outType = OBJ_ARROW_BUY;  outAnchorCount = 1; return true; }
   if(typeStr == "arrow_sell") { outType = OBJ_ARROW_SELL; outAnchorCount = 1; return true; }
   return false;
}

string CrSerializeChartDrawingsArray(const long cid)
{
   ENUM_TIMEFRAMES tf = ChartPeriod(cid);
   string tfStr = CrTimeframeToStr(tf);
   int total = ObjectsTotal(cid, -1, -1);

   string itemsJson = "";
   int count = 0;
   for(int i = 0; i < total; i++)
   {
      string name = ObjectName(cid, i, -1, -1);
      if(CrIsPluginOrMarkerObj(name))
         continue;

      ENUM_OBJECT objType = (ENUM_OBJECT)ObjectGetInteger(cid, name, OBJPROP_TYPE);
      string typeStr = "";
      int anchors = 1;
      if(!CrIsExportableDrawingType(objType, typeStr, anchors))
         continue;

      int subwin = ObjectFind(cid, name);
      if(subwin < 0) subwin = 0;

      color clr = (color)ObjectGetInteger(cid, name, OBJPROP_COLOR);
      ENUM_LINE_STYLE style = (ENUM_LINE_STYLE)ObjectGetInteger(cid, name, OBJPROP_STYLE);
      long width = ObjectGetInteger(cid, name, OBJPROP_WIDTH);
      bool fill = (ObjectGetInteger(cid, name, OBJPROP_FILL) != 0);
      bool back = (ObjectGetInteger(cid, name, OBJPROP_BACK) != 0);
      bool rayLeft = (ObjectGetInteger(cid, name, OBJPROP_RAY_LEFT) != 0);
      bool rayRight = (ObjectGetInteger(cid, name, OBJPROP_RAY_RIGHT) != 0);
      string text = ObjectGetString(cid, name, OBJPROP_TEXT);
      string font = ObjectGetString(cid, name, OBJPROP_FONT);
      long fontSize = ObjectGetInteger(cid, name, OBJPROP_FONTSIZE);

      string obj = "{";
      obj += StringFormat("\"chart_tf\":\"%s\",", tfStr);
      obj += StringFormat("\"name\":\"%s\",", CrJsonEscape(name));
      obj += StringFormat("\"type\":\"%s\",", typeStr);
      obj += StringFormat("\"subwindow\":%d,", subwin);

      obj += "\"anchors\":[";
      for(int a = 0; a < anchors; a++)
      {
         long tChart = ObjectGetInteger(cid, name, OBJPROP_TIME, a);
         double p = ObjectGetDouble(cid, name, OBJPROP_PRICE, a);
         if(a > 0) obj += ",";
         obj += StringFormat("{\"time_chart_sec\":%I64d,\"price\":%.10g}", tChart, p);
      }
      obj += "],";

      obj += StringFormat("\"color\":\"%s\",", CrColorToHex(clr));
      obj += StringFormat("\"style\":\"%s\",", CrLineStyleToStr(style));
      obj += StringFormat("\"width\":%I64d,", width);
      obj += StringFormat("\"fill\":%s,", fill ? "true" : "false");
      obj += StringFormat("\"back\":%s,", back ? "true" : "false");
      obj += StringFormat("\"ray_left\":%s,", rayLeft ? "true" : "false");
      obj += StringFormat("\"ray_right\":%s,", rayRight ? "true" : "false");
      obj += StringFormat("\"text\":\"%s\",", CrJsonEscape(text));
      obj += StringFormat("\"font\":\"%s\",", CrJsonEscape(font));
      obj += StringFormat("\"font_size\":%I64d", fontSize);

      if(objType == OBJ_LABEL)
      {
         long xd = ObjectGetInteger(cid, name, OBJPROP_XDISTANCE);
         long yd = ObjectGetInteger(cid, name, OBJPROP_YDISTANCE);
         long corner = ObjectGetInteger(cid, name, OBJPROP_CORNER);
         obj += StringFormat(",\"x_distance\":%I64d,\"y_distance\":%I64d,\"corner\":%I64d", xd, yd, corner);
      }
      if(objType == OBJ_ARROW)
      {
         long arrowCode = ObjectGetInteger(cid, name, OBJPROP_ARROWCODE);
         obj += StringFormat(",\"arrow_code\":%I64d", arrowCode);
      }
      if(objType == OBJ_FIBO)
      {
         int levels = (int)ObjectGetInteger(cid, name, OBJPROP_LEVELS);
         obj += ",\"fibo_levels\":[";
         for(int lv = 0; lv < levels; lv++)
         {
            double lval = ObjectGetDouble(cid, name, OBJPROP_LEVELVALUE, lv);
            string ldesc = ObjectGetString(cid, name, OBJPROP_LEVELTEXT, lv);
            if(lv > 0) obj += ",";
            obj += StringFormat("{\"value\":%.6f,\"description\":\"%s\"}", lval, CrJsonEscape(ldesc));
         }
         obj += "]";
      }

      obj += "}";
      if(count > 0) itemsJson += ",";
      itemsJson += obj;
      count++;
   }
   return itemsJson;
}

int CrRestoreDrawingItemsToChart(const long cid, const string &items[], const bool replaceAll)
{
   string chartTf = CrTimeframeToStr(ChartPeriod(cid));
   if(replaceAll)
   {
      int total = ObjectsTotal(cid, -1, -1);
      for(int i = total - 1; i >= 0; i--)
      {
         string existingName = ObjectName(cid, i, -1, -1);
         if(CrIsPluginOrMarkerObj(existingName))
            continue;
         ENUM_OBJECT et = (ENUM_OBJECT)ObjectGetInteger(cid, existingName, OBJPROP_TYPE);
         string dummyStr; int dummyAnchors;
         if(CrIsExportableDrawingType(et, dummyStr, dummyAnchors))
            ObjectDelete(cid, existingName);
      }
   }

   int restored = 0;
   int n = ArraySize(items);
   for(int i = 0; i < n; i++)
   {
      string itemTf, name, typeStr;
      CrJsonGetString(items[i], "chart_tf", itemTf, "");
      if(StringLen(itemTf) > 0 && itemTf != chartTf)
         continue;
      if(!CrJsonGetString(items[i], "name", name, "") || StringLen(name) == 0)
         continue;
      if(CrIsPluginOrMarkerObj(name))
         continue;
      if(!CrJsonGetString(items[i], "type", typeStr, ""))
         continue;

      ENUM_OBJECT objType = OBJ_HLINE;
      int expectedAnchors = 1;
      if(!CrParseDrawingType(typeStr, objType, expectedAnchors))
         continue;

      if(ObjectFind(cid, name) >= 0)
      {
         if(!replaceAll)
            continue;
         ObjectDelete(cid, name);
      }

      long subwin = 0;
      CrJsonGetLong(items[i], "subwindow", subwin, 0);

      long t0 = 0, t1 = 0, t2 = 0;
      double p0 = 0.0, p1 = 0.0, p2 = 0.0;
      string anchorsArr;
      if(CrJsonGetArray(items[i], "anchors", anchorsArr))
      {
         string anchorItems[];
         if(CrJsonSplitArray(anchorsArr, anchorItems))
         {
            int ac = ArraySize(anchorItems);
            if(ac >= 1)
            {
               CrJsonGetLong(anchorItems[0], "time_chart_sec", t0, 0);
               CrJsonGetDouble(anchorItems[0], "price", p0, 0.0);
            }
            if(ac >= 2)
            {
               CrJsonGetLong(anchorItems[1], "time_chart_sec", t1, t0);
               CrJsonGetDouble(anchorItems[1], "price", p1, p0);
            }
            if(ac >= 3)
            {
               CrJsonGetLong(anchorItems[2], "time_chart_sec", t2, t1);
               CrJsonGetDouble(anchorItems[2], "price", p2, p1);
            }
         }
      }

      bool ok = false;
      if(expectedAnchors == 0)
         ok = ObjectCreate(cid, name, objType, (int)subwin, 0, 0.0);
      else if(expectedAnchors == 1)
         ok = ObjectCreate(cid, name, objType, (int)subwin, (datetime)t0, p0);
      else if(expectedAnchors == 2)
         ok = ObjectCreate(cid, name, objType, (int)subwin, (datetime)t0, p0, (datetime)t1, p1);
      else
         ok = ObjectCreate(cid, name, objType, (int)subwin, (datetime)t0, p0, (datetime)t1, p1, (datetime)t2, p2);

      if(!ok)
         continue;

      string clrHex, styleStr, textStr, fontStr;
      color clr = clrDodgerBlue;
      if(CrJsonGetString(items[i], "color", clrHex, ""))
         CrParseColorHex(clrHex, clr);
      CrJsonGetString(items[i], "style", styleStr, "solid");
      long width = 1, fontSize = 10;
      bool fill = false, back = false, rayLeft = false, rayRight = false;
      CrJsonGetLong(items[i], "width", width, 1);
      CrJsonGetBool(items[i], "fill", fill, false);
      CrJsonGetBool(items[i], "back", back, false);
      CrJsonGetBool(items[i], "ray_left", rayLeft, false);
      CrJsonGetBool(items[i], "ray_right", rayRight, (typeStr == "ray_right"));
      CrJsonGetString(items[i], "text", textStr, "");
      CrJsonGetString(items[i], "font", fontStr, "");
      CrJsonGetLong(items[i], "font_size", fontSize, 10);

      ObjectSetInteger(cid, name, OBJPROP_COLOR, clr);
      ObjectSetInteger(cid, name, OBJPROP_STYLE, CrParseLineStyle(styleStr));
      ObjectSetInteger(cid, name, OBJPROP_WIDTH, width);
      ObjectSetInteger(cid, name, OBJPROP_FILL, fill);
      ObjectSetInteger(cid, name, OBJPROP_BACK, back);
      ObjectSetInteger(cid, name, OBJPROP_RAY_LEFT, rayLeft);
      ObjectSetInteger(cid, name, OBJPROP_RAY_RIGHT, rayRight);
      if(StringLen(textStr) > 0)
         ObjectSetString(cid, name, OBJPROP_TEXT, textStr);
      if(StringLen(fontStr) > 0)
         ObjectSetString(cid, name, OBJPROP_FONT, fontStr);
      if(fontSize > 0)
         ObjectSetInteger(cid, name, OBJPROP_FONTSIZE, fontSize);

      if(objType == OBJ_LABEL)
      {
         long xd = 0, yd = 0, corner = 0;
         CrJsonGetLong(items[i], "x_distance", xd, 10);
         CrJsonGetLong(items[i], "y_distance", yd, 10);
         CrJsonGetLong(items[i], "corner", corner, 0);
         ObjectSetInteger(cid, name, OBJPROP_CORNER, corner);
         ObjectSetInteger(cid, name, OBJPROP_XDISTANCE, xd);
         ObjectSetInteger(cid, name, OBJPROP_YDISTANCE, yd);
      }
      if(objType == OBJ_ARROW)
      {
         long acode = 159;
         CrJsonGetLong(items[i], "arrow_code", acode, 159);
         ObjectSetInteger(cid, name, OBJPROP_ARROWCODE, acode);
      }
      if(objType == OBJ_FIBO)
      {
         string fibArr;
         if(CrJsonGetArray(items[i], "fibo_levels", fibArr))
         {
            string fibItems[];
            if(CrJsonSplitArray(fibArr, fibItems))
            {
               int lvCount = ArraySize(fibItems);
               ObjectSetInteger(cid, name, OBJPROP_LEVELS, lvCount);
               for(int lv = 0; lv < lvCount; lv++)
               {
                  double lval = 0.0; string ldesc = "";
                  CrJsonGetDouble(fibItems[lv], "value", lval, 0.0);
                  CrJsonGetString(fibItems[lv], "description", ldesc, "");
                  ObjectSetDouble(cid, name, OBJPROP_LEVELVALUE, lv, lval);
                  ObjectSetString(cid, name, OBJPROP_LEVELTEXT, lv, ldesc);
               }
            }
         }
      }
      restored++;
   }

   if(restored > 0)
      ChartRedraw(cid);
   return restored;
}

#endif // CLEANREPLAY_IPC_MQH
