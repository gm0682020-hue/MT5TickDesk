export function formatClockHms(chartMs: number, utcSec: number): string {
  const effectiveMs = chartMs > 0 ? chartMs : utcSec * 1000;
  if (!Number.isFinite(effectiveMs) || effectiveMs <= 0) {
    return '--:--:--';
  }
  const d = new Date(effectiveMs);
  const hh = String(d.getUTCHours()).padStart(2, '0');
  const mm = String(d.getUTCMinutes()).padStart(2, '0');
  const ss = String(d.getUTCSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

export function formatIsoDateTime(chartMs: number, utcSec: number): string {
  const effectiveMs = chartMs > 0 ? chartMs : utcSec * 1000;
  if (!Number.isFinite(effectiveMs) || effectiveMs <= 0) {
    return 'No session loaded';
  }
  const d = new Date(effectiveMs);
  const yyyy = d.getUTCFullYear();
  const mo = String(d.getUTCMonth() + 1).padStart(2, '0');
  const dd = String(d.getUTCDate()).padStart(2, '0');
  const hh = String(d.getUTCHours()).padStart(2, '0');
  const mm = String(d.getUTCMinutes()).padStart(2, '0');
  const ss = String(d.getUTCSeconds()).padStart(2, '0');
  return `${yyyy}-${mo}-${dd} ${hh}:${mm}:${ss}`;
}

export const TZ_PRESETS = [
  { value: 'NY_CLOSE_EET', label: 'NY Close (UTC+2/+3)', short: 'NY Close' },
  { value: 'AMERICA_NEW_YORK', label: 'New York (EST/EDT)', short: 'New York' },
  { value: 'EUROPE_LONDON', label: 'London (GMT/BST)', short: 'London' },
  { value: 'ASIA_TOKYO', label: 'Tokyo (JST)', short: 'Tokyo' },
  { value: 'UTC', label: 'UTC+0', short: 'UTC' },
  { value: 'CUSTOM_OFFSET', label: 'Custom Offset (min)', short: 'Custom' },
] as const;

export function formatSpeed(speed: number, mode: 'time' | 'ticks' = 'time'): string {
  if (mode === 'ticks') {
    const val = Number.isInteger(speed) ? String(speed) : String(Number(speed.toFixed(1)));
    return `${val} t/s`;
  }
  if (speed >= 3600 && speed % 3600 === 0) return `${speed / 3600}h/s`;
  if (speed >= 60) {
    const m = speed / 60;
    return Number.isInteger(m) ? `${m}m/s` : `${Number(m.toFixed(1))}m/s`;
  }
  if (Number.isInteger(speed)) return `${speed}s/s`;
  return `${Number(speed.toFixed(2))}s/s`;
}

// Smooth logarithmic slider mapping [0..100] <-> speed range
export function speedToSlider(value: number, mode: 'time' | 'ticks'): number {
  const min = mode === 'ticks' ? 0.5 : 0.25;
  const max = mode === 'ticks' ? 500 : 3600;
  const clamped = Math.min(max, Math.max(min, value));
  const ratio = Math.log(clamped / min) / Math.log(max / min);
  return Math.round(ratio * 100);
}

export function sliderToSpeed(pos: number, mode: 'time' | 'ticks'): number {
  const min = mode === 'ticks' ? 0.5 : 0.25;
  const max = mode === 'ticks' ? 500 : 3600;
  const t = Math.min(1, Math.max(0, pos / 100));
  const raw = min * Math.pow(max / min, t);
  if (raw < 2) return Math.round(raw * 4) / 4;
  if (raw < 20) return Math.round(raw);
  if (raw < 120) return Math.round(raw / 5) * 5;
  if (raw < 600) return Math.round(raw / 15) * 15;
  return Math.round(raw / 60) * 60;
}

export function formatBytesMb(bytes: number): string {
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(1)} MB`;
}
