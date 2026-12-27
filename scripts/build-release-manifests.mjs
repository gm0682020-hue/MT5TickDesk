#!/usr/bin/env node
// Generates dist-assets/registry.json from packaged official .mtdplug bundles,
// their SHA256SUMS.txt, and Ed25519 minisign .sig files.
// Usage: node scripts/build-release-manifests.mjs <tag> <mtdplug-dir> <out-file>

import fs from 'node:fs';
import path from 'node:path';

const [, , tag, mtdplugDir, outFile] = process.argv;
if (!tag || !mtdplugDir || !outFile) {
  console.error('Usage: node scripts/build-release-manifests.mjs <tag> <mtdplug-dir> <out-file>');
  process.exit(1);
}

const repo = process.env.GITHUB_REPOSITORY || 'gm0682020-hue/MT5TickDesk';
const appVersion = tag.replace(/^v/i, '');
const shaPath = path.join(mtdplugDir, 'SHA256SUMS.txt');
const shaMap = new Map();
if (fs.existsSync(shaPath)) {
  for (const line of fs.readFileSync(shaPath, 'utf8').split(/\r?\n/)) {
    const m = line.trim().match(/^([0-9a-fA-F]{64})\s+\*?(.+)$/);
    if (m) shaMap.set(path.basename(m[2].trim()), m[1].toLowerCase());
  }
}

const officialRoot = path.resolve('official-plugins');
const plugins = [];
for (const entry of fs.readdirSync(officialRoot, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
  if (!entry.isDirectory()) continue;
  const dir = path.join(officialRoot, entry.name);
  const manifestPath = path.join(dir, 'manifest.json');
  const descPath = path.join(dir, 'mt5tickdesk-plugin.json');
  if (!fs.existsSync(manifestPath)) continue;

  const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  const desc = fs.existsSync(descPath) ? JSON.parse(fs.readFileSync(descPath, 'utf8')) : {};
  const pkgName = `${manifest.id}-${manifest.version}.mtdplug`;
  const pkgPath = path.join(mtdplugDir, pkgName);
  const sigPath = `${pkgPath}.sig`;
  const sha256 = shaMap.get(pkgName);
  if (!fs.existsSync(pkgPath) || !sha256) {
    console.error(`Missing packaged bundle or SHA-256 for ${pkgName}`);
    process.exit(1);
  }
  if (!fs.existsSync(sigPath)) {
    console.error(`Missing Ed25519 signature file for ${pkgName}`);
    process.exit(1);
  }

  plugins.push({
    id: manifest.id,
    name: manifest.name || desc.name || manifest.id,
    version: manifest.version,
    apiVersion: manifest.apiVersion || desc.apiVersion || '2.1',
    minAppVersion: desc.minAppVersion || appVersion,
    description: manifest.description || desc.description || null,
    repository: desc.repository || `https://github.com/${repo}/tree/main/official-plugins/${manifest.id}`,
    packageUrl: `https://github.com/${repo}/releases/download/${tag}/${pkgName}`,
    signatureUrl: `https://github.com/${repo}/releases/download/${tag}/${pkgName}.sig`,
    sha256,
    permissions: Array.isArray(manifest.permissions) ? manifest.permissions : [],
    changelog: desc.changelog || null,
  });
}

const registry = {
  schemaVersion: 1,
  appVersion,
  releaseTag: tag,
  generatedAt: new Date().toISOString(),
  plugins,
};

fs.mkdirSync(path.dirname(outFile), { recursive: true });
fs.writeFileSync(outFile, JSON.stringify(registry, null, 2) + '\n', 'utf8');
console.log(`Generated ${outFile} with ${plugins.length} signed official plugins for ${tag}.`);
