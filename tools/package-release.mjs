#!/usr/bin/env node
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const rootDir = path.resolve(__dirname, '..');

function readSyncedVersion() {
  const pkgVersion = JSON.parse(
    fs.readFileSync(path.join(rootDir, 'package.json'), 'utf8'),
  ).version;
  const tauriVersion = JSON.parse(
    fs.readFileSync(path.join(rootDir, 'src-tauri', 'tauri.conf.json'), 'utf8'),
  ).version;
  const cargoToml = fs.readFileSync(path.join(rootDir, 'src-tauri', 'Cargo.toml'), 'utf8');
  const cargoMatch = cargoToml.match(
    /\[workspace\.package\][\s\S]*?^\s*version\s*=\s*"(\d+\.\d+\.\d+)"/m,
  );
  const cargoVersion = cargoMatch ? cargoMatch[1] : null;
  if (!pkgVersion || pkgVersion !== tauriVersion || pkgVersion !== cargoVersion) {
    throw new Error(
      `Version mismatch across manifests! package.json=${pkgVersion}, tauri.conf.json=${tauriVersion}, Cargo.toml=${cargoVersion}. Run "node tools/bump-version.mjs" to synchronize.`,
    );
  }
  return pkgVersion;
}

const VARIANT_CONFIGS = {
  'power-save': {
    id: 'power-save',
    folderSuffix: '省电按需3D版',
    title: '省电按需 3D 版（默认推荐 · 小地图先触发 3D）',
    modeCode: 'on_demand',
    summary:
      '常态无星彩时 3D 视野通道完全休眠（0 ms/s、0% 单核 CPU、0 MB 复用缓冲），仅当小地图通道先命中星彩奇波时自动开启 3D 融合确认。',
    bestFor: '笔记本、核显/中低配电脑、长时间挂机探索、追求最低后台 CPU 占用的玩家。',
    tradeoff: '需星彩进入小地图视野后才唤醒 3D 通道，不进行常态 3D 远距预扫。',
  },
  '3d-first': {
    id: '3d-first',
    folderSuffix: '全时3D预扫版',
    title: '全时 3D 预扫版（支持 3D 先看到 · 1 帧小地图极速确认）',
    modeCode: 'always_3d',
    summary:
      '保持 6.25 Hz（每 160ms）全时 3D 视野预扫，支持在星彩尚未进入小地图前由 3D 视野率先发现，并在出现小地图信号后 1 帧极速确认。',
    bestFor: '台式机/高配环境、希望在远距离 3D 画面里第一时间捕获星彩奇波的玩家。',
    tradeoff:
      '基于 v3.2.2 零拷贝 ROI / 线程局部缓冲复用 / 早退优化，常态 3D 仅约 ~23.4 ms/s（~3.75 ms/帧，约 2.3% 单核 CPU）与 2.5~6.7 MB 复用缓冲（0 MB/s 堆抖动）。',
  },
};

function parseCliArgs(argv) {
  let variant = null;
  let exePath = null;
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg.startsWith('--variant=')) {
      variant = arg.slice('--variant='.length).trim();
    } else if (arg === '--variant' && i + 1 < argv.length) {
      variant = argv[++i].trim();
    } else if (arg.startsWith('--exe=')) {
      exePath = arg.slice('--exe='.length).trim();
    } else if (arg === '--exe' && i + 1 < argv.length) {
      exePath = argv[++i].trim();
    } else {
      throw new Error(
        `Unknown argument "${arg}". Usage: node tools/package-release.mjs [--variant=power-save|3d-first] [--exe=<path>]`,
      );
    }
  }
  if (variant !== null && !Object.prototype.hasOwnProperty.call(VARIANT_CONFIGS, variant)) {
    throw new Error(
      `Unsupported --variant="${variant}". Expected one of: ${Object.keys(VARIANT_CONFIGS).join(', ')}`,
    );
  }
  return {
    variantConfig: variant ? VARIANT_CONFIGS[variant] : null,
    exePath: exePath ? path.resolve(rootDir, exePath) : null,
  };
}

const { variantConfig, exePath: customExePath } = parseCliArgs(process.argv.slice(2));
const APP_VERSION = readSyncedVersion();
const RELEASE_NAME = variantConfig
  ? `星原探索地图-${APP_VERSION}-${variantConfig.folderSuffix}-Windows-x64`
  : `星原探索地图-${APP_VERSION}-Windows-x64`;
const releaseRoot = path.join(rootDir, 'release');
const stageDir = path.join(releaseRoot, RELEASE_NAME);
const zipPath = path.join(releaseRoot, `${RELEASE_NAME}.zip`);

const builtExe =
  customExePath ?? path.join(rootDir, 'src-tauri', 'target', 'release', 'starbond-atlas.exe');
const targetExe = path.join(stageDir, '星原探索地图.exe');
const srcAssetsDir = path.join(rootDir, 'src-tauri', 'resources', 'assets-3217420');
const dstAssetsDir = path.join(stageDir, 'assets-3217420');
const runtimeDir = path.join(stageDir, 'runtime');
const wv2Installer = path.join(runtimeDir, 'MicrosoftEdgeWebView2RuntimeInstallerX64.exe');
const WV2_OFFLINE_URL = 'https://go.microsoft.com/fwlink/?linkid=2124701';

function buildVariantReadmeBanner(cfg) {
  const otherLabel =
    cfg.id === 'power-save' ? '全时 3D 预扫版（3d-first）' : '省电按需 3D 版（power-save）';
  return [
    `> **当前整合包版本说明 · 星原探索地图 v${APP_VERSION}（${cfg.title}）**`,
    '>',
    `> - **运行模式**：\`world3dPrecheckMode = ${cfg.modeCode}\`（主界面顶栏「星彩雷达」按钮悬停可随时查看当前版本与性能备注）`,
    `> - **核心特点**：${cfg.summary}`,
    `> - **适用场景**：${cfg.bestFor}`,
    `> - **取舍与备注**：${cfg.tradeoff} 如需切换另一策略，可直接下载同版本的 **${otherLabel}**。`,
    '>',
    '> **实测性能对比（1920×1080 真实游戏帧 · `--release` · 6.25 Hz / 每 160ms 一帧）**',
    '>',
    '> | 版本变体 | 常态无星彩 3D 耗时 | 常态 3D 单核 CPU | 常驻 3D 复用缓冲 | 堆内存分配抖动 | 3D 先看到路径 | 相比旧版 v3.2.1 收益 |',
    '> | --- | --- | --- | --- | --- | --- | --- |',
    `> | **省电按需 3D 版（\`on_demand\`）**${cfg.id === 'power-save' ? ' ← 当前包' : ''} | \`0 ms/s\` | \`0%\` | \`0 MB\` | \`0 MB/s\` | 否（小地图先命中再开 3D） | 省 **~66.5 ms/s（~6.6% 单核 CPU）+ 42.4 MB/s 堆抖动**；较全时 3D 版再省 ~23.4 ms/s（~2.3% 单核 CPU）与 2.5~6.7 MB |`,
    `> | **全时 3D 预扫版（\`always_3d\`）**${cfg.id === '3d-first' ? ' ← 当前包' : ''} | \`~23.4 ms/s\`（~3.75 ms/帧） | \`~2.3%\` | \`2.5~6.7 MB\` | \`0 MB/s\` | 是（3D 先看到 + 1 帧小地图极速确认） | 较 v3.2.1 仍省约 **65% 3D 耗时 + 100% 堆抖动** |`,
    '> | 旧版 v3.2.1（基线） | `~66.5 ms/s` | `~6.6%` | 每次重分配 | `42.4 MB/s` | 是 | 基线版本 |',
    '',
    '---',
    '',
  ].join('\n');
}

function writeStageReadme() {
  const srcReadme = fs.readFileSync(path.join(rootDir, 'README.md'), 'utf8');
  const dstReadmePath = path.join(stageDir, 'README.md');
  if (!variantConfig) {
    fs.writeFileSync(dstReadmePath, srcReadme, 'utf8');
    return;
  }
  const content = `${buildVariantReadmeBanner(variantConfig)}${srcReadme}`;
  fs.writeFileSync(dstReadmePath, content, 'utf8');
  console.log(`[pack-release] Injected variant README banner (${variantConfig.id})`);
}

function findExistingWebView2Installer() {
  if (!fs.existsSync(releaseRoot)) return null;
  const resolvedStageDir = path.resolve(stageDir);
  const dirs = fs
    .readdirSync(releaseRoot, { withFileTypes: true })
    .filter((d) => d.isDirectory() && /^星原探索地图-.*-Windows-x64$/i.test(d.name))
    .map((d) => d.name)
    .sort()
    .reverse();
  for (const name of dirs) {
    if (path.resolve(releaseRoot, name) === resolvedStageDir) {
      continue;
    }
    const candidate = path.join(
      releaseRoot,
      name,
      'runtime',
      'MicrosoftEdgeWebView2RuntimeInstallerX64.exe',
    );
    if (
      candidate !== wv2Installer &&
      fs.existsSync(candidate) &&
      fs.statSync(candidate).size > 50 * 1024 * 1024
    ) {
      return candidate;
    }
  }
  return null;
}

function verifyBuiltExeVersion() {
  const peVersion = execFileSync(
    'powershell.exe',
    [
      '-NoProfile',
      '-Command',
      '(Get-Item -LiteralPath $env:STARBOND_EXE_PATH).VersionInfo.ProductVersion',
    ],
    {
      encoding: 'utf8',
      env: { ...process.env, STARBOND_EXE_PATH: builtExe },
    },
  ).trim();
  if (peVersion && peVersion !== APP_VERSION) {
    throw new Error(
      `Built EXE ProductVersion (${peVersion}) does not match manifests (${APP_VERSION}). Rebuild release binary first: cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol`,
    );
  }
  console.log(`[pack-release] Verified EXE version: ${peVersion || APP_VERSION} (${RELEASE_NAME})`);
}

function ensureWebView2Installer() {
  fs.mkdirSync(runtimeDir, { recursive: true });
  if (fs.existsSync(wv2Installer) && fs.statSync(wv2Installer).size > 50 * 1024 * 1024) {
    console.log(`[pack-release] Reusing cached WebView2 offline installer: ${wv2Installer}`);
    return;
  }
  const cached = findExistingWebView2Installer();
  if (cached) {
    console.log(`[pack-release] Reusing existing cached WebView2 offline installer: ${cached}`);
    fs.copyFileSync(cached, wv2Installer);
    return;
  }
  console.log('[pack-release] Downloading official Microsoft WebView2 x64 offline installer...');
  const tmpFile = `${wv2Installer}.download`;
  execFileSync(
    'curl.exe',
    ['-fSL', '--retry', '3', '--connect-timeout', '20', '-o', tmpFile, WV2_OFFLINE_URL],
    { stdio: 'inherit' },
  );
  fs.renameSync(tmpFile, wv2Installer);
}

function copyDirSync(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const srcPath = path.join(src, entry.name);
    const dstPath = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyDirSync(srcPath, dstPath);
    } else if (entry.isFile()) {
      fs.copyFileSync(srcPath, dstPath);
    }
  }
}

function syncAssets() {
  if (!fs.existsSync(path.join(srcAssetsDir, 'maps', 'catalog.json'))) {
    if (fs.existsSync(path.join(dstAssetsDir, 'maps', 'catalog.json'))) {
      console.log('[pack-release] Using existing staged assets-3217420.');
      return;
    }
    throw new Error(`Missing assets directory: ${srcAssetsDir}. Run "npm run pack-assets" first.`);
  }
  fs.rmSync(dstAssetsDir, { recursive: true, force: true });
  copyDirSync(srcAssetsDir, dstAssetsDir);
}

const STAGE_ALLOWLIST = new Set([
  '星原探索地图.exe',
  'README.md',
  'assets-3217420',
  'runtime',
]);

function cleanupStaleRunningPrev() {
  if (!fs.existsSync(releaseRoot)) {
    return;
  }
  for (const entry of fs.readdirSync(releaseRoot, { withFileTypes: true })) {
    if (!entry.isFile() || !/^_running_prev_.*\.exe$/i.test(entry.name)) {
      continue;
    }
    const fullPath = path.join(releaseRoot, entry.name);
    try {
      fs.rmSync(fullPath, { force: true });
      console.log(`[pack-release] Removed stale backup EXE: ${fullPath}`);
    } catch (err) {
      if (err && (err.code === 'EBUSY' || err.code === 'EPERM' || err.code === 'EACCES')) {
        console.log(`[pack-release] Skipping locked backup EXE: ${fullPath}`);
      } else {
        throw err;
      }
    }
  }
}

function cleanStageDir() {
  for (const entry of fs.readdirSync(stageDir, { withFileTypes: true })) {
    if (!STAGE_ALLOWLIST.has(entry.name)) {
      const strayPath = path.join(stageDir, entry.name);
      fs.rmSync(strayPath, { recursive: true, force: true });
      console.log(`[pack-release] Removed stray stage entry: ${strayPath}`);
    }
  }
  if (fs.existsSync(runtimeDir)) {
    for (const entry of fs.readdirSync(runtimeDir, { withFileTypes: true })) {
      if (entry.isFile() && entry.name.endsWith('.download')) {
        const dlPath = path.join(runtimeDir, entry.name);
        fs.rmSync(dlPath, { force: true });
        console.log(`[pack-release] Removed stale partial download: ${dlPath}`);
      }
    }
  }
}

function copyExeSafely(src, dst) {
  try {
    fs.copyFileSync(src, dst);
  } catch (err) {
    if (err && (err.code === 'EBUSY' || err.code === 'EPERM' || err.code === 'EACCES')) {
      const backup = path.join(releaseRoot, `_running_prev_${Date.now()}.exe`);
      fs.renameSync(dst, backup);
      fs.copyFileSync(src, dst);
      console.log(`[pack-release] Running EXE moved aside to ${backup}`);
      return;
    }
    throw err;
  }
}

function createZip() {
  if (fs.existsSync(zipPath)) {
    fs.rmSync(zipPath, { force: true });
  }
  const psScript = `
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$stageDir = [System.IO.Path]::GetFullPath($env:STARBOND_STAGE_DIR)
$zipPath  = [System.IO.Path]::GetFullPath($env:STARBOND_ZIP_PATH)
$rootName = [System.IO.Path]::GetFileName($stageDir)
$fs = [System.IO.File]::Open($zipPath, [System.IO.FileMode]::Create)
try {
  $zip = New-Object System.IO.Compression.ZipArchive($fs, [System.IO.Compression.ZipArchiveMode]::Create, $false, [System.Text.Encoding]::UTF8)
  try {
    Get-ChildItem -Path $stageDir -Recurse -File | ForEach-Object {
      $rel = $_.FullName.Substring($stageDir.Length + 1).Replace('\\', '/')
      $entryName = "$rootName/$rel"
      $ext = $_.Extension.ToLowerInvariant()
      $level = if ($rel.StartsWith('runtime/') -or $ext -in @('.png','.jpg','.jpeg','.webp','.zip')) {
        [System.IO.Compression.CompressionLevel]::NoCompression
      } else {
        [System.IO.Compression.CompressionLevel]::Optimal
      }
      [System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entryName, $level) | Out-Null
    }
  } finally {
    $zip.Dispose()
  }
} finally {
  $fs.Dispose()
}
`;
  execFileSync('powershell.exe', ['-NoProfile', '-Command', psScript], {
    stdio: 'inherit',
    env: {
      ...process.env,
      STARBOND_STAGE_DIR: stageDir,
      STARBOND_ZIP_PATH: zipPath,
    },
  });
}

function main() {
  if (!fs.existsSync(builtExe)) {
    throw new Error(`Release EXE not found at ${builtExe}. Build release first.`);
  }
  verifyBuiltExeVersion();
  cleanupStaleRunningPrev();
  fs.mkdirSync(stageDir, { recursive: true });
  copyExeSafely(builtExe, targetExe);
  writeStageReadme();
  syncAssets();
  ensureWebView2Installer();

  // Verify Microsoft Authenticode signature on the bundled WebView2 offline installer
  const sigStatus = execFileSync(
    'powershell.exe',
    [
      '-NoProfile',
      '-Command',
      '(Get-AuthenticodeSignature -LiteralPath $env:STARBOND_WV2_PATH).Status.ToString()',
    ],
    {
      encoding: 'utf8',
      env: { ...process.env, STARBOND_WV2_PATH: wv2Installer },
    },
  ).trim();
  if (sigStatus !== 'Valid') {
    throw new Error(`Bundled WebView2 installer signature invalid: ${sigStatus}`);
  }

  cleanStageDir();
  console.log('[pack-release] Creating portable zip archive...');
  createZip();
  const sizeMb = (fs.statSync(zipPath).size / (1024 * 1024)).toFixed(2);
  console.log(`[pack-release] Done: ${zipPath} (${sizeMb} MB)`);

  const pkgVersion = JSON.parse(
    fs.readFileSync(path.join(rootDir, 'package.json'), 'utf8'),
  ).version;
  const nsisDir = path.join(rootDir, 'src-tauri', 'target', 'release', 'bundle', 'nsis');
  if (!variantConfig && fs.existsSync(nsisDir)) {
    const setupFile = fs
      .readdirSync(nsisDir)
      .find((f) => f.includes(`_${pkgVersion}_`) && f.endsWith('-setup.exe'));
    if (setupFile) {
      const srcSetup = path.join(nsisDir, setupFile);
      if (fs.statSync(srcSetup).mtimeMs >= fs.statSync(builtExe).mtimeMs) {
        const dstSetup = path.join(releaseRoot, setupFile);
        fs.copyFileSync(srcSetup, dstSetup);
        const setupMb = (fs.statSync(dstSetup).size / (1024 * 1024)).toFixed(2);
        console.log(`[pack-release] Copied offline NSIS installer: ${dstSetup} (${setupMb} MB)`);
      } else {
        console.warn(
          `[pack-release] Warning: NSIS installer (${setupFile}) is older than built EXE; skipping copy.`,
        );
      }
    }
  }
}

main();
