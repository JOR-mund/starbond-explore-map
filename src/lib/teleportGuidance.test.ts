import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  buildRouteSegmentTeleportHint,
  computeSmartTeleportHint,
  DEFAULT_MAP_SCALES,
  FALLBACK_UNITS_PER_METER,
  findNearestPlayableTeleport,
  getPlayableTeleportNodes,
  resolveUnitsPerMeter,
  VERIFIED_BORDER_PORTAL_IDS,
} from '@/lib/teleportGuidance';
import type {
  MapDataset,
  MapPoint,
  PresetRouteDetail,
  TrackingTelemetry,
} from '@/types/atlas';

function makePoint(overrides: Partial<MapPoint>): MapPoint {
  return {
    id: 'p1',
    name: '测试点',
    markerType: 'node',
    keys: ['p1'],
    x: 1000,
    y: 1000,
    feature: 'None',
    icon: 'None',
    regionCounted: false,
    areaId: 0,
    teleportLandingId: null,
    chipoIds: [],
    conditionalChipos: [],
    storyCondition: null,
    sceneImage: null,
    landmark: null,
    ...overrides,
  };
}

function makeDataset(points: MapPoint[], mapId = 'tc-100000', name = '新芽山谷'): MapDataset {
  return {
    map: {
      id: mapId,
      name,
      width: 8192,
      height: 8192,
      minZoom: 4,
      maxZoom: 8,
      tileUrl: null,
      overviewImage: null,
      tileGrid: null,
    },
    areas: [],
    points,
  };
}

function makeTelemetry(overrides?: Partial<TrackingTelemetry>): TrackingTelemetry {
  return {
    connected: true,
    gameStatus: '已连接',
    trackingActive: true,
    isFresh: true,
    isLoadingScreen: false,
    mapId: 'tc-100000',
    x: 1000,
    y: 1000,
    heading: 0,
    miniScale: 2.27,
    matchScore: 0.95,
    statusText: '实时定位',
    activeAnchorName: null,
    activeAccountHash: 'acc1',
    accountVerified: true,
    ...overrides,
  };
}

describe('teleportGuidance', () => {
  it('resolves map unitsPerMeter scales with exact defaults and fallback', () => {
    expect(DEFAULT_MAP_SCALES['tc-100000']).toBeCloseTo(3.900952, 6);
    expect(DEFAULT_MAP_SCALES['tc-101000']).toBeCloseTo(3.2768, 6);
    expect(resolveUnitsPerMeter('tc-100000')).toBeCloseTo(3.900952, 6);
    expect(resolveUnitsPerMeter('tc-101000')).toBeCloseTo(3.2768, 6);
    expect(resolveUnitsPerMeter('tc-200000')).toBe(FALLBACK_UNITS_PER_METER);
    expect(resolveUnitsPerMeter('tc-100000', 4.2)).toBe(4.2);
    expect(resolveUnitsPerMeter('tc-100000', 0)).toBeCloseTo(3.900952, 6);
    expect(resolveUnitsPerMeter('tc-100000', Number.NaN)).toBeCloseTo(3.900952, 6);
  });

  it('strictly filters playable teleports, resolves distinct landingPos, includes 3 border portals, and excludes world_borthpos', () => {
    const landingA = makePoint({
      id: 'world_borthpos.json:10050',
      name: '落点 10050',
      x: 3194.8,
      y: 6311.2,
    });
    const starValid = makePoint({
      id: 'worldmap_100.json:200128',
      name: '狼嚎平原·星脉节点',
      icon: 'StarNode',
      x: 3166.3,
      y: 6275.9,
      teleportLandingId: 'world_borthpos.json:10050',
    });
    const simpleValidNoTarget = makePoint({
      id: 'worldmap_100.json:201075',
      name: '沐风小径·简易节点',
      icon: 'SimpleNode',
      x: 4455.6,
      y: 5230.0,
      teleportLandingId: 'world_borthpos.json:missing',
    });
    const starWithoutLanding = makePoint({
      id: 'worldmap_100.json:999999',
      name: '未解锁假节点',
      icon: 'StarNode',
      x: 500,
      y: 500,
      teleportLandingId: null,
    });
    const unwhitelistedPortal = makePoint({
      id: 'worldmap_100.json:888888',
      name: '副本入口门',
      icon: 'TeleportPortal',
      x: 600,
      y: 600,
      teleportLandingId: null,
    });
    const whitelistedBorder1 = makePoint({
      id: 'worldmap_100.json:201035',
      name: '传送点',
      icon: 'TeleportPortal',
      x: 5183,
      y: 6591.8,
      teleportLandingId: null,
    });
    const whitelistedBorder2 = makePoint({
      id: 'worldmap_100.json:201067',
      name: '夏露露村',
      icon: 'StarNode',
      x: 3567,
      y: 7891.2,
      teleportLandingId: null,
    });
    const rawRespawnWithStarIcon = makePoint({
      id: 'world_borthpos.json:10099',
      name: '复活点',
      icon: 'StarNode',
      x: 100,
      y: 100,
      teleportLandingId: 'world_borthpos.json:10050',
    });

    const ds = makeDataset([
      landingA,
      starValid,
      simpleValidNoTarget,
      starWithoutLanding,
      unwhitelistedPortal,
      whitelistedBorder1,
      whitelistedBorder2,
      rawRespawnWithStarIcon,
    ]);

    const nodes = getPlayableTeleportNodes(ds);
    expect(nodes.map((n) => n.id)).toEqual([
      'worldmap_100.json:200128',
      'worldmap_100.json:201075',
      'worldmap_100.json:201035',
      'worldmap_100.json:201067',
    ]);

    // Distinct facility vs landing pos when landing point exists
    expect(nodes[0].facilityPos).toEqual([3166.3, 6275.9]);
    expect(nodes[0].landingPos).toEqual([3194.8, 6311.2]);
    // Falls back to facilityPos if landing point id missing or null (whitelisted border portal)
    expect(nodes[1].landingPos).toEqual([4455.6, 5230.0]);
    expect(nodes[2].landingPos).toEqual([5183, 6591.8]);
    expect(nodes.every((n) => !n.id.startsWith('world_borthpos.json:'))).toBe(true);
  });

  it('matches all verified playable teleports on real bundled tc-100000 and tc-101000 datasets', () => {
    const assetsDir = path.resolve(process.cwd(), 'src-tauri/resources/assets-3217420/maps');
    const ds100 = JSON.parse(fs.readFileSync(path.join(assetsDir, 'tc-100000.json'), 'utf8')) as MapDataset;
    const ds101 = JSON.parse(fs.readFileSync(path.join(assetsDir, 'tc-101000.json'), 'utf8')) as MapDataset;

    const nodes100 = getPlayableTeleportNodes(ds100);
    const nodes101 = getPlayableTeleportNodes(ds101);

    expect(nodes100.length).toBe(14);
    expect(nodes101.length).toBe(14);
    expect(nodes100.some((n) => n.id === 'worldmap_100.json:201035')).toBe(true);
    expect(nodes100.some((n) => n.id === 'worldmap_100.json:201067')).toBe(true);
    expect(nodes101.some((n) => n.id === 'worldmap_101.json:200369')).toBe(true);
    expect(VERIFIED_BORDER_PORTAL_IDS.size).toBe(3);
    expect([...nodes100, ...nodes101].every((n) => !n.id.startsWith('world_borthpos.json:'))).toBe(
      true,
    );
  });

  it('computes cross-map and same-map smart teleport hints with exact 260m & 110m thresholds', () => {
    // Use unitsPerMeter = 1 for crisp exact meter arithmetic
    const tpLanding = makePoint({
      id: 'world_borthpos.json:lp1',
      x: 520,
      y: 0,
    });
    const tpNode = makePoint({
      id: 'worldmap_100.json:tp1',
      name: '倚风林地·星脉节点',
      icon: 'StarNode',
      x: 500,
      y: 0,
      teleportLandingId: 'world_borthpos.json:lp1',
    });
    const ds = makeDataset([tpLanding, tpNode], 'tc-100000', '新芽山谷');

    // 1. Cross-map when telemetry.isFresh === true -> returns cross_map hint
    const crossHint = computeSmartTeleportHint({
      targetPos: [600, 0],
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-101000', x: 100, y: 100, isFresh: true }),
      unitsPerMeter: 1,
    });
    expect(crossHint).toEqual({
      reason: 'cross_map',
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      isCrossMap: true,
      teleportId: 'worldmap_100.json:tp1',
      teleportName: '倚风林地·星脉节点',
      facilityPos: [500, 0],
      landingPos: [520, 0],
      entryLineTo: [600, 0],
      directDistMeters: null,
      afterTeleportDistMeters: 80,
      headline: '切图【新芽山谷】→ 传送【倚风林地·星脉节点】',
    });

    // Cross-map with stale telemetry (isFresh === false) -> does NOT trigger cross_map nag
    const staleCrossHint = computeSmartTeleportHint({
      targetPos: [600, 0],
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-101000', x: 100, y: 100, isFresh: false }),
      unitsPerMeter: 1,
    });
    expect(staleCrossHint).toBeNull();

    // 2. Same-map faster teleport: direct = 400m (>= 260), afterTeleport from landing(520,0) to (600,0) = 80m -> saves 320m (> 110)
    const fasterHint = computeSmartTeleportHint({
      targetPos: [600, 0],
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-100000', x: 200, y: 0 }),
      unitsPerMeter: 1,
    });
    expect(fasterHint).toEqual({
      reason: 'faster_teleport',
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      isCrossMap: false,
      teleportId: 'worldmap_100.json:tp1',
      teleportName: '倚风林地·星脉节点',
      facilityPos: [500, 0],
      landingPos: [520, 0],
      entryLineTo: [600, 0],
      directDistMeters: 400,
      afterTeleportDistMeters: 80,
      headline: '推荐传送 → 倚风林地·星脉节点（省 320m）',
    });

    // 3. Direct distance < 260m (250m) -> null even if teleport is right next to target
    const closeEnough = computeSmartTeleportHint({
      targetPos: [600, 0],
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-100000', x: 350, y: 0 }),
      unitsPerMeter: 1,
    });
    expect(closeEnough).toBeNull();

    // 4. Direct >= 260m (280m) but afterTeleport = 180m -> saves only 100m (not > 110m) -> null
    const lowSavings = computeSmartTeleportHint({
      targetPos: [700, 0],
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-100000', x: 420, y: 0 }),
      unitsPerMeter: 1,
    });
    expect(lowSavings).toBeNull();

    expect(findNearestPlayableTeleport(ds, [600, 0])?.distUnits).toBe(80);
  });

  it('builds route segment teleport hints with same-map, cross-map, and dataset landing fallback', () => {
    const tpLanding = makePoint({
      id: 'world_borthpos.json:10051',
      x: 5198.2,
      y: 5243.2,
    });
    const tpNode = makePoint({
      id: 'worldmap_100.json:200129',
      name: '倚风林地·星脉节点',
      icon: 'StarNode',
      x: 5202.9,
      y: 5281.7,
      teleportLandingId: 'world_borthpos.json:10051',
    });
    const ds = makeDataset([tpLanding, tpNode], 'tc-100000', '新芽山谷');

    const route: PresetRouteDetail = {
      schemaVersion: 'starbond-route-detail/1',
      id: 'xysg-test',
      mapId: 'tc-100000',
      category: 'egg_thief',
      completionMode: 'interact_waypoints',
      name: '新芽测试',
      shortDesc: '测试路线',
      unitsPerMeter: 3.900952,
      distanceMeters: 200,
      estimatedMinutes: 1,
      segments: [
        {
          id: 'seg-01',
          index: 1,
          label: '倚风林地·东南蛋点',
          startTeleportId: 'worldmap_100.json:200129',
          startTeleportName: '倚风林地·星脉节点',
          startTeleportPos: [5202.9, 5281.7],
          // Omit startTeleportLandingPos to test dataset cross-check fallback
          startTeleportLandingPos: null,
          distanceMeters: 88,
          points: [
            [5198.2, 5243.2],
            [5238.4, 5583.3],
          ],
          targetPointIds: ['worldmap_100.json:4800018'],
          tips: '测试提示',
        },
        {
          id: 'seg-02',
          index: 2,
          label: '第二段',
          startTeleportId: 'worldmap_100.json:200129',
          startTeleportName: '倚风林地·星脉节点',
          startTeleportPos: [5202.9, 5281.7],
          startTeleportLandingPos: [5198.2, 5243.2],
          distanceMeters: 112,
          points: [
            [5198.2, 5243.2],
            [5600, 5243.2],
          ],
        },
      ],
    };

    const sameMapHint = buildRouteSegmentTeleportHint({
      route,
      segment: route.segments[0],
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-100000', x: 4000, y: 5000, isFresh: true }),
    });
    expect(sameMapHint.reason).toBe('route_start');
    expect(sameMapHint.isCrossMap).toBe(false);
    expect(sameMapHint.facilityPos).toEqual([5202.9, 5281.7]);
    expect(sameMapHint.landingPos).toEqual([5198.2, 5243.2]);
    expect(sameMapHint.entryLineTo).toEqual([5198.2, 5243.2]);
    expect(sameMapHint.headline).toBe('传送 → 倚风林地·星脉节点（第 1/2 段）');

    const crossMapHint = buildRouteSegmentTeleportHint({
      route,
      segment: route.segments[0],
      targetMapName: '新芽山谷',
      dataset: ds,
      telemetry: makeTelemetry({ mapId: 'tc-101000', x: 3000, y: 3000, isFresh: true }),
    });
    expect(crossMapHint.isCrossMap).toBe(true);
    expect(crossMapHint.headline).toBe('切图【新芽山谷】→ 传送【倚风林地·星脉节点】（第 1/2 段）');
    expect(crossMapHint.directDistMeters).toBeNull();
  });

  it('caches getPlayableTeleportNodes per dataset.points via WeakMap without allowing caller mutation', () => {
    const landingA = makePoint({
      id: 'world_borthpos.json:lp-a',
      x: 1020,
      y: 2020,
    });
    const nodeA = makePoint({
      id: 'worldmap_100.json:tp-a',
      name: '星脉节点 A',
      icon: 'StarNode',
      x: 1000,
      y: 2000,
      teleportLandingId: 'world_borthpos.json:lp-a',
    });
    const nodeB = makePoint({
      id: 'worldmap_100.json:tp-b',
      name: '星脉节点 B',
      icon: 'SimpleNode',
      x: 3000,
      y: 4000,
      teleportLandingId: 'world_borthpos.json:lp-a',
    });

    const ds = makeDataset([landingA, nodeA]);
    const first = getPlayableTeleportNodes(ds);
    const second = getPlayableTeleportNodes(ds);
    expect(first).toHaveLength(1);
    expect(second).toHaveLength(1);
    // Cache hit reuses cached TeleportNodeInfo element objects
    expect(second[0]).toBe(first[0]);
    // Returning a shallow copy shields the cache from caller array mutations
    expect(second).not.toBe(first);
    first.pop();
    expect(getPlayableTeleportNodes(ds)).toHaveLength(1);

    // Passing a new dataset object with a fresh points array recomputes accurately
    const updatedDs: MapDataset = { ...ds, points: [landingA, nodeA, nodeB] };
    const updated = getPlayableTeleportNodes(updatedDs);
    expect(updated.map((n) => n.id)).toEqual([
      'worldmap_100.json:tp-a',
      'worldmap_100.json:tp-b',
    ]);
  });
});
