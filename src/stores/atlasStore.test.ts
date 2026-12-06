import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { extractFileBasename, formatBackupFilename } from '@/lib/backup';
import { atlasApi } from '@/lib/ipc';
import {
  getChipoSpawns,
  isPointCompleted,
  resetAtlasStoreInternalsForTest,
  resolveActiveArea,
  useAtlasStore,
} from '@/stores/atlasStore';
import { useRouteStore } from '@/stores/routeStore';
import {
  pointEncounterKind,
  pointInArea,
  type BootstrapPayload,
  type ChipoSpecies,
  type ExplorationArea,
  type MapDataset,
  type MapPoint,
  type PointProgressRecord,
  type TrackingTelemetry,
} from '@/types/atlas';

const SAMPLE_AREA: ExplorationArea = {
  id: 101,
  name: '牧场原野',
  outline: [
    [0, 0],
    [100, 0],
    [100, 100],
    [0, 100],
  ],
};

function makePoint(overrides: Partial<MapPoint>): MapPoint {
  return {
    id: 'p1',
    name: '测试点位',
    x: 50,
    y: 50,
    markerType: 'chipo_puzzle',
    icon: 'ChipoPuzzle',
    feature: 'ChipoPuzzle',
    regionCounted: true,
    areaId: 101,
    teleportLandingId: null,
    keys: ['k1', 'k2'],
    chipoIds: [],
    conditionalChipos: [],
    sceneImage: null,
    landmark: null,
    storyCondition: null,
    ...overrides,
  };
}

function makeRecord(overrides: Partial<PointProgressRecord>): PointProgressRecord {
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

describe('Atlas pure domain selectors', () => {
  it('checks point-in-polygon boundaries accurately', () => {
    expect(pointInArea(SAMPLE_AREA, 50, 50)).toBe(true);
    expect(pointInArea(SAMPLE_AREA, 150, 50)).toBe(false);
    expect(pointInArea(SAMPLE_AREA, -1, 20)).toBe(false);
  });

  it('resolves encounter completion by direct id or alias keys except chests/readings', () => {
    const puzzle = makePoint({ id: 'p-puzzle', icon: 'ChipoPuzzle', keys: ['alias-1'] });
    const chest = makePoint({ id: 'p-chest', icon: 'FixedChest', feature: 'None', keys: ['alias-1'] });

    const progress = {
      'alias-1': makeRecord({ pointKey: 'alias-1', status: 'automatic' }),
    };

    expect(isPointCompleted(puzzle, progress)).toBe(true);
    expect(isPointCompleted(chest, progress)).toBe(false);
    expect(pointEncounterKind(puzzle)).toBe('ChipoPuzzle');
    expect(pointEncounterKind(chest)).toBe('FixedChest');
  });

  it('resolves active subregion from follow telemetry or explicit id', () => {
    const dataset: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [],
    };
    const telemetry: TrackingTelemetry = {
      connected: true,
      gameStatus: 'ok',
      trackingActive: true,
      isFresh: true,
      isLoadingScreen: false,
      mapId: 'tc-100000',
      x: 42,
      y: 42,
      heading: 0,
      miniScale: 2,
      matchScore: 0.9,
      statusText: 'ok',
      activeAnchorName: null,
      activeAccountHash: null,
      accountVerified: false,
    };

    expect(resolveActiveArea(dataset, 'follow', telemetry)?.id).toBe(101);
    expect(resolveActiveArea(dataset, 'follow', { ...telemetry, isFresh: false })?.id).toBe(101);
    expect(
      resolveActiveArea(dataset, 'follow', { ...telemetry, mapId: 'tc-101000', isFresh: true }),
    ).toBeNull();
    expect(resolveActiveArea(dataset, 'all', telemetry)).toBeNull();
    expect(resolveActiveArea(dataset, 101, { ...telemetry, isFresh: false })?.id).toBe(101);
  });

  it('computes Chipo spawn progression and falls back to habitat anchors', () => {
    const sp1 = makePoint({ id: 's1', x: 10, y: 10, chipoIds: ['500023'] });
    const sp2 = makePoint({ id: 's2', x: 20, y: 20, chipoIds: ['500023'] });
    const habAnchor = makePoint({ id: 'anchor-1', x: 30, y: 30, chipoIds: [] });

    const dataset: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [sp1, sp2, habAnchor],
    };

    const speciesWithSpawns: ChipoSpecies = {
      id: '500023',
      number: '12',
      name: '苗鸡',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: null,
    };
    const direct = getChipoSpawns(dataset, speciesWithSpawns, SAMPLE_AREA, ['s1']);
    expect(direct.habitatOnly).toBe(false);
    expect(direct.all.map((p) => p.id)).toEqual(['s1', 's2']);
    expect(direct.remaining.map((p) => p.id)).toEqual(['s2']);

    const habitatSpecies: ChipoSpecies = {
      id: '500999',
      number: '99',
      name: '栖息奇波',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: [],
      habitats: [{ map: 'tc-100000', anchor: 'anchor-1' }],
      portrait: null,
    };
    const hab = getChipoSpawns(dataset, habitatSpecies, SAMPLE_AREA, []);
    expect(hab.habitatOnly).toBe(true);
    expect(hab.all.map((p) => p.id)).toEqual(['anchor-1']);
  });
});

describe('Elevation & Progress Data Management workflows', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetAtlasStoreInternalsForTest();
    useAtlasStore.setState({
      initialized: false,
      loadingMap: false,
      currentMapId: 'tc-100000',
      dataset: null,
      elevation: null,
      dataModalMode: null,
      pendingRestorePath: null,
      toasts: [],
      account: null,
      accounts: [],
      scanRuns: [],
      theme: 'dark',
      desktopMode: 'standalone',
      overlayInteractive: false,
      dockLayout: {
        docked: false,
        leftWidth: 420,
        topHeight: 244,
        gameWidth: 0,
        gameHeight: 0,
      },
      autoRegion: true,
      guideHotkey: 'F7',
      toggleHotkey: 'Alt+M',
      stopHotkey: 'F8',
      hotkeyModalOpen: false,
      pointProgress: {},
      customImages: {},
      chipoProgress: {},
      activeArchiveRunId: null,
      selectedAreaMode: 'follow',
      activeAreaId: null,
      selectedPointId: 'p1',
      selectedChipoId: null,
      selectedSpawnPointId: null,
      chipoCompletedRoutes: { 'tc-100000:500023': ['s1'] },
      calibrationOpen: false,
      calibrationLandmarks: [],
      pendingMiniLandmark: null,
      mapFocusRequest: null,
      followPlayerSeq: 0,
    });
  });

  afterEach(() => {
    resetAtlasStoreInternalsForTest();
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it('formats backup filenames and extracts Windows/POSIX basenames cleanly', () => {
    expect(formatBackupFilename(new Date(2026, 3, 9))).toBe('starbond-atlas-backup-20260409.json');
    expect(extractFileBasename('D:\\Backups\\starbond-atlas-backup-20260409.json')).toBe(
      'starbond-atlas-backup-20260409.json',
    );
    expect(extractFileBasename('/tmp/atlas/my-backup.json')).toBe('my-backup.json');
  });

  it('refreshes elevation status and reports UAC failure with a warning toast', async () => {
    vi.spyOn(atlasApi, 'getElevationStatus').mockResolvedValue({
      appElevated: false,
      gameRunning: true,
      gameElevated: true,
      needsElevation: true,
    });
    vi.spyOn(atlasApi, 'relaunchAsAdmin').mockRejectedValue(new Error('用户取消了 UAC 提权授权'));

    await useAtlasStore.getState().refreshElevationStatus();
    expect(useAtlasStore.getState().elevation).toEqual({
      appElevated: false,
      gameRunning: true,
      gameElevated: true,
      needsElevation: true,
    });

    await useAtlasStore.getState().relaunchAsAdmin();
    const toasts = useAtlasStore.getState().toasts;
    expect(toasts).toHaveLength(1);
    expect(toasts[0].tone).toBe('warning');
    expect(toasts[0].detail).toContain('用户取消了 UAC 提权授权');
  });

  it('handles backup restore confirmation, full state refresh, and scoped progress reset', async () => {
    const restoredBootstrap: BootstrapPayload = {
      maps: { packageVersion: '2.0', maps: [] },
      chipoCatalog: { packageVersion: '2.0', spriteSheet: '', cellSize: 64, columns: 10, items: [] },
      areaRoster: { areas: [] },
      account: {
        accountHash: 'uid_abc',
        alias: '恢复账号',
        starLevel: 45,
        homeLevel: 30,
        mainStoryTitle: '星脉之章',
        mainStoryObjective: null,
        hasStoryImage: false,
        updatedAt: 100,
      },
      accounts: [
        {
          accountHash: 'uid_abc',
          alias: '恢复账号',
          starLevel: 45,
          homeLevel: 30,
          mainStoryTitle: '星脉之章',
          mainStoryObjective: null,
          hasStoryImage: false,
          updatedAt: 100,
        },
      ],
      ocrState: 'ready',
      desktopMode: 'standalone',
      elevation: {
        appElevated: true,
        gameRunning: false,
        gameElevated: null,
        needsElevation: false,
      },
      scanRuns: [
        {
          runId: 'run-1',
          accountHash: 'uid_abc',
          isSupplement: false,
          isComplete: true,
          confirmedCount: 215,
          totalCount: 215,
          elapsedMs: 12000,
          createdAt: 100,
        },
      ],
      telemetry: useAtlasStore.getState().telemetry,
      guideHotkey: 'F9',
      theme: 'light',
    };

    const mockDataset: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [],
    };

    vi.spyOn(atlasApi, 'importProgressBackup').mockResolvedValue({
      accountsCount: 1,
      pointsCount: 42,
      chiposCount: 18,
      scanRunsCount: 1,
      restoredAccountHash: 'uid_abc',
    });
    vi.spyOn(atlasApi, 'getBootstrapData').mockResolvedValue(restoredBootstrap);
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: mockDataset,
      progress: [makeRecord({ pointKey: 'restored-pt', status: 'manual' })],
      customImages: {},
    });
    vi.spyOn(atlasApi, 'getChipoProgressList').mockResolvedValue([]);

    useAtlasStore.getState().openRestoreConfirm('C:\\backup\\atlas.json');
    expect(useAtlasStore.getState().dataModalMode).toBe('restore');
    expect(useAtlasStore.getState().pendingRestorePath).toBe('C:\\backup\\atlas.json');

    const restored = await useAtlasStore.getState().importProgressBackup('C:\\backup\\atlas.json');
    expect(restored).toBe(true);
    expect(useAtlasStore.getState().dataModalMode).toBeNull();
    expect(useAtlasStore.getState().pendingRestorePath).toBeNull();
    expect(useAtlasStore.getState().account?.accountHash).toBe('uid_abc');
    expect(useAtlasStore.getState().accounts).toHaveLength(1);
    expect(useAtlasStore.getState().scanRuns).toHaveLength(1);
    expect(useAtlasStore.getState().theme).toBe('light');
    expect(useAtlasStore.getState().guideHotkey).toBe('F9');
    expect(useAtlasStore.getState().pointProgress['restored-pt']?.status).toBe('manual');
    expect(useAtlasStore.getState().toasts.at(-1)?.tone).toBe('success');

    // Now test scoped reset ('points_only')
    const resetSpy = vi.spyOn(atlasApi, 'resetProgress').mockResolvedValue({
      scope: 'points_only',
      clearedPoints: 42,
      clearedChipos: 0,
      clearedScanRuns: 0,
    });
    vi.spyOn(atlasApi, 'listScanRuns').mockResolvedValue(restoredBootstrap.scanRuns);
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: mockDataset,
      progress: [],
      customImages: {},
    });

    useAtlasStore.getState().openResetModal();
    expect(useAtlasStore.getState().dataModalMode).toBe('reset');

    const didReset = await useAtlasStore.getState().resetProgress('points_only');
    expect(didReset).toBe(true);
    expect(resetSpy).toHaveBeenCalledWith('points_only');
    expect(useAtlasStore.getState().dataModalMode).toBeNull();
    expect(useAtlasStore.getState().pointProgress).toEqual({});
    expect(useAtlasStore.getState().toasts.at(-1)?.detail).toContain('42 处探索点位');
  });

  it('selectChipo keeps camera centered on player when Chipo exists on player map, and focuses spawn only cross-region', async () => {
    const localSpecies: ChipoSpecies = {
      id: '17',
      name: '蒜鸟',
      number: 'NO.17',
      rewardGoal: 5,
      regions: ['tc-100000'],
      spawnRegions: ['tc-100000'],
      habitats: [],
      portrait: null,
    };
    const remoteSpecies: ChipoSpecies = {
      id: '99',
      name: '异区奇波',
      number: 'NO.99',
      rewardGoal: 5,
      regions: ['tc-101000'],
      spawnRegions: ['tc-101000'],
      habitats: [],
      portrait: null,
    };
    const ds100: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [makePoint({ id: 'sp-17', x: 5100, y: 5200, chipoIds: ['17'] })],
    };
    const ds101: MapDataset = {
      map: {
        id: 'tc-101000',
        name: '弗利斯城邦',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [],
      points: [makePoint({ id: 'sp-99', x: 3200, y: 4100, chipoIds: ['99'] })],
    };

    vi.spyOn(atlasApi, 'getMapBundle').mockImplementation(async (mapId) => ({
      dataset: mapId === 'tc-101000' ? ds101 : ds100,
      progress: [],
      customImages: {},
    }));

    useAtlasStore.setState({
      currentMapId: 'tc-100000',
      dataset: ds100,
      chipoCatalog: {
        packageVersion: '3217420',
        spriteSheet: 'chipo/sprites.webp',
        cellSize: 96,
        columns: 16,
        items: [localSpecies, remoteSpecies],
      },
      mapFocusRequest: { x: 100, y: 100, seq: 3 },
      followPlayerSeq: 1,
      telemetry: {
        ...useAtlasStore.getState().telemetry,
        connected: true,
        trackingActive: true,
        isFresh: true,
        mapId: 'tc-100000',
        x: 4312,
        y: 5484,
      },
    });

    // Selecting a Chipo available on the player's current map must return focus to player
    await useAtlasStore.getState().selectChipo('17');
    expect(useAtlasStore.getState().selectedChipoId).toBe('17');
    expect(useAtlasStore.getState().mapFocusRequest).toBeNull();
    expect(useAtlasStore.getState().followPlayerSeq).toBe(2);

    // Selecting a Chipo only in another region switches to that map and focuses its spawn
    await useAtlasStore.getState().selectChipo('99');
    expect(useAtlasStore.getState().currentMapId).toBe('tc-101000');
    expect(useAtlasStore.getState().mapFocusRequest?.x).toBe(3200);
    expect(useAtlasStore.getState().mapFocusRequest?.y).toBe(4100);

    // Clicking back to a Chipo on the player's live map jumps back to player map & player camera
    await useAtlasStore.getState().selectChipo('17');
    expect(useAtlasStore.getState().currentMapId).toBe('tc-100000');
    expect(useAtlasStore.getState().mapFocusRequest).toBeNull();
    expect(useAtlasStore.getState().followPlayerSeq).toBe(3);
  });

  it('[P1-D1] undoPoint() passes undefined for generic undo while undoPoint(true) targets automatic only', async () => {
    const undoSpy = vi.spyOn(atlasApi, 'undoLastPoint').mockResolvedValue({
      id: 1,
      accountHash: 'u1',
      mapId: 'tc-100000',
      pointKey: 'p1',
      previousStatus: 'uncompleted',
      label: '自动奇遇点',
      isAutomatic: true,
    });
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: {
        map: {
          id: 'tc-100000',
          name: '新芽山谷',
          width: 8192,
          height: 8192,
          minZoom: 2,
          maxZoom: 6,
          overviewImage: null,
          tileGrid: null,
          tileUrl: null,
        },
        areas: [],
        points: [],
      },
      progress: [],
      customImages: {},
    });

    await useAtlasStore.getState().undoPoint();
    expect(undoSpy).toHaveBeenNthCalledWith(1, undefined);

    await useAtlasStore.getState().undoPoint(true);
    expect(undoSpy).toHaveBeenNthCalledWith(2, true);
  });

  it('[P1-D3] locatePlayerNow(true) switches view back to tele.mapId AND triggers relocate with one-shot sync', async () => {
    const makeDs = (id: string): MapDataset => ({
      map: {
        id,
        name: id,
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [],
      points: [],
    });

    const bundleSpy = vi.spyOn(atlasApi, 'getMapBundle').mockImplementation(async (mapId) => ({
      dataset: makeDs(mapId),
      progress: [],
      customImages: {},
    }));
    const relocateSpy = vi.spyOn(atlasApi, 'triggerRelocate').mockResolvedValue();

    // User is viewing tc-101000 while player is actually on tc-100000
    useAtlasStore.setState({
      currentMapId: 'tc-101000',
      dataset: makeDs('tc-101000'),
      autoRegion: false,
      telemetry: {
        ...useAtlasStore.getState().telemetry,
        connected: true,
        trackingActive: true,
        isFresh: true,
        mapId: 'tc-100000',
        x: 3200,
        y: 4100,
      },
    });

    await useAtlasStore.getState().locatePlayerNow(true);
    expect(useAtlasStore.getState().currentMapId).toBe('tc-100000');
    expect(bundleSpy).toHaveBeenCalledWith('tc-100000');
    expect(relocateSpy).toHaveBeenCalledWith(null);

    // Simulate one-shot pendingSyncToPlayerMap when user inspected another map while relocate ran
    // and fresh relocated telemetry returns on the SAME prev.mapId ('tc-100000') even with autoRegion=false
    useAtlasStore.setState({ currentMapId: 'tc-101000', dataset: makeDs('tc-101000') });
    useAtlasStore.getState().updateTelemetry({
      ...useAtlasStore.getState().telemetry,
      isFresh: true,
      mapId: 'tc-100000',
      x: 3210,
      y: 4110,
    });
    await vi.runAllTimersAsync();
    expect(useAtlasStore.getState().currentMapId).toBe('tc-100000');

    // One-shot flag must now be consumed: inspecting tc-101000 again should NOT be forced back
    useAtlasStore.setState({ currentMapId: 'tc-101000', dataset: makeDs('tc-101000') });
    useAtlasStore.getState().updateTelemetry({
      ...useAtlasStore.getState().telemetry,
      isFresh: true,
      mapId: 'tc-100000',
      x: 3220,
      y: 4120,
    });
    await vi.runAllTimersAsync();
    expect(useAtlasStore.getState().currentMapId).toBe('tc-101000');
  });

  it('[P1-D4] applyCalibration preserves calibrationOpen=true so a 2nd calibration is never locked out', async () => {
    vi.spyOn(atlasApi, 'applyManualCalibration').mockResolvedValue(1.42);
    useAtlasStore.setState({
      calibrationOpen: true,
      calibrationLandmarks: [
        { from: { x: 80, y: 80 }, to: { x: 1000, y: 1000 } },
        { from: { x: 110, y: 110 }, to: { x: 1200, y: 1200 } },
      ],
      pendingMiniLandmark: { x: 95, y: 95 },
    });

    await useAtlasStore.getState().applyCalibration();
    expect(useAtlasStore.getState().calibrationOpen).toBe(true);
    expect(useAtlasStore.getState().calibrationLandmarks).toEqual([]);
    expect(useAtlasStore.getState().pendingMiniLandmark).toBeNull();
  });

  it('[P1-D5] loadMapProgressOnly clears selectedPointId when that point becomes completed', async () => {
    const pt = makePoint({ id: 'p-auto', keys: ['alias-auto'] });
    const ds: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [],
      points: [pt],
    };

    useAtlasStore.setState({
      currentMapId: 'tc-100000',
      dataset: ds,
      selectedPointId: 'p-auto',
      pointProgress: {},
    });

    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: ds,
      progress: [makeRecord({ pointKey: 'alias-auto', status: 'automatic' })],
      customImages: {},
    });

    await useAtlasStore.getState().loadMapProgressOnly();
    expect(useAtlasStore.getState().selectedPointId).toBeNull();
  });

  it('[P1-D6] guards async races in loadMap, loadMapProgressOnly, selectChipo, and bootstrap', async () => {
    const makeDs = (id: string, points: MapPoint[] = []): MapDataset => ({
      map: {
        id,
        name: id,
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [],
      points,
    });

    // 1. Out-of-order loadMap: slow map A must not overwrite fast map B
    let resolveA!: () => void;
    const pA = new Promise<void>((r) => {
      resolveA = r;
    });
    vi.spyOn(atlasApi, 'getMapBundle').mockImplementation(async (mapId) => {
      if (mapId === 'tc-100000') {
        await pA;
      }
      return {
        dataset: makeDs(mapId),
        progress: [makeRecord({ mapId, pointKey: `pt-${mapId}` })],
        customImages: {},
      };
    });

    const loadA = useAtlasStore.getState().loadMap('tc-100000', false);
    const loadB = useAtlasStore.getState().loadMap('tc-101000', false);
    await loadB;
    expect(useAtlasStore.getState().dataset?.map.id).toBe('tc-101000');

    resolveA();
    await loadA;
    expect(useAtlasStore.getState().dataset?.map.id).toBe('tc-101000');
    expect(useAtlasStore.getState().pointProgress['pt-tc-101000']).toBeDefined();
    expect(useAtlasStore.getState().pointProgress['pt-tc-100000']).toBeUndefined();

    // 2. Stale loadMapProgressOnly aborted when currentMapId changes mid-flight
    let resolveProg!: () => void;
    const pProg = new Promise<void>((r) => {
      resolveProg = r;
    });
    vi.spyOn(atlasApi, 'getMapBundle').mockImplementationOnce(async () => {
      await pProg;
      return {
        dataset: makeDs('tc-101000'),
        progress: [makeRecord({ mapId: 'tc-101000', pointKey: 'stale-pt' })],
        customImages: {},
      };
    });
    const staleProg = useAtlasStore.getState().loadMapProgressOnly();
    useAtlasStore.setState({ currentMapId: 'tc-200000', pointProgress: {} });
    resolveProg();
    await staleProg;
    expect(useAtlasStore.getState().pointProgress['stale-pt']).toBeUndefined();

    // 3. selectChipo race: earlier slow selection must not steal camera focus after a newer selection
    let resolveSlowMap!: () => void;
    const pSlowMap = new Promise<void>((r) => {
      resolveSlowMap = r;
    });
    const spSlow: ChipoSpecies = {
      id: 'slow-1',
      name: '慢奇波',
      number: '1',
      rewardGoal: 5,
      regions: ['tc-200000'],
      spawnRegions: ['tc-200000'],
      habitats: [],
      portrait: null,
    };
    const spFast: ChipoSpecies = {
      id: 'fast-2',
      name: '快奇波',
      number: '2',
      rewardGoal: 5,
      regions: ['tc-101000'],
      spawnRegions: ['tc-101000'],
      habitats: [],
      portrait: null,
    };
    const ds101 = makeDs('tc-101000', [makePoint({ id: 'sp-fast', x: 2222, y: 3333, chipoIds: ['fast-2'] })]);
    const ds200 = makeDs('tc-200000', [makePoint({ id: 'sp-slow', x: 7777, y: 7777, chipoIds: ['slow-1'] })]);
    vi.spyOn(atlasApi, 'getMapBundle').mockImplementation(async (mapId) => {
      if (mapId === 'tc-200000') {
        await pSlowMap;
        return { dataset: ds200, progress: [], customImages: {} };
      }
      return { dataset: ds101, progress: [], customImages: {} };
    });
    useAtlasStore.setState({
      currentMapId: 'tc-100000',
      dataset: makeDs('tc-100000'),
      chipoCatalog: { packageVersion: '1', spriteSheet: '', cellSize: 80, columns: 12, items: [spSlow, spFast] },
      telemetry: { ...useAtlasStore.getState().telemetry, mapId: 'tc-100000', x: null, y: null },
      mapFocusRequest: null,
    });
    const selSlow = useAtlasStore.getState().selectChipo('slow-1');
    const selFast = useAtlasStore.getState().selectChipo('fast-2');
    await selFast;
    expect(useAtlasStore.getState().mapFocusRequest).toMatchObject({ x: 2222, y: 3333 });
    resolveSlowMap();
    await selSlow;
    expect(useAtlasStore.getState().selectedChipoId).toBe('fast-2');
    expect(useAtlasStore.getState().mapFocusRequest).toMatchObject({ x: 2222, y: 3333 });

    // 4. bootstrap: dedupes StrictMode double calls, preserves live dock/mode/telemetry, and prefers telemetry.mapId
    resetAtlasStoreInternalsForTest();
    useAtlasStore.setState({
      initialized: false,
      desktopMode: 'standalone',
      dockLayout: { docked: false, leftWidth: 420, topHeight: 244, gameWidth: 0, gameHeight: 0 },
    });
    let resolveBoot!: () => void;
    const bootGate = new Promise<void>((r) => {
      resolveBoot = r;
    });
    const bootSpy = vi.spyOn(atlasApi, 'getBootstrapData').mockImplementation(async () => {
      await bootGate;
      return {
        maps: {
          packageVersion: '3.0',
          maps: [
            makeDs('tc-100000').map,
            makeDs('tc-101000').map,
          ],
        },
        chipoCatalog: { packageVersion: '3.0', spriteSheet: '', cellSize: 80, columns: 12, items: [] },
        areaRoster: { areas: [] },
        account: {
          accountHash: 'u1',
          alias: '主号',
          starLevel: 10,
          homeLevel: 10,
          mainStoryTitle: null,
          mainStoryObjective: null,
          hasStoryImage: false,
          updatedAt: 1,
        },
        accounts: [],
        ocrState: 'ready',
        desktopMode: 'standalone',
        dockLayout: { docked: false, leftWidth: 420, topHeight: 244, gameWidth: 0, gameHeight: 0 },
        scanRuns: [],
        telemetry: {
          ...useAtlasStore.getState().telemetry,
          mapId: 'tc-101000',
          x: 1000,
          y: 1000,
        },
        guideHotkey: 'F7',
        theme: 'dark',
      };
    });
    vi.spyOn(atlasApi, 'getMapBundle').mockImplementation(async (mapId) => ({
      dataset: makeDs(mapId),
      progress: [],
      customImages: {},
    }));
    vi.spyOn(atlasApi, 'getChipoProgressList').mockResolvedValue([]);

    const b1 = useAtlasStore.getState().bootstrap();
    const b2 = useAtlasStore.getState().bootstrap();
    // Live events arrive mid-bootstrap!
    useAtlasStore.getState().setDockLayout({
      docked: true,
      leftWidth: 500,
      topHeight: 260,
      gameWidth: 1280,
      gameHeight: 720,
    });
    useAtlasStore.getState().setDesktopModeState('snap_dock');
    resolveBoot();
    await Promise.all([b1, b2]);

    expect(bootSpy).toHaveBeenCalledTimes(1);
    expect(useAtlasStore.getState().currentMapId).toBe('tc-101000');
    expect(useAtlasStore.getState().dockLayout.docked).toBe(true);
    expect(useAtlasStore.getState().dockLayout.leftWidth).toBe(500);
    expect(useAtlasStore.getState().desktopMode).toBe('snap_dock');
  });

  it('[P1-D7] selectChipo cross-map branch ignores other-map telemetry coordinates when choosing focus spawn', async () => {
    const spRemote: ChipoSpecies = {
      id: '88',
      name: '远区波',
      number: '88',
      rewardGoal: 5,
      regions: ['tc-101000'],
      spawnRegions: ['tc-101000'],
      habitats: [],
      portrait: null,
    };
    const cornerSpawn = makePoint({ id: 'sp-corner', x: 100, y: 100, chipoIds: ['88'] });
    const centerSpawn = makePoint({ id: 'sp-center', x: 4100, y: 4100, chipoIds: ['88'] });
    const ds101: MapDataset = {
      map: {
        id: 'tc-101000',
        name: '弗利斯城邦',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [],
      points: [cornerSpawn, centerSpawn],
    };

    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: ds101,
      progress: [],
      customImages: {},
    });

    useAtlasStore.setState({
      currentMapId: 'tc-100000',
      dataset: {
        map: {
          id: 'tc-100000',
          name: '新芽山谷',
          width: 8192,
          height: 8192,
          minZoom: 2,
          maxZoom: 6,
          overviewImage: null,
          tileGrid: null,
          tileUrl: null,
        },
        areas: [],
        points: [],
      },
      chipoCatalog: { packageVersion: '1', spriteSheet: '', cellSize: 80, columns: 12, items: [spRemote] },
      // Player is at (90, 90) on tc-100000 — must NOT bias tc-101000 toward cornerSpawn!
      telemetry: {
        ...useAtlasStore.getState().telemetry,
        mapId: 'tc-100000',
        x: 90,
        y: 90,
      },
    });

    await useAtlasStore.getState().selectChipo('88');
    expect(useAtlasStore.getState().currentMapId).toBe('tc-101000');
    expect(useAtlasStore.getState().mapFocusRequest).toMatchObject({ x: 4100, y: 4100 });
  });

  it('[P2-1] setCustomPointPhoto appends monotonic cache-busting query and surfaces errors as warning toast', async () => {
    vi.spyOn(atlasApi, 'saveCustomScenePhoto')
      .mockResolvedValueOnce('https://asset.localhost/custom/p1.png')
      .mockResolvedValueOnce('https://asset.localhost/custom/p1.png')
      .mockRejectedValueOnce(new Error('图片体积超过 15MB 限制'));

    await useAtlasStore.getState().setCustomPointPhoto('p1', 'C:\\pic1.png');
    const firstUrl = useAtlasStore.getState().customImages['p1'];
    expect(firstUrl).toMatch(/^https:\/\/asset\.localhost\/custom\/p1\.png\?v=\d+$/);

    await useAtlasStore.getState().setCustomPointPhoto('p1', 'C:\\pic2.png');
    const secondUrl = useAtlasStore.getState().customImages['p1'];
    expect(secondUrl).toMatch(/^https:\/\/asset\.localhost\/custom\/p1\.png\?v=\d+$/);
    expect(secondUrl).not.toBe(firstUrl);

    // Error shows Chinese warning toast without throwing unhandled
    await useAtlasStore.getState().setCustomPointPhoto('p1', 'C:\\huge.png');
    const lastToast = useAtlasStore.getState().toasts.at(-1);
    expect(lastToast?.tone).toBe('warning');
    expect(lastToast?.detail).toContain('15MB');
  });

  it('[P2-2] account switch clears activeArchiveRunId, refreshes chipo/map progress, and refreshes account/accounts/scanRuns only', async () => {
    const chipoSpy = vi.spyOn(atlasApi, 'getChipoProgressList').mockResolvedValue([]);
    const ds: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [],
      points: [],
    };
    const bundleSpy = vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: ds,
      progress: [],
      customImages: {},
    });
    vi.spyOn(atlasApi, 'getBootstrapData').mockResolvedValue({
      maps: { packageVersion: '3.0', maps: [] },
      chipoCatalog: { packageVersion: '3.0', spriteSheet: '', cellSize: 80, columns: 12, items: [] },
      areaRoster: { areas: [] },
      account: {
        accountHash: 'uid_new',
        alias: '小号',
        starLevel: 20,
        homeLevel: 12,
        mainStoryTitle: '新主线',
        mainStoryObjective: null,
        hasStoryImage: false,
        updatedAt: 200,
      },
      accounts: [
        {
          accountHash: 'uid_new',
          alias: '小号',
          starLevel: 20,
          homeLevel: 12,
          mainStoryTitle: '新主线',
          mainStoryObjective: null,
          hasStoryImage: false,
          updatedAt: 200,
        },
      ],
      ocrState: 'ready',
      desktopMode: 'standalone',
      scanRuns: [
        {
          runId: 'run-new',
          accountHash: 'uid_new',
          isSupplement: false,
          isComplete: true,
          confirmedCount: 100,
          totalCount: 215,
          elapsedMs: 5000,
          createdAt: 200,
        },
      ],
      telemetry: useAtlasStore.getState().telemetry,
      guideHotkey: 'F7',
      theme: 'dark',
    });

    useAtlasStore.setState({
      currentMapId: 'tc-100000',
      dataset: ds,
      activeArchiveRunId: 'old-account-run',
      telemetry: { ...useAtlasStore.getState().telemetry, activeAccountHash: 'uid_old' },
    });

    useAtlasStore.getState().updateTelemetry({
      ...useAtlasStore.getState().telemetry,
      activeAccountHash: 'uid_new',
    });
    await vi.runAllTimersAsync();

    expect(chipoSpy).toHaveBeenCalledWith(null);
    expect(useAtlasStore.getState().activeArchiveRunId).toBeNull();
    expect(bundleSpy).toHaveBeenCalledWith('tc-100000');
    expect(useAtlasStore.getState().account?.accountHash).toBe('uid_new');
    expect(useAtlasStore.getState().accounts).toHaveLength(1);
    expect(useAtlasStore.getState().scanRuns[0]?.runId).toBe('run-new');
    expect(useAtlasStore.getState().dataset).toBe(ds);
  });

  it('[P2-3] triggerRelocate syncs currentMapId for anchor relocates, and loadMap clears calibration landmarks on map switch', async () => {
    const callOrder: string[] = [];
    const cfgSpy = vi.spyOn(atlasApi, 'setTrackingConfig').mockImplementation(async () => {
      callOrder.push('setTrackingConfig');
    });
    const relSpy = vi.spyOn(atlasApi, 'triggerRelocate').mockImplementation(async () => {
      callOrder.push('triggerRelocate');
    });

    useAtlasStore.setState({ currentMapId: 'tc-101000', autoRegion: true });
    await useAtlasStore.getState().triggerRelocate('anchor-42');
    expect(cfgSpy).toHaveBeenCalledWith(true, true, 'tc-101000');
    expect(relSpy).toHaveBeenCalledWith('anchor-42');
    expect(callOrder).toEqual(['setTrackingConfig', 'triggerRelocate']);

    // Switching to another map clears in-progress calibration landmarks & pending mini point
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: {
        map: {
          id: 'tc-100000',
          name: '新芽山谷',
          width: 8192,
          height: 8192,
          minZoom: 2,
          maxZoom: 6,
          overviewImage: null,
          tileGrid: null,
          tileUrl: null,
        },
        areas: [],
        points: [],
      },
      progress: [],
      customImages: {},
    });
    useAtlasStore.setState({
      currentMapId: 'tc-101000',
      calibrationLandmarks: [{ from: { x: 80, y: 80 }, to: { x: 1000, y: 1000 } }],
      pendingMiniLandmark: { x: 90, y: 90 },
    });
    await useAtlasStore.getState().loadMap('tc-100000', false);
    expect(useAtlasStore.getState().calibrationLandmarks).toEqual([]);
    expect(useAtlasStore.getState().pendingMiniLandmark).toBeNull();
  });

  it('[P2-5] resetProgress(points_only) skips refreshChipoProgress and preserves activeArchiveRunId', async () => {
    const chipoSpy = vi.spyOn(atlasApi, 'getChipoProgressList').mockResolvedValue([]);
    vi.spyOn(atlasApi, 'resetProgress').mockResolvedValue({
      scope: 'points_only',
      clearedPoints: 12,
      clearedChipos: 0,
      clearedScanRuns: 0,
    });
    vi.spyOn(atlasApi, 'listScanRuns').mockResolvedValue([]);
    vi.spyOn(atlasApi, 'getBootstrapData').mockRejectedValue(new Error('skip'));
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: {
        map: {
          id: 'tc-100000',
          name: '新芽山谷',
          width: 8192,
          height: 8192,
          minZoom: 2,
          maxZoom: 6,
          overviewImage: null,
          tileGrid: null,
          tileUrl: null,
        },
        areas: [],
        points: [],
      },
      progress: [],
      customImages: {},
    });

    useAtlasStore.setState({ activeArchiveRunId: 'historical-run-9' });
    const ok = await useAtlasStore.getState().resetProgress('points_only');
    expect(ok).toBe(true);
    expect(chipoSpy).not.toHaveBeenCalled();
    expect(useAtlasStore.getState().activeArchiveRunId).toBe('historical-run-9');
  });

  it('[3.1 Blocker-1] importProgressBackup and resetProgress(all) refresh useRouteStore so stale route progress is never resurrected', async () => {
    const refreshRouteSpy = vi
      .spyOn(useRouteStore.getState(), 'refreshProgressForAccount')
      .mockResolvedValue();
    vi.spyOn(atlasApi, 'importProgressBackup').mockResolvedValue({
      accountsCount: 1,
      pointsCount: 10,
      chiposCount: 5,
      scanRunsCount: 1,
      restoredAccountHash: 'acc1',
    });
    vi.spyOn(atlasApi, 'resetProgress').mockResolvedValue({
      scope: 'all',
      clearedPoints: 10,
      clearedChipos: 5,
      clearedScanRuns: 1,
    });
    vi.spyOn(atlasApi, 'listScanRuns').mockResolvedValue([]);
    vi.spyOn(atlasApi, 'getBootstrapData').mockRejectedValue(new Error('skip'));
    vi.spyOn(atlasApi, 'getChipoProgressList').mockResolvedValue([]);
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: {
        map: {
          id: 'tc-100000',
          name: '新芽山谷',
          width: 8192,
          height: 8192,
          minZoom: 2,
          maxZoom: 6,
          overviewImage: null,
          tileGrid: null,
          tileUrl: null,
        },
        areas: [],
        points: [],
      },
      progress: [],
      customImages: {},
    });

    const imported = await useAtlasStore.getState().importProgressBackup('C:/backup.json');
    expect(imported).toBe(true);
    expect(refreshRouteSpy).toHaveBeenCalledTimes(1);

    const resetAll = await useAtlasStore.getState().resetProgress('all');
    expect(resetAll).toBe(true);
    expect(refreshRouteSpy).toHaveBeenCalledTimes(2);
  });

  it('manages custom hotkeys modal, saves all 3 bindings, formats overlay toast, and guards conflicts', async () => {
    useAtlasStore.getState().openHotkeyModal();
    expect(useAtlasStore.getState().hotkeyModalOpen).toBe(true);
    useAtlasStore.getState().closeHotkeyModal();
    expect(useAtlasStore.getState().hotkeyModalOpen).toBe(false);

    const setHotkeysSpy = vi.spyOn(atlasApi, 'setHotkeys').mockResolvedValueOnce({
      guideHotkey: 'Mouse4',
      toggleHotkey: 'Mouse5',
      stopHotkey: 'Delete',
    });

    const ok = await useAtlasStore.getState().setHotkeys({
      guideHotkey: 'Mouse4',
      toggleHotkey: 'Mouse5',
      stopHotkey: 'Delete',
    });
    expect(ok).toBe(true);
    expect(setHotkeysSpy).toHaveBeenCalledWith({
      guideHotkey: 'Mouse4',
      toggleHotkey: 'Mouse5',
      stopHotkey: 'Delete',
    });
    expect(useAtlasStore.getState().guideHotkey).toBe('Mouse4');
    expect(useAtlasStore.getState().toggleHotkey).toBe('Mouse5');
    expect(useAtlasStore.getState().stopHotkey).toBe('Delete');
    expect(useAtlasStore.getState().toasts.at(-1)?.tone).toBe('success');
    expect(useAtlasStore.getState().toasts.at(-1)?.detail).toContain('鼠标侧键4');

    // Overlay desktop mode toast uses dynamic toggleHotkey display
    vi.spyOn(atlasApi, 'setDesktopMode').mockResolvedValue('overlay');
    await useAtlasStore.getState().setDesktopMode('overlay');
    expect(useAtlasStore.getState().toasts.at(-1)?.title).toContain('按 鼠标侧键5 随时呼出大地图');

    // Quick setGuideHotkey rejects conflicting binding without calling backend
    await useAtlasStore.getState().setGuideHotkey('Mouse5');
    expect(setHotkeysSpy).toHaveBeenCalledTimes(1);
    expect(useAtlasStore.getState().guideHotkey).toBe('Mouse4');
    expect(useAtlasStore.getState().toasts.at(-1)?.tone).toBe('warning');

    // Backend error returns false and surfaces warning toast without mutating state
    setHotkeysSpy.mockRejectedValueOnce(new Error('热键被其他应用占用'));
    const failed = await useAtlasStore.getState().setHotkeys({
      guideHotkey: 'F6',
      toggleHotkey: 'Alt+Q',
      stopHotkey: 'F10',
    });
    expect(failed).toBe(false);
    expect(useAtlasStore.getState().guideHotkey).toBe('Mouse4');
    expect(useAtlasStore.getState().toasts.at(-1)?.tone).toBe('warning');
    expect(useAtlasStore.getState().toasts.at(-1)?.detail).toContain('热键被其他应用占用');
  });

  it('[v3.2.2 perf] deduplicates identical telemetry ticks and caches sticky activeAreaId across loadMap/telemetry/area changes', async () => {
    const ds: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 2,
        maxZoom: 6,
        overviewImage: null,
        tileGrid: null,
        tileUrl: null,
      },
      areas: [SAMPLE_AREA],
      points: [],
    };
    vi.spyOn(atlasApi, 'getMapBundle').mockResolvedValue({
      dataset: ds,
      progress: [],
      customImages: {},
    });

    useAtlasStore.setState({
      telemetry: {
        ...useAtlasStore.getState().telemetry,
        mapId: 'tc-100000',
        x: null,
        y: null,
        isFresh: false,
      },
    });
    await useAtlasStore.getState().loadMap('tc-100000', false);
    expect(useAtlasStore.getState().activeAreaId).toBeNull();

    const insideTele: TrackingTelemetry = {
      ...useAtlasStore.getState().telemetry,
      connected: true,
      trackingActive: true,
      isFresh: true,
      mapId: 'tc-100000',
      x: 50,
      y: 50,
      heading: 0.5,
      statusText: '实时追踪',
    };
    useAtlasStore.getState().updateTelemetry(insideTele);
    expect(useAtlasStore.getState().activeAreaId).toBe(101);

    // Identical telemetry heartbeat -> ZERO Zustand subscriber churn
    const listener = vi.fn();
    const unsub = useAtlasStore.subscribe(listener);
    try {
      useAtlasStore.getState().updateTelemetry({ ...insideTele });
      useAtlasStore.getState().updateTelemetry({ ...insideTele });
      expect(listener).not.toHaveBeenCalled();

      // Invariant #4: same-map isFresh === false keeps sticky sub-area 101
      useAtlasStore.getState().updateTelemetry({ ...insideTele, isFresh: false });
      expect(listener).toHaveBeenCalledTimes(1);
      expect(useAtlasStore.getState().activeAreaId).toBe(101);

      // Explicit area mode switching updates activeAreaId immediately
      useAtlasStore.getState().setSelectedAreaMode('all');
      expect(useAtlasStore.getState().activeAreaId).toBeNull();
      useAtlasStore.getState().setSelectedAreaMode(101);
      expect(useAtlasStore.getState().activeAreaId).toBe(101);
    } finally {
      unsub();
    }
  });
});
