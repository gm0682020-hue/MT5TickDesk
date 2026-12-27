#!/usr/bin/env node
// Unified MT5TickDesk release artifact script (Node 22 ESM).
// Replaces pack-plugins.sh, build-release-manifests.mjs, and generate-checksums.ps1.
//
// Subcommands:
//   pack-plugins <out-dir>
//     Builds deterministic .mtdplug ZIPs + MT5TickDesk-Plugins-Pack.zip.
//   sign-and-manifest <tag> <staging-dir> <notes-out>
//     Signs .exe, .AppImage, *.mtdplug, and registry.json with pinned local Tauri CLI,
//     generates latest.json (exact real filenames + CHANGELOG notes), registry.json,
//     and one unified flat SHA256SUMS.txt. Fails closed on any missing asset/sig.

import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const [cmd, ...rest] = process.argv.slice(2);

function sha256(buf) {
  return crypto.createHash('sha256').update(buf).digest('hex');
}

// Pure Node deterministic ZIP writer (STORE/DEFLATE, fixed DOS timestamp 2026-01-01, sorted paths).
const CRC_TABLE = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = i;
  for (let k = 0; k < 8; k++) c = (c & 1) ? (0xedb88320 ^ (c >>> 1)) : (c >>> 1);
  CRC_TABLE[i] = c >>> 0;
}
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function buildZip(entries) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  const dosTime = 0x0000;
  const dosDate = ((2026 - 1980) << 9) | (1 << 5) | 1;
  for (const { name, data } of entries.sort((a, b) => a.name.localeCompare(b.name))) {
    const nameBuf = Buffer.from(name.replace(/\\/g, '/'), 'utf8');
    const comp = zlib.deflateRawSync(data, { level: 9 });
    const crc = crc32(data);
    const lhdr = Buffer.alloc(30);
    lhdr.writeUInt32LE(0x04034b50, 0);
    lhdr.writeUInt16LE(20, 4);
    lhdr.writeUInt16LE(0x0800, 6);
    lhdr.writeUInt16LE(8, 8);
    lhdr.writeUInt16LE(dosTime, 10);
    lhdr.writeUInt16LE(dosDate, 12);
    lhdr.writeUInt32LE(crc, 14);
    lhdr.writeUInt32LE(comp.length, 18);
    lhdr.writeUInt32LE(data.length, 22);
    lhdr.writeUInt16LE(nameBuf.length, 26);
    lhdr.writeUInt16LE(0, 28);
    locals.push(lhdr, nameBuf, comp);

    const chdr = Buffer.alloc(46);
    chdr.writeUInt32LE(0x02014b50, 0);
    chdr.writeUInt16LE(20, 4);
    chdr.writeUInt16LE(20, 6);
    chdr.writeUInt16LE(0x0800, 8);
    chdr.writeUInt16LE(8, 10);
    chdr.writeUInt16LE(dosTime, 12);
    chdr.writeUInt16LE(dosDate, 14);
    chdr.writeUInt32LE(crc, 16);
    chdr.writeUInt32LE(comp.length, 20);
    chdr.writeUInt32LE(data.length, 24);
    chdr.writeUInt16LE(nameBuf.length, 28);
    chdr.writeUInt16LE(0, 30);
    chdr.writeUInt16LE(0, 32);
    chdr.writeUInt16LE(0, 34);
    chdr.writeUInt16LE(0, 36);
    chdr.writeUInt32LE(0, 38);
    chdr.writeUInt32LE(offset, 42);
    centrals.push(chdr, nameBuf);
    offset += lhdr.length + nameBuf.length + comp.length;
  }
  const cdSize = centrals.reduce((s, b) => s + b.length, 0);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(entries.length, 8);
  eocd.writeUInt16LE(entries.length, 10);
  eocd.writeUInt32LE(cdSize, 12);
  eocd.writeUInt32LE(offset, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([...locals, ...centrals, eocd]);
}

function collectPluginFiles(rootDir, baseDir = rootDir, acc = []) {
  for (const ent of fs.readdirSync(baseDir, { withFileTypes: true })) {
    if (ent.name.startsWith('.') || ent.name === 'mt5tickdesk-plugin.json') continue;
    const full = path.join(baseDir, ent.name);
    if (ent.isSymbolicLink()) throw new Error(`Symlink forbidden: ${full}`);
    if (ent.isDirectory()) collectPluginFiles(rootDir, full, acc);
    else if (ent.isFile()) {
      acc.push({ name: path.relative(rootDir, full).replace(/\\/g, '/'), data: fs.readFileSync(full) });
    }
  }
  return acc;
}

function extractChangelogNotes(version) {
  const txt = fs.readFileSync(path.join(ROOT, 'CHANGELOG.md'), 'utf8');
  const lines = txt.split(/\r?\n/);
  const prefix = `## [${version}]`;
  const start = lines.findIndex((l) => l === prefix || l.startsWith(`${prefix} `));
  if (start >= 0) {
    let end = lines.length;
    for (let i = start + 1; i < lines.length; i++) {
      if (lines[i].startsWith('## [')) { end = i; break; }
    }
    const body = lines.slice(start + 1, end).join('\n').trim();
    if (body) return body;
  }
  return `MT5TickDesk v${version}`;
}

// Canonical release notes template shared identically by every release (v3.0.0+).
function buildReleaseNotesMarkdown(tag, stagingFiles, changelogNotes) {
  const repo = process.env.GITHUB_REPOSITORY || 'gm0682020-hue/MT5TickDesk';
  const baseUrl = `https://github.com/${repo}/releases/download/${tag}`;
  const find = (pred) => stagingFiles.find(pred);
  const winExe = find((f) => f.endsWith('.exe'));
  const appImage = find((f) => f.endsWith('.AppImage'));
  const deb = find((f) => f.endsWith('.deb'));
  const pluginsZip = find((f) => f === 'MT5TickDesk-Plugins-Pack.zip');
  const eaEx5 = find((f) => f === 'MT5TickDesk.ex5');
  const helperEx5 = find((f) => f === 'CleanReplayHelper.ex5');
  const linkCell = (file) => (file ? `[${file}](${baseUrl}/${file})` : '—');
  const bridgeCell = [eaEx5, helperEx5].filter(Boolean).map((f) => `[${f}](${baseUrl}/${f})`).join(' · ') || '—';

  return [
    '<div dir="rtl" align="right">',
    '',
    `## راهنمای سریع دانلود و نصب (MT5TickDesk ${tag})`,
    '',
    '| پلتفرم / فایل | دانلود مستقیم | توضیح |',
    '|:---|:---|:---|',
    `| **ویندوز ۱۰ و ۱۱ (نصاب پیشنهادی)** | ${linkCell(winExe)} | تشخیص خودکار متاتریدر ۵، نصب اکسپرت و ۱۵ پلاگین رسمی |`,
    `| **لینوکس (AppImage)** | ${linkCell(appImage)} | اجرای مستقیم در لینوکس (به‌همراه [install-mt5.sh](${baseUrl}/install-mt5.sh)) |`,
    `| **لینوکس (Debian / Ubuntu)** | ${linkCell(deb)} | بسته نصبی \`.deb\` |`,
    `| **بسته یکجای ۱۵ پلاگین رسمی (MIT)** | ${linkCell(pluginsZip)} | شامل تمام ۱۵ پلاگین رسمی + \`PLUGIN-SHA256SUMS.txt\` |`,
    `| **اکسپرت و هلپر متاتریدر ۵** | ${bridgeCell} | \`OrderSend = 0\` (همراه نصاب نیز نصب می‌شوند) |`,
    `| **فهرست آپدیت و امضاها** | [latest.json](${baseUrl}/latest.json) · [registry.json](${baseUrl}/registry.json) · [SHA256SUMS.txt](${baseUrl}/SHA256SUMS.txt) | فایل‌های \`.sig\` امضای \`Ed25519\` برای آپدیتر داخل برنامه هستند و برای نصب عادی نیاز به دانلود دستی ندارند |`,
    '',
    '> **نکته:** تمام فایل‌های `.mtdplug` و `.sig` پایین این صفحه برای **آپدیت خودکار داخل برنامه** هستند؛ کاربران عادی فقط کافی است فایل نصبی سیستم‌عامل خود را دانلود کنند.',
    '',
    '</div>',
    '',
    '---',
    '',
    `### Changes (${tag})`,
    '',
    changelogNotes,
  ].join('\n');
}

function tauriBin() {
  const local = path.join(ROOT, 'ui/node_modules/.bin', process.platform === 'win32' ? 'tauri.cmd' : 'tauri');
  if (fs.existsSync(local)) return local;
  throw new Error(`Pinned local @tauri-apps/cli not found at ${local}. Run: npm --prefix ui ci`);
}

function signFile(bin, filePath) {
  execFileSync(bin, ['signer', 'sign', filePath], { stdio: 'inherit', env: process.env });
  const sigPath = `${filePath}.sig`;
  if (!fs.existsSync(sigPath) || fs.statSync(sigPath).size === 0) {
    throw new Error(`Missing or empty signature generated for ${filePath}`);
  }
  return fs.readFileSync(sigPath, 'utf8').trim();
}

if (cmd === 'pack-plugins') {
  const outDir = path.resolve(rest[0] || path.join(ROOT, 'dist-assets/mtdplug'));
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });
  const pluginsRoot = path.join(ROOT, 'official-plugins');
  const seen = new Set();
  const shaLines = [];
  const packEntries = [];
  for (const ent of fs.readdirSync(pluginsRoot, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    if (!ent.isDirectory()) continue;
    const pdir = path.join(pluginsRoot, ent.name);
    const manifest = JSON.parse(fs.readFileSync(path.join(pdir, 'manifest.json'), 'utf8'));
    if (manifest.id !== ent.name || seen.has(manifest.id)) {
      throw new Error(`Invalid/duplicate plugin id: ${manifest.id} (dir ${ent.name})`);
    }
    seen.add(manifest.id);
    const pkgName = `${manifest.id}-${manifest.version}.mtdplug`;
    const zipBuf = buildZip(collectPluginFiles(pdir));
    fs.writeFileSync(path.join(outDir, pkgName), zipBuf);
    shaLines.push(`${sha256(zipBuf)}  ${pkgName}`);
    packEntries.push({ name: pkgName, data: zipBuf });
    console.log(`Packed ${pkgName} (${zipBuf.length} bytes)`);
  }
  if (seen.size !== 15) throw new Error(`Expected 15 plugins, packed ${seen.size}`);
  const pluginSums = Buffer.from(shaLines.join('\n') + '\n', 'utf8');
  fs.writeFileSync(path.join(outDir, 'PLUGIN-SHA256SUMS.txt'), pluginSums);
  packEntries.push({ name: 'PLUGIN-SHA256SUMS.txt', data: pluginSums });
  fs.writeFileSync(path.join(outDir, 'MT5TickDesk-Plugins-Pack.zip'), buildZip(packEntries));
  console.log(`Deterministic pack complete (${seen.size} plugins) -> ${outDir}`);
} else if (cmd === 'sign-and-manifest') {
  const [tag, stagingDirArg, notesOut] = rest;
  if (!tag || !stagingDirArg || !notesOut) {
    throw new Error('Usage: sign-and-manifest <tag> <staging-dir> <notes-out>');
  }
  if (!/^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$/.test(tag)) {
    throw new Error(`Invalid tag: ${tag}`);
  }
  const repo = process.env.GITHUB_REPOSITORY || 'gm0682020-hue/MT5TickDesk';
  const ver = tag.slice(1);
  const staging = path.resolve(stagingDirArg);
  const bin = tauriBin();

  const files = fs.readdirSync(staging).filter((f) => fs.statSync(path.join(staging, f)).isFile());
  const winExes = files.filter((f) => f.endsWith('.exe'));
  const appImages = files.filter((f) => f.endsWith('.AppImage'));
  const debs = files.filter((f) => f.endsWith('.deb'));
  const mtdplugs = files.filter((f) => f.endsWith('.mtdplug')).sort();

  if (winExes.length !== 1) throw new Error(`Expected exactly 1 Windows .exe installer, found: ${winExes.join(', ')}`);
  if (appImages.length !== 1) throw new Error(`Expected exactly 1 Linux .AppImage, found: ${appImages.join(', ')}`);
  if (debs.length !== 1) throw new Error(`Expected exactly 1 Linux .deb, found: ${debs.join(', ')}`);
  if (mtdplugs.length !== 15) throw new Error(`Expected 15 .mtdplug bundles, found: ${mtdplugs.length}`);

  // 1. Sign app installers
  const winSig = signFile(bin, path.join(staging, winExes[0]));
  const linuxSig = signFile(bin, path.join(staging, appImages[0]));

  // 2. Sign all 15 official .mtdplug bundles & build registry.json
  const pluginsRoot = path.join(ROOT, 'official-plugins');
  const pluginsMeta = [];
  for (const pkgName of mtdplugs) {
    const pkgPath = path.join(staging, pkgName);
    signFile(bin, pkgPath);
    const id = pkgName.replace(/-[0-9]+\.[0-9]+\.[0-9]+.*\.mtdplug$/, '');
    const manifest = JSON.parse(fs.readFileSync(path.join(pluginsRoot, id, 'manifest.json'), 'utf8'));
    const descPath = path.join(pluginsRoot, id, 'mt5tickdesk-plugin.json');
    const desc = fs.existsSync(descPath) ? JSON.parse(fs.readFileSync(descPath, 'utf8')) : {};
    const hash = sha256(fs.readFileSync(pkgPath));
    pluginsMeta.push({
      id: manifest.id,
      name: manifest.name || id,
      version: manifest.version,
      apiVersion: manifest.apiVersion || '2.1',
      minAppVersion: desc.minAppVersion || ver,
      description: manifest.description || null,
      repository: `https://github.com/${repo}/tree/main/official-plugins/${manifest.id}`,
      packageUrl: `https://github.com/${repo}/releases/download/${tag}/${pkgName}`,
      signatureUrl: `https://github.com/${repo}/releases/download/${tag}/${pkgName}.sig`,
      sha256: hash,
      permissions: Array.isArray(manifest.permissions) ? manifest.permissions : [],
      changelog: desc.changelog || null,
    });
  }
  const registryPath = path.join(staging, 'registry.json');
  fs.writeFileSync(registryPath, JSON.stringify({
    schemaVersion: 1,
    appVersion: ver,
    releaseTag: tag,
    generatedAt: new Date().toISOString(),
    plugins: pluginsMeta,
  }, null, 2) + '\n', 'utf8');
  signFile(bin, registryPath);

  // 3. Build latest.json from exact staged filenames & CHANGELOG notes
  const notes = extractChangelogNotes(ver);
  const finalFilesForNotes = fs.readdirSync(staging)
    .filter((f) => fs.statSync(path.join(staging, f)).isFile());
  const releaseNotesMd = buildReleaseNotesMarkdown(tag, finalFilesForNotes, notes);
  fs.writeFileSync(path.resolve(notesOut), releaseNotesMd + '\n', 'utf8');
  const latest = {
    version: ver,
    notes,
    pub_date: new Date().toISOString(),
    platforms: {
      'windows-x86_64': {
        signature: winSig,
        url: `https://github.com/${repo}/releases/download/${tag}/${winExes[0]}`,
      },
      'linux-x86_64': {
        signature: linuxSig,
        url: `https://github.com/${repo}/releases/download/${tag}/${appImages[0]}`,
      },
    },
  };
  fs.writeFileSync(path.join(staging, 'latest.json'), JSON.stringify(latest, null, 2) + '\n', 'utf8');

  // 4. Unified flat SHA256SUMS.txt covering every uploaded asset (except itself)
  const finalFiles = fs.readdirSync(staging)
    .filter((f) => f !== 'SHA256SUMS.txt' && fs.statSync(path.join(staging, f)).isFile())
    .sort((a, b) => a.localeCompare(b));
  const sumLines = finalFiles.map((f) => `${sha256(fs.readFileSync(path.join(staging, f)))}  ${f}`);
  fs.writeFileSync(path.join(staging, 'SHA256SUMS.txt'), sumLines.join('\n') + '\n', 'utf8');
  console.log(`Signed & manifested ${finalFiles.length} assets for ${tag}.`);
} else if (cmd === 'self-test') {
  const sample = extractChangelogNotes('3.0.0');
  const required = ['Rebuilt Zero-Race', 'Hardened Signed App', 'Fixed Static'];
  const missing = required.filter((s) => !sample.includes(s));
  if (missing.length > 0) {
    throw new Error(`extractChangelogNotes('3.0.0') truncated; missing: ${missing.join(', ')}\nGot:\n${sample}`);
  }
  const md = buildReleaseNotesMarkdown('v3.0.0', [
    'MT5TickDesk_3.0.0_x64-setup.exe',
    'MT5TickDesk_3.0.0_amd64.AppImage',
    'MT5TickDesk_3.0.0_amd64.deb',
    'MT5TickDesk-Plugins-Pack.zip',
    'MT5TickDesk.ex5',
    'CleanReplayHelper.ex5',
  ], sample);
  if (!md.includes('راهنمای سریع دانلود و نصب (MT5TickDesk v3.0.0)') || !md.includes('.mtdplug') || !md.includes('Rebuilt Zero-Race')) {
    throw new Error('buildReleaseNotesMarkdown self-test failed');
  }
  console.log('release-artifacts.mjs self-test passed (full v3.0.0 changelog & canonical RTL download table verified).');
} else {
  console.error('Usage: node scripts/release-artifacts.mjs <pack-plugins|sign-and-manifest|self-test> ...');
  process.exit(1);
}
