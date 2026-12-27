#!/usr/bin/env node
// MT5TickDesk Release Integrity & Safety Gate (Node 22 ESM, zero external deps).
// Verifies:
//   1. Exact version parity across Cargo workspace, tauri.conf.json, ui/package.json,
//      MT5TickDesk.mq5, CleanReplayHelper.mq5, build-manifest.json, CHANGELOG.md, and optional --tag.
//   2. Ed25519 pubkey parity between tauri.conf.json and src-tauri/src/plugin_pkg.rs.
//   3. Zero OrderSend / OrderSendAsync / PositionOpen calls in mt5/MQL5/ (comment- & UTF-16LE-aware).
//   4. Valid official-plugins/*/manifest.json entries (id == folder, entrypoints exist, no symlinks).

import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const tagIdx = args.indexOf('--tag');
const tagArg = tagIdx >= 0 ? args[tagIdx + 1] : null;
const isSelfTest = args.includes('--self-test');

const errors = [];
const fail = (msg) => errors.push(msg);

function readTextSmart(filePath) {
  const buf = fs.readFileSync(filePath);
  if (buf.length >= 2 && buf[0] === 0xff && buf[1] === 0xfe) {
    return buf.subarray(2).toString('utf16le');
  }
  if (buf.length >= 2 && buf[0] === 0xfe && buf[1] === 0xff) {
    const swapped = Buffer.allocUnsafe(buf.length - 2);
    for (let i = 2; i + 1 < buf.length; i += 2) {
      swapped[i - 2] = buf[i + 1];
      swapped[i - 1] = buf[i];
    }
    return swapped.toString('utf16le');
  }
  return buf.toString('utf8');
}

function sha256File(filePath, normalizeLf = false) {
  let buf = fs.readFileSync(filePath);
  if (normalizeLf) buf = Buffer.from(buf.toString('utf8').replace(/\r\n/g, '\n'), 'utf8');
  return crypto.createHash('sha256').update(buf).digest('hex');
}

function stripMqlCommentsAndStrings(src) {
  let out = '';
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    const next = src[i + 1];
    if (ch === '/' && next === '/') {
      while (i < src.length && src[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && next === '*') {
      i += 2;
      while (i < src.length && !(src[i] === '*' && src[i + 1] === '/')) i++;
      i += 2;
      out += ' ';
      continue;
    }
    if (ch === '"') {
      i++;
      while (i < src.length) {
        if (src[i] === '\\') { i += 2; continue; }
        if (src[i] === '"') { i++; break; }
        i++;
      }
      out += '""';
      continue;
    }
    if (ch === "'") {
      i++;
      while (i < src.length) {
        if (src[i] === '\\') { i += 2; continue; }
        if (src[i] === "'") { i++; break; }
        i++;
      }
      out += "''";
      continue;
    }
    out += ch;
    i++;
  }
  return out;
}

function findForbiddenTradeCalls(code) {
  const cleaned = stripMqlCommentsAndStrings(code);
  const re = /\b(OrderSend|OrderSendAsync|PositionOpen)\s*\(/g;
  const hits = [];
  let m;
  while ((m = re.exec(cleaned)) !== null) hits.push(m[1]);
  return hits;
}

if (isSelfTest) {
  const pos = findForbiddenTradeCalls('   OrderSend(req, res);\n/* ok */ PositionOpen(sym);');
  const neg = findForbiddenTradeCalls('// OrderSend(req, res);\n/* PositionOpen(x); */\nstring s = "OrderSend(1)";');
  if (pos.length !== 2 || neg.length !== 0) {
    console.error('OrderSend scanner self-test failed:', { pos, neg });
    process.exit(1);
  }
  console.log('OK: OrderSend scanner self-test passed.');
  process.exit(0);
}

// 1. Version parity
const tauriConf = JSON.parse(fs.readFileSync(path.join(ROOT, 'src-tauri/tauri.conf.json'), 'utf8'));
const expected = tauriConf.version;
if (!/^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$/.test(expected)) {
  fail(`Invalid semver in src-tauri/tauri.conf.json: ${expected}`);
}
const shortVer = expected.split('-')[0].split('.').slice(0, 2).join('.') === expected.split('-')[0]
  ? expected
  : (() => { const [maj, min] = expected.split('.'); return `${maj}.${min.padStart(2, '0')}`; })();

if (tagArg) {
  if (!/^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$/.test(tagArg)) {
    fail(`Invalid release tag format: ${tagArg}`);
  } else if (tagArg !== `v${expected}`) {
    fail(`Tag ${tagArg} does not match tauri.conf.json version v${expected}`);
  }
}

const rootCargo = fs.readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8');
const wsVerMatch = rootCargo.match(/\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m);
if (!wsVerMatch || wsVerMatch[1] !== expected) {
  fail(`Cargo.toml [workspace.package] version (${wsVerMatch?.[1] ?? 'missing'}) != ${expected}`);
}
for (const rel of ['crates/core/Cargo.toml', 'crates/bridge/Cargo.toml', 'crates/plugins/Cargo.toml', 'src-tauri/Cargo.toml']) {
  const txt = fs.readFileSync(path.join(ROOT, rel), 'utf8');
  if (!/^version\.workspace\s*=\s*true/m.test(txt)) {
    const m = txt.match(/^version\s*=\s*"([^"]+)"/m);
    if (!m || m[1] !== expected) fail(`${rel} version (${m?.[1] ?? 'missing'}) != ${expected}`);
  }
}

const uiPkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'ui/package.json'), 'utf8'));
if (uiPkg.version !== expected) fail(`ui/package.json version (${uiPkg.version}) != ${expected}`);
const uiLock = JSON.parse(fs.readFileSync(path.join(ROOT, 'ui/package-lock.json'), 'utf8'));
if (uiLock.version !== expected || uiLock.packages?.['']?.version !== expected) {
  fail(`ui/package-lock.json version (${uiLock.version}) != ${expected}`);
}

const eaMq5Path = path.join(ROOT, 'mt5/MQL5/Experts/MT5TickDesk.mq5');
const eaEx5Path = path.join(ROOT, 'src-tauri/resources/mt5/MT5TickDesk.ex5');
const helperMq5Path = path.join(ROOT, 'mt5/MQL5/Indicators/CleanReplay/CleanReplayHelper.mq5');
const helperEx5Path = path.join(ROOT, 'src-tauri/resources/mt5/CleanReplayHelper.ex5');
const eaSrc = readTextSmart(eaMq5Path);
const eaVerMatch = eaSrc.match(/^#define\s+CR_EA_VERSION\s+"([^"]+)"/m);
if (!eaVerMatch || eaVerMatch[1] !== expected) {
  fail(`MT5TickDesk.mq5 CR_EA_VERSION (${eaVerMatch?.[1] ?? 'missing'}) != ${expected}`);
}
const eaPropMatch = eaSrc.match(/^#property\s+version\s+"([^"]+)"/m);
if (!eaPropMatch || eaPropMatch[1] !== shortVer) {
  fail(`MT5TickDesk.mq5 #property version (${eaPropMatch?.[1] ?? 'missing'}) != ${shortVer}`);
}
const helperSrc = readTextSmart(helperMq5Path);
const helperPropMatch = helperSrc.match(/^#property\s+version\s+"([^"]+)"/m);
if (!helperPropMatch || helperPropMatch[1] !== shortVer) {
  fail(`CleanReplayHelper.mq5 #property version (${helperPropMatch?.[1] ?? 'missing'}) != ${shortVer}`);
}

const buildManifestPath = path.join(ROOT, 'src-tauri/resources/mt5/build-manifest.json');
if (!fs.existsSync(buildManifestPath)) {
  fail('Missing src-tauri/resources/mt5/build-manifest.json');
} else {
  const bm = JSON.parse(fs.readFileSync(buildManifestPath, 'utf8'));
  if (bm.eaVersion !== expected) fail(`build-manifest.json eaVersion (${bm.eaVersion}) != ${expected}`);
  if (bm.mq5Sha256 !== sha256File(eaMq5Path, true)) fail('build-manifest.json mq5Sha256 mismatch (recompile MT5TickDesk.ex5)');
  if (bm.ex5Sha256 !== sha256File(eaEx5Path)) fail('build-manifest.json ex5Sha256 mismatch');
  if (bm.helperMq5Sha256 !== sha256File(helperMq5Path, true)) fail('build-manifest.json helperMq5Sha256 mismatch (recompile CleanReplayHelper.ex5)');
  if (bm.helperEx5Sha256 !== sha256File(helperEx5Path)) fail('build-manifest.json helperEx5Sha256 mismatch');
}

const changelog = fs.readFileSync(path.join(ROOT, 'CHANGELOG.md'), 'utf8');
if (!new RegExp(`^## \\[${expected.replace(/\./g, '\\.')}\\]`, 'm').test(changelog)) {
  fail(`CHANGELOG.md missing section heading ## [${expected}]`);
}

// 2. Ed25519 pubkey parity
const confPubkey = tauriConf.plugins?.updater?.pubkey?.trim();
const pluginPkgRs = fs.readFileSync(path.join(ROOT, 'src-tauri/src/plugin_pkg.rs'), 'utf8');
const rsPubMatch = pluginPkgRs.match(/pub const OFFICIAL_PLUGIN_PUBKEY_B64:\s*&str\s*=\s*"([^"]+)"/);
if (!confPubkey || !rsPubMatch || confPubkey !== rsPubMatch[1]) {
  fail('Ed25519 pubkey mismatch between src-tauri/tauri.conf.json and src-tauri/src/plugin_pkg.rs');
}

// 3. MQL5 OrderSend = 0 safety scan (UTF-8 + UTF-16LE, comment/string stripped)
function walkMql(dir) {
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, ent.name);
    if (ent.isDirectory()) walkMql(p);
    else if (/\.(mq5|mqh)$/i.test(ent.name)) {
      const hits = findForbiddenTradeCalls(readTextSmart(p));
      if (hits.length > 0) fail(`Forbidden trading call(s) ${hits.join(', ')} in ${path.relative(ROOT, p)}`);
    }
  }
}
walkMql(path.join(ROOT, 'mt5/MQL5'));

// 4. Official plugins manifest integrity
const pluginsRoot = path.join(ROOT, 'official-plugins');
const seenIds = new Set();
const pluginDirs = fs.readdirSync(pluginsRoot, { withFileTypes: true })
  .filter((e) => e.isDirectory())
  .sort((a, b) => a.name.localeCompare(b.name));
for (const ent of pluginDirs) {
  const dir = path.join(pluginsRoot, ent.name);
  const mp = path.join(dir, 'manifest.json');
  if (!fs.existsSync(mp)) { fail(`Missing manifest.json in official-plugins/${ent.name}`); continue; }
  const m = JSON.parse(fs.readFileSync(mp, 'utf8'));
  if (!/^[a-z0-9][a-z0-9_-]{1,62}$/.test(m.id || '')) fail(`Invalid plugin id in ${ent.name}: ${m.id}`);
  if (m.id !== ent.name) fail(`Plugin id '${m.id}' != folder '${ent.name}'`);
  if (seenIds.has(m.id)) fail(`Duplicate plugin id: ${m.id}`);
  seenIds.add(m.id);
  if (!/^[0-9]+\.[0-9]+\.[0-9]+/.test(m.version || '')) fail(`Invalid plugin version for ${m.id}: ${m.version}`);
  if (m.main && !fs.existsSync(path.join(dir, m.main))) fail(`Missing main '${m.main}' in ${m.id}`);
  if (m.theme && !fs.existsSync(path.join(dir, m.theme))) fail(`Missing theme '${m.theme}' in ${m.id}`);
  for (const loc of m.contributes?.locales || []) {
    if (!fs.existsSync(path.join(dir, loc.file))) fail(`Missing locale '${loc.file}' in ${m.id}`);
  }
  const checkSymlinks = (d) => {
    for (const c of fs.readdirSync(d, { withFileTypes: true })) {
      const cp = path.join(d, c.name);
      if (c.isSymbolicLink()) fail(`Symlink forbidden in official plugin: ${path.relative(ROOT, cp)}`);
      else if (c.isDirectory()) checkSymlinks(cp);
    }
  };
  checkSymlinks(dir);
}
if (seenIds.size !== 15) fail(`Expected 15 official plugins, found ${seenIds.size}`);

if (errors.length > 0) {
  console.error('RELEASE INTEGRITY CHECK FAILED:');
  for (const e of errors) console.error(`  - ${e}`);
  process.exit(1);
}
console.log(`OK: v${expected} integrity passed (${seenIds.size} plugins, pubkey parity, build-manifest, OrderSend=0).`);
