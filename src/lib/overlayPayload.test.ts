import { afterEach, describe, expect, it, vi } from 'vitest';
import { atlasApi, resolveLocalFileSrc } from '@/lib/ipc';
import {
  buildOverlayChipoQuickList,
  buildOverlayHudPayload,
  buildOverlayMarkers,
  computeOverlayDistance,
  formatChipoStarbondLabel,
  resolveOverlaySceneImage,
  resolveOverlayTelemetry,
} from '@/lib/overlayPayload';
import { useAtlasStore } from '@/stores/atlasStore';
import {
  ENCOUNTER_META,
  setAssetBaseUrl,
  type AutomationProgressEvent,
  type ChipoCatalogFile,
  type ChipoSpecies,
  type EffectiveChipoProgress,
  type EncounterKind,
  type ExplorationArea,
  type MapDataset,
  type MapPoint,
  type PointProgressRecord,
  type TrackingTelemetry,
} from '@/types/atlas';

const AREA_A: ExplorationArea = {
  id: 100001,
  name: '倚风林地',
  outline: [
    [0, 0],
    [1000, 0],
    [1000, 1000],
    [0, 1000],
  ],
};

const DEFAULT_KINDS: Record<EncounterKind, boolean> = {
  ChipoPuzzle: true,
  ExplorationChallenge: true,
  Umi: true,
  Astraxiom: true,
  FixedChest: false,
  Reading: false,
};

function makePoint(overrides: Partial<MapPoint>): MapPoint {
  return {
    id: 'p1',
    name: '测试奇遇',
    markerType: 'puzzle',
    keys: ['p1'],
    x: 200,
    y: 200,
    feature: 'ChipoPuzzle',
    icon: 'ChipoPuzzle',
    regionCounted: true,
    areaId: AREA_A.id,
    teleportLandingId: null,
    chipoIds: [],
    conditionalChipos: [],
    storyCondition: null,
    sceneImage: null,
    landmark: null,
    ...overrides,
  };
}

function makeProgress(overrides: Partial<PointProgressRecord>): PointProgressRecord {
  return {
    mapId: 'tc-100000',
    pointKey: 'p1',
    status: 'manual',
    ignoreAutoComplete: false,
    isAerial: false,
    customLabel: null,
    customX: null,
    customY: null,
    customAngle: null,
    customScale: null,
    customTemplateB64: null,
    updatedAt: 1,
    ...overrides,
  };
}

function makeDataset(points: MapPoint[], overrides?: Partial<MapDataset['map']>): MapDataset {
  return {
    map: {
      id: 'tc-100000',
      name: '新芽山谷',
      width: 8192,
      height: 8192,
      minZoom: 4,
      maxZoom: 8,
      tileUrl: 'https://example.com/{z}/tile-{x}_{y}.png',
      overviewImage: null,
      tileGrid: { zoom: 4, left: -2, right: 1, top: -2, bottom: 1 },
      ...overrides,
    },
    areas: [AREA_A],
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
    x: 250,
    y: 250,
    heading: 0.5,
    miniScale: 2.27,
    matchScore: 0.95,
    statusText: '实时定位中',
    activeAnchorName: null,
    activeAccountHash: 'uid_1',
    accountVerified: true,
    ...overrides,
  };
}

afterEach(() => {
  setAssetBaseUrl('/assets-3217420');
  vi.restoreAllMocks();
});

describe('overlayPayload pure builders', () => {
  it('filters Explore mode encounters by kind, area, completion, aerial flag, and keeps teleports', () => {
    const pActivePuzzle = makePoint({
      id: 'puzzle-1',
      x: 210,
      y: 210,
      feature: 'ChipoPuzzle',
      icon: 'ChipoPuzzle',
      areaId: AREA_A.id,
    });
    const pDonePuzzle = makePoint({
      id: 'puzzle-done',
      keys: ['alias-done'],
      x: 220,
      y: 220,
      feature: 'ChipoPuzzle',
      icon: 'ChipoPuzzle',
      areaId: AREA_A.id,
    });
    const pOtherArea = makePoint({
      id: 'umi-other',
      x: 230,
      y: 230,
      feature: 'Umi',
      icon: 'Umi',
      areaId: 999999,
    });
    const pChestInside = makePoint({
      id: 'chest-in',
      x: 300,
      y: 300,
      feature: 'None',
      icon: 'FixedChest',
      areaId: 0,
    });
    const pChestOutside = makePoint({
      id: 'chest-out',
      x: 1500,
      y: 1500,
      feature: 'None',
      icon: 'FixedChest',
      areaId: AREA_A.id,
    });
    const pTeleport = makePoint({
      id: 'tp-1',
      x: 400,
      y: 400,
      feature: 'StarNode',
      icon: 'StarNode',
      areaId: AREA_A.id,
    });

    const dataset = makeDataset([
      pActivePuzzle,
      pDonePuzzle,
      pOtherArea,
      pChestInside,
      pChestOutside,
      pTeleport,
    ]);
    const pointProgress: Record<string, PointProgressRecord> = {
      'alias-done': makeProgress({ pointKey: 'alias-done', status: 'automatic' }),
      'puzzle-1': makeProgress({ pointKey: 'puzzle-1', status: 'uncompleted', isAerial: true }),
    };

    const res = buildOverlayMarkers({
      dataset,
      pointProgress,
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: { ...DEFAULT_KINDS, FixedChest: true },
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: pActivePuzzle,
      playerX: 200,
      playerY: 200,
    });

    // puzzle-1 and chest-in are active encounters; tp-1 is teleport (excluded from remainingCount)
    expect(res.remainingCount).toBe(2);
    expect(res.markers.map((m) => m.id).sort()).toEqual(['chest-in', 'puzzle-1', 'tp-1']);

    const puzzleMarker = res.markers.find((m) => m.id === 'puzzle-1');
    expect(puzzleMarker).toMatchObject({
      kind: 'ChipoPuzzle',
      color: ENCOUNTER_META.ChipoPuzzle.color,
      isTarget: true,
      isAerial: true,
    });
    const tpMarker = res.markers.find((m) => m.id === 'tp-1');
    expect(tpMarker).toMatchObject({
      kind: 'Teleport',
      color: '#38bdf8',
      isTarget: false,
    });

    // When onlyAerial is enabled, non-aerial chest-in is excluded
    const aerialRes = buildOverlayMarkers({
      dataset,
      pointProgress,
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: { ...DEFAULT_KINDS, FixedChest: true },
      activeArea: AREA_A,
      onlyAerial: true,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: pActivePuzzle,
      playerX: 200,
      playerY: 200,
    });
    expect(aerialRes.remainingCount).toBe(1);
    expect(aerialRes.markers.map((m) => m.id).sort()).toEqual(['puzzle-1', 'tp-1']);
  });

  it('builds Chipo spawn markers with conditional colors, completed route filtering, and area fallback', () => {
    const species: ChipoSpecies = {
      id: '500023',
      number: 'NO.12',
      name: '苗鸡',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: null,
    };

    const spNormal = makePoint({
      id: 'sp-normal',
      x: 150,
      y: 150,
      chipoIds: ['500023'],
      conditionalChipos: [],
    });
    const spDone = makePoint({
      id: 'sp-done',
      x: 180,
      y: 180,
      chipoIds: ['500023'],
    });
    const spCond = makePoint({
      id: 'sp-cond',
      x: 260,
      y: 260,
      chipoIds: ['500023'],
      conditionalChipos: ['500023'],
    });
    const spOutside = makePoint({
      id: 'sp-outside',
      x: 2200,
      y: 2200,
      chipoIds: ['500023'],
    });
    const tp = makePoint({
      id: 'tp-portal',
      x: 300,
      y: 300,
      feature: 'TeleportPortal',
      icon: 'TeleportPortal',
    });

    const dataset = makeDataset([spNormal, spDone, spCond, spOutside, tp]);

    const res = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: true,
      navSection: 'chipo',
      enabledKinds: DEFAULT_KINDS,
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: species,
      chipoAllRegions: false,
      chipoCompletedRoutes: { 'tc-100000:500023': ['sp-done'] },
      activeTarget: spNormal,
      playerX: 160,
      playerY: 160,
    });

    expect(res.remainingCount).toBe(2);
    expect(res.markers.map((m) => m.id).sort()).toEqual(['sp-cond', 'sp-normal', 'tp-portal']);
    expect(res.markers.find((m) => m.id === 'sp-normal')).toMatchObject({
      kind: 'ChipoSpawn',
      color: '#f59e0b',
      isConditional: false,
      isTarget: true,
    });
    expect(res.markers.find((m) => m.id === 'sp-cond')).toMatchObject({
      kind: 'ChipoSpawn',
      color: '#a78bfa',
      isConditional: true,
      isTarget: false,
    });

    // Favorites section ignores activeArea and includes sp-outside
    const favRes = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: true,
      navSection: 'favorites',
      enabledKinds: DEFAULT_KINDS,
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: species,
      chipoAllRegions: false,
      chipoCompletedRoutes: { 'tc-100000:500023': ['sp-done'] },
      activeTarget: spNormal,
      playerX: 160,
      playerY: 160,
    });
    expect(favRes.remainingCount).toBe(3);
    expect(favRes.markers.map((m) => m.id)).toContain('sp-outside');
  });

  it('prioritizes customImages over default target.sceneImage in resolveOverlaySceneImage', () => {
    setAssetBaseUrl('/assets-3217420');
    const pt = makePoint({
      id: 'p-photo',
      sceneImage: 'scenes/tc-100000/default.jpg',
    });

    expect(resolveOverlaySceneImage(null, { 'p-photo': 'https://custom.local/pic.png' })).toBeNull();
    expect(
      resolveOverlaySceneImage(pt, { 'p-photo': 'https://custom.local/pic.png' }),
    ).toBe('https://custom.local/pic.png');
    expect(resolveOverlaySceneImage(pt, {})).toBe('/assets-3217420/scenes/tc-100000/default.jpg');
    expect(resolveOverlaySceneImage(makePoint({ id: 'no-img', sceneImage: null }), {})).toBeNull();
  });

  it('computes rounded Euclidean distance and rejects non-finite coordinates', () => {
    expect(computeOverlayDistance(100, 200, 103, 204)).toBe(5);
    expect(computeOverlayDistance(0, 0, 10, 10)).toBe(14);
    expect(computeOverlayDistance(null, 200, 103, 204)).toBeNull();
    expect(computeOverlayDistance(100, 200, null, 204)).toBeNull();
    expect(computeOverlayDistance(Number.NaN, 200, 103, 204)).toBeNull();
    expect(computeOverlayDistance(100, 200, Number.POSITIVE_INFINITY, 204)).toBeNull();
  });

  it('caps markers to maxMarkers, prioritizes encounters over distant teleports, and ALWAYS preserves activeTarget', () => {
    const points: MapPoint[] = [];
    // 10 encounters at increasing distances from player (0, 0)
    for (let i = 1; i <= 10; i++) {
      points.push(
        makePoint({
          id: `enc-${i}`,
          x: i * 100,
          y: 0,
          feature: 'ChipoPuzzle',
          icon: 'ChipoPuzzle',
          areaId: AREA_A.id,
        }),
      );
    }
    // 5 teleports, some closer than distant encounters
    for (let i = 1; i <= 5; i++) {
      points.push(
        makePoint({
          id: `tp-${i}`,
          x: i * 250,
          y: 0,
          feature: 'SimpleNode',
          icon: 'SimpleNode',
          areaId: AREA_A.id,
        }),
      );
    }

    const farthestTarget = points[9]; // enc-10 at x = 1000
    const dataset = makeDataset(points);

    const res = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: null,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: farthestTarget,
      playerX: 0,
      playerY: 0,
      maxMarkers: 5,
    });

    // remainingCount must be full count BEFORE capping (all 10 encounters, excluding teleports)
    expect(res.remainingCount).toBe(10);
    expect(res.markers).toHaveLength(5);

    // Closest 4 non-target encounters + farthest activeTarget guaranteed with isTarget: true
    const ids = res.markers.map((m) => m.id);
    expect(ids).toContain('enc-10');
    expect(res.markers.find((m) => m.id === 'enc-10')?.isTarget).toBe(true);
    expect(ids.slice(0, 4)).toEqual(['enc-1', 'enc-2', 'enc-3', 'enc-4']);
    // Teleports did not push out closer/primary encounters
    expect(ids.some((id) => id.startsWith('tp-'))).toBe(false);
  });

  it('assembles full OverlayHudPayload for tileGrid & overview maps and isolates cross-map telemetry', () => {
    setAssetBaseUrl('http://asset.localhost/assets-3217420');
    const target = makePoint({
      id: 't-1',
      name: '碎裂雕像',
      x: 500,
      y: 500,
      feature: 'ExplorationChallenge',
      icon: 'ExplorationChallenge',
      sceneImage: 'scenes/tc-100000/sample.jpg',
      landmark: '浮岛石门旁的草地',
    });

    const tileDataset = makeDataset([target]);
    const payload = buildOverlayHudPayload({
      dataset: tileDataset,
      pointProgress: {},
      customImages: {},
      telemetry: makeTelemetry({ x: 470, y: 460, heading: -0.4 }),
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: target,
      hotkeyLabel: 'F7',
      toastMessage: '已完成 · 测试',
      interactive: true,
      zoom: 0.72,
    });

    expect(payload.mapId).toBe('tc-100000');
    expect(payload.overviewImage).toBeNull();
    expect(payload.tileBaseUrl).toBe('http://asset.localhost/assets-3217420/maps/tiles/tc-100000');
    expect(payload.tileGrid).toEqual({ zoom: 4, left: -2, right: 1, top: -2, bottom: 1 });
    expect(payload.targetName).toBe('碎裂雕像');
    expect(payload.targetCategory).toBe('探索挑战');
    expect(payload.targetDistance).toBe(50);
    expect(payload.targetSceneImage).toBe(
      'http://asset.localhost/assets-3217420/scenes/tc-100000/sample.jpg',
    );
    expect(payload.interactive).toBe(true);
    expect(payload.zoom).toBe(0.72);
    expect(payload.remainingCount).toBe(1);

    // Cross-map telemetry should not inject another map's player coordinates
    const overviewDataset = makeDataset([target], {
      id: 'tc-200000',
      name: '夏露露村',
      width: 2048,
      height: 2048,
      overviewImage: 'maps/overview/tc-200000.webp',
      tileGrid: null,
    });
    const crossMapPayload = buildOverlayHudPayload({
      dataset: overviewDataset,
      pointProgress: {},
      customImages: {},
      telemetry: makeTelemetry({ mapId: 'tc-100000', x: 5000, y: 5000, isFresh: true }),
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: null,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: null,
      hotkeyLabel: 'F7',
      toastMessage: null,
    });
    expect(crossMapPayload.overviewImage).toBe(
      'http://asset.localhost/assets-3217420/maps/overview/tc-200000.webp',
    );
    expect(crossMapPayload.tileBaseUrl).toBeNull();
    expect(crossMapPayload.playerX).toBeNull();
    expect(crossMapPayload.playerY).toBeNull();
    expect(crossMapPayload.trackingFresh).toBe(false);
    expect(crossMapPayload.targetName).toBeNull();
  });

  it('deduplicates Chipo habitat anchors sharing a teleport ID and preserves filtered-out activeTarget', () => {
    const habTeleport = makePoint({
      id: 'tp-hab-1',
      x: 320,
      y: 320,
      feature: 'StarNode',
      icon: 'StarNode',
      chipoIds: [],
    });
    const hiddenChest = makePoint({
      id: 'chest-manual',
      x: 600,
      y: 600,
      feature: 'None',
      icon: 'FixedChest',
    });
    const habSpecies: ChipoSpecies = {
      id: '500777',
      number: 'NO.77',
      name: '星栖波',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: [],
      habitats: [{ map: 'tc-100000', anchor: 'tp-hab-1' }],
      portrait: null,
    };

    const dataset = makeDataset([habTeleport, hiddenChest]);
    const habRes = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: true,
      navSection: 'chipo',
      enabledKinds: DEFAULT_KINDS,
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: habSpecies,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: habTeleport,
      playerX: 300,
      playerY: 300,
    });
    expect(habRes.markers.filter((m) => m.id === 'tp-hab-1')).toHaveLength(1);
    expect(habRes.markers[0]).toMatchObject({
      id: 'tp-hab-1',
      kind: 'ChipoSpawn',
      color: '#a78bfa',
      isConditional: true,
      isTarget: true,
    });

    // Manually selected FixedChest is still guaranteed in Explore markers even with FixedChest disabled
    const filteredRes = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: hiddenChest,
      playerX: 300,
      playerY: 300,
    });
    expect(filteredRes.markers.find((m) => m.id === 'chest-manual')).toMatchObject({
      kind: 'FixedChest',
      color: ENCOUNTER_META.FixedChest.color,
      isTarget: true,
    });
  });

  it('toggles overlayInteractive via atlasApi, defaults true on entering overlay, and resets when leaving', async () => {
    vi.spyOn(atlasApi, 'setOverlayInteractive').mockImplementation(async (v) => v);
    vi.spyOn(atlasApi, 'setDesktopMode').mockImplementation(async (m) => m);

    useAtlasStore.setState({ desktopMode: 'snap_dock', overlayInteractive: false, toasts: [] });

    await useAtlasStore.getState().setDesktopMode('overlay');
    expect(useAtlasStore.getState().desktopMode).toBe('overlay');
    expect(useAtlasStore.getState().overlayInteractive).toBe(true);

    await useAtlasStore.getState().toggleOverlayInteractive();
    expect(useAtlasStore.getState().overlayInteractive).toBe(false);

    await useAtlasStore.getState().toggleOverlayInteractive();
    expect(useAtlasStore.getState().overlayInteractive).toBe(true);

    await useAtlasStore.getState().setDesktopMode('snap_dock');
    expect(useAtlasStore.getState().desktopMode).toBe('snap_dock');
    expect(useAtlasStore.getState().overlayInteractive).toBe(false);

    useAtlasStore.setState({ desktopMode: 'overlay', overlayInteractive: true });
    useAtlasStore.getState().setDesktopModeState('standalone');
    expect(useAtlasStore.getState().overlayInteractive).toBe(false);
  });

  it('formats Chipo starbond labels accurately across all progress states', () => {
    const baseSpecies: ChipoSpecies = {
      id: '500023',
      name: '苗鸡',
      number: '12',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: { x: 80, y: 160, w: 80, h: 80 },
    };
    const makeProg = (overrides: Partial<EffectiveChipoProgress>): EffectiveChipoProgress => ({
      speciesId: baseSpecies.id,
      status: 'unknown',
      remaining: null,
      caught: null,
      goal: 5,
      source: 'none',
      isFavorite: false,
      accountVerified: true,
      needsStarbonds: false,
      breakdown: [],
      ...overrides,
    });

    expect(formatChipoStarbondLabel(undefined, null)).toBeNull();
    expect(
      formatChipoStarbondLabel(undefined, { ...baseSpecies, rewardGoal: 0 }),
    ).toBe('无星结奖励');
    expect(
      formatChipoStarbondLabel(makeProg({ status: 'no_reward', goal: 0 }), baseSpecies),
    ).toBe('无星结奖励');
    expect(
      formatChipoStarbondLabel(makeProg({ status: 'completed', remaining: 0, caught: 5 }), baseSpecies),
    ).toBe('星结已满 5/5');
    expect(
      formatChipoStarbondLabel(
        makeProg({ status: 'remaining', remaining: 3, caught: 2, needsStarbonds: true }),
        baseSpecies,
      ),
    ).toBe('星结 2/5 · 剩 3 次');
    expect(
      formatChipoStarbondLabel(
        makeProg({ status: 'remaining', remaining: 1, caught: null, needsStarbonds: true }),
        baseSpecies,
      ),
    ).toBe('星结 4/5 · 剩 1 次');
    expect(
      formatChipoStarbondLabel(
        makeProg({ status: 'undiscovered', remaining: null, caught: null, needsStarbonds: true }),
        baseSpecies,
      ),
    ).toBe('未发现 · 剩 5 次');
    expect(formatChipoStarbondLabel(makeProg({ status: 'unknown' }), baseSpecies)).toBe(
      '星结待核对 · 上限 5 次',
    );
    expect(formatChipoStarbondLabel(undefined, baseSpecies)).toBe('星结待核对 · 上限 5 次');
  });

  it('sorts buildOverlayChipoQuickList by current-map spawns, favorite, needsStarbonds, then catalog order', () => {
    const makeSp = (id: string, name: string, number: string, rewardGoal = 5): ChipoSpecies => ({
      id,
      name,
      number,
      rewardGoal,
      regions: ['tc-100000'],
      spawnRegions: [],
      habitats: [],
      portrait: { x: 0, y: 0, w: 80, h: 80 },
    });

    const catalog: ChipoCatalogFile = {
      packageVersion: '3217420',
      spriteSheet: 'chipo/portraits.png',
      cellSize: 80,
      columns: 12,
      items: [
        makeSp('remote-fav', '远方收藏', '1'),
        makeSp('local-done', '本地已满', '2'),
        makeSp('local-undisc', '本地未发现', '3'),
        makeSp('local-cond-rem', '本地条件剩', '4'),
        makeSp('local-fav-done', '本地收藏已满', '5'),
        makeSp('local-fav-rem', '本地收藏剩', '6'),
        makeSp('remote-norew', '远方无奖', '7', 0),
      ],
    };

    const dataset = makeDataset([
      makePoint({
        id: 'sp-a',
        chipoIds: ['local-done', 'local-undisc', 'local-fav-done', 'local-fav-rem'],
        conditionalChipos: ['local-cond-rem'],
      }),
    ]);

    const makeProg = (
      speciesId: string,
      overrides: Partial<EffectiveChipoProgress>,
    ): EffectiveChipoProgress => ({
      speciesId,
      status: 'unknown',
      remaining: null,
      caught: null,
      goal: 5,
      source: 'catalog_scan',
      isFavorite: false,
      accountVerified: true,
      needsStarbonds: false,
      breakdown: [],
      ...overrides,
    });

    const progress: Record<string, EffectiveChipoProgress> = {
      'remote-fav': makeProg('remote-fav', { isFavorite: true, status: 'remaining', remaining: 2, needsStarbonds: true }),
      'local-done': makeProg('local-done', { status: 'completed', remaining: 0, caught: 5 }),
      'local-undisc': makeProg('local-undisc', { status: 'undiscovered', remaining: null, needsStarbonds: true }),
      'local-cond-rem': makeProg('local-cond-rem', { status: 'remaining', remaining: 4, caught: 1, needsStarbonds: true }),
      'local-fav-done': makeProg('local-fav-done', { isFavorite: true, status: 'completed', remaining: 0, caught: 5 }),
      'local-fav-rem': makeProg('local-fav-rem', { isFavorite: true, status: 'remaining', remaining: 1, caught: 4, needsStarbonds: true }),
      'remote-norew': makeProg('remote-norew', { status: 'no_reward', goal: 0 }),
    };

    const quick = buildOverlayChipoQuickList(catalog, progress, dataset);
    expect(quick.map((q) => q.id)).toEqual([
      'local-fav-rem',   // local + favorite + needsStarbonds
      'local-fav-done',  // local + favorite + !needsStarbonds
      'local-undisc',    // local + !favorite + needsStarbonds (catalog idx 2)
      'local-cond-rem',  // local (conditional) + !favorite + needsStarbonds (catalog idx 3)
      'local-done',      // local + !favorite + !needsStarbonds
      'remote-fav',      // !local + favorite + needsStarbonds
      'remote-norew',    // !local + !favorite + !needsStarbonds
    ]);

    expect(quick.find((q) => q.id === 'local-cond-rem')?.hasSpawnsInCurrentMap).toBe(true);
    expect(quick.find((q) => q.id === 'local-undisc')?.remaining).toBe(5);
    expect(quick.find((q) => q.id === 'local-done')?.remaining).toBe(0);
    expect(quick.find((q) => q.id === 'remote-norew')).toMatchObject({
      goal: 0,
      remaining: null,
      hasSpawnsInCurrentMap: false,
    });
  });

  it('populates all 11 action-bar, Chipo quick-list, and automation fields in buildOverlayHudPayload', () => {
    setAssetBaseUrl('http://asset.localhost/assets-3217420');
    const species: ChipoSpecies = {
      id: '500023',
      name: '苗鸡',
      number: '12',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: { x: 160, y: 240, w: 80, h: 80 },
    };
    const catalog: ChipoCatalogFile = {
      packageVersion: '3217420',
      spriteSheet: 'chipo/portraits.png',
      cellSize: 80,
      columns: 12,
      items: [species],
    };
    const chipoProgress: Record<string, EffectiveChipoProgress> = {
      '500023': {
        speciesId: '500023',
        status: 'remaining',
        remaining: 2,
        caught: 3,
        goal: 5,
        source: 'live_reward',
        isFavorite: true,
        accountVerified: true,
        needsStarbonds: true,
        breakdown: [],
      },
    };
    const spawnPoint = makePoint({
      id: 'sp-500023',
      x: 420,
      y: 420,
      chipoIds: ['500023'],
    });
    const dataset = makeDataset([spawnPoint]);
    const runningAuto: AutomationProgressEvent = {
      task: 'catalog_scan',
      running: true,
      stage: '扫描图鉴 48/142',
      confirmed: 48,
      total: 142,
      elapsedMs: 4200,
      error: null,
      runId: null,
    };

    const chipoPayload = buildOverlayHudPayload({
      dataset,
      pointProgress: {},
      customImages: {},
      telemetry: makeTelemetry({ x: 400, y: 400 }),
      isChipoMode: true,
      navSection: 'chipo',
      enabledKinds: { ...DEFAULT_KINDS, FixedChest: true },
      activeArea: AREA_A,
      onlyAerial: true,
      selectedChipo: species,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: spawnPoint,
      hotkeyLabel: 'F7',
      toastMessage: null,
      interactive: true,
      chipoCatalog: catalog,
      chipoProgress,
      automation: runningAuto,
    });

    expect(chipoPayload.mode).toBe('chipo');
    expect(chipoPayload.enabledKinds).toEqual([
      'ChipoPuzzle',
      'ExplorationChallenge',
      'Umi',
      'Astraxiom',
      'FixedChest',
    ]);
    expect(chipoPayload.onlyAerial).toBe(true);
    expect(chipoPayload.chipoSpeciesId).toBe('500023');
    expect(chipoPayload.chipoName).toBe('苗鸡');
    expect(chipoPayload.chipoPortrait).toEqual({ x: 160, y: 240, w: 80, h: 80 });
    expect(chipoPayload.chipoPortraitSheet).toBe(
      'http://asset.localhost/assets-3217420/chipo/portraits.png',
    );
    expect(chipoPayload.chipoStarbondLabel).toBe('星结 3/5 · 剩 2 次');
    expect(chipoPayload.chipoQuickList).toHaveLength(1);
    expect(chipoPayload.chipoQuickList[0]).toMatchObject({
      id: '500023',
      remaining: 2,
      goal: 5,
      hasSpawnsInCurrentMap: true,
      isFavorite: true,
    });
    expect(chipoPayload.automationRunning).toBe(true);
    expect(chipoPayload.automationStage).toBe('扫描图鉴 48/142');

    // In explore mode with finished automation, Chipo target fields clear while quickList & sheet stay available
    const explorePayload = buildOverlayHudPayload({
      dataset,
      pointProgress: {},
      customImages: {},
      telemetry: makeTelemetry({ x: 400, y: 400 }),
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: AREA_A,
      onlyAerial: false,
      selectedChipo: species,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: null,
      hotkeyLabel: 'F7',
      toastMessage: null,
      chipoCatalog: catalog,
      chipoProgress,
      automation: { ...runningAuto, running: false },
    });

    expect(explorePayload.mode).toBe('explore');
    expect(explorePayload.chipoSpeciesId).toBeNull();
    expect(explorePayload.chipoName).toBeNull();
    expect(explorePayload.chipoPortrait).toBeNull();
    expect(explorePayload.chipoStarbondLabel).toBeNull();
    expect(explorePayload.chipoPortraitSheet).toBe(
      'http://asset.localhost/assets-3217420/chipo/portraits.png',
    );
    expect(explorePayload.chipoQuickList).toHaveLength(1);
    expect(explorePayload.automationRunning).toBe(false);
    expect(explorePayload.automationStage).toBeNull();
  });

  it('merges live overlay telemetry authoritatively without leaking cross-map coords or frozen heading (P1-D7)', () => {
    const hudSnapshot = {
      mapId: 'tc-100000',
      playerX: 1200,
      playerY: 1400,
      playerHeading: 0.75,
      trackingFresh: true,
      statusText: '实时定位中',
    };

    // 1. No live telemetry yet -> falls back to HUD snapshot
    expect(resolveOverlayTelemetry(hudSnapshot, null)).toEqual({
      playerX: 1200,
      playerY: 1400,
      playerHeading: 0.75,
      trackingFresh: true,
      statusText: '实时定位中',
    });

    // 2. Cross-map live telemetry -> explicitly nulls coords/heading & fresh=false (never falls back to stale HUD!)
    expect(
      resolveOverlayTelemetry(hudSnapshot, {
        mapId: 'tc-101000',
        x: 5000,
        y: 6000,
        heading: -1.2,
        isFresh: true,
        statusText: '弗利斯城邦定位中',
      }),
    ).toEqual({
      playerX: null,
      playerY: null,
      playerHeading: null,
      trackingFresh: false,
      statusText: '弗利斯城邦定位中',
    });

    // 3. Same-map live telemetry with null heading -> passes null authoritatively (never falls back to frozen HUD heading!)
    expect(
      resolveOverlayTelemetry(hudSnapshot, {
        mapId: 'tc-100000',
        x: 1250,
        y: 1450,
        heading: null,
        isFresh: true,
        statusText: '实时定位中',
      }),
    ).toEqual({
      playerX: 1250,
      playerY: 1450,
      playerHeading: null,
      trackingFresh: true,
      statusText: '实时定位中',
    });
  });

  it('safely appends cache-busting query params in resolveLocalFileSrc without corrupting data URIs or empty strings (P2-1)', () => {
    expect(resolveLocalFileSrc('https://asset.localhost/p1.png', 1700000001)).toBe(
      'https://asset.localhost/p1.png?v=1700000001',
    );
    expect(resolveLocalFileSrc('https://asset.localhost/p1.png?foo=1', 42)).toBe(
      'https://asset.localhost/p1.png?foo=1&v=42',
    );
    expect(resolveLocalFileSrc('data:image/png;base64,AAAA', 99)).toBe(
      'data:image/png;base64,AAAA',
    );
    expect(resolveLocalFileSrc('', 99)).toBe('');
    expect(resolveLocalFileSrc('https://asset.localhost/p1.png')).toBe(
      'https://asset.localhost/p1.png',
    );
  });

  it('supports 3.1 route mode payloads and guarantees teleportHint & route egg targets are never dropped by maxMarkers', () => {
    const points: MapPoint[] = [];
    // 15 closer encounters near player (0, 0)
    for (let i = 1; i <= 15; i++) {
      points.push(
        makePoint({
          id: `enc-${i}`,
          x: i * 10,
          y: 0,
          feature: 'ChipoPuzzle',
          icon: 'ChipoPuzzle',
          areaId: AREA_A.id,
        }),
      );
    }
    // Far teleport + far egg point (which has icon: 'None' in real datasets!)
    const farTeleport = makePoint({
      id: 'tp-far',
      name: '远方星脉节点',
      x: 5000,
      y: 5000,
      feature: 'StarNode',
      icon: 'StarNode',
    });
    const farEgg = makePoint({
      id: 'egg-far',
      name: '每日蛋点',
      x: 5200,
      y: 5200,
      feature: 'None',
      icon: 'None',
    });
    points.push(farTeleport, farEgg);

    const dataset = makeDataset(points);
    const activeRoute = {
      routeId: 'xysg-egg-thief',
      routeName: '新芽 · 每日偷蛋',
      category: 'egg_thief' as const,
      completionMode: 'interact_waypoints' as const,
      unitsPerMeter: 3.900952,
      phase: 'need_teleport' as const,
      activeSegmentIndex: 0,
      activeSegmentLabel: '沐风小径·东侧蛋点',
      segmentCount: 9,
      completedCount: 1,
      segmentProgressPct: 0,
      showRadar100m: true,
      currentPoints: [
        [5000, 5000] as [number, number],
        [5200, 5200] as [number, number],
      ],
      otherSegments: [],
      targetPointIds: ['egg-far'],
      tips: '摸蛋后按 F7 打卡',
    };
    const teleportHint = {
      reason: 'route_start' as const,
      targetMapId: 'tc-100000',
      targetMapName: '新芽山谷',
      isCrossMap: false,
      teleportId: 'tp-far',
      teleportName: '远方星脉节点',
      facilityPos: [5000, 5000] as [number, number],
      landingPos: [5010, 5010] as [number, number],
      entryLineTo: [5200, 5200] as [number, number],
      directDistMeters: 1500,
      afterTeleportDistMeters: 60,
      headline: '传送 → 远方星脉节点（第 1/9 段）',
    };

    // 1. Even in explore mode with maxMarkers = 5, pinned teleportHint.teleportId is NEVER dropped!
    const explorePinned = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: null,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: points[0],
      teleportHint,
      playerX: 0,
      playerY: 0,
      maxMarkers: 5,
    });
    expect(explorePinned.markers).toHaveLength(5);
    expect(explorePinned.markers.some((m) => m.id === 'tp-far')).toBe(true);
    expect(explorePinned.markers.some((m) => m.id === 'enc-1' && m.isTarget)).toBe(true);

    // 2. Foreign-map teleportHint MUST NOT be injected into tc-100000 markers
    const foreignHint = { ...teleportHint, targetMapId: 'tc-101000', isCrossMap: true };
    const foreignCheck = buildOverlayMarkers({
      dataset,
      pointProgress: {},
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: null,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: points[0],
      teleportHint: foreignHint,
      playerX: 0,
      playerY: 0,
      maxMarkers: 5,
    });
    expect(foreignCheck.markers.some((m) => m.id === 'tp-far')).toBe(false);

    // 3. Route mode payload populates mode='route', activeRoute, teleportHint, routeQuickList, and pins egg-far & tp-far
    const routePayload = buildOverlayHudPayload({
      dataset,
      pointProgress: {},
      customImages: {},
      telemetry: makeTelemetry({ x: 0, y: 0 }),
      isChipoMode: false,
      isRouteMode: true,
      navSection: 'routes',
      enabledKinds: DEFAULT_KINDS,
      activeArea: null,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: null,
      hotkeyLabel: 'F7',
      toastMessage: null,
      maxMarkers: 4,
      activeRoute,
      teleportHint,
      routeQuickList: [
        {
          id: 'xysg-egg-thief',
          mapId: 'tc-100000',
          category: 'egg_thief',
          name: '新芽 · 每日偷蛋',
          segmentCount: 9,
          distanceMeters: 1205,
          completedCount: 1,
        },
      ],
    });

    expect(routePayload.mode).toBe('route');
    expect(routePayload.activeRoute?.routeId).toBe('xysg-egg-thief');
    expect(routePayload.teleportHint?.teleportId).toBe('tp-far');
    expect(routePayload.routeQuickList).toHaveLength(1);
    expect(routePayload.targetName).toBe('沐风小径·东侧蛋点');
    expect(routePayload.targetCategory).toBe('每日偷蛋');
    expect(routePayload.markers.some((m) => m.id === 'tp-far')).toBe(true);
    expect(routePayload.markers.some((m) => m.id === 'egg-far' && m.kind === 'EggTarget')).toBe(
      true,
    );
  });

  it('populates clamped overviewAreas and strictly playable overviewTeleports in buildOverlayHudPayload', () => {
    const playableStar = makePoint({
      id: 'worldmap_101.json:200101',
      name: '融冬湖·星脉节点',
      x: 4200,
      y: 1650,
      feature: 'StarNode',
      icon: 'StarNode',
      teleportLandingId: 'worldmap_101.json:landing-1',
    });
    const playableSimple = makePoint({
      id: 'worldmap_101.json:200102',
      name: '融冬飞瀑·简易节点',
      x: 3100,
      y: 2400,
      feature: 'SimpleNode',
      icon: 'SimpleNode',
      teleportLandingId: 'worldmap_101.json:landing-2',
    });
    const whitelistedPortal = makePoint({
      id: 'worldmap_101.json:200369',
      name: '新芽山谷',
      x: 1188,
      y: 5200,
      feature: 'TeleportPortal',
      icon: 'TeleportPortal',
      teleportLandingId: null,
    });
    const unverifiedNode = makePoint({
      id: 'worldmap_101.json:999999',
      name: '未验证节点',
      x: 2000,
      y: 2000,
      feature: 'SimpleNode',
      icon: 'SimpleNode',
      teleportLandingId: null,
    });
    const rawBirthpos = makePoint({
      id: 'world_borthpos.json:1001',
      name: '出生点',
      x: 2100,
      y: 2100,
      feature: 'StarNode',
      icon: 'StarNode',
      teleportLandingId: 'landing-x',
    });

    const dataset: MapDataset = {
      ...makeDataset([playableStar, playableSimple, whitelistedPortal, unverifiedNode, rawBirthpos], {
        id: 'tc-101000',
        name: '弗利斯城邦',
        width: 8192,
        height: 8192,
      }),
      areas: [
        {
          id: 1,
          name: '迷迹森林',
          outline: [
            [-1186, 3000],
            [4000, 3000],
            [4000, 8400],
            [-1186, 8400],
          ],
        },
        {
          id: 2,
          name: '终战之痕',
          outline: [
            [4000, 100],
            [11300, 100],
            [11300, 7700],
            [4000, 7700],
          ],
        },
        {
          id: 3,
          name: '空区域',
          outline: [],
        },
      ],
    };

    const payload = buildOverlayHudPayload({
      dataset,
      pointProgress: {},
      customImages: {},
      telemetry: makeTelemetry({ mapId: 'tc-101000', x: 3000, y: 3000 }),
      isChipoMode: false,
      navSection: 'explore',
      enabledKinds: DEFAULT_KINDS,
      activeArea: null,
      onlyAerial: false,
      selectedChipo: null,
      chipoAllRegions: false,
      chipoCompletedRoutes: {},
      activeTarget: null,
      hotkeyLabel: 'F7',
      toastMessage: null,
    });

    expect(payload.overviewAreas).toEqual([
      { name: '迷迹森林', cx: 2000, cy: 5596 },
      { name: '终战之痕', cx: 6096, cy: 3900 },
    ]);
    for (const area of payload.overviewAreas ?? []) {
      expect(area.cx).toBeGreaterThanOrEqual(0);
      expect(area.cx).toBeLessThanOrEqual(8192);
      expect(area.cy).toBeGreaterThanOrEqual(0);
      expect(area.cy).toBeLessThanOrEqual(8192);
    }

    expect(payload.overviewTeleports).toEqual([
      { id: 'worldmap_101.json:200101', name: '融冬湖·星脉节点', x: 4200, y: 1650 },
      { id: 'worldmap_101.json:200102', name: '融冬飞瀑·简易节点', x: 3100, y: 2400 },
      { id: 'worldmap_101.json:200369', name: '新芽山谷', x: 1188, y: 5200 },
    ]);
  });
});
