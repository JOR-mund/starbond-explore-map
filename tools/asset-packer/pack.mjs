import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import zlib from 'node:zlib';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const PROJECT_ROOT = path.resolve(__dirname, '../..');

const DEFAULT_SOURCE_ROOT = 'D:\\CODEX\\蓝色星原 家园奇波推荐\\星原探索地图';
const SOURCE_ROOT = process.env.STARBOND_SOURCE_DIR || DEFAULT_SOURCE_ROOT;
const MAP_CACHE_DIR = path.join(SOURCE_ROOT, '地图数据', '3217420');
const SCENE_ROOT = path.join(SOURCE_ROOT, '奇遇地点资料');
const PROFILE_PATH = path.join(PROJECT_ROOT, 'assets', 'profiles', 'cn-pc-3217420.json');
const OUT_ROOT = path.join(PROJECT_ROOT, 'src-tauri', 'resources', 'assets-3217420');
const ICONS_OUT = path.join(PROJECT_ROOT, 'src-tauri', 'icons');

const BASE_URI = 'https://promilia.wiki/interactive-map/';
const VERSION = '3217420';
const MAP_IDS = ['tc-200000', 'tc-100000', 'tc-101000'];
const LANDING_PREFIX = 'world_borthpos.json:';

function sha256Hex(input) {
  return crypto.createHash('sha256').update(input).digest('hex').toUpperCase();
}

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true });
}

function readCachedAsset(urlOrRelative) {
  const fullUrl = urlOrRelative.startsWith('http')
    ? urlOrRelative
    : new URL(urlOrRelative, BASE_URI).href;
  const binPath = path.join(MAP_CACHE_DIR, `${sha256Hex(fullUrl)}.bin`);
  if (!fs.existsSync(binPath)) {
    throw new Error(`Missing cached asset for ${fullUrl} (${binPath})`);
  }
  return fs.readFileSync(binPath);
}

function writeJson(filePath, data) {
  ensureDir(path.dirname(filePath));
  fs.writeFileSync(filePath, JSON.stringify(data, null, 2), 'utf8');
}

function copyFile(src, dst) {
  ensureDir(path.dirname(dst));
  fs.copyFileSync(src, dst);
}

function featureFromPoint(type, label) {
  switch (type) {
    case 'puzzle':
    case 'puzzle_thunder':
    case 'puzzle_wind':
    case 'puzzle_water':
      return 'ChipoPuzzle';
    case 'challenge':
      return label === '挑战' || label === '探索挑战' ? 'ExplorationChallenge' : 'None';
    case 'umi':
      return 'Umi';
    case 'astraxiom':
      return 'Astraxiom';
    default:
      return 'None';
  }
}

function anchorIcon(id, type, name) {
  const isAnchor = type === 'teleport' || type === 'star_node';
  const isLanding = id.startsWith(LANDING_PREFIX);
  if (!isAnchor || isLanding) return 'None';
  if (type === 'star_node') return 'StarNode';
  return name.endsWith('简易节点') ? 'SimpleNode' : 'TeleportPortal';
}

function isUnrestrictedSpawn(branch) {
  const prob = branch?.probability;
  return (
    branch?.branch === 'default' &&
    prob != null &&
    Number(prob.day) === 100 &&
    Number(prob.night) === 100
  );
}

function parseOfficialPoints(mapDef, rawBytes, fixedChestIds, questConditions) {
  const text = rawBytes.toString('utf8').replace(/^\uFEFF/, '').trim();
  const match = text.match(/^\s*window\.TCMapData\.receive\("(?<id>tc-\d+)"\s*,\s*"(?<data>[A-Za-z0-9+/=]+)"\s*\);\s*$/);
  if (!match || match.groups.id !== mapDef.id) {
    throw new Error(`Invalid TCMapData wrapper for ${mapDef.id}`);
  }
  const gz = Buffer.from(match.groups.data, 'base64');
  const root = JSON.parse(zlib.gunzipSync(gz).toString('utf8').replace(/^\uFEFF/, ''));
  if (root.mapId !== mapDef.id || root.sourceVersion !== `CN-PC-${VERSION}`) {
    throw new Error(`Version mismatch in ${mapDef.id}`);
  }

  const entries = root.points || [];
  const poolControls = new Set(
    entries
      .map((p) => p?.randomPool?.controlPointId)
      .filter((id) => typeof id === 'string' && id.length > 0),
  );

  const result = [];
  for (const point of entries) {
    const id = point.id;
    const name = point.displayName || id;
    const x = Number(point.map.lng);
    const y = mapDef.height - Number(point.map.lat);
    if (!Number.isFinite(x) || !Number.isFinite(y) || x < 0 || y < 0 || x >= mapDef.width || y >= mapDef.height) {
      continue;
    }
    const keys = new Set([id]);
    for (const f of ['canonicalId', 'progressKey']) {
      if (typeof point[f] === 'string' && point[f]) keys.add(point[f]);
    }
    if (Array.isArray(point.progressAliases)) {
      for (const a of point.progressAliases) {
        if (typeof a === 'string' && a) keys.add(a);
      }
    }

    const type = point.markerType || '';
    const raw = point.raw || null;
    const isStory = raw && raw.isstory === 1;
    const capture = poolControls.has(id) || isStory ? null : point.capture || null;

    let chipoIds = [];
    let conditionalChipos = [];
    let storyCondition = null;
    if (capture && Array.isArray(capture.entries)) {
      const speciesEntries = capture.entries.filter((e) => e && typeof e.petId === 'string' && /^\d{6}$/.test(e.petId));
      chipoIds = [...new Set(speciesEntries.map((e) => e.petId))];
      const appearCond = raw && typeof raw.appearCond === 'string' ? raw.appearCond : null;
      const restricted = point.randomPool != null || Boolean(appearCond);
      if (restricted) {
        conditionalChipos = [...chipoIds];
      } else {
        conditionalChipos = chipoIds.filter((petId) => {
          const branches = speciesEntries
            .filter((e) => e.petId === petId)
            .flatMap((e) => (Array.isArray(e.branches) ? e.branches : []));
          return !branches.some(isUnrestrictedSpawn);
        });
      }
      if (appearCond && questConditions[appearCond]) {
        storyCondition = questConditions[appearCond];
      }
    }

    const categoryLabel = point.categoryLabel || '';
    let mapIcon = 'None';
    if (type === 'book' && categoryLabel === '阅读物') mapIcon = 'Reading';
    if (
      fixedChestIds.has(id) &&
      ((type === 'chest' && categoryLabel === '宝箱') ||
        (type === 'flower' && categoryLabel === '采集物' && name === '金质宝箱'))
    ) {
      mapIcon = 'FixedChest';
    }

    const feature = featureFromPoint(type, categoryLabel);
    const icon = mapIcon !== 'None' ? mapIcon : feature !== 'None' ? feature : anchorIcon(id, type, name);
    const expandId = raw && Number.isInteger(raw.expandId) && raw.expandId > 0 ? raw.expandId : null;
    const teleportLandingId = (type === 'star_node' || type === 'teleport') && expandId ? `${LANDING_PREFIX}${expandId}` : null;

    result.push({
      id,
      name,
      markerType: type,
      keys: [...keys],
      x: Math.round(x * 100) / 100,
      y: Math.round(y * 100) / 100,
      feature,
      icon,
      regionCounted: false,
      areaId: 0,
      teleportLandingId,
      chipoIds,
      conditionalChipos,
      storyCondition,
      sceneImage: null,
      landmark: null,
    });
  }
  return result;
}

function parseRegionData(mapDef, rawBytes) {
  const prefix = 'window.RegionExplorationData=';
  const wrapped = rawBytes.toString('utf8').replace(/^\uFEFF/, '').trim();
  if (!wrapped.startsWith(prefix) || !wrapped.endsWith(';')) {
    throw new Error('Invalid region-exploration-data.js wrapper');
  }
  const root = JSON.parse(wrapped.slice(prefix.length, -1));
  if (root.resourceVersion !== VERSION) {
    throw new Error(`Unexpected region-exploration resourceVersion: ${root.resourceVersion}`);
  }
  const mapAreas = root.maps?.[mapDef.id];
  if (!Array.isArray(mapAreas)) return { areas: [], points: [] };

  const areas = [];
  const points = [];
  const categoryMap = {
    puzzle: 'ChipoPuzzle',
    challenge: 'ExplorationChallenge',
    wumi: 'Umi',
    astral: 'Astraxiom',
  };

  for (const area of mapAreas) {
    const outline = (area.outline || []).map(([lat, lng]) => [
      Math.round(Number(lng) * 100) / 100,
      Math.round((mapDef.height - Number(lat)) * 100) / 100,
    ]);
    areas.push({
      id: area.id,
      name: area.name,
      outline,
    });
    for (const goal of area.goals || []) {
      const feature = categoryMap[goal.category];
      if (!feature) continue;
      for (const pin of goal.points || []) {
        const [lat, lng] = pin.map;
        const x = Number(lng);
        const y = mapDef.height - Number(lat);
        const keys = new Set([pin.id, goal.key]);
        if (Array.isArray(pin.completionKeys)) {
          for (const k of pin.completionKeys) keys.add(k);
        }
        points.push({
          id: pin.id,
          name: pin.name,
          markerType: goal.category,
          keys: [...keys],
          x: Math.round(x * 100) / 100,
          y: Math.round(y * 100) / 100,
          feature,
          icon: feature,
          regionCounted: true,
          areaId: area.id,
          teleportLandingId: null,
          chipoIds: [],
          conditionalChipos: [],
          storyCondition: null,
          sceneImage: null,
          landmark: null,
        });
      }
    }
  }
  return { areas, points };
}

function collectScenePhotos() {
  // Returns Map<mapId, Map<pointId, { srcPath, ext, landmark }>>
  const scenes = new Map([
    ['tc-100000', new Map()],
    ['tc-101000', new Map()],
    ['tc-200000', new Map()],
  ]);

  // 1. 新芽山谷 (BV1Fq1WzNE6h) - 299 cropped photos
  const nyCropDir = path.join(SCENE_ROOT, 'BV1Fq1WzNE6h', '奇遇地点裁剪');
  const nyManifestPath = path.join(nyCropDir, '裁剪清单.json');
  if (fs.existsSync(nyManifestPath)) {
    const ny = JSON.parse(fs.readFileSync(nyManifestPath, 'utf8').replace(/^\uFEFF/, ''));
    const map = scenes.get('tc-100000');
    for (const p of ny.points || []) {
      const srcPath = path.join(nyCropDir, p.file);
      if (p.mapPointId && fs.existsSync(srcPath)) {
        map.set(p.mapPointId, {
          srcPath,
          ext: path.extname(srcPath).toLowerCase() || '.jpg',
          landmark: p.landmark || null,
        });
      }
    }
  }

  // 2. 弗利斯城邦 (BV1oQ1tzgEHi) - 350 cropped photos
  const flsDir = path.join(SCENE_ROOT, 'BV1oQ1tzgEHi');
  const flsManifestPath = path.join(flsDir, '配图索引.json');
  if (fs.existsSync(flsManifestPath)) {
    const fls = JSON.parse(fs.readFileSync(flsManifestPath, 'utf8').replace(/^\uFEFF/, ''));
    const map = scenes.get('tc-101000');
    for (const p of fls.points || []) {
      if (!p.pointId || !p.crop) continue;
      const srcPath = path.join(flsDir, p.crop);
      if (fs.existsSync(srcPath) && !map.has(p.pointId)) {
        map.set(p.pointId, {
          srcPath,
          ext: path.extname(srcPath).toLowerCase() || '.png',
          landmark: p.landmark || null,
        });
      }
    }
  }

  // 3. 夏露露村 - 2 cropped photos
  const xllDir = path.join(SCENE_ROOT, '夏露露村');
  const xllManifestPath = path.join(xllDir, '乌咪点位记录.json');
  if (fs.existsSync(xllManifestPath)) {
    const xll = JSON.parse(fs.readFileSync(xllManifestPath, 'utf8').replace(/^\uFEFF/, ''));
    const map = scenes.get('tc-200000');
    for (const p of xll.points || []) {
      if (!p.pointId || !p.crop) continue;
      const srcPath = path.join(xllDir, p.crop);
      if (fs.existsSync(srcPath)) {
        map.set(p.pointId, {
          srcPath,
          ext: path.extname(srcPath).toLowerCase() || '.png',
          landmark: p.landmark || null,
        });
      }
    }
  }

  return scenes;
}

function main() {
  console.log(`[asset-packer] Source: ${SOURCE_ROOT}`);
  console.log(`[asset-packer] Output: ${OUT_ROOT}`);

  const profile = JSON.parse(fs.readFileSync(PROFILE_PATH, 'utf8'));
  const fixedChestIds = new Set(profile.fixedChestIds || []);
  const questConditions = profile.questGates?.conditions || {};

  // Clean output
  fs.rmSync(OUT_ROOT, { recursive: true, force: true });
  ensureDir(OUT_ROOT);

  // Copy profile
  copyFile(PROFILE_PATH, path.join(OUT_ROOT, 'profile.json'));

  // Copy app icons to src-tauri/icons
  ensureDir(ICONS_OUT);
  const icoSrc = path.join(SOURCE_ROOT, 'AppIcon.ico');
  const pngSrc = path.join(SOURCE_ROOT, 'UI设计', '软件图标-透明.png');
  if (fs.existsSync(icoSrc)) copyFile(icoSrc, path.join(ICONS_OUT, 'icon.ico'));
  if (fs.existsSync(pngSrc)) copyFile(pngSrc, path.join(ICONS_OUT, 'icon.png'));

  // 1. Parse map-config.json
  const mapConfig = JSON.parse(readCachedAsset('map-config.json').toString('utf8').replace(/^\uFEFF/, ''));
  const regionBytes = readCachedAsset('js/region-exploration-data.js');
  const sceneMap = collectScenePhotos();

  const catalog = [];
  let totalPoints = 0;
  let totalScenePhotosCopied = 0;

  for (const mapId of MAP_IDS) {
    const m = mapConfig.maps[mapId];
    const isVillage = mapId === 'tc-200000';
    const def = {
      id: mapId,
      name: m.name,
      width: m.width,
      height: m.height,
      minZoom: isVillage ? 0 : m.bwiki.minZoom,
      maxZoom: isVillage ? 0 : m.bwiki.maxZoom,
      tileUrl: isVillage ? null : m.bwiki.tileUrl,
      overviewImage: isVillage ? 'maps/overview/tc-200000.webp' : null,
      tileGrid: null,
    };

    if (isVillage) {
      const webpBytes = readCachedAsset(m.image);
      const outPath = path.join(OUT_ROOT, 'maps', 'overview', 'tc-200000.webp');
      ensureDir(path.dirname(outPath));
      fs.writeFileSync(outPath, webpBytes);
    } else {
      const z = def.minZoom;
      const units = 256 * Math.pow(2, 7 - z);
      const left = Math.floor((0 - def.width / 2) / units);
      const right = Math.floor((def.width - 1 - def.width / 2) / units);
      const top = Math.floor((0 - def.height / 2) / units);
      const bottom = Math.floor((def.height - 1 - def.height / 2) / units);
      def.tileGrid = { zoom: z, left, right, top, bottom };

      for (let ty = top; ty <= bottom; ty++) {
        for (let tx = left; tx <= right; tx++) {
          const tileUrl = def.tileUrl
            .replace('{x}', String(tx))
            .replace('{y}', String(ty))
            .replace('{z}', String(z));
          const tileBytes = readCachedAsset(tileUrl);
          const outTile = path.join(OUT_ROOT, 'maps', 'tiles', mapId, String(z), `${tx}_${ty}.png`);
          ensureDir(path.dirname(outTile));
          fs.writeFileSync(outTile, tileBytes);
        }
      }
    }

    // Parse official points & merge region exploration data
    const officialPoints = parseOfficialPoints(
      def,
      readCachedAsset(m.officialData.url),
      fixedChestIds,
      questConditions,
    );

    let mergedPoints = officialPoints;
    let areas = [];

    if (!isVillage) {
      const region = parseRegionData(def, regionBytes);
      areas = region.areas;
      const regionIds = new Set(region.points.map((p) => p.id));
      const officialById = new Map();
      for (const p of officialPoints) {
        if (!officialById.has(p.id)) officialById.set(p.id, []);
        officialById.get(p.id).push(p);
      }

      const combined = [];
      for (const p of officialPoints) {
        if (regionIds.has(p.id)) continue;
        if (p.feature !== 'None') {
          // Non-region-counted exploration duplicate downgraded to base point
          combined.push({ ...p, feature: 'None', icon: anchorIcon(p.id, p.markerType, p.name) });
        } else {
          combined.push(p);
        }
      }
      for (const rp of region.points) {
        const originals = officialById.get(rp.id) || [];
        const first = originals[0];
        if (!first) {
          combined.push(rp);
        } else {
          const allKeys = new Set([...rp.keys, ...originals.flatMap((o) => o.keys)]);
          combined.push({
            ...rp,
            markerType: first.markerType,
            keys: [...allKeys],
            teleportLandingId: first.teleportLandingId,
            chipoIds: first.chipoIds,
            conditionalChipos: first.conditionalChipos,
            storyCondition: first.storyCondition,
          });
        }
      }
      mergedPoints = combined;
    }

    // Attach scene photos & landmark descriptions
    const mapScenes = sceneMap.get(mapId) || new Map();
    const attachedKeys = new Set();
    let attachedForMap = 0;

    for (const p of mergedPoints) {
      let scene = mapScenes.get(p.id);
      if (!scene) {
        for (const k of p.keys) {
          if (mapScenes.has(k)) {
            scene = mapScenes.get(k);
            break;
          }
        }
      }
      if (scene) {
        const fileHash = sha256Hex(p.id).slice(0, 16);
        const relScene = `scenes/${mapId}/${fileHash}${scene.ext}`;
        if (!attachedKeys.has(relScene)) {
          copyFile(scene.srcPath, path.join(OUT_ROOT, relScene));
          attachedKeys.add(relScene);
          totalScenePhotosCopied++;
        }
        p.sceneImage = relScene;
        p.landmark = scene.landmark;
        attachedForMap++;
      }
    }

    writeJson(path.join(OUT_ROOT, 'maps', `${mapId}.json`), {
      map: def,
      areas,
      points: mergedPoints,
    });

    totalPoints += mergedPoints.length;
    catalog.push(def);
    console.log(
      `  [map] ${mapId} (${def.name}): ${mergedPoints.length} points, ${areas.length} subregions, ${attachedForMap} scene photos`,
    );
  }

  writeJson(path.join(OUT_ROOT, 'maps', 'catalog.json'), {
    packageVersion: VERSION,
    maps: catalog,
  });

  // 2. Copy pin icons (including blue teleport variants)
  const pinIcons = [
    'kibo-puzzle',
    'challenge',
    'wumi',
    'astraxiom',
    'teleport-star',
    'teleport-simple',
    'teleport-portal',
  ];
  for (const name of pinIcons) {
    const bytes = readCachedAsset(`assets/game-map-icons/pins/${name}.png`);
    const dst = path.join(OUT_ROOT, 'icons', `${name}.png`);
    ensureDir(path.dirname(dst));
    fs.writeFileSync(dst, bytes);
  }
  for (const blue of ['teleport-star-blue.png', 'teleport-simple-blue.png']) {
    const src = path.join(MAP_CACHE_DIR, blue);
    if (fs.existsSync(src)) copyFile(src, path.join(OUT_ROOT, 'icons', blue));
  }

  // 3. Chipo catalog, area roster, and portrait atlas
  const chipoCatalog = JSON.parse(
    fs.readFileSync(path.join(MAP_CACHE_DIR, 'chipo-catalog.json'), 'utf8').replace(/^\uFEFF/, ''),
  );
  const chipoRoster = JSON.parse(
    fs.readFileSync(path.join(MAP_CACHE_DIR, 'chipo-area-roster.json'), 'utf8').replace(/^\uFEFF/, ''),
  );
  const portraitIds = fs
    .readFileSync(path.join(MAP_CACHE_DIR, 'chipo-portraits.txt'), 'utf8')
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);

  const portraitIndex = {};
  const CELL = 80;
  const COLS = 12;
  portraitIds.forEach((id, i) => {
    portraitIndex[id] = { x: (i % COLS) * CELL, y: Math.floor(i / COLS) * CELL, w: CELL, h: CELL };
  });

  const enrichedItems = (chipoCatalog.items || [])
    .map((item) => ({
      ...item,
      portrait: portraitIndex[item.id] || null,
    }))
    .sort((a, b) => {
      const na = parseInt(a.number.replace(/[ABC]$/, ''), 10);
      const nb = parseInt(b.number.replace(/[ABC]$/, ''), 10);
      return na !== nb ? na - nb : a.number.localeCompare(b.number);
    });

  writeJson(path.join(OUT_ROOT, 'chipo', 'catalog.json'), {
    packageVersion: VERSION,
    spriteSheet: 'chipo/portraits.png',
    cellSize: CELL,
    columns: COLS,
    items: enrichedItems,
  });
  writeJson(path.join(OUT_ROOT, 'chipo', 'area-roster.json'), chipoRoster);
  copyFile(path.join(MAP_CACHE_DIR, 'chipo-portraits.png'), path.join(OUT_ROOT, 'chipo', 'portraits.png'));

  // 4. Write manifest
  const manifest = {
    schemaVersion: 'starbond-assets/2',
    packageVersion: VERSION,
    generatedAt: new Date().toISOString(),
    stats: {
      maps: catalog.length,
      points: totalPoints,
      chipos: enrichedItems.length,
      portraits: portraitIds.length,
      scenePhotos: totalScenePhotosCopied,
    },
  };
  writeJson(path.join(OUT_ROOT, 'manifest.json'), manifest);
  console.log('[asset-packer] Done!', JSON.stringify(manifest.stats));
}

main();
