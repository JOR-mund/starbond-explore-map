#!/usr/bin/env node
/**
 * Atomically bumps and synchronizes the Starbond Atlas SemVer version across:
 *   - package.json
 *   - src-tauri/tauri.conf.json
 *   - src-tauri/Cargo.toml ([workspace.package] + description)
 *   - README.md (top heading)
 *   - docs/architecture.md (header + workspace/release references)
 *
 * Runtime UI labels (`TopLeftCommandCard`, `overlay.tsx`), Rust HTTP User-Agent
 * (`CARGO_PKG_VERSION`), and `tools/package-release.mjs` read this version dynamically.
 *
 * Usage:
 *   node tools/bump-version.mjs patch        # 3.1.0 -> 3.1.1 (default)
 *   node tools/bump-version.mjs minor        # 3.1.1 -> 3.2.0
 *   node tools/bump-version.mjs major        # 3.1.1 -> 4.0.0
 *   node tools/bump-version.mjs 3.1.5        # explicit x.y.z
 *   node tools/bump-version.mjs --dry-run patch
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const rootDir = path.resolve(__dirname, '..');

const SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)$/;

function parseSemver(ver) {
  const m = SEMVER_RE.exec(String(ver ?? '').trim());
  if (!m) {
    throw new Error(`Invalid SemVer string: "${ver}" (expected x.y.z)`);
  }
  return [Number(m[1]), Number(m[2]), Number(m[3])];
}

function computeNextVersion(currentVer, arg) {
  const [maj, min, pat] = parseSemver(currentVer);
  if (!arg || arg === 'patch') return `${maj}.${min}.${pat + 1}`;
  if (arg === 'minor') return `${maj}.${min + 1}.0`;
  if (arg === 'major') return `${maj + 1}.0.0`;
  parseSemver(arg);
  return arg.trim();
}

function readUtf8(relPath) {
  return fs.readFileSync(path.join(rootDir, relPath), 'utf8');
}

function writeUtf8(relPath, content, dryRun) {
  if (!dryRun) {
    fs.writeFileSync(path.join(rootDir, relPath), content, 'utf8');
  }
}

function replaceVersionGroup(content, regex, nextVer, label) {
  let count = 0;
  const next = content.replace(regex, (_match, prefix, suffix) => {
    count += 1;
    return `${prefix}${nextVer}${suffix}`;
  });
  if (count === 0) {
    throw new Error(`Pattern not found while updating ${label}`);
  }
  return next;
}

function extractCargoWorkspaceVersion(cargoToml) {
  const m = cargoToml.match(
    /(\[workspace\.package\][\s\S]*?^\s*version\s*=\s*")(\d+\.\d+\.\d+)(")/m,
  );
  if (!m) {
    throw new Error('Could not locate [workspace.package] version in src-tauri/Cargo.toml');
  }
  return m[2];
}

function main() {
  const rawArgs = process.argv.slice(2);
  const dryRun = rawArgs.includes('--dry-run');
  const positional = rawArgs.filter((a) => !a.startsWith('--'));
  const targetArg = positional[0] ?? 'patch';

  const pkgPath = 'package.json';
  const pkgRaw = readUtf8(pkgPath);
  const pkgObj = JSON.parse(pkgRaw);
  const currentVer = pkgObj.version;
  const nextVer = computeNextVersion(currentVer, targetArg);

  if (nextVer === currentVer) {
    console.log(`[bump-version] Already at version ${currentVer}; nothing to change.`);
    return;
  }

  // 1. package.json
  let nextPkg = replaceVersionGroup(
    pkgRaw,
    /("version"\s*:\s*")\d+\.\d+\.\d+(")/,
    nextVer,
    'package.json version',
  );
  nextPkg = replaceVersionGroup(
    nextPkg,
    /("description"\s*:\s*"星原探索地图 )\d+\.\d+(?:\.\d+)?( \(Starbond Atlas\))/,
    nextVer,
    'package.json description',
  );

  // 2. src-tauri/tauri.conf.json
  const tauriConfPath = 'src-tauri/tauri.conf.json';
  let nextTauriConf = readUtf8(tauriConfPath);
  nextTauriConf = replaceVersionGroup(
    nextTauriConf,
    /("version"\s*:\s*")\d+\.\d+\.\d+(")/,
    nextVer,
    'src-tauri/tauri.conf.json version',
  );
  nextTauriConf = replaceVersionGroup(
    nextTauriConf,
    /("title"\s*:\s*"星原探索地图 )\d+\.\d+(?:\.\d+)?( · 悬浮辅助地图")/,
    nextVer,
    'src-tauri/tauri.conf.json overlay title',
  );

  // 3. src-tauri/Cargo.toml
  const cargoTomlPath = 'src-tauri/Cargo.toml';
  let nextCargoToml = readUtf8(cargoTomlPath);
  nextCargoToml = replaceVersionGroup(
    nextCargoToml,
    /(\[workspace\.package\][\s\S]*?^\s*version\s*=\s*")\d+\.\d+\.\d+(")/m,
    nextVer,
    'src-tauri/Cargo.toml [workspace.package] version',
  );
  nextCargoToml = replaceVersionGroup(
    nextCargoToml,
    /(^\s*description\s*=\s*"星原探索地图 )\d+\.\d+(?:\.\d+)?( \(Starbond Atlas\) Windows x64")/m,
    nextVer,
    'src-tauri/Cargo.toml description',
  );

  // 4. README.md
  const readmePath = 'README.md';
  let nextReadme = readUtf8(readmePath);
  nextReadme = replaceVersionGroup(
    nextReadme,
    /^(# 星原探索地图 )\d+\.\d+(?:\.\d+)?( · Starbond Atlas)/m,
    nextVer,
    'README.md H1 heading',
  );

  // 5. docs/architecture.md
  const archPath = 'docs/architecture.md';
  let nextArch = readUtf8(archPath);
  nextArch = replaceVersionGroup(
    nextArch,
    /^(# 星原探索地图 )\d+\.\d+(?:\.\d+)?(（Starbond Atlas）架构文档)/m,
    nextVer,
    'docs/architecture.md H1 heading',
  );
  nextArch = replaceVersionGroup(
    nextArch,
    /(本文档记录 \*\*星原探索地图 )\d+\.\d+(?:\.\d+)?(\*\*)/,
    nextVer,
    'docs/architecture.md intro',
  );
  nextArch = replaceVersionGroup(
    nextArch,
    /(Tauri v2 \+ Rust Workspace \(v)\d+\.\d+\.\d+(\))/,
    nextVer,
    'docs/architecture.md workspace version',
  );
  nextArch = replaceVersionGroup(
    nextArch,
    /(星原探索地图-)\d+\.\d+(?:\.\d+)?(-Windows-x64\/)/,
    nextVer,
    'docs/architecture.md release folder name',
  );

  // Validate all generated manifests in memory BEFORE touching disk (atomic safety)
  const vPkg = JSON.parse(nextPkg).version;
  const vTauri = JSON.parse(nextTauriConf).version;
  const vCargo = extractCargoWorkspaceVersion(nextCargoToml);
  if (vPkg !== nextVer || vTauri !== nextVer || vCargo !== nextVer) {
    throw new Error(
      `Pre-write manifest validation failed: package.json=${vPkg}, tauri.conf.json=${vTauri}, Cargo.toml=${vCargo}`,
    );
  }

  writeUtf8(pkgPath, nextPkg, dryRun);
  writeUtf8(tauriConfPath, nextTauriConf, dryRun);
  writeUtf8(cargoTomlPath, nextCargoToml, dryRun);
  writeUtf8(readmePath, nextReadme, dryRun);
  writeUtf8(archPath, nextArch, dryRun);

  console.log(
    `[bump-version] ${dryRun ? '(dry-run) ' : ''}${currentVer} -> ${nextVer} (synced package.json, tauri.conf.json, Cargo.toml, README.md, docs/architecture.md)`,
  );
}

main();
