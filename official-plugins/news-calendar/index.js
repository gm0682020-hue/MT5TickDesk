const CHUNK_BYTES = 262144;
const MAX_RECORDS_PER_TURN = 5000;
const CRNEWS_MAGIC = [0x43, 0x52, 0x4e, 0x57]; // "CRNW"
const NULL_OFF = 0xffffffff;
const LONG_MIN_STR = "-9223372036854775808";
const LONG_MAX_STR = "9223372036854775807";
const RECORD_SLAB_LEN = 4096;
const POOL_SLAB_BYTES = 65536;
const MAX_STR_INTERN_ENTRIES = 8192;

const IMPACT = { holiday: 0, none: 1, low: 2, medium: 3, high: 4 };
const IMPACT_NAMES = ["holiday", "none", "low", "medium", "high"];
const PRECISION = { exact: 0, all_day: 1, tentative: 2 };
const PRECISION_NAMES = ["exact", "all_day", "tentative"];

const dec = new TextDecoder("utf-8");
const enc = new TextEncoder();

function cleanStr(s) {
  if (s === null || s === undefined) return null;
  const trimmed = String(s).replace(/\u00a0/g, " ").trim();
  if (!trimmed || trimmed.toLowerCase() === "null" || trimmed === "-" || trimmed === "--") {
    return null;
  }
  return trimmed;
}

function normCcy(s) {
  const c = String(s || "ALL").trim().toUpperCase().replace(/[^A-Z]/g, "");
  if (c.length >= 3) return c.slice(0, 3);
  return (c + "ALL").slice(0, 3);
}

function packCcy(ccyStr) {
  const c = normCcy(ccyStr);
  return (
    (c.charCodeAt(0) & 0xff) |
    ((c.charCodeAt(1) & 0xff) << 8) |
    ((c.charCodeAt(2) & 0xff) << 16)
  );
}

function normFfBinImpact(raw) {
  // Forex Factory simulator_ff_events.bin stores 1=High, 2=Medium, 3=Low, 0=None/Holiday
  if (raw <= 0) return IMPACT.none;
  if (raw === 1) return IMPACT.high;
  if (raw === 2) return IMPACT.medium;
  if (raw === 3) return IMPACT.low;
  return IMPACT.low;
}

function normImpact(raw, isMt5Importance) {
  if (typeof raw === "number") {
    if (isMt5Importance) {
      if (raw <= 0) return IMPACT.none;
      if (raw === 1) return IMPACT.low;
      if (raw === 2) return IMPACT.medium;
      return IMPACT.high;
    }
    if (raw <= 0) return IMPACT.none;
    if (raw === 1) return IMPACT.low;
    if (raw === 2) return IMPACT.medium;
    return IMPACT.high;
  }
  const s = String(raw || "").trim().toLowerCase();
  if (!s || s.includes("non") || s === "0") return IMPACT.none;
  if (s.includes("holiday") || s.includes("grey") || s.includes("gray")) return IMPACT.holiday;
  if (s.includes("high") || s.includes("red") || s === "3" || s.includes("3 bull")) return IMPACT.high;
  if (s.includes("med") || s.includes("mod") || s.includes("orange") || s === "2" || s.includes("2 bull")) return IMPACT.medium;
  if (s.includes("low") || s.includes("yellow") || s === "1" || s.includes("1 bull")) return IMPACT.low;
  return IMPACT.low;
}

function scaleMt5Value(raw) {
  const s = cleanStr(raw);
  if (
    !s ||
    s === LONG_MIN_STR ||
    s === LONG_MAX_STR ||
    s === "9223372036854775808" ||
    s === "-9223372036854775000"
  ) {
    return null;
  }
  if (/^-?\d+$/.test(s)) {
    const n = Number(s);
    if (!Number.isFinite(n) || Math.abs(n) >= 9223372036854775000) return null;
    if (n === 0) return "0";
    const scaled = n / 1000000;
    const rounded = Math.round(scaled * 1000000) / 1000000;
    return String(rounded);
  }
  return s;
}

function parseNaiveToUtc(ctx, dateTimeStr, sourceTz) {
  const s = String(dateTimeStr || "").trim();
  if (!s) return null;
  if (/^\d{10}$/.test(s)) return Number(s);
  if (/^\d{13}$/.test(s)) return Math.floor(Number(s) / 1000);

  // Explicit offset or Z
  if (/(?:Z|[+-]\d{2}:?\d{2})$/i.test(s)) {
    const ms = Date.parse(s);
    return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
  }

  // Normalize YYYY.MM.DD HH:MM(:SS) or YYYY-MM-DD(T| )HH:MM(:SS) or MM-DD-YYYY
  let year, month, day, hh = 0, mm = 0, ss = 0;
  let m = /^(\d{4})[.\-/](\d{1,2})[.\-/](\d{1,2})(?:[T\s]+(\d{1,2}):(\d{2})(?::(\d{2}))?)?/.exec(s);
  if (m) {
    year = Number(m[1]); month = Number(m[2]); day = Number(m[3]);
    hh = Number(m[4] || 0); mm = Number(m[5] || 0); ss = Number(m[6] || 0);
  } else {
    m = /^(\d{1,2})[.\-/](\d{1,2})[.\-/](\d{4})(?:\s+(\d{1,2}):(\d{2})(?::(\d{2}))?\s*(am|pm)?)?/i.exec(s);
    if (!m) {
      const ms = Date.parse(s.includes("T") ? s : `${s}Z`);
      return Number.isFinite(ms) ? Math.floor(ms / 1000) : null;
    }
    // Reject invalid day-first rollover (e.g. 14-02-2024 -> swap to day=14, month=2)
    let a = Number(m[1]), b = Number(m[2]);
    year = Number(m[3]);
    if (a > 12 && b <= 12) {
      day = a; month = b;
    } else {
      month = a; day = b;
    }
    if (month < 1 || month > 12 || day < 1 || day > 31) return null;
    hh = Number(m[4] || 0); mm = Number(m[5] || 0); ss = Number(m[6] || 0);
    if (m[7]) {
      const ap = m[7].toLowerCase();
      if (ap === "pm" && hh < 12) hh += 12;
      if (ap === "am" && hh === 12) hh = 0;
    }
  }

  const naiveSec = Math.floor(Date.UTC(year, month - 1, day, hh, mm, ss) / 1000);
  const tz = sourceTz || "UTC";
  if (tz === "UTC") return naiveSec;
  const c1 = ctx.tz.convert(naiveSec, tz);
  let utc = naiveSec - c1.offset_minutes * 60;
  const c2 = ctx.tz.convert(utc, tz);
  if (c2.chart_sec !== naiveSec) utc = naiveSec - c2.offset_minutes * 60;
  return utc;
}

function parseFfTimeStr(timeStr) {
  const t = String(timeStr || "").trim().toLowerCase();
  if (!t || t === "all day" || t === "day 1" || t === "day 2") {
    return { hms: "00:00:00", precision: PRECISION.all_day };
  }
  if (t === "tentative") {
    return { hms: "00:00:00", precision: PRECISION.tentative };
  }
  const m = /^(\d{1,2}):(\d{2})\s*(am|pm)?$/i.exec(t);
  if (!m) return { hms: "00:00:00", precision: PRECISION.tentative };
  let h = Number(m[1]);
  const min = Number(m[2]);
  const ap = (m[3] || "").toLowerCase();
  if (ap === "pm" && h < 12) h += 12;
  if (ap === "am" && h === 12) h = 0;
  return {
    hms: `${String(h).padStart(2, "0")}:${String(min).padStart(2, "0")}:00`,
    precision: PRECISION.exact
  };
}

function stripBom(text) {
  return text.charCodeAt(0) === 0xfeff ? text.slice(1) : text;
}

function sniffDelimiter(line) {
  const counts = { ",": 0, ";": 0, "\t": 0 };
  let inQ = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (ch === "\"") inQ = !inQ;
    else if (!inQ && counts[ch] !== undefined) counts[ch] += 1;
  }
  if (counts["\t"] > counts[","] && counts["\t"] >= counts[";"]) return "\t";
  if (counts[";"] > counts[","]) return ";";
  return ",";
}

function parseCsvLine(line, delim) {
  const cells = [];
  let cur = "";
  let inQ = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (ch === "\"") {
      if (inQ && line[i + 1] === "\"") {
        cur += "\"";
        i += 1;
      } else {
        inQ = !inQ;
      }
    } else if (ch === delim && !inQ) {
      cells.push(cur);
      cur = "";
    } else {
      cur += ch;
    }
  }
  cells.push(cur);
  return cells;
}

function read7BitString(bytes, pos) {
  let len = 0;
  let shift = 0;
  let done = false;
  while (pos < bytes.length) {
    const b = bytes[pos++];
    len |= (b & 0x7f) << shift;
    if ((b & 0x80) === 0) {
      done = true;
      break;
    }
    shift += 7;
  }
  if (!done || len < 0 || pos + len > bytes.length) return null;
  const str = dec.decode(bytes.subarray(pos, pos + len));
  return { str, nextPos: pos + len };
}

function unescapeXml(s) {
  return String(s || "")
    .replace(/^<!\[CDATA\[([\s\S]*?)\]\]>$/, "$1")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, "\"")
    .replace(/&apos;/g, "'");
}

function parseIcsDate(val, ctx, fallbackTz) {
  const tzMatch = /TZID=([^:;]+)/i.exec(val);
  const colonIdx = val.indexOf(":");
  const raw = (colonIdx >= 0 ? val.slice(colonIdx + 1) : val).trim();
  const m = /^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?/.exec(raw);
  if (!m) return null;
  const iso = `${m[1]}-${m[2]}-${m[3]} ${m[4] || "00"}:${m[5] || "00"}:${m[6] || "00"}`;
  if (m[7] === "Z") return parseNaiveToUtc(ctx, `${iso}Z`, "UTC");
  return parseNaiveToUtc(ctx, iso, (tzMatch && tzMatch[1]) || fallbackTz || "UTC");
}

// Streaming compact .crnews slab accumulator — zero retained JS event objects across turns!
class CrNewsBuilder {
  constructor() {
    this.count = 0;
    this.tsSlabs = [];
    this.metaSlabs = [];
    this.curTs = null;
    this.curMeta = null;
    this.curSlot = RECORD_SLAB_LEN;

    this.poolSlabs = [];
    this.curPoolSlab = new Uint8Array(POOL_SLAB_BYTES);
    this.curPoolUsed = 0;
    this.poolLen = 0;
    this.strMap = new Map();
    this.isSorted = true;
    this.lastTs = 0;
  }

  intern(str) {
    if (!str) return NULL_OFF;
    if (this.strMap.size < MAX_STR_INTERN_ENTRIES && str.length <= 96) {
      const existing = this.strMap.get(str);
      if (existing !== undefined) return existing;
    }

    const raw = enc.encode(str);
    const l = Math.min(65535, raw.length);
    const need = 2 + l;

    if (this.curPoolUsed + need > this.curPoolSlab.length) {
      if (this.curPoolUsed > 0) {
        this.poolSlabs.push(this.curPoolSlab.subarray(0, this.curPoolUsed));
      }
      this.curPoolSlab = new Uint8Array(Math.max(POOL_SLAB_BYTES, need));
      this.curPoolUsed = 0;
    }

    const off = this.poolLen;
    this.curPoolSlab[this.curPoolUsed] = l & 0xff;
    this.curPoolSlab[this.curPoolUsed + 1] = (l >> 8) & 0xff;
    this.curPoolSlab.set(raw.subarray(0, l), this.curPoolUsed + 2);
    this.curPoolUsed += need;
    this.poolLen += need;

    if (this.strMap.size < MAX_STR_INTERN_ENTRIES && str.length <= 96) {
      this.strMap.set(str, off);
    }
    return off;
  }

  push(tsUtc, precision, ccyStr, impactLevel, title, actual, forecast, previous) {
    if (this.curSlot >= RECORD_SLAB_LEN) {
      this.curTs = new Uint32Array(RECORD_SLAB_LEN);
      this.curMeta = new Uint32Array(RECORD_SLAB_LEN * 5);
      this.tsSlabs.push(this.curTs);
      this.metaSlabs.push(this.curMeta);
      this.curSlot = 0;
    }

    const ts = tsUtc >>> 0;
    if (this.count > 0 && ts < this.lastTs) {
      this.isSorted = false;
    }
    this.lastTs = ts;

    const slot = this.curSlot;
    this.curTs[slot] = ts;
    const packed =
      packCcy(ccyStr) |
      ((impactLevel & 0x0f) << 24) |
      ((precision & 0x0f) << 28);
    const base = slot * 5;
    this.curMeta[base] = packed >>> 0;
    this.curMeta[base + 1] = this.intern(title);
    this.curMeta[base + 2] = this.intern(actual);
    this.curMeta[base + 3] = this.intern(forecast);
    this.curMeta[base + 4] = this.intern(previous);

    this.curSlot += 1;
    this.count += 1;
  }

  finalize() {
    this.strMap.clear();
    this.strMap = null;

    if (this.curPoolUsed > 0) {
      this.poolSlabs.push(this.curPoolSlab.subarray(0, this.curPoolUsed));
    }
    this.curPoolSlab = null;

    const n = this.count;
    if (n === 0) {
      this.tsSlabs = null;
      this.metaSlabs = null;
      this.poolSlabs = null;
      const empty = new Uint8Array(16);
      empty.set(CRNEWS_MAGIC, 0);
      const dv = new DataView(empty.buffer);
      dv.setUint32(4, 1, true);
      dv.setUint32(8, 0, true);
      dv.setUint32(12, 0, true);
      return empty;
    }

    // Flatten nothing unnecessarily: decode strings directly from poolSlabs!
    const poolLen = this.poolLen;
    const slabStarts = new Uint32Array(this.poolSlabs.length);
    let acc = 0;
    for (let i = 0; i < this.poolSlabs.length; i++) {
      slabStarts[i] = acc;
      acc += this.poolSlabs[i].length;
    }

    const readPoolStrFromSlabs = (off) => {
      if (off === NULL_OFF || off + 2 > poolLen) return "";
      let lo = 0;
      let hi = slabStarts.length - 1;
      while (lo < hi) {
        const mid = (lo + hi + 1) >>> 1;
        if (slabStarts[mid] <= off) lo = mid;
        else hi = mid - 1;
      }
      const slab = this.poolSlabs[lo];
      const local = off - slabStarts[lo];
      if (local + 2 > slab.length) return "";
      const len = slab[local] | (slab[local + 1] << 8);
      if (local + 2 + len > slab.length) return "";
      return dec.decode(slab.subarray(local + 2, local + 2 + len));
    };

    const getTs = (idx) => {
      const s = (idx / RECORD_SLAB_LEN) | 0;
      return this.tsSlabs[s][idx - s * RECORD_SLAB_LEN];
    };

    // Build stable sorted order permutation only if input is not already sorted
    let order = null;
    if (!this.isSorted) {
      order = new Uint32Array(n);
      let tmp = new Uint32Array(n);
      for (let i = 0; i < n; i++) order[i] = i;

      for (let width = 1; width < n; width *= 2) {
        for (let i = 0; i < n; i += width * 2) {
          const left = i;
          const mid = Math.min(i + width, n);
          const right = Math.min(i + width * 2, n);
          let l = left;
          let r = mid;
          let k = left;
          while (l < mid && r < right) {
            if (getTs(order[l]) <= getTs(order[r])) {
              tmp[k++] = order[l++];
            } else {
              tmp[k++] = order[r++];
            }
          }
          while (l < mid) tmp[k++] = order[l++];
          while (r < right) tmp[k++] = order[r++];
        }
        const swap = order;
        order = tmp;
        tmp = swap;
      }
      tmp = null;
    }

    // Sliding single-minute deduplication over sorted order -> O(1) memory!
    const keepMask = new Uint8Array(n);
    let keepCount = 0;
    let lastMinute = -1;
    let firstIdxInMinute = -1;
    let minuteSet = null;

    const makeDedupKey = (idx) => {
      const s = (idx / RECORD_SLAB_LEN) | 0;
      const off = (idx - s * RECORD_SLAB_LEN) * 5;
      const meta = this.metaSlabs[s];
      const ccy24 = meta[off] & 0xffffff;
      const title = readPoolStrFromSlabs(meta[off + 1]).toLowerCase().replace(/\s+/g, " ").trim();
      return `${ccy24}|${title}`;
    };

    for (let pos = 0; pos < n; pos++) {
      const idx = order ? order[pos] : pos;
      const minute = Math.floor(getTs(idx) / 60);
      if (minute !== lastMinute) {
        lastMinute = minute;
        firstIdxInMinute = idx;
        minuteSet = null;
        keepMask[pos] = 1;
        keepCount += 1;
      } else {
        if (minuteSet === null) {
          minuteSet = new Set([makeDedupKey(firstIdxInMinute)]);
        }
        const key = makeDedupKey(idx);
        if (!minuteSet.has(key)) {
          minuteSet.add(key);
          keepMask[pos] = 1;
          keepCount += 1;
        }
      }
    }
    minuteSet = null;

    const totalBytes = 16 + keepCount * 4 + keepCount * 20 + poolLen;
    const out = new Uint8Array(totalBytes);
    const dv = new DataView(out.buffer);
    out.set(CRNEWS_MAGIC, 0);
    dv.setUint32(4, 1, true);
    dv.setUint32(8, keepCount, true);
    dv.setUint32(12, poolLen, true);

    const tsOut = new Uint32Array(out.buffer, 16, keepCount);
    const metaOut = new Uint32Array(out.buffer, 16 + keepCount * 4, keepCount * 5);

    let w = 0;
    for (let pos = 0; pos < n; pos++) {
      if (!keepMask[pos]) continue;
      const idx = order ? order[pos] : pos;
      const s = (idx / RECORD_SLAB_LEN) | 0;
      const slot = idx - s * RECORD_SLAB_LEN;
      tsOut[w] = this.tsSlabs[s][slot];
      const srcBase = slot * 5;
      const dstBase = w * 5;
      const metaSrc = this.metaSlabs[s];
      metaOut[dstBase] = metaSrc[srcBase];
      metaOut[dstBase + 1] = metaSrc[srcBase + 1];
      metaOut[dstBase + 2] = metaSrc[srcBase + 2];
      metaOut[dstBase + 3] = metaSrc[srcBase + 3];
      metaOut[dstBase + 4] = metaSrc[srcBase + 4];
      w += 1;
    }

    // Release record slabs before copying pool slabs
    this.tsSlabs = null;
    this.metaSlabs = null;
    this.curTs = null;
    this.curMeta = null;
    order = null;

    let pCur = 16 + keepCount * 24;
    for (let i = 0; i < this.poolSlabs.length; i++) {
      const s = this.poolSlabs[i];
      out.set(s, pCur);
      pCur += s.length;
    }
    this.poolSlabs = null;
    return out;
  }
}

// Builds compact .crnews binary cache + Uint32Array index
function encodeCrNews(events) {
  const builder = new CrNewsBuilder();
  for (let i = 0; i < events.length; i++) {
    const ev = events[i];
    builder.push(
      ev.ts_utc,
      ev.precision ?? PRECISION.exact,
      ev.currency,
      ev.impact ?? IMPACT.low,
      ev.title,
      ev.actual,
      ev.forecast,
      ev.previous
    );
  }
  return builder.finalize();
}

class CrNewsIndex {
  constructor(bytes) {
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (
      bytes.length < 16 ||
      bytes[0] !== CRNEWS_MAGIC[0] ||
      bytes[1] !== CRNEWS_MAGIC[1] ||
      bytes[2] !== CRNEWS_MAGIC[2] ||
      bytes[3] !== CRNEWS_MAGIC[3]
    ) {
      throw new Error("Invalid .crnews magic");
    }
    this.count = dv.getUint32(8, true);
    const tsBytes = this.count * 4;
    const metaBytes = this.count * 20;
    this.tsArr = new Uint32Array(bytes.buffer, bytes.byteOffset + 16, this.count);
    this.metaArr = new Uint32Array(bytes.buffer, bytes.byteOffset + 16 + tsBytes, this.count * 5);
    this.pool = bytes.subarray(16 + tsBytes + metaBytes);
  }

  readPoolStr(off) {
    if (off === NULL_OFF || off + 2 > this.pool.length) return null;
    const len = this.pool[off] | (this.pool[off + 1] << 8);
    if (off + 2 + len > this.pool.length) return null;
    return dec.decode(this.pool.subarray(off + 2, off + 2 + len));
  }

  queryRange(fromUtc, toUtc, replayUtc, filters) {
    const loIdx = lowerBound(this.tsArr, fromUtc >>> 0);
    const out = [];
    const ccyFilter = filters && filters.currency && filters.currency !== "ALL" ? filters.currency : null;
    const minImpact = filters && typeof filters.minImpact === "number" ? filters.minImpact : 0;
    const revealEarly = Boolean(filters && filters.revealActualEarly);
    const limit = (filters && filters.limit) || 200;

    for (let i = loIdx; i < this.count; i++) {
      const ts = this.tsArr[i];
      if (ts > toUtc) break;
      const base = i * 5;
      const packed = this.metaArr[base];
      const impact = (packed >>> 24) & 0x0f;
      if (impact < minImpact) continue;
      const ccy = String.fromCharCode(packed & 0xff, (packed >>> 8) & 0xff, (packed >>> 16) & 0xff);
      if (ccyFilter && ccy !== ccyFilter) continue;
      const precision = (packed >>> 28) & 0x0f;
      const rawActual = this.readPoolStr(this.metaArr[base + 2]);
      // Strict look-ahead bias guard:
      // - exact events: hide actual while replayUtc < ts
      // - all_day / tentative events stamped at 00:00:00: hide actual until end of that UTC day
      const revealAtUtc = precision === 0 ? ts : ts + 86399;
      const visibleActual = revealEarly || replayUtc >= revealAtUtc ? rawActual : null;

      out.push({
        ts_utc: ts,
        time_precision: PRECISION_NAMES[precision] || "exact",
        currency: ccy,
        impact: IMPACT_NAMES[impact] || "low",
        impact_level: impact,
        title: this.readPoolStr(this.metaArr[base + 1]) || "",
        actual: visibleActual,
        forecast: this.readPoolStr(this.metaArr[base + 3]),
        previous: this.readPoolStr(this.metaArr[base + 4])
      });
      if (out.length >= limit) break;
    }
    return out;
  }
}

function decodeIndexFromBytes(bytes) {
  return new CrNewsIndex(bytes);
}

function lowerBound(arr, target) {
  let lo = 0;
  let hi = arr.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (arr[mid] < target) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

export default function apply(ctx) {
  let index = null;
  const loadCachedIndex = () => {
    const cachedBytes = ctx.storage.getBytes("news_cache_v1");
    if (cachedBytes && cachedBytes.length >= 16) {
      try {
        index = decodeIndexFromBytes(cachedBytes);
        return true;
      } catch (_e) {
        index = null;
      }
    }
    return false;
  };
  loadCachedIndex();
  // Respect explicit cacheCleared sentinel; if not cleared and storage empty, check bundled asset reader when host provides one
  if (!index && !ctx.storage.get("cacheCleared")) {
    try {
      const readBundled =
        (ctx.assets && typeof ctx.assets.readBytes === "function" && ((p) => ctx.assets.readBytes(p))) ||
        (ctx.fs && typeof ctx.fs.readBundleBytes === "function" && ((p) => ctx.fs.readBundleBytes(p)));
      if (readBundled) {
        const bundled = readBundled("data/default_news.crnews");
        if (bundled && bundled.length >= 16) {
          ctx.storage.setBytes("news_cache_v1", bundled);
          index = decodeIndexFromBytes(bundled);
        }
      }
    } catch (_e) {
      // Host seeds default_news.crnews via state.rs::seed_default_news_cache on desktop
    }
  }

  let filters = ctx.storage.get("filters") || {
    currency: "ALL",
    minImpact: IMPACT.medium,
    drawVlines: false,
    revealActualEarly: false
  };
  let watchlist = Array.isArray(ctx.storage.get("watchlist"))
    ? ctx.storage.get("watchlist")
    : [
        { id: "nfp", keyword: "Non-Farm", currency: "USD", minImpact: IMPACT.high, color: "#DC2626" },
        { id: "cpi", keyword: "CPI", currency: "USD", minImpact: IMPACT.high, color: "#D97706" },
        { id: "fomc", keyword: "FOMC", currency: "USD", minImpact: IMPACT.high, color: "#7C3AED" }
      ];
  let importStatus = { state: "idle", imported: 0, total: index ? index.count : 0, error: null };
  let activeTimer = null;
  let lastVlineSig = "";
  let watchSeq = 0;
  let lastPushSig = "";

  const sanitizeFilters = (raw) => {
    const src = raw && typeof raw === "object" ? raw : {};
    const out = {};
    if (src.currency !== undefined) {
      const c = String(src.currency || "ALL").trim().toUpperCase();
      out.currency = c === "ALL" ? "ALL" : c.replace(/[^A-Z]/g, "").slice(0, 3) || "ALL";
    }
    if (src.minImpact !== undefined) {
      const n = Math.trunc(Number(src.minImpact));
      if (Number.isFinite(n)) out.minImpact = Math.max(0, Math.min(4, n));
    }
    if (src.drawVlines !== undefined) out.drawVlines = Boolean(src.drawVlines);
    if (src.revealActualEarly !== undefined) out.revealActualEarly = Boolean(src.revealActualEarly);
    if (src.limit !== undefined) {
      const l = Math.trunc(Number(src.limit));
      if (Number.isFinite(l)) out.limit = Math.max(1, Math.min(1000, l));
    }
    return out;
  };

  const projectUtc = (utcSec) => {
    const tz = ctx.inject("time.projector?");
    if (tz && typeof tz.convertUtc === "function") return tz.convertUtc(utcSec);
    return ctx.tz.convert(utcSec, "NY_CLOSE_EET");
  };

  const getReplayUtc = () => {
    const snap = ctx.replay.state();
    if (!snap) return 0;
    if (snap.utc_sec > 0) return snap.utc_sec;
    return snap.start_day > 0 ? snap.start_day * 86400 : 0;
  };

  const shortenNewsTitle = (title) => {
    const cleaned = String(title || "")
      .replace(/\bNon-Farm Employment Change\b/i, "NFP")
      .replace(/\bEmployment Change\b/i, "Empl")
      .replace(/\bUnemployment Rate\b/i, "Unemp")
      .replace(/\bGoods Trade Balance\b/i, "Trade")
      .replace(/\bFederal Funds Rate\b/i, "FOMC Rate")
      .replace(/\bInterest Rate Decision\b/i, "Rate Dec")
      .replace(/\bConsumer Price Index\b/i, "CPI")
      .replace(/\s+/g, " ")
      .trim();
    if (cleaned.length <= 16) return cleaned;
    const cut = cleaned.slice(0, 16);
    const sp = cut.lastIndexOf(" ");
    return (sp >= 6 ? cut.slice(0, sp) : cut).replace(/[,:;.\-–—]+$/, "").trim();
  };

  const renderPill = (upcoming) => {
    const shortTitle = upcoming ? shortenNewsTitle(upcoming.title) : "";
    ctx.ui.render("news-pill", {
      kind: "button",
      id: "news-next-pill",
      label: upcoming
        ? `${upcoming.currency} ${shortTitle} ${upcoming.chart_hms}`
        : "News",
      title: upcoming
        ? `Upcoming news: ${upcoming.currency} ${upcoming.title} at ${upcoming.chart_hms} — click to open News schedule`
        : `Economic News Calendar (${index ? index.count : 0} cached events)`,
      variant: upcoming && upcoming.impact === "high" ? "primary" : "secondary",
      action: "open-news-drawer"
    });
  };

  const matchWatchlistRule = (ev) => {
    if (!ev || watchlist.length === 0) return null;
    for (const w of watchlist) {
      const kw = String(w.keyword || "").trim().toLowerCase();
      if (!kw) continue;
      const ccyOk = !w.currency || w.currency === "ALL" || ev.currency === w.currency.toUpperCase();
      const impOk = ev.impact_level >= (Number(w.minImpact) || 0);
      if (ccyOk && impOk && ev.title.toLowerCase().includes(kw)) {
        return w;
      }
    }
    return null;
  };

  const pushState = () => {
    const replayUtc = getReplayUtc();
    const fromUtc = Math.max(0, replayUtc - 12 * 3600);
    const toUtc = replayUtc + 24 * 3600;
    let events = index && replayUtc > 0
      ? index.queryRange(fromUtc, toUtc, replayUtc, filters).map((ev) => {
          const p = projectUtc(ev.ts_utc);
          return { ...ev, chart_date: p.date_iso, chart_hms: p.time_hms.slice(0, 5) };
        })
      : [];

    // On quiet weekends/holidays with 0 events in today's window, show next upcoming events in drawer only
    if (events.length === 0 && index && replayUtc > 0) {
      events = index.queryRange(replayUtc, replayUtc + 7 * 86400, replayUtc, { ...filters, limit: 15 }).map((ev) => {
        const p = projectUtc(ev.ts_utc);
        return { ...ev, chart_date: p.date_iso, chart_hms: `${p.date_iso.slice(5)} ${p.time_hms.slice(0, 5)}` };
      });
    }

    // FocusBar news-pill shows ONLY watchlisted/marked upcoming events — never unmarked ones!
    let upcoming = null;
    if (index && replayUtc > 0 && watchlist.length > 0) {
      const pillWindow = index.queryRange(
        replayUtc,
        replayUtc + 24 * 3600,
        replayUtc,
        { currency: "ALL", minImpact: 0, revealActualEarly: false, limit: 5000 }
      );
      for (const ev of pillWindow) {
        if (matchWatchlistRule(ev)) {
          const p = projectUtc(ev.ts_utc);
          upcoming = { ...ev, chart_date: p.date_iso, chart_hms: p.time_hms.slice(0, 5) };
          break;
        }
      }
    }
    renderPill(upcoming);

    // Right-edge vertical news color stripe for active replay day (future Actual masked!)
    const activeDayIso = replayUtc > 0 ? projectUtc(replayUtc).date_iso : null;
    const edgeItems = [];
    if (activeDayIso && index && watchlist.length > 0) {
      const dayEvents = index.queryRange(
        Math.max(0, replayUtc - 24 * 3600),
        replayUtc + 36 * 3600,
        replayUtc,
        { currency: "ALL", minImpact: 0, revealActualEarly: false, limit: 10000 }
      );
      for (const ev of dayEvents) {
        const proj = projectUtc(ev.ts_utc);
        if (proj.date_iso !== activeDayIso) continue;
        const w = matchWatchlistRule(ev);
        if (w) {
          edgeItems.push({
            title: ev.title,
            currency: ev.currency,
            time: proj.time_hms.slice(0, 5),
            color: String(w.color || "#DC2626")
          });
        }
        if (edgeItems.length >= 6) break;
      }
    }
    ctx.ui.render("news-edge", {
      kind: "text",
      id: "news-edge-items",
      text: JSON.stringify(edgeItems)
    });

    if (filters.drawVlines && replayUtc > 0 && index) {
      const toDraw = [];
      for (const ev of events) {
        if (ev.impact_level < IMPACT.medium) continue;
        const p = projectUtc(ev.ts_utc);
        toDraw.push({
          id: `ev_${ev.ts_utc}_${ev.currency}_${toDraw.length}`,
          t: p.chart_sec,
          high: ev.impact === "high",
          text: `${ev.currency} ${ev.title}`
        });
        if (toDraw.length >= 12) break;
      }
      const sig = JSON.stringify(toDraw);
      if (sig !== lastVlineSig) {
        lastVlineSig = sig;
        ctx.chart.clearNamespace(ctx.pluginId);
        for (const item of toDraw) {
          ctx.chart.setObject(ctx.pluginId, {
            id: item.id,
            type: "vline",
            time_chart_sec: item.t,
            color: item.high ? "#BE123C" : "#B45309",
            style: "dot",
            width: 1,
            hidden: true,
            selectable: false,
            back: true,
            text: item.text
          });
        }
      }
    } else if (lastVlineSig !== "") {
      lastVlineSig = "";
      ctx.chart.clearNamespace(ctx.pluginId);
    }

    const payload = {
      type: "state",
      totalEvents: index ? index.count : 0,
      replayUtc,
      filters,
      watchlist,
      edgeItems,
      importStatus,
      events
    };
    ctx.ui.post("news-drawer", payload);
    ctx.ui.post("news-import", payload);
  };

  const commitCrNewsBytes = (encoded) => {
    ctx.storage.set("cacheCleared", false);
    ctx.storage.setBytes("news_cache_v1", encoded);
    lastVlineSig = "";
    index = decodeIndexFromBytes(encoded);
    importStatus = { state: "done", imported: index.count, total: index.count, error: null };
    pushState();
    ctx.notice(`Imported ${index.count} news event(s) into .crnews cache`);
  };

  const commitBuilder = (builder) => {
    // Drop previous index before allocating final .crnews output to minimize peak heap
    index = null;
    const encoded = builder.finalize();
    commitCrNewsBytes(encoded);
  };

  // Streaming chunked binary importer for simulator_ff_events.bin (<= 5,000 records/turn!)
  const startBinImport = (fileToken) => {
    const hdrBytes = ctx.fs.readSlice(fileToken, 0, 12);
    if (hdrBytes.length < 12) throw new Error("Truncated simulator_ff_events.bin header");
    const dv = new DataView(hdrBytes.buffer, hdrBytes.byteOffset, 12);
    const totalCount = dv.getUint32(8, true);

    let fileOffset = 12;
    let carry = new Uint8Array(0);
    let parsedCount = 0;
    const builder = new CrNewsBuilder();
    importStatus = { state: "importing", imported: 0, total: totalCount, error: null };
    pushState();

    const step = () => {
      try {
        // Drain existing carry BEFORE reading more bytes to prevent unbounded OOM growth!
        let buf = carry;
        let nextSliceLen = 0;
        if (buf.length < CHUNK_BYTES) {
          const nextSlice = ctx.fs.readSlice(fileToken, fileOffset, CHUNK_BYTES);
          nextSliceLen = nextSlice.length;
          fileOffset += nextSliceLen;
          if (nextSliceLen > 0) {
            const combined = new Uint8Array(buf.length + nextSliceLen);
            combined.set(buf, 0);
            combined.set(nextSlice, buf.length);
            buf = combined;
          }
        }

        let pos = 0;
        let recordsThisTurn = 0;
        while (parsedCount < totalCount && recordsThisTurn < MAX_RECORDS_PER_TURN) {
          if (pos + 4 > buf.length) break;
          const recStart = pos;
          const bdv = new DataView(buf.buffer, buf.byteOffset + pos, 4);
          const tsUtc = bdv.getUint32(0, true);
          pos += 4;

          const ccyRes = read7BitString(buf, pos);
          if (!ccyRes) { pos = recStart; break; }
          pos = ccyRes.nextPos;

          if (pos + 4 > buf.length) { pos = recStart; break; }
          const impactRaw = new DataView(buf.buffer, buf.byteOffset + pos, 4).getInt32(0, true);
          pos += 4;

          const nameRes = read7BitString(buf, pos);
          if (!nameRes) { pos = recStart; break; }
          pos = nameRes.nextPos;

          const actRes = read7BitString(buf, pos);
          if (!actRes) { pos = recStart; break; }
          pos = actRes.nextPos;

          const fcRes = read7BitString(buf, pos);
          if (!fcRes) { pos = recStart; break; }
          pos = fcRes.nextPos;

          const prevRes = read7BitString(buf, pos);
          if (!prevRes) { pos = recStart; break; }
          pos = prevRes.nextPos;

          builder.push(
            tsUtc,
            PRECISION.exact,
            ccyRes.str,
            normFfBinImpact(impactRaw),
            cleanStr(nameRes.str) || "Event",
            cleanStr(actRes.str),
            cleanStr(fcRes.str),
            cleanStr(prevRes.str)
          );
          parsedCount += 1;
          recordsThisTurn += 1;
        }

        // Copy leftover tail so the full chunk `buf` can be collected immediately
        carry = pos < buf.length ? new Uint8Array(buf.subarray(pos)) : new Uint8Array(0);
        importStatus = { state: "importing", imported: parsedCount, total: totalCount, error: null };
        pushState();

        if (parsedCount >= totalCount || (buf.length < CHUNK_BYTES && nextSliceLen === 0 && recordsThisTurn < MAX_RECORDS_PER_TURN)) {
          activeTimer = null;
          carry = null;
          commitBuilder(builder);
        } else {
          activeTimer = ctx.setTimeout(step, 0);
        }
      } catch (err) {
        activeTimer = null;
        carry = null;
        importStatus = { state: "error", imported: parsedCount, total: totalCount, error: String(err) };
        pushState();
      }
    };

    activeTimer = ctx.setTimeout(step, 0);
  };

  // Streaming chunked line-based importer for large CSV / TSV / JSONL / NDJSON
  const startStreamTextLineImport = (fileToken, opts, firstHeadStr) => {
    const sourceTz = (opts && opts.sourceTz) || "UTC";
    const colMap = (opts && opts.columnMap) || {};
    const isJsonl = firstHeadStr.trimStart().startsWith("{");

    let fileOffset = 0;
    let carry = new Uint8Array(0);
    let bomStripped = false;
    let headerParsed = isJsonl;
    let delim = ",";
    let isMt5Csv = false;
    let cDate = -1, cTime = -1, cCcy = -1, cImp = -1, cTitle = -1, cAct = -1, cFc = -1, cPrev = -1;
    let parsedCount = 0;
    const builder = new CrNewsBuilder();

    importStatus = { state: "importing", imported: 0, total: 0, error: null };
    pushState();

    const initCsvHeaders = (headerLine) => {
      delim = sniffDelimiter(headerLine);
      const headers = parseCsvLine(headerLine, delim).map((h) => h.trim().toLowerCase());
      const findCol = (custom, candidates) => {
        if (custom && headers.includes(custom.toLowerCase())) return headers.indexOf(custom.toLowerCase());
        for (const cand of candidates) {
          const idx = headers.indexOf(cand);
          if (idx >= 0) return idx;
        }
        return -1;
      };
      isMt5Csv = headers.includes("valueid") && headers.includes("eventid") && headers.includes("importance");
      cDate = findCol(colMap.date, ["datetime", "date", "time", "date_utc", "start"]);
      cTime = findCol(colMap.time, ["time"]);
      cCcy = findCol(colMap.currency, ["currency", "exc_currency", "country"]);
      cImp = findCol(colMap.impact, ["importance", "exc_importance", "impact"]);
      cTitle = findCol(colMap.title, ["eventname", "event", "title", "name"]);
      cAct = findCol(colMap.actual, ["actual", "exc_actual"]);
      cFc = findCol(colMap.forecast, ["forecast", "teforecast", "exc_forecast"]);
      cPrev = findCol(colMap.previous, ["previous", "prev", "exc_previous"]);
      headerParsed = true;
    };

    const pushLine = (rawLine) => {
      const line = rawLine.trim();
      if (!line) return;
      if (!headerParsed) {
        initCsvHeaders(line);
        return;
      }
      if (isJsonl) {
        let obj;
        try {
          obj = JSON.parse(line);
        } catch (_e) {
          return; // Skip single malformed JSONL line without aborting whole import
        }
        const rawTs = typeof obj.ts_utc === "number" ? obj.ts_utc : null;
        const ts = rawTs !== null
          ? Math.floor(rawTs > 1e11 ? rawTs / 1000 : rawTs)
          : parseNaiveToUtc(ctx, obj.date || obj.ts_utc, obj.source_tz || sourceTz);
        if (ts === null) return;
        builder.push(
          ts,
          PRECISION[obj.time_precision] ?? PRECISION.exact,
          obj.currency,
          normImpact(obj.impact, false),
          cleanStr(obj.title) || "Event",
          cleanStr(obj.actual),
          cleanStr(obj.forecast),
          cleanStr(obj.previous)
        );
        parsedCount += 1;
        return;
      }

      const row = parseCsvLine(line, delim);
      if (row.length < 2) return;
      let dtStr = cDate >= 0 ? row[cDate] : "";
      let prec = PRECISION.exact;
      if (cTime >= 0 && cTime !== cDate && row[cTime]) {
        const tf = parseFfTimeStr(row[cTime]);
        prec = tf.precision;
        dtStr = `${dtStr} ${tf.hms}`;
      }
      const ts = parseNaiveToUtc(ctx, dtStr, isMt5Csv && sourceTz === "UTC" ? "NY_CLOSE_EET" : sourceTz);
      if (ts === null) return;

      const rawImp = cImp >= 0 ? row[cImp] : "low";
      const actRaw = cAct >= 0 ? row[cAct] : null;
      const fcRaw = cFc >= 0 ? row[cFc] : null;
      const prevRaw = cPrev >= 0 ? row[cPrev] : null;

      builder.push(
        ts,
        prec,
        cCcy >= 0 ? row[cCcy] : "ALL",
        normImpact(isMt5Csv && /^\d+$/.test(rawImp) ? Number(rawImp) : rawImp, isMt5Csv),
        cleanStr(cTitle >= 0 ? row[cTitle] : "Event") || "Event",
        isMt5Csv ? scaleMt5Value(actRaw) : cleanStr(actRaw),
        isMt5Csv ? scaleMt5Value(fcRaw) : cleanStr(fcRaw),
        isMt5Csv ? scaleMt5Value(prevRaw) : cleanStr(prevRaw)
      );
      parsedCount += 1;
    };

    const step = () => {
      try {
        // Drain existing carry BEFORE reading more bytes to prevent unbounded OOM growth!
        let buf = carry;
        let nextSliceLen = 0;
        if (buf.length < CHUNK_BYTES) {
          const nextSlice = ctx.fs.readSlice(fileToken, fileOffset, CHUNK_BYTES);
          nextSliceLen = nextSlice.length;
          fileOffset += nextSliceLen;
          if (nextSliceLen > 0) {
            const combined = new Uint8Array(buf.length + nextSliceLen);
            combined.set(buf, 0);
            combined.set(nextSlice, buf.length);
            buf = combined;
          }
        }

        let start = 0;
        if (!bomStripped && buf.length >= 3 && buf[0] === 0xef && buf[1] === 0xbb && buf[2] === 0xbf) {
          start = 3;
          bomStripped = true;
        } else if (buf.length >= 3) {
          bomStripped = true;
        }

        let recordsThisTurn = 0;
        let pos = start;
        while (pos < buf.length && recordsThisTurn < MAX_RECORDS_PER_TURN) {
          let nl = -1;
          for (let i = pos; i < buf.length; i++) {
            if (buf[i] === 0x0a) {
              nl = i;
              break;
            }
          }
          if (nl < 0) break;
          let end = nl;
          if (end > pos && buf[end - 1] === 0x0d) end -= 1;
          const line = dec.decode(buf.subarray(pos, end));
          pos = nl + 1;
          const before = parsedCount;
          pushLine(line);
          if (parsedCount > before) recordsThisTurn += 1;
        }

        if (nextSliceLen === 0 && recordsThisTurn < MAX_RECORDS_PER_TURN && pos < buf.length) {
          const tail = dec.decode(buf.subarray(pos));
          pos = buf.length;
          pushLine(tail);
        }

        carry = pos < buf.length ? new Uint8Array(buf.subarray(pos)) : new Uint8Array(0);
        importStatus = { state: "importing", imported: parsedCount, total: parsedCount, error: null };
        pushState();

        if (buf.length < CHUNK_BYTES && nextSliceLen === 0 && recordsThisTurn < MAX_RECORDS_PER_TURN) {
          activeTimer = null;
          carry = null;
          commitBuilder(builder);
        } else {
          activeTimer = ctx.setTimeout(step, 0);
        }
      } catch (err) {
        activeTimer = null;
        carry = null;
        importStatus = { state: "error", imported: parsedCount, total: 0, error: String(err && err.message ? err.message : err) };
        ctx.notice(`News import error: ${importStatus.error}`);
        pushState();
      }
    };

    activeTimer = ctx.setTimeout(step, 0);
  };

  // Chunked text/JSON/XML/CSV/ICS/JSONL importer directly into CrNewsBuilder
  const parseTextToBuilder = (textRaw, opts, builder) => {
    const text = stripBom(textRaw);
    const trimmed = text.trimStart();
    const sourceTz = (opts && opts.sourceTz) || "UTC";

    // Fair Economy HTML "Request Denied" guard
    if (/^<(?:!doctype|html)/i.test(trimmed) || (trimmed.startsWith("<") && /request denied/i.test(trimmed.slice(0, 512)))) {
      throw new Error("Fair Economy 'Request Denied' HTML response detected; cannot parse as calendar feed.");
    }

    // 1. Forex Factory XML (<weeklyevents><event>)
    if (trimmed.startsWith("<")) {
      const reEv = /<event>([\s\S]*?)<\/event>/gi;
      let m;
      const tag = (body, name) => {
        const tm = new RegExp(`<${name}>([\\s\\S]*?)<\\/${name}>`, "i").exec(body);
        return tm ? unescapeXml(tm[1]).trim() : "";
      };
      while ((m = reEv.exec(trimmed)) !== null) {
        const body = m[1];
        const dateStr = tag(body, "date");
        const timeParsed = parseFfTimeStr(tag(body, "time"));
        const ts = parseNaiveToUtc(ctx, `${dateStr} ${timeParsed.hms}`, sourceTz);
        if (ts === null) continue;
        builder.push(
          ts,
          timeParsed.precision,
          tag(body, "country") || tag(body, "currency"),
          normImpact(tag(body, "impact"), false),
          cleanStr(tag(body, "title")) || "Event",
          cleanStr(tag(body, "actual")),
          cleanStr(tag(body, "forecast")),
          cleanStr(tag(body, "previous"))
        );
      }
      return;
    }

    // 2. iCalendar (.ics)
    if (trimmed.startsWith("BEGIN:VCALENDAR")) {
      const blocks = trimmed.split(/BEGIN:VEVENT/i).slice(1);
      for (const blk of blocks) {
        const lines = blk.split(/\r?\n/);
        let dtStart = "", summary = "", desc = "", cats = "";
        for (const line of lines) {
          if (line.startsWith("DTSTART")) dtStart = line;
          else if (line.startsWith("SUMMARY:")) summary = line.slice(8);
          else if (line.startsWith("DESCRIPTION:")) desc = line.slice(12);
          else if (line.startsWith("CATEGORIES:")) cats = line.slice(11);
        }
        const ts = parseIcsDate(dtStart, ctx, sourceTz);
        if (ts === null) continue;
        const ccyM = /\[([A-Z]{3})\]/.exec(summary);
        builder.push(
          ts,
          PRECISION.exact,
          (ccyM && ccyM[1]) || cats || "ALL",
          normImpact(desc + " " + cats, false),
          cleanStr(summary.replace(/\[[A-Z]{3}\]\s*/, "")) || "Event",
          null,
          null,
          null
        );
      }
      return;
    }

    // 3. JSON Array (FF JSON / Trading Economics JSON / JBlanked JSON / Myfxbook / FXStreet)
    if (trimmed.startsWith("[") || (trimmed.startsWith("{") && !trimmed.includes("\n{"))) {
      const parsed = JSON.parse(trimmed);
      const arr = Array.isArray(parsed) ? parsed : Array.isArray(parsed.events) ? parsed.events : [parsed];
      for (let i = 0; i < arr.length; i++) {
        const row = arr[i];
        if (!row || typeof row !== "object") continue;
        const dtRaw = row.date_utc || row.date || row.Date || row.datetime || row.ts_utc;
        const ts = typeof dtRaw === "number"
          ? Math.floor(dtRaw > 1e11 ? dtRaw / 1000 : dtRaw)
          : parseNaiveToUtc(ctx, dtRaw, row.TEForecast !== undefined ? "UTC" : sourceTz);
        if (ts === null) continue;
        const isNumericImp = typeof (row.importance ?? row.Importance) === "number";
        builder.push(
          ts,
          PRECISION.exact,
          row.currency || row.Currency || row.country || row.Country,
          normImpact(row.impact ?? row.importance ?? row.Importance ?? row.Impact, isNumericImp),
          cleanStr(row.title || row.event || row.Event || row.name) || "Event",
          cleanStr(row.actual ?? row.Actual),
          cleanStr(row.forecast ?? row.Forecast ?? row.TEForecast),
          cleanStr(row.previous ?? row.Previous)
        );
      }
      return;
    }

    // 4. CleanReplay JSONL / NDJSON
    if (trimmed.startsWith("{") && trimmed.includes("\n")) {
      for (const line of trimmed.split(/\r?\n/)) {
        const l = line.trim();
        if (!l) continue;
        let obj;
        try {
          obj = JSON.parse(l);
        } catch (_e) {
          continue;
        }
        const ts = typeof obj.ts_utc === "number"
          ? Math.floor(obj.ts_utc > 1e11 ? obj.ts_utc / 1000 : obj.ts_utc)
          : parseNaiveToUtc(ctx, obj.date || obj.ts_utc, obj.source_tz || sourceTz);
        if (ts === null) continue;
        builder.push(
          ts,
          PRECISION[obj.time_precision] ?? PRECISION.exact,
          obj.currency,
          normImpact(obj.impact, false),
          cleanStr(obj.title) || "Event",
          cleanStr(obj.actual),
          cleanStr(obj.forecast),
          cleanStr(obj.previous)
        );
      }
      return;
    }

    // 5. CSV / TSV (MT5 CSV, FF CSV, Investing.com CSV, TE CSV, Myfxbook/FXStreet, Generic)
    const lines = trimmed.split(/\r?\n/).filter((l) => l.trim().length > 0);
    if (lines.length < 2) return;
    const delim = sniffDelimiter(lines[0]);
    const headers = parseCsvLine(lines[0], delim).map((h) => h.trim().toLowerCase());
    const colMap = (opts && opts.columnMap) || {};

    const findCol = (custom, candidates) => {
      if (custom && headers.includes(custom.toLowerCase())) return headers.indexOf(custom.toLowerCase());
      for (const cand of candidates) {
        const idx = headers.indexOf(cand);
        if (idx >= 0) return idx;
      }
      return -1;
    };

    const isMt5Csv = headers.includes("valueid") && headers.includes("eventid") && headers.includes("importance");
    const cDate = findCol(colMap.date, ["datetime", "date", "time", "date_utc", "start"]);
    const cTime = findCol(colMap.time, ["time"]);
    const cCcy = findCol(colMap.currency, ["currency", "exc_currency", "country"]);
    const cImp = findCol(colMap.impact, ["importance", "exc_importance", "impact"]);
    const cTitle = findCol(colMap.title, ["eventname", "event", "title", "name"]);
    const cAct = findCol(colMap.actual, ["actual", "exc_actual"]);
    const cFc = findCol(colMap.forecast, ["forecast", "teforecast", "exc_forecast"]);
    const cPrev = findCol(colMap.previous, ["previous", "prev", "exc_previous"]);

    for (let i = 1; i < lines.length; i++) {
      const row = parseCsvLine(lines[i], delim);
      if (row.length < 2) continue;
      let dtStr = cDate >= 0 ? row[cDate] : "";
      let prec = PRECISION.exact;
      if (cTime >= 0 && cTime !== cDate && row[cTime]) {
        const tf = parseFfTimeStr(row[cTime]);
        prec = tf.precision;
        dtStr = `${dtStr} ${tf.hms}`;
      }
      const ts = parseNaiveToUtc(ctx, dtStr, isMt5Csv && sourceTz === "UTC" ? "NY_CLOSE_EET" : sourceTz);
      if (ts === null) continue;

      const rawImp = cImp >= 0 ? row[cImp] : "low";
      const actRaw = cAct >= 0 ? row[cAct] : null;
      const fcRaw = cFc >= 0 ? row[cFc] : null;
      const prevRaw = cPrev >= 0 ? row[cPrev] : null;

      builder.push(
        ts,
        prec,
        cCcy >= 0 ? row[cCcy] : "ALL",
        normImpact(isMt5Csv && /^\d+$/.test(rawImp) ? Number(rawImp) : rawImp, isMt5Csv),
        cleanStr(cTitle >= 0 ? row[cTitle] : "Event") || "Event",
        isMt5Csv ? scaleMt5Value(actRaw) : cleanStr(actRaw),
        isMt5Csv ? scaleMt5Value(fcRaw) : cleanStr(fcRaw),
        isMt5Csv ? scaleMt5Value(prevRaw) : cleanStr(prevRaw)
      );
    }
  };

  const importFile = (opts) => {
    if (activeTimer !== null) {
      ctx.clearTimeout(activeTimer);
      activeTimer = null;
    }
    const tok = ctx.fs.pickOpen([
      { name: "News Calendar Files", extensions: ["bin", "json", "jsonl", "ndjson", "xml", "csv", "tsv", "ics"] }
    ]);
    if (!tok) return;
    try {
      const head = ctx.fs.readSlice(tok, 0, 4096);
      // Detect simulator_ff_events.bin: 12B header where start_day ~ 5000..40000 & end_day >= start_day & count > 0
      if (head.length >= 12) {
        const dv = new DataView(head.buffer, head.byteOffset, 12);
        const sDay = dv.getUint32(0, true);
        const eDay = dv.getUint32(4, true);
        const cnt = dv.getUint32(8, true);
        const firstByte = head[0];
        const looksText = firstByte === 0x7b || firstByte === 0x5b || firstByte === 0x3c || firstByte === 0xef || firstByte === 0x42;
        if (!looksText && sDay > 5000 && sDay < 40000 && eDay >= sDay && eDay < 40000 && cnt > 0 && cnt < 2000000) {
          startBinImport(tok);
          return;
        }
      }

      const headText = stripBom(dec.decode(head)).trimStart();
      const isStreamableText =
        !headText.startsWith("<") &&
        !headText.startsWith("[") &&
        !headText.startsWith("BEGIN:VCALENDAR") &&
        (!headText.startsWith("{") || headText.includes("\n{"));

      if (isStreamableText) {
        // Check if file is larger than one chunk; streaming works cleanly for any size CSV/TSV/JSONL
        const probe = ctx.fs.readSlice(tok, CHUNK_BYTES, 1);
        if (probe.length > 0) {
          startStreamTextLineImport(tok, opts, headText);
          return;
        }
      }

      const rawBytes = ctx.fs.readPicked(tok);
      const builder = new CrNewsBuilder();
      parseTextToBuilder(dec.decode(rawBytes), opts, builder);
      if (builder.count > MAX_RECORDS_PER_TURN) {
        importStatus = { state: "importing", imported: MAX_RECORDS_PER_TURN, total: builder.count, error: null };
        pushState();
        activeTimer = ctx.setTimeout(() => {
          activeTimer = null;
          commitBuilder(builder);
        }, 0);
      } else {
        commitBuilder(builder);
      }
    } catch (err) {
      importStatus = { state: "error", imported: 0, total: 0, error: String(err && err.message ? err.message : err) };
      ctx.notice(`News import error: ${importStatus.error}`);
      pushState();
    }
  };

  const handleUiMsg = (msg) => {
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "ready" || msg.type === "refresh") {
      lastPushSig = "";
      pushState();
    } else if (msg.type === "import") {
      importFile(msg.options || {});
    } else if (msg.type === "setFilters") {
      filters = { ...filters, ...sanitizeFilters(msg.filters) };
      ctx.storage.set("filters", filters);
      if (!filters.drawVlines) ctx.chart.clearNamespace(ctx.pluginId);
      lastPushSig = "";
      pushState();
    } else if (msg.type === "setWatchlist" && Array.isArray(msg.watchlist)) {
      watchlist = msg.watchlist
        .filter((w) => w && typeof w === "object")
        .map((w, idx) => {
          const rawColor = String(w.color || "").trim();
          const safeColor = /^#[0-9a-fA-F]{6}$/.test(rawColor) ? rawColor : "#DC2626";
          const imp = Number(w.minImpact ?? IMPACT.medium);
          return {
            id: String(w.id || `w_${Date.now()}_${idx}`),
            keyword: String(w.keyword || "").trim().slice(0, 64),
            currency: String(w.currency || "ALL").trim().toUpperCase().slice(0, 8) || "ALL",
            minImpact: Number.isFinite(imp) ? Math.max(0, Math.min(4, Math.trunc(imp))) : IMPACT.medium,
            color: safeColor
          };
        });
      ctx.storage.set("watchlist", watchlist);
      lastPushSig = "";
      pushState();
    } else if (msg.type === "addWatch" && msg.item) {
      const kw = String(msg.item.keyword || "").trim().slice(0, 64);
      const ccy = String(msg.item.currency || "ALL").trim().toUpperCase().slice(0, 8) || "ALL";
      const impRaw = Number(msg.item.minImpact ?? IMPACT.medium);
      const minImpact = Number.isFinite(impRaw) ? Math.max(0, Math.min(4, Math.trunc(impRaw))) : IMPACT.medium;
      if (!kw && ccy === "ALL" && minImpact === 0) {
        ctx.notice("Enter a keyword, currency, or impact filter");
        return;
      }
      const dup = watchlist.some(
        (w) => w.keyword.toLowerCase() === kw.toLowerCase() && w.currency === ccy && w.minImpact === minImpact
      );
      if (dup) {
        ctx.notice("Watchlist rule already exists");
        return;
      }
      const rawColor = String(msg.item.color || "").trim();
      const safeColor = /^#[0-9a-fA-F]{6}$/.test(rawColor) ? rawColor : "#DC2626";
      watchSeq += 1;
      watchlist.push({
        id: `w_${Date.now()}_${watchSeq}`,
        keyword: kw,
        currency: ccy,
        minImpact,
        color: safeColor
      });
      ctx.storage.set("watchlist", watchlist);
      lastPushSig = "";
      pushState();
    } else if (msg.type === "removeWatch" && msg.id) {
      watchlist = watchlist.filter((w) => w.id !== msg.id);
      ctx.storage.set("watchlist", watchlist);
      lastPushSig = "";
      pushState();
    } else if (msg.type === "clearCache") {
      index = null;
      lastVlineSig = "";
      lastPushSig = "";
      ctx.storage.set("cacheCleared", true);
      ctx.storage.setBytes("news_cache_v1", new Uint8Array(0));
      ctx.chart.clearNamespace(ctx.pluginId);
      importStatus = { state: "idle", imported: 0, total: 0, error: null };
      pushState();
    }
  };

  ctx.effect(() => {
    const disposers = [];
    const track = (d) => { if (typeof d === "function") disposers.push(d); };
    track(ctx.ui.onMessage("news-pill", (msg) => {
      if (!msg || typeof msg !== "object") return;
      if (msg.action === "open-news-drawer") {
        ctx.ui.post("news-drawer", { type: "cr:focus" });
        lastPushSig = "";
        pushState();
      } else if (msg.type === "slot:mount") {
        lastPushSig = "";
        pushState();
      }
    }));
    track(ctx.ui.onMessage("news-drawer", handleUiMsg));
    track(ctx.ui.onMessage("news-import", handleUiMsg));
    track(ctx.on("tick.batch", () => {
      const ru = getReplayUtc();
      const replayMin = ru > 0 ? Math.floor(ru / 60) : 0;
      const sig = `${replayMin}|${index ? index.count : 0}|${filters.currency}|${filters.minImpact}|${filters.drawVlines}|${watchlist.length}`;
      if (sig !== lastPushSig) {
        lastPushSig = sig;
        pushState();
      }
    }));
    track(ctx.on("replay.state", () => {
      lastPushSig = "";
      pushState();
    }));
    track(ctx.on("timezone.changed", () => {
      lastPushSig = "";
      pushState();
    }));
    pushState();
    return () => {
      for (const d of disposers) {
        try { d(); } catch (_e) { /* ignore */ }
      }
      if (activeTimer !== null) {
        ctx.clearTimeout(activeTimer);
        activeTimer = null;
      }
      ctx.chart.clearNamespace(ctx.pluginId);
    };
  });
}
