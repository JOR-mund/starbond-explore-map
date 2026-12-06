import { describe, expect, it } from 'vitest';
import {
  hitTestRouteSegmentBadge,
  splitPolylineByFraction,
} from '@/components/map/routeCanvasLayer';
import {
  buildOverlayRoutePayload,
  buildOverlayRouteQuickList,
  simplifyPolyline,
} from '@/lib/overlayRoutePayload';
import type {
  PresetRouteDetail,
  RouteCatalogFile,
  RouteProgressRecord,
} from '@/types/atlas';

function makeRouteDetail(): PresetRouteDetail {
  return {
    schemaVersion: 'starbond-route-detail/1',
    id: 'xysg-egg-thief',
    mapId: 'tc-100000',
    category: 'egg_thief',
    completionMode: 'interact_waypoints',
    name: '新芽 · 每日偷蛋',
    shortDesc: '测试偷蛋',
    unitsPerMeter: 3.900952,
    distanceMeters: 400,
    estimatedMinutes: 1.5,
    segments: [
      {
        id: 'seg-01',
        index: 1,
        label: '双蛋连摸',
        startTeleportId: 'tp-1',
        startTeleportName: '节点一',
        startTeleportPos: [100, 100],
        startTeleportLandingPos: [100, 100],
        distanceMeters: 200,
        points: [
          [100, 100],
          [200, 100],
          [300, 100],
        ],
        targetPointIds: ['egg-1', 'egg-2'],
        tips: '按 F7 打卡',
      },
      {
        id: 'seg-02',
        index: 2,
        label: '长折线测试段',
        startTeleportId: 'tp-2',
        startTeleportName: '节点二',
        startTeleportPos: [500, 500],
        startTeleportLandingPos: [500, 500],
        distanceMeters: 200,
        // Collinear intermediate points should be simplified while preserving endpoints
        points: [
          [500, 500],
          [520, 500],
          [540, 500],
          [560, 500],
          [600, 500],
          [600, 620],
        ],
        targetPointIds: ['egg-3'],
        tips: null,
      },
      {
        id: 'seg-03',
        index: 3,
        label: '已完成段',
        startTeleportId: 'tp-3',
        startTeleportName: '节点三',
        startTeleportPos: [800, 800],
        startTeleportLandingPos: [800, 800],
        distanceMeters: 100,
        points: [
          [800, 800],
          [900, 800],
        ],
      },
    ],
  };
}

describe('overlayRoutePayload & routeCanvasLayer helpers', () => {
  it('simplifies collinear polylines while preserving endpoints and honoring maxPoints cap', () => {
    const collinear: [number, number][] = [
      [0, 0],
      [25, 0],
      [50, 0],
      [75, 0],
      [100, 0],
      [100, 100],
    ];
    const simplified = simplifyPolyline(collinear, 24, 5);
    expect(simplified).toEqual([
      [0, 0],
      [100, 0],
      [100, 100],
    ]);

    // Zig-zag polyline exceeding maxPoints cap still preserves exact start and end
    const dense: [number, number][] = Array.from({ length: 60 }, (_, i) => [
      i * 20,
      i % 2 === 0 ? 0 : 80,
    ]);
    const capped = simplifyPolyline(dense, 10, 1);
    expect(capped).toHaveLength(10);
    expect(capped[0]).toEqual(dense[0]);
    expect(capped[capped.length - 1]).toEqual(dense[dense.length - 1]);
  });

  it('builds OverlayRoutePayload with full currentPoints, simplified otherSegments, and uncompleted targetPointIds', () => {
    const route = makeRouteDetail();
    const payload = buildOverlayRoutePayload({
      route,
      completedSegmentIds: ['seg-03'],
      completedPointIds: ['egg-1'],
      runtime: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.456,
        highWaterProgress: 0.5,
        lastEventMessage: null,
      },
      showRadar100m: true,
    });

    expect(payload.routeId).toBe('xysg-egg-thief');
    expect(payload.phase).toBe('following');
    expect(payload.activeSegmentIndex).toBe(0);
    expect(payload.activeSegmentLabel).toBe('双蛋连摸');
    expect(payload.segmentCount).toBe(3);
    expect(payload.completedCount).toBe(1);
    expect(payload.segmentProgressPct).toBe(46);
    expect(payload.showRadar100m).toBe(true);
    expect(payload.currentPoints).toEqual([
      [100, 100],
      [200, 100],
      [300, 100],
    ]);
    // egg-1 completed -> only egg-2 remains in targetPointIds
    expect(payload.targetPointIds).toEqual(['egg-2']);
    expect(payload.tips).toBe('按 F7 打卡');

    // otherSegments uses 0-based indices (1, 2) and simplifies seg-02 collinear points
    expect(payload.otherSegments).toHaveLength(2);
    expect(payload.otherSegments[0]).toEqual({
      index: 1,
      completed: false,
      points: [
        [500, 500],
        [600, 500],
        [600, 620],
      ],
    });
    expect(payload.otherSegments[1]).toEqual({
      index: 2,
      completed: true,
      points: [
        [800, 800],
        [900, 800],
      ],
    });
  });

  it('orders buildOverlayRouteQuickList with current-map routes first and accurate completedCount', () => {
    const catalog: RouteCatalogFile = {
      schemaVersion: 'starbond-routes/1',
      packageVersion: '3217420',
      mapScales: {},
      routes: [
        {
          id: 'r-100-a',
          mapId: 'tc-100000',
          category: 'quick_sweep',
          completionMode: 'sweep_polyline',
          name: '新芽速扫',
          shortDesc: '',
          segmentCount: 13,
          distanceMeters: 4884,
          estimatedMinutes: 7.8,
          file: 'routes/r-100-a.json',
        },
        {
          id: 'r-101-a',
          mapId: 'tc-101000',
          category: 'quick_sweep',
          completionMode: 'sweep_polyline',
          name: '弗利斯速扫',
          shortDesc: '',
          segmentCount: 12,
          distanceMeters: 5737,
          estimatedMinutes: 8.8,
          file: 'routes/r-101-a.json',
        },
        {
          id: 'r-101-egg',
          mapId: 'tc-101000',
          category: 'egg_thief',
          completionMode: 'interact_waypoints',
          name: '弗利斯偷蛋',
          shortDesc: '',
          segmentCount: 1,
          distanceMeters: 165,
          estimatedMinutes: 0.5,
          file: 'routes/r-101-egg.json',
        },
      ],
    };

    const progress: Record<string, RouteProgressRecord> = {
      'r-101-a': {
        accountHash: 'acc1',
        routeId: 'r-101-a',
        dayKey: '2026-05-10',
        completedSegmentIds: ['seg-01', 'seg-02', 'seg-03'],
        completedPointIds: [],
        activeSegmentIndex: 3,
        updatedAt: 1,
      },
    };

    const quick = buildOverlayRouteQuickList({
      catalog,
      progressByRouteId: progress,
      currentMapId: 'tc-101000',
    });

    expect(quick.map((q) => q.id)).toEqual(['r-101-a', 'r-101-egg', 'r-100-a']);
    expect(quick[0].completedCount).toBe(3);
    expect(quick[1].completedCount).toBe(0);
  });

  it('splits polylines cleanly and hit-tests segment badges accurately', () => {
    const split = splitPolylineByFraction(
      [
        [0, 0],
        [100, 0],
        [100, 100],
      ],
      0.75,
    );
    expect(split.traversed).toEqual([
      [0, 0],
      [100, 0],
      [100, 50],
    ]);
    expect(split.remaining).toEqual([
      [100, 50],
      [100, 100],
    ]);

    const toScreen = (wx: number, wy: number): [number, number] => [wx * 0.5, wy * 0.5];
    const segments = [
      { index: 1, completed: false, points: [[200, 200], [300, 200]] as [number, number][] },
      { index: 2, completed: true, points: [[400, 200], [500, 200]] as [number, number][] },
    ];

    // Badge 1 is at screen [100, 100], badge 2 is at screen [200, 100]
    expect(hitTestRouteSegmentBadge(105, 98, segments, toScreen)).toBe(1);
    expect(hitTestRouteSegmentBadge(200, 100, segments, toScreen)).toBe(2);
    expect(
      hitTestRouteSegmentBadge(200, 100, segments, toScreen, { onlyUncompleted: true }),
    ).toBeNull();
    expect(hitTestRouteSegmentBadge(0, 0, segments, toScreen)).toBeNull();
  });

  it('clears targetPointIds when runtime.phase is finished even if completedPointIds omitted them', () => {
    const finished = buildOverlayRoutePayload({
      route: makeRouteDetail(),
      runtime: {
        phase: 'finished',
        activeSegmentIndex: 0,
        segmentProgress: 1,
        highWaterProgress: 1,
        lastEventMessage: null,
      },
      completedSegmentIds: ['seg-01', 'seg-02', 'seg-03'],
      completedPointIds: [],
      showRadar100m: true,
    });
    expect(finished.phase).toBe('finished');
    expect(finished.targetPointIds).toEqual([]);
  });
});
