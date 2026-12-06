import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { atlasApi } from '@/lib/ipc';
import { getGameDayKeyBeijing04 } from '@/lib/routeGuidance';
import {
  resetRouteStoreInternalsForTest,
  ROUTE_PREFS_STORAGE_KEY,
  useRouteStore,
} from '@/stores/routeStore';
import type {
  PresetRouteDetail,
  RouteCatalogFile,
  RouteProgressRecord,
  TrackingTelemetry,
} from '@/types/atlas';

function makeCatalog(): RouteCatalogFile {
  return {
    schemaVersion: 'starbond-routes/1',
    packageVersion: '3217420',
    mapScales: {
      'tc-100000': { unitsPerMeter: 1, rideRadiusM: 100, walkRadiusM: 35 },
    },
    routes: [
      {
        id: 'route-sweep',
        mapId: 'tc-100000',
        category: 'quick_sweep',
        completionMode: 'sweep_polyline',
        name: '新芽速扫',
        shortDesc: '2 段测试',
        segmentCount: 2,
        distanceMeters: 600,
        estimatedMinutes: 2,
        file: 'routes/route-sweep.json',
      },
      {
        id: 'route-egg',
        mapId: 'tc-100000',
        category: 'egg_thief',
        completionMode: 'interact_waypoints',
        name: '新芽偷蛋',
        shortDesc: '双蛋 + 单蛋',
        segmentCount: 2,
        distanceMeters: 300,
        estimatedMinutes: 1,
        file: 'routes/route-egg.json',
      },
    ],
  };
}

function makeSweepDetail(): PresetRouteDetail {
  return {
    schemaVersion: 'starbond-route-detail/1',
    id: 'route-sweep',
    mapId: 'tc-100000',
    category: 'quick_sweep',
    completionMode: 'sweep_polyline',
    name: '新芽速扫',
    shortDesc: '2 段测试',
    unitsPerMeter: 1,
    distanceMeters: 600,
    estimatedMinutes: 2,
    segments: [
      {
        id: 'seg-01',
        index: 1,
        label: '第一段',
        startTeleportId: 'tp-1',
        startTeleportName: '节点一',
        startTeleportPos: [100, 0],
        startTeleportLandingPos: [100, 0],
        distanceMeters: 300,
        points: [
          [100, 0],
          [400, 0],
        ],
      },
      {
        id: 'seg-02',
        index: 2,
        label: '第二段',
        startTeleportId: 'tp-2',
        startTeleportName: '节点二',
        startTeleportPos: [1000, 0],
        startTeleportLandingPos: [1000, 0],
        distanceMeters: 300,
        points: [
          [1000, 0],
          [1300, 0],
        ],
      },
    ],
  };
}

function makeEggDetail(): PresetRouteDetail {
  return {
    schemaVersion: 'starbond-route-detail/1',
    id: 'route-egg',
    mapId: 'tc-100000',
    category: 'egg_thief',
    completionMode: 'interact_waypoints',
    name: '新芽偷蛋',
    shortDesc: '双蛋 + 单蛋',
    unitsPerMeter: 1,
    distanceMeters: 300,
    estimatedMinutes: 1,
    segments: [
      {
        id: 'egg-seg-01',
        index: 1,
        label: '风障山坞·双蛋连摸',
        startTeleportId: 'tp-e1',
        startTeleportName: '风障山坞',
        startTeleportPos: [0, 0],
        startTeleportLandingPos: [0, 0],
        distanceMeters: 200,
        points: [
          [0, 0],
          [100, 0],
          [200, 0],
        ],
        targetPointIds: ['egg-a', 'egg-b'],
      },
      {
        id: 'egg-seg-02',
        index: 2,
        label: '终段单蛋',
        startTeleportId: 'tp-e2',
        startTeleportName: '雾叶密林',
        startTeleportPos: [500, 500],
        startTeleportLandingPos: [500, 500],
        distanceMeters: 100,
        points: [
          [500, 500],
          [600, 500],
        ],
        targetPointIds: ['egg-c'],
      },
    ],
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
    x: 100,
    y: 0,
    heading: 0,
    miniScale: 2.27,
    matchScore: 0.96,
    statusText: '实时定位',
    activeAnchorName: null,
    activeAccountHash: 'acc1',
    accountVerified: true,
    ...overrides,
  };
}

function resetStoreState(dayKey = getGameDayKeyBeijing04()): void {
  resetRouteStoreInternalsForTest();
  useRouteStore.setState({
    loaded: false,
    loading: false,
    error: null,
    catalog: null,
    detailsById: {},
    selectedRouteId: null,
    categoryFilter: 'all',
    routePanelTab: 'routes',
    onlyUncompletedSegments: false,
    showRadar100m: true,
    eggAutoCompleteOnPass: false,
    dayKey,
    progressByRouteId: {},
    runtime: null,
    guidanceActive: false,
    lastToast: null,
  });
}

describe('useRouteStore', () => {
  beforeEach(() => {
    resetStoreState();
    if (typeof localStorage !== 'undefined') {
      localStorage.removeItem(ROUTE_PREFS_STORAGE_KEY);
    }
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('loads catalog, progress, and initial route detail on ensureLoaded', async () => {
    const cat = makeCatalog();
    const sweep = makeSweepDetail();
    const savedRec: RouteProgressRecord = {
      accountHash: 'acc1',
      routeId: 'route-sweep',
      dayKey: getGameDayKeyBeijing04(),
      completedSegmentIds: ['seg-01'],
      completedPointIds: [],
      activeSegmentIndex: 1,
      updatedAt: 1000,
    };

    vi.spyOn(atlasApi, 'getRouteCatalog').mockResolvedValue(cat);
    vi.spyOn(atlasApi, 'getRouteProgress').mockResolvedValue([savedRec]);
    vi.spyOn(atlasApi, 'getRouteDetail').mockResolvedValue(sweep);

    await useRouteStore.getState().ensureLoaded();

    const st = useRouteStore.getState();
    expect(st.loaded).toBe(true);
    expect(st.catalog?.routes).toHaveLength(2);
    expect(st.selectedRouteId).toBe('route-sweep');
    expect(st.detailsById['route-sweep']).toEqual(sweep);
    expect(st.runtime?.phase).toBe('need_teleport');
    expect(st.runtime?.activeSegmentIndex).toBe(1);
  });

  it('handles selectSegment, stepSegment (with onlyUncompletedSegments), and markSegmentCompleted', async () => {
    const sweep = makeSweepDetail();
    const saveSpy = vi.spyOn(atlasApi, 'saveRouteProgress').mockImplementation(async (p) => ({
      accountHash: 'acc1',
      routeId: p.routeId,
      dayKey: p.dayKey ?? getGameDayKeyBeijing04(),
      completedSegmentIds: p.completedSegmentIds,
      completedPointIds: p.completedPointIds,
      activeSegmentIndex: p.activeSegmentIndex,
      updatedAt: Date.now(),
    }));

    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'route-sweep': sweep },
      selectedRouteId: 'route-sweep',
      runtime: {
        phase: 'need_teleport',
        activeSegmentIndex: 0,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
      },
    });

    useRouteStore.getState().stepSegment(1);
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(1);

    // Wrap around backwards
    useRouteStore.getState().stepSegment(-1);
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);

    // Mark seg-01 completed -> auto-advances to seg-02 (index 1)
    await useRouteStore.getState().markSegmentCompleted('seg-01', true);
    expect(useRouteStore.getState().progressByRouteId['route-sweep'].completedSegmentIds).toEqual([
      'seg-01',
    ]);
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(1);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');

    // Mark seg-02 completed -> phase transitions to finished
    await useRouteStore.getState().markSegmentCompleted('seg-02', true);
    expect(useRouteStore.getState().runtime?.phase).toBe('finished');

    // Unmark seg-01 -> resumes need_teleport on index 0
    await useRouteStore.getState().markSegmentCompleted('seg-01', false);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);
    expect(saveSpy).toHaveBeenCalled();
  });

  it('checks off multi-egg segments cleanly with completeActiveEggPoint (F7 hotkey)', async () => {
    const egg = makeEggDetail();
    vi.spyOn(atlasApi, 'saveRouteProgress').mockImplementation(async (p) => ({
      accountHash: 'acc1',
      routeId: p.routeId,
      dayKey: p.dayKey ?? getGameDayKeyBeijing04(),
      completedSegmentIds: p.completedSegmentIds,
      completedPointIds: p.completedPointIds,
      activeSegmentIndex: p.activeSegmentIndex,
      updatedAt: Date.now(),
    }));

    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'route-egg': egg },
      selectedRouteId: 'route-egg',
      runtime: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.4,
        highWaterProgress: 0.4,
        lastEventMessage: null,
      },
    });

    // Press F7 near egg-b [200, 0] -> completes egg-b first (closest to player!), segment still active
    const r1 = await useRouteStore.getState().completeActiveEggPoint(null, [195, 2]);
    expect(r1.completedPointId).toBe('egg-b');
    expect(r1.completedSegmentId).toBeNull();
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);
    expect(useRouteStore.getState().progressByRouteId['route-egg'].completedPointIds).toEqual([
      'egg-b',
    ]);

    // Press F7 again -> completes remaining egg-a AND egg-seg-01, auto-advances to egg-seg-02!
    const r2 = await useRouteStore.getState().completeActiveEggPoint(null);
    expect(r2.completedPointId).toBe('egg-a');
    expect(r2.completedSegmentId).toBe('egg-seg-01');
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(1);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');

    // Press F7 on final segment -> completes egg-c, egg-seg-02, and finishes route!
    const r3 = await useRouteStore.getState().completeActiveEggPoint(null);
    expect(r3.completedPointId).toBe('egg-c');
    expect(r3.completedSegmentId).toBe('egg-seg-02');
    expect(useRouteStore.getState().runtime?.phase).toBe('finished');
  });

  it('drives telemetry state machine, persists completion, and rolls over automatically at Beijing 04:00', async () => {
    const sweep = makeSweepDetail();
    const day1Ms = Date.parse('2026-05-10T03:58:00+08:00');
    const day1Key = getGameDayKeyBeijing04(day1Ms); // '2026-05-09'
    const day2Ms = Date.parse('2026-05-10T04:01:00+08:00');
    const day2Key = getGameDayKeyBeijing04(day2Ms); // '2026-05-10'

    const saveSpy = vi.spyOn(atlasApi, 'saveRouteProgress').mockImplementation(async (p) => ({
      accountHash: 'acc1',
      routeId: p.routeId,
      dayKey: p.dayKey ?? day1Key,
      completedSegmentIds: p.completedSegmentIds,
      completedPointIds: p.completedPointIds,
      activeSegmentIndex: p.activeSegmentIndex,
      updatedAt: Date.now(),
    }));
    vi.spyOn(atlasApi, 'getRouteProgress').mockResolvedValue([]);

    resetStoreState(day1Key);
    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'route-sweep': sweep },
      selectedRouteId: 'route-sweep',
      runtime: {
        phase: 'need_teleport',
        activeSegmentIndex: 0,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
      },
    });

    // 1. Land at seg-01 start -> following
    useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 105, y: 0 }), null, day1Ms);
    expect(useRouteStore.getState().runtime?.phase).toBe('following');

    // 2. Reach seg-01 end [400, 0] -> completes seg-01 & persists
    const doneRes = useRouteStore
      .getState()
      .applyTelemetry(makeTelemetry({ x: 390, y: 0 }), null, day1Ms + 5000);
    expect(doneRes.completedSegmentId).toBe('seg-01');
    expect(doneRes.rolledOverDay).toBe(false);
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(1);
    expect(useRouteStore.getState().progressByRouteId['route-sweep'].completedSegmentIds).toEqual([
      'seg-01',
    ]);
    expect(saveSpy).toHaveBeenCalledTimes(1);

    // 3. Cross Beijing 04:00 boundary -> auto-rolls over dayKey, clears stale progress, resets to segment 0!
    const rolloverRes = useRouteStore
      .getState()
      .applyTelemetry(makeTelemetry({ x: 5000, y: 5000 }), null, day2Ms);
    expect(rolloverRes.rolledOverDay).toBe(true);
    expect(useRouteStore.getState().dayKey).toBe(day2Key);
    expect(useRouteStore.getState().progressByRouteId).toEqual({});
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');
  });

  it('supports resetRouteProgress, refreshProgressForAccount, and setGuidanceActive', async () => {
    const sweep = makeSweepDetail();
    vi.spyOn(atlasApi, 'resetRouteProgress').mockResolvedValue();
    vi.spyOn(atlasApi, 'setRouteGuidanceActive').mockResolvedValue();
    vi.spyOn(atlasApi, 'getRouteProgress').mockResolvedValue([
      {
        accountHash: 'acc2',
        routeId: 'route-sweep',
        dayKey: getGameDayKeyBeijing04(),
        completedSegmentIds: ['seg-01', 'seg-02'],
        completedPointIds: [],
        activeSegmentIndex: 1,
        updatedAt: Date.now(),
      },
    ]);

    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'route-sweep': sweep },
      selectedRouteId: 'route-sweep',
      progressByRouteId: {
        'route-sweep': {
          accountHash: 'acc1',
          routeId: 'route-sweep',
          dayKey: getGameDayKeyBeijing04(),
          completedSegmentIds: ['seg-01'],
          completedPointIds: [],
          activeSegmentIndex: 1,
          updatedAt: 1,
        },
      },
      runtime: {
        phase: 'need_teleport',
        activeSegmentIndex: 1,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
      },
    });

    await useRouteStore.getState().resetRouteProgress('route-sweep');
    expect(useRouteStore.getState().progressByRouteId['route-sweep']).toBeUndefined();
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);

    await useRouteStore.getState().refreshProgressForAccount();
    expect(useRouteStore.getState().progressByRouteId['route-sweep'].accountHash).toBe('acc2');
    expect(useRouteStore.getState().runtime?.phase).toBe('finished');

    await useRouteStore.getState().setGuidanceActive(true);
    expect(useRouteStore.getState().guidanceActive).toBe(true);
  });

  it('persists route prefs and supports browser-preview route progress fallback via localStorage', async () => {
    const store = new Map<string, string>();
    const mockStorage = {
      getItem: (k: string) => store.get(k) ?? null,
      setItem: (k: string, v: string) => {
        store.set(k, v);
      },
      removeItem: (k: string) => {
        store.delete(k);
      },
    };
    vi.stubGlobal('localStorage', mockStorage);

    try {
      useRouteStore.getState().setShowRadar100m(false);
      useRouteStore.getState().setOnlyUncompletedSegments(true);
      useRouteStore.getState().setEggAutoCompleteOnPass(true);

      const persisted = JSON.parse(store.get(ROUTE_PREFS_STORAGE_KEY) || '{}');
      expect(persisted).toMatchObject({
        showRadar100m: false,
        onlyUncompletedSegments: true,
        eggAutoCompleteOnPass: true,
      });

      const day = '2026-05-10';
      const saved = await atlasApi.saveRouteProgress({
        routeId: 'xysg-egg-thief',
        dayKey: day,
        completedSegmentIds: ['seg-01', 'seg-01'],
        completedPointIds: ['p-1'],
        activeSegmentIndex: 1,
      });
      expect(saved.completedSegmentIds).toEqual(['seg-01']);
      expect(saved.dayKey).toBe(day);

      const loaded = await atlasApi.getRouteProgress(day);
      expect(loaded).toHaveLength(1);
      expect(loaded[0].routeId).toBe('xysg-egg-thief');

      await atlasApi.resetRouteProgress('xysg-egg-thief', day);
      expect(await atlasApi.getRouteProgress(day)).toEqual([]);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('marks targetPointIds completed when auto-completing sweep boss segments and ignores stale save responses', async () => {
    const bossRoute: PresetRouteDetail = {
      ...makeSweepDetail(),
      id: 'xysg-boss-sweep',
      segments: [
        {
          id: 'seg-boss-1',
          index: 1,
          label: '首领段',
          startTeleportId: 'tp-1',
          startTeleportName: '雾叶密林·星脉节点',
          startTeleportPos: [100, 100],
          startTeleportLandingPos: [100, 100],
          distanceMeters: 100,
          points: [
            [100, 100],
            [490, 100],
          ],
          targetPointIds: ['boss-1', 'boss-2'],
        },
      ],
    };

    let resolveStaleSave!: (r: RouteProgressRecord) => void;
    const stalePromise = new Promise<RouteProgressRecord>((res) => {
      resolveStaleSave = res;
    });
    vi.spyOn(atlasApi, 'saveRouteProgress').mockReturnValueOnce(stalePromise);
    vi.spyOn(atlasApi, 'resetRouteProgress').mockResolvedValue();

    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'xysg-boss-sweep': bossRoute },
      selectedRouteId: 'xysg-boss-sweep',
      dayKey: '2026-05-10',
      progressByRouteId: {},
      runtime: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.9,
        highWaterProgress: 0.9,
        lastEventMessage: null,
      },
    });

    const stepRes = useRouteStore.getState().applyTelemetry(
      {
        connected: true,
        gameStatus: '已连接',
        trackingActive: true,
        isFresh: true,
        isLoadingScreen: false,
        mapId: 'tc-100000',
        x: 488,
        y: 100,
        heading: 0,
        miniScale: 2.27,
        matchScore: 0.96,
        statusText: '实时定位',
        activeAnchorName: null,
        activeAccountHash: 'acc1',
        accountVerified: true,
      },
      null,
      Date.UTC(2026, 4, 10, 6, 0, 0),
    );

    expect(stepRes.completedSegmentId).toBe('seg-boss-1');
    expect(useRouteStore.getState().runtime?.phase).toBe('finished');
    expect(useRouteStore.getState().progressByRouteId['xysg-boss-sweep']?.completedPointIds).toEqual(
      ['boss-1', 'boss-2'],
    );

    // Reset immediately while the earlier saveRouteProgress is still in-flight
    await useRouteStore.getState().resetRouteProgress('xysg-boss-sweep');
    expect(useRouteStore.getState().progressByRouteId['xysg-boss-sweep']).toBeUndefined();

    // Late-resolving stale save must NOT resurrect wiped progress
    resolveStaleSave({
      accountHash: 'acc1',
      routeId: 'xysg-boss-sweep',
      dayKey: '2026-05-10',
      completedSegmentIds: ['seg-boss-1'],
      completedPointIds: ['boss-1', 'boss-2'],
      activeSegmentIndex: 0,
      updatedAt: 1,
    });
    await Promise.resolve();
    await Promise.resolve();
    expect(useRouteStore.getState().progressByRouteId['xysg-boss-sweep']).toBeUndefined();
  });

  it('prevents 90ms auto-snap hijack after manual selectSegment while standing at another segment landing', () => {
    const threeSegRoute: PresetRouteDetail = {
      ...makeSweepDetail(),
      id: 'route-3seg',
      segments: [
        ...makeSweepDetail().segments,
        {
          id: 'seg-03',
          index: 3,
          label: '第三段',
          startTeleportId: 'tp-3',
          startTeleportName: '节点三',
          startTeleportPos: [3000, 0],
          startTeleportLandingPos: [3000, 0],
          distanceMeters: 300,
          points: [
            [3000, 0],
            [3300, 0],
          ],
        },
      ],
    };
    vi.spyOn(atlasApi, 'saveRouteProgress').mockImplementation(async (p) => ({
      accountHash: 'acc1',
      routeId: p.routeId,
      dayKey: p.dayKey ?? getGameDayKeyBeijing04(),
      completedSegmentIds: p.completedSegmentIds,
      completedPointIds: p.completedPointIds,
      activeSegmentIndex: p.activeSegmentIndex,
      updatedAt: Date.now(),
    }));

    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'route-3seg': threeSegRoute },
      selectedRouteId: 'route-3seg',
      runtime: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
      },
    });

    // Player is standing at seg-01 landing [100, 0]
    useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 100, y: 0 }));

    // Player manually clicks seg-03 (index 2)
    useRouteStore.getState().selectSegment(2);
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(2);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');
    expect(useRouteStore.getState().runtime?.awaitSnapDeparture).toBe(true);

    // 90ms telemetry ticks while still standing at seg-01 landing [100, 0] MUST NOT snap back to seg-01!
    const t1 = useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 100, y: 0 }));
    expect(t1.snappedToSegmentIndex).toBeNull();
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(2);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');
    expect(useRouteStore.getState().runtime?.suppressedSnapSegmentIds).toEqual(['seg-01']);

    const t2 = useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 102, y: 0 }));
    expect(t2.snappedToSegmentIndex).toBeNull();
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(2);
    expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');

    // Moving > 75m away from seg-01 clears suppression; later teleporting back to seg-01 snaps cleanly
    useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 200, y: 0 }));
    expect(useRouteStore.getState().runtime?.suppressedSnapSegmentIds).toBeUndefined();

    const tBack = useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 100, y: 0 }));
    expect(tBack.snappedToSegmentIndex).toBe(0);
    expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);
    expect(useRouteStore.getState().runtime?.phase).toBe('following');
  });

  it('tracks prevPlayerPos outside Zustand to block reverse-finish hijack and prevent 90ms subscriber churn', () => {
    const sweep = makeSweepDetail();
    vi.spyOn(atlasApi, 'saveRouteProgress').mockImplementation(async (p) => ({
      accountHash: 'acc1',
      routeId: p.routeId,
      dayKey: p.dayKey ?? getGameDayKeyBeijing04(),
      completedSegmentIds: p.completedSegmentIds,
      completedPointIds: p.completedPointIds,
      activeSegmentIndex: p.activeSegmentIndex,
      updatedAt: Date.now(),
    }));

    useRouteStore.setState({
      loaded: true,
      catalog: makeCatalog(),
      detailsById: { 'route-sweep': sweep },
      selectedRouteId: 'route-sweep',
      runtime: {
        phase: 'need_teleport',
        activeSegmentIndex: 0,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
      },
    });

    // 1. Zero-churn check in need_teleport when standing still or walking far from all segments
    const listener = vi.fn();
    const unsubscribe = useRouteStore.subscribe(listener);
    try {
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 2500, y: 2500 }));
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 2503, y: 2501 }));
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 2506, y: 2502 }));
      expect(listener).not.toHaveBeenCalled();

      // 2. Fly non-guided seg-02 ([1000, 0] -> [1300, 0]) in reverse into its start [1000, 0]
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 1120, y: 0 })); // 40%
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 1075, y: 0 })); // 25%
      const enterStart = useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 1030, y: 0 })); // 10%, within 45m
      const onLanding = useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 1000, y: 0 })); // 0%, right on landing
      expect(enterStart.snappedToSegmentIndex).toBeNull();
      expect(onLanding.snappedToSegmentIndex).toBeNull();
      expect(useRouteStore.getState().runtime?.activeSegmentIndex).toBe(0);
      expect(useRouteStore.getState().runtime?.phase).toBe('need_teleport');

      // 3. Zero-churn check in following when stationary or moving < 0.5% progress
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 100, y: 0 })); // teleport to seg-01 -> following
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 250, y: 0 })); // progress = 0.5
      listener.mockClear();
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 250, y: 0 }));
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 250.005, y: 0 }));
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 251, y: 0 })); // +0.33% < 0.5% -> skipped
      expect(listener).not.toHaveBeenCalled();

      // Moving >= 0.5% publishes runtime update cleanly
      useRouteStore.getState().applyTelemetry(makeTelemetry({ x: 252, y: 0 })); // +0.67% >= 0.5% -> publishes
      expect(listener).toHaveBeenCalledTimes(1);
      expect(useRouteStore.getState().runtime?.segmentProgress).toBeCloseTo(152 / 300, 4);
    } finally {
      unsubscribe();
    }
  });
});
