const CR_TOKEN_PATTERN = /^--cr-[a-zA-Z0-9_-]+$/;
const FORBIDDEN_VALUE_PATTERN =
  /url\s*\(|@import|expression\s*\(|javascript:|behavior:|-moz-binding:|<\/style|<script/i;

export const CRISP_LIGHT_TOKENS: Record<string, string> = {
  '--cr-bg': '#F8F9FA',
  '--cr-surface': '#FFFFFF',
  '--cr-surface-subtle': '#F3F4F6',
  '--cr-surface-inset': '#F9FAFB',
  '--cr-border': '#E5E7EB',
  '--cr-border-soft': '#F3F4F6',
  '--cr-border-hover': '#9CA3AF',
  '--cr-ink': '#111827',
  '--cr-ink-secondary': '#4B5563',
  '--cr-muted': '#6B7280',
  '--cr-subtle-ink': '#9CA3AF',
  '--cr-primary': '#171717',
  '--cr-primary-hover': '#262626',
  '--cr-primary-ink': '#FFFFFF',
  '--cr-equity': '#1A1A1A',
  '--cr-tp': '#047857',
  '--cr-tp-bg': '#ECFDF5',
  '--cr-sl': '#BE123C',
  '--cr-sl-bg': '#FFF1F2',
  '--cr-be': '#B45309',
  '--cr-be-bg': '#FFFBEB',
};

let appliedTokenKeys: string[] = [];

export function parseSanitizedCrVariables(cssText: string): Record<string, string> {
  const result: Record<string, string> = {};
  if (!cssText) return result;

  // Strip CSS comments first
  const clean = cssText.replace(/\/\*[\s\S]*?\*\//g, ' ');
  const blockRegex = /(:root|\.cr-theme)\s*\{([^}]*)\}/g;
  let match: RegExpExecArray | null;

  while ((match = blockRegex.exec(clean)) !== null) {
    const body = match[2];
    const decls = body.split(';');
    for (const rawDecl of decls) {
      const idx = rawDecl.indexOf(':');
      if (idx === -1) continue;
      const prop = rawDecl.slice(0, idx).trim();
      const val = rawDecl.slice(idx + 1).trim();
      if (!CR_TOKEN_PATTERN.test(prop)) continue;
      if (!val || FORBIDDEN_VALUE_PATTERN.test(val)) continue;
      result[prop] = val;
    }
  }
  return result;
}

export function applySanitizedThemes(themes: Array<{ pluginId: string; css: string }>): Record<string, string> {
  const root = document.documentElement;
  for (const prevKey of appliedTokenKeys) {
    root.style.removeProperty(prevKey);
  }

  const merged: Record<string, string> = {};
  for (const theme of themes) {
    const parsed = parseSanitizedCrVariables(theme.css);
    for (const [key, val] of Object.entries(parsed)) {
      merged[key] = val;
    }
  }

  const nextKeys = Object.keys(merged);
  for (const [key, val] of Object.entries(merged)) {
    root.style.setProperty(key, val);
  }
  appliedTokenKeys = nextKeys;
  return merged;
}

export function readCurrentCrThemeVars(): Record<string, string> {
  const computed = getComputedStyle(document.documentElement);
  const vars: Record<string, string> = {};
  for (const key of Object.keys(CRISP_LIGHT_TOKENS)) {
    const val = computed.getPropertyValue(key).trim();
    vars[key] = val || CRISP_LIGHT_TOKENS[key];
  }
  for (const key of appliedTokenKeys) {
    const val = computed.getPropertyValue(key).trim();
    if (val) vars[key] = val;
  }
  return vars;
}
