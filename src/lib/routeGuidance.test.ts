import { describe, expect, it } from 'vitest';
import {
  createInitialRouteRuntimeState,
  evaluateRouteGuidanceStep,
  getGameDayKeyBeijing04,
  isRuntimeEqual,
  projectPointToPolyline,
  projectPointToPolylineWindowed,
  resolveSegmentTargetPositions,
  ROUTE_FOLLOWING_ABANDON_DIST_M,
  ROUTE_FOLLOWING_TELEPORT_ABANDON_DIST_M,
  ROUTE_POLYLINE_ENTRY_MAX_PROGRESS,
  ROUTE_SWEEP_COMPLETE_END_RADIUS_M,
  type RouteRuntimeState,
} from '@/lib/routeGuidance';
import type { MapDataset, MapPoint, PresetRouteDetail, TrackingTelemetry } from '@/types/atlas';

function makeTelemetry(overrides?: Partial<TrackingTelemetry>): TrackingTelemetry {
  return {
    connected: true,
    gameStatus: '已连接',
    trackingActive: true,
    isFresh: true,
    isLoadingScreen: false,
    mapId: 'tc-100000',
    x: 0,
    y: 0,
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

// Route with unitsPerMeter = 1 so world units equal meters directly for clean tests
function makeSweepRoute(): PresetRouteDetail {
  return {
    schemaVersion: 'starbond-route-detail/1',
    id: 'test-sweep',
    mapId: 'tc-100000',
    category: 'quick_sweep',
    completionMode: 'sweep_polyline',
    name: '测试速扫',
    shortDesc: '测试 3 段速扫',
    unitsPerMeter: 1,
    distanceMeters: 1500,
    estimatedMinutes: 3,
    segments: [
      {
        id: 'seg-01',
        index: 1,
        label: '第一段',
        startTeleportId: 'tp-1',
        startTeleportName: '节点一',
        startTeleportPos: [90, 0],
        startTeleportLandingPos: [100, 0],
        distanceMeters: 500,
        points: [
          [100, 0],
          [350, 0],
          [600, 0],
        ],
      },
      {
        id: 'seg-02',
        index: 2,
        label: '第二段',
        startTeleportId: 'tp-2',
        startTeleportName: '节点二',
        startTeleportPos: [1990, 2000],
        startTeleportLandingPos: [2000, 2000],
        distanceMeters: 500,
        points: [
          [2000, 2000],
          [2500, 2000],
        ],
      },
      {
        id: 'seg-03',
        index: 3,
        label: '第三段',
        startTeleportId: 'tp-3',
        startTeleportName: '节点三',
        startTeleportPos: [4990, 5000],
        startTeleportLandingPos: [5000, 5000],
        distanceMeters: 500,
        points: [
          [5000, 5000],
          [5500, 5000],
        ],
      },
    ],
  };
}

function makeEggRoute(): PresetRouteDetail {
  return {
    schemaVersion: 'starbond-route-detail/1',
    id: 'test-egg',
    mapId: 'tc-100000',
    category: 'egg_thief',
    completionMode: 'interact_waypoints',
    name: '测试偷蛋',
    shortDesc: '测试双蛋 + 单蛋',
    unitsPerMeter: 1,
    distanceMeters: 300,
    estimatedMinutes: 1,
    segments: [
      {
        id: 'seg-01',
        index: 1,
        label: '双蛋连摸',
        startTeleportId: 'tp-egg-1',
        startTeleportName: '蛋节点一',
        startTeleportPos: [0, 0],
        startTeleportLandingPos: [0, 0],
        distanceMeters: 200,
        points: [
          [0, 0],
          [100, 0],
          [200, 0],
        ],
        targetPointIds: ['egg-1', 'egg-2'],
      },
      {
        id: 'seg-02',
        index: 2,
        label: '单蛋终段',
        startTeleportId: 'tp-egg-2',
        startTeleportName: '蛋节点二',
        startTeleportPos: [1000, 1000],
        startTeleportLandingPos: [1000, 1000],
        distanceMeters: 100,
        points: [
          [1000, 1000],
          [1100, 1000],
        ],
        targetPointIds: ['egg-3'],
      },
    ],
  };
}

describe('routeGuidance pure engine', () => {
  it('computes Beijing 04:00 game day key accurately across boundaries and years', () => {
    expect(getGameDayKeyBeijing04(Date.parse('2026-05-10T03:59:59+08:00'))).toBe('2026-05-09');
    expect(getGameDayKeyBeijing04(Date.parse('2026-05-10T04:00:00+08:00'))).toBe('2026-05-10');
    expect(getGameDayKeyBeijing04(Date.parse('2026-05-10T23:59:59+08:00'))).toBe('2026-05-10');
    expect(getGameDayKeyBeijing04(Date.parse('2026-01-01T03:59:00+08:00'))).toBe('2025-12-31');
    expect(getGameDayKeyBeijing04(Date.parse('2026-01-01T04:00:00+08:00'))).toBe('2026-01-01');
  });

  it('projects points onto L-shaped polylines and handles degenerate cases', () => {
    expect(projectPointToPolyline(10, 10, [])).toMatchObject({
      progress: 0,
      distPx: Number.POSITIVE_INFINITY,
      totalLenPx: 0,
    });
    expect(projectPointToPolyline(13, 14, [[10, 10]])).toMatchObject({
      progress: 1,
      distPx: 5,
      closestPoint: [10, 10],
      totalLenPx: 0,
    });

    const poly: [number, number][] = [
      [0, 0],
      [100, 0],
      [100, 100],
    ];
    const startProj = projectPointToPolyline(0, 0, poly);
    expect(startProj.progress).toBeCloseTo(0, 5);
    expect(startProj.distPx).toBeCloseTo(0, 5);
    expect(startProj.totalLenPx).toBeCloseTo(200, 5);

    const midProj = projectPointToPolyline(50, 20, poly);
    expect(midProj.progress).toBeCloseTo(0.25, 5);
    expect(midProj.distPx).toBeCloseTo(20, 5);
    expect(midProj.closestPoint).toEqual([50, 0]);

    const cornerEndProj = projectPointToPolyline(110, 75, poly);
    expect(cornerEndProj.progress).toBeCloseTo(0.875, 5);
    expect(cornerEndProj.distPx).toBeCloseTo(10, 5);
    expect(cornerEndProj.closestPoint).toEqual([100, 75]);
  });

  it('freezes state on stale or null telemetry (zero-flicker invariant) and handles cross-map safely', () => {
    const route = makeSweepRoute();
    const prev: RouteRuntimeState = {
      phase: 'following',
      activeSegmentIndex: 0,
      segmentProgress: 0.55,
      highWaterProgress: 0.62,
      lastEventMessage: 'keep',
    };

    const staleOut = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev,
      telemetry: makeTelemetry({ isFresh: false, x: 9999, y: 9999 }),
    });
    expect(staleOut.next).toBe(prev);
    expect(staleOut.toast).toBeNull();

    const nullCoordOut = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev,
      telemetry: makeTelemetry({ isFresh: true, x: null, y: null }),
    });
    expect(nullCoordOut.next).toBe(prev);

    const crossMapOut = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(['seg-02']),
      completedPointIds: new Set(),
      prev,
      telemetry: makeTelemetry({ isFresh: true, mapId: 'tc-101000', x: 500, y: 500 }),
    });
    expect(crossMapOut.next.phase).toBe('need_teleport');
    expect(crossMapOut.next.activeSegmentIndex).toBe(0);
    expect(crossMapOut.newlyCompletedSegmentId).toBeNull();
  });

  it('runs full sweep_polyline lifecycle: need_teleport -> following -> auto-advance -> finished', () => {
    const route = makeSweepRoute();
    const completed = new Set<string>();
    let state = createInitialRouteRuntimeState(route, completed, 0);
    expect(state.phase).toBe('need_teleport');

    // Player far away stays in need_teleport
    let out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: state,
      telemetry: makeTelemetry({ x: 3000, y: 3000 }),
    });
    expect(out.next.phase).toBe('need_teleport');
    state = out.next;

    // Player lands within 55m (<= 60m) of seg-01 landing [100, 0] -> switches to following
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: state,
      telemetry: makeTelemetry({ x: 100, y: 55 }),
    });
    expect(out.next.phase).toBe('following');
    expect(out.toast).toBeTruthy();
    state = out.next;

    // Player flies within 110m (<= 115m) flight tolerance at midpoint -> advances highWaterProgress
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: state,
      telemetry: makeTelemetry({ x: 350, y: 110 }),
    });
    expect(out.next.phase).toBe('following');
    expect(out.next.highWaterProgress).toBeCloseTo(0.5, 3);
    state = out.next;

    // Player drifts 150m off-line (> 115m) -> highWaterProgress freezes
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: state,
      telemetry: makeTelemetry({ x: 550, y: 150 }),
    });
    expect(out.next.highWaterProgress).toBeCloseTo(0.5, 3);
    state = out.next;

    // Player reaches near end (96% progress, 20m <= 45m from end [600, 0]) -> completes seg-01 and auto-advances to seg-02!
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: state,
      telemetry: makeTelemetry({ x: 580, y: 0 }),
    });
    expect(out.newlyCompletedSegmentId).toBe('seg-01');
    expect(out.next.phase).toBe('need_teleport');
    expect(out.next.activeSegmentIndex).toBe(1);
    expect(out.next.segmentProgress).toBe(0);
    expect(out.next.highWaterProgress).toBe(0);
    completed.add('seg-01');
    state = out.next;

    // Mark seg-02 done already and finish seg-03 -> transitions to finished
    completed.add('seg-02');
    state = {
      phase: 'following',
      activeSegmentIndex: 2,
      segmentProgress: 0.95,
      highWaterProgress: 0.95,
      lastEventMessage: null,
    };
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: state,
      telemetry: makeTelemetry({ x: 5490, y: 0 + 5000 }),
    });
    expect(out.newlyCompletedSegmentId).toBe('seg-03');
    expect(out.next.phase).toBe('finished');
    expect(out.next.segmentProgress).toBe(1);
  });

  it('supports self-healing auto-snap in both need_teleport and early following phases', () => {
    const route = makeSweepRoute();
    const completed = new Set<string>(['seg-02']);

    // Active is seg-01 (index 0), player teleports onto seg-03 landing [5000, 5000] (dist 30m <= 45m)
    const needTpSnap = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: createInitialRouteRuntimeState(route, completed, 0),
      telemetry: makeTelemetry({ x: 5030, y: 5000 }),
    });
    expect(needTpSnap.snappedToSegmentIndex).toBe(2);
    expect(needTpSnap.next.activeSegmentIndex).toBe(2);
    expect(needTpSnap.next.phase).toBe('following');
    expect(needTpSnap.toast).toContain('第 3 段');

    // Does NOT snap to already-completed seg-02 landing [2000, 2000]
    const ignoreDoneSnap = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: createInitialRouteRuntimeState(route, completed, 0),
      telemetry: makeTelemetry({ x: 2005, y: 2000 }),
    });
    expect(ignoreDoneSnap.snappedToSegmentIndex).toBeNull();
    expect(ignoreDoneSnap.next.phase).toBe('need_teleport');

    // In following with highWaterProgress < 0.15 and far (> 140m) from seg-01, landing within 40m of seg-03 snaps!
    const earlyFollowingSnap = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.05,
        highWaterProgress: 0.1,
        lastEventMessage: null,
      },
      telemetry: makeTelemetry({ x: 5025, y: 5000 }),
    });
    expect(earlyFollowingSnap.snappedToSegmentIndex).toBe(2);
    expect(earlyFollowingSnap.next.activeSegmentIndex).toBe(2);
    expect(earlyFollowingSnap.next.phase).toBe('following');

    // If already past 15% progress, does NOT snap away from current segment
    const committedNoSnap = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completed,
      completedPointIds: new Set(),
      prev: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.2,
        highWaterProgress: 0.2,
        lastEventMessage: null,
      },
      telemetry: makeTelemetry({ x: 5025, y: 5000 }),
    });
    expect(committedNoSnap.snappedToSegmentIndex).toBeNull();
    expect(committedNoSnap.next.activeSegmentIndex).toBe(0);
  });

  it('handles interact_waypoints (Egg Thief) with manual default vs eggAutoCompleteOnPass', () => {
    const route = makeEggRoute();
    const completedSegs = new Set<string>();
    const completedPts = new Set<string>();
    let state: RouteRuntimeState = {
      phase: 'following',
      activeSegmentIndex: 0,
      segmentProgress: 0,
      highWaterProgress: 0,
      lastEventMessage: null,
    };

    // Default (eggAutoCompleteOnPass = false): standing right on egg-1 [100, 0] does NOT auto-complete
    let out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completedSegs,
      completedPointIds: completedPts,
      prev: state,
      telemetry: makeTelemetry({ x: 100, y: 0 }),
      eggAutoCompleteOnPass: false,
    });
    expect(out.newlyCompletedPointId).toBeNull();
    expect(out.newlyCompletedSegmentId).toBeNull();
    expect(out.next.segmentProgress).toBeCloseTo(0.5, 3);

    // With eggAutoCompleteOnPass = true: passing within 18m of egg-1 completes point only (egg-2 remains)
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completedSegs,
      completedPointIds: completedPts,
      prev: state,
      telemetry: makeTelemetry({ x: 112, y: 0 }),
      eggAutoCompleteOnPass: true,
    });
    expect(out.newlyCompletedPointId).toBe('egg-1');
    expect(out.newlyCompletedSegmentId).toBeNull();
    expect(out.next.phase).toBe('following');
    completedPts.add('egg-1');
    state = out.next;

    // Passing within 18m of egg-2 [200, 0] completes both egg-2 AND seg-01, advancing to seg-02!
    out = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: completedSegs,
      completedPointIds: completedPts,
      prev: state,
      telemetry: makeTelemetry({ x: 190, y: 5 }),
      eggAutoCompleteOnPass: true,
    });
    expect(out.newlyCompletedPointId).toBe('egg-2');
    expect(out.newlyCompletedSegmentId).toBe('seg-01');
    expect(out.next.phase).toBe('need_teleport');
    expect(out.next.activeSegmentIndex).toBe(1);
    expect(out.next.awaitSnapDeparture).toBe(true);
  });

  it('Trap 1 escape hatch: recovers from following back to need_teleport on teleport jump > 220m', () => {
    expect(ROUTE_FOLLOWING_TELEPORT_ABANDON_DIST_M).toBe(220);
    expect(ROUTE_FOLLOWING_ABANDON_DIST_M).toBe(360);
    const sweepRoute = makeSweepRoute();
    const followingState: RouteRuntimeState = {
      phase: 'following',
      activeSegmentIndex: 0,
      segmentProgress: 0.45,
      highWaterProgress: 0.52,
      lastEventMessage: '已就位 · 第 1 段 第一段',
    };

    // 180m off-line (<= 220m) stays in following without resetting progress
    const mildDrift = evaluateRouteGuidanceStep({
      route: sweepRoute,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: followingState,
      telemetry: makeTelemetry({ x: 350, y: 180 }),
    });
    expect(mildDrift.next.phase).toBe('following');
    expect(mildDrift.next.activeSegmentIndex).toBe(0);
    expect(mildDrift.next.highWaterProgress).toBeCloseTo(0.52, 4);

    // 250m away (> 220m) via instant teleport jump (or missing prevPlayerPos) recovers cleanly to need_teleport
    const abandoned = evaluateRouteGuidanceStep({
      route: sweepRoute,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: followingState,
      telemetry: makeTelemetry({ x: 350, y: 250 }),
      prevPlayerPos: [350, 0],
    });
    expect(abandoned.next.phase).toBe('need_teleport');
    expect(abandoned.next.activeSegmentIndex).toBe(0);
    expect(abandoned.next.segmentProgress).toBe(0);
    expect(abandoned.next.highWaterProgress).toBe(0);
    expect(abandoned.next.resumeHighWater).toBeUndefined();
    expect(abandoned.next.lastEventMessage).toBeNull();
    expect(abandoned.toast).toBeNull();
    expect(abandoned.snappedToSegmentIndex).toBeNull();

    // Same escape hatch applies to interact_waypoints (Egg Thief) segments
    const eggRoute = makeEggRoute();
    const eggAbandoned = evaluateRouteGuidanceStep({
      route: eggRoute,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(['egg-1']),
      prev: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.5,
        highWaterProgress: 0.5,
        lastEventMessage: 'keep',
      },
      telemetry: makeTelemetry({ x: 100, y: 260 }),
      prevPlayerPos: [100, 0],
    });
    expect(eggAbandoned.next.phase).toBe('need_teleport');
    expect(eggAbandoned.next.activeSegmentIndex).toBe(0);
    expect(eggAbandoned.next.segmentProgress).toBe(0);
    expect(eggAbandoned.next.highWaterProgress).toBe(0);
    expect(eggAbandoned.next.resumeHighWater).toBeUndefined();
  });

  it('Trap 2A relaxed sweep completion: completes at 75m (<= 95m) from end and via tail corridor >= 96%', () => {
    expect(ROUTE_SWEEP_COMPLETE_END_RADIUS_M).toBe(95);
    const route = makeSweepRoute();
    const nearEndState: RouteRuntimeState = {
      phase: 'following',
      activeSegmentIndex: 0,
      segmentProgress: 0.9,
      highWaterProgress: 0.93,
      lastEventMessage: null,
    };

    // Finishing 75m off-axis from segEnd [600, 0] (inside 100m radar & <= 95m end radius) completes seg-01!
    const radarEndOut = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: nearEndState,
      telemetry: makeTelemetry({ x: 600, y: 75 }),
    });
    expect(radarEndOut.newlyCompletedSegmentId).toBe('seg-01');
    expect(radarEndOut.next.phase).toBe('need_teleport');
    expect(radarEndOut.next.activeSegmentIndex).toBe(1);
    expect(radarEndOut.next.awaitSnapDeparture).toBe(true);

    // Sweeping at 97% progress, 105m lateral (> 95m endDistM, but <= 115m corridor & >= 0.96 highWater & >= 0.94 progress) also completes!
    const tailCorridorOut = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: {
        phase: 'following',
        activeSegmentIndex: 0,
        segmentProgress: 0.96,
        highWaterProgress: 0.96,
        lastEventMessage: null,
      },
      telemetry: makeTelemetry({ x: 585, y: 105 }),
    });
    expect(tailCorridorOut.newlyCompletedSegmentId).toBe('seg-01');
    expect(tailCorridorOut.next.phase).toBe('need_teleport');
    expect(tailCorridorOut.next.activeSegmentIndex).toBe(1);
  });

  it('Trap 3 mid/tail polyline protection: brushing past active segment at 69% progress does NOT hijack need_teleport', () => {
    expect(ROUTE_POLYLINE_ENTRY_MAX_PROGRESS).toBe(0.2);
    const route = makeSweepRoute();
    const initial = createInitialRouteRuntimeState(route, new Set(), 0);

    // seg-01 runs [100, 0] -> [600, 0] (500m). x = 445 is 69% progress, y = 30 is 30m (<= 40m) from polyline!
    const brushMid = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: initial,
      telemetry: makeTelemetry({ x: 445, y: 30 }),
    });
    expect(brushMid.next.phase).toBe('need_teleport');
    expect(brushMid.next.activeSegmentIndex).toBe(0);
    expect(brushMid.next.highWaterProgress).toBe(0);
    expect(brushMid.next).toBe(initial);

    // Entering near the start (x = 175 -> 15% <= 20%, y = 30 <= 40m) still transitions to following
    const nearStartLine = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: initial,
      telemetry: makeTelemetry({ x: 175, y: 30 }),
    });
    expect(nearStartLine.next.phase).toBe('following');
    expect(nearStartLine.next.activeSegmentIndex).toBe(0);
    expect(nearStartLine.next.highWaterProgress).toBeCloseTo(0.15, 3);
  });

  it('Trap 4 & 2B: blocks reverse-finish auto-snap hijack and enforces departure suppression', () => {
    const route = makeSweepRoute();
    const initial = createInitialRouteRuntimeState(route, new Set(), 0);

    // 1. Reverse-finish anti-hijack: active is seg-01 (need_teleport); player flies seg-02 ([2000,2000]->[2500,2000])
    // in reverse from 25% ([2125, 2000]) continuously into seg-02 start ([2035, 2000], step = 90m < 100m)
    const reverseStep1 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: initial,
      telemetry: makeTelemetry({ x: 2035, y: 2000 }),
      prevPlayerPos: [2125, 2000],
    });
    expect(reverseStep1.snappedToSegmentIndex).toBeNull();
    expect(reverseStep1.next.phase).toBe('need_teleport');
    expect(reverseStep1.next.activeSegmentIndex).toBe(0);
    expect(reverseStep1.next.suppressedSnapSegmentIds).toEqual(['seg-02']);

    // Subsequent tick right onto seg-02 landing [2000, 2000] stays suppressed (does NOT snap 90ms later!)
    const reverseStep2 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: reverseStep1.next,
      telemetry: makeTelemetry({ x: 2000, y: 2000 }),
      prevPlayerPos: [2035, 2000],
    });
    expect(reverseStep2.snappedToSegmentIndex).toBeNull();
    expect(reverseStep2.next.phase).toBe('need_teleport');
    expect(reverseStep2.next.activeSegmentIndex).toBe(0);
    expect(reverseStep2.next).toBe(reverseStep1.next);

    // Leaving > 75m away from seg-02 clears suppression
    const leftSeg2 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: reverseStep2.next,
      telemetry: makeTelemetry({ x: 1900, y: 2000 }),
      prevPlayerPos: [2000, 2000],
    });
    expect(leftSeg2.next.suppressedSnapSegmentIds).toBeUndefined();

    // Genuine teleport (>= 100m jump) onto seg-02 landing now snaps cleanly!
    const genuineTp = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: leftSeg2.next,
      telemetry: makeTelemetry({ x: 2005, y: 2000 }),
      prevPlayerPos: [1900, 2000],
    });
    expect(genuineTp.snappedToSegmentIndex).toBe(1);
    expect(genuineTp.next.activeSegmentIndex).toBe(1);
    expect(genuineTp.next.phase).toBe('following');

    // 2. awaitSnapDeparture captures co-located segment when standing still, but does NOT block an immediate teleport jump
    const awaitingState: RouteRuntimeState = {
      phase: 'need_teleport',
      activeSegmentIndex: 2,
      segmentProgress: 0,
      highWaterProgress: 0,
      lastEventMessage: null,
      awaitSnapDeparture: true,
    };
    const stillStandingAtSeg1 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: awaitingState,
      telemetry: makeTelemetry({ x: 100, y: 0 }),
      prevPlayerPos: [100, 0],
    });
    expect(stillStandingAtSeg1.snappedToSegmentIndex).toBeNull();
    expect(stillStandingAtSeg1.next.activeSegmentIndex).toBe(2);
    expect(stillStandingAtSeg1.next.phase).toBe('need_teleport');
    expect(stillStandingAtSeg1.next.awaitSnapDeparture).toBeUndefined();
    expect(stillStandingAtSeg1.next.suppressedSnapSegmentIds).toEqual(['seg-01']);

    const immediateTpToSeg2 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: awaitingState,
      telemetry: makeTelemetry({ x: 2000, y: 2000 }),
      prevPlayerPos: [100, 0],
    });
    expect(immediateTpToSeg2.snappedToSegmentIndex).toBe(1);
    expect(immediateTpToSeg2.next.activeSegmentIndex).toBe(1);
    expect(immediateTpToSeg2.next.phase).toBe('following');
  });

  it('zero-churn identity stability & WeakMap point-index cache in resolveSegmentTargetPositions', () => {
    const route = makeSweepRoute();
    const tpState = createInitialRouteRuntimeState(route, new Set(), 0);

    // Repeated stationary / distant ticks in need_teleport return exact prev reference
    const tpTick1 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: tpState,
      telemetry: makeTelemetry({ x: 3000, y: 3000 }),
      prevPlayerPos: [3000, 3000],
    });
    expect(tpTick1.next).toBe(tpState);

    const tpTick2 = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: tpTick1.next,
      telemetry: makeTelemetry({ x: 3004, y: 3002 }),
      prevPlayerPos: [3000, 3000],
    });
    expect(tpTick2.next).toBe(tpState);

    // Repeated stationary ticks in following return exact prev reference
    const followState: RouteRuntimeState = {
      phase: 'following',
      activeSegmentIndex: 0,
      segmentProgress: 0.5,
      highWaterProgress: 0.5,
      lastEventMessage: '已就位',
    };
    const followTick = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: followState,
      telemetry: makeTelemetry({ x: 350.01, y: 0 }),
      prevPlayerPos: [350, 0],
    });
    expect(followTick.next).toBe(followState);
    expect(isRuntimeEqual(followState, { ...followState, segmentProgress: 0.50001 })).toBe(true);
    expect(isRuntimeEqual(followState, { ...followState, segmentProgress: 0.51 })).toBe(false);

    // resolveSegmentTargetPositions WeakMap cache keyed on dataset.points
    const eggRoute = makeEggRoute();
    const makePt = (id: string, x: number, y: number): MapPoint => ({
      id,
      name: id,
      markerType: 'egg',
      keys: [id],
      x,
      y,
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
    });
    const baseDataset: MapDataset = {
      map: {
        id: 'tc-100000',
        name: '新芽山谷',
        width: 8192,
        height: 8192,
        minZoom: 4,
        maxZoom: 8,
        tileUrl: null,
        overviewImage: null,
        tileGrid: null,
      },
      areas: [],
      points: [makePt('egg-1', 111, 222), makePt('egg-2', 333, 444)],
    };
    const res1 = resolveSegmentTargetPositions(eggRoute.segments[0], baseDataset);
    const res2 = resolveSegmentTargetPositions(eggRoute.segments[0], baseDataset);
    expect(res1).toEqual([
      { id: 'egg-1', pos: [111, 222] },
      { id: 'egg-2', pos: [333, 444] },
    ]);
    expect(res2[0].pos).toBe(res1[0].pos); // cached tuple reference reused!

    // Fresh points array recomputes cleanly
    const updatedDataset: MapDataset = {
      ...baseDataset,
      points: [makePt('egg-1', 555, 666), makePt('egg-2', 777, 888)],
    };
    const res3 = resolveSegmentTargetPositions(eggRoute.segments[0], updatedDataset);
    expect(res3).toEqual([
      { id: 'egg-1', pos: [555, 666] },
      { id: 'egg-2', pos: [777, 888] },
    ]);
  });

  it('projectPointToPolylineWindowed clamps partial sub-segments accurately and ignores future legs', () => {
    // U-turn loop: outbound (0,0)->(0,500) [0..46.7%], turnaround (0,500)->(70,500) [46.7..53.3%],
    // return (70,500)->(70,0) [53.3..100%], totalLen = 1070
    const loop: [number, number][] = [
      [0, 0],
      [0, 500],
      [70, 500],
      [70, 0],
    ];
    // Point (50, 100) is 20m from return leg (~90.7%) and 50m from outbound leg (~9.3%)
    const globalProj = projectPointToPolyline(50, 100, loop);
    expect(globalProj.progress).toBeGreaterThan(0.88);
    expect(globalProj.distPx).toBeCloseTo(20, 4);

    // Windowed to maxProgress = 0.45 stays strictly on outbound leg!
    const windowed = projectPointToPolylineWindowed(50, 100, loop, 0.45);
    expect(windowed.progress).toBeCloseTo(100 / 1070, 4);
    expect(windowed.distPx).toBeCloseTo(50, 4);
    expect(windowed.closestPoint).toEqual([0, 100]);

    // Clamping inside a partial sub-segment (maxProgress = 0.25 -> maxAlong = 267.5 on first leg)
    const clamped = projectPointToPolylineWindowed(0, 400, loop, 0.25);
    expect(clamped.progress).toBeCloseTo(0.25, 5);
    expect(clamped.closestPoint[0]).toBeCloseTo(0, 5);
    expect(clamped.closestPoint[1]).toBeCloseTo(267.5, 4);
    expect(clamped.distPx).toBeCloseTo(132.5, 4);

    // Degenerate zero-window returns start point cleanly
    const zeroWin = projectPointToPolylineWindowed(30, 40, loop, 0);
    expect(zeroWin.progress).toBe(0);
    expect(zeroWin.distPx).toBeCloseTo(50, 4);
    expect(zeroWin.closestPoint).toEqual([0, 0]);
  });

  it('Bug 1 loop/U-turn anti-skip: detouring sideways toward a Shiny never jumps 36% -> 91% or falsely completes', () => {
    // 1. Realistic 1000m U-turn loop: outbound north 0..465m, turnaround 70m east, return south 465m
    // End [70, 35] is only 70m from outbound leg near 36%!
    const loopRoute: PresetRouteDetail = {
      ...makeSweepRoute(),
      id: 'test-uturn-loop',
      segments: [
        {
          id: 'seg-loop',
          index: 1,
          label: 'U 型折返段',
          startTeleportId: 'tp-loop',
          startTeleportName: '折返节点',
          startTeleportPos: [0, 0],
          startTeleportLandingPos: [0, 0],
          distanceMeters: 1000,
          points: [
            [0, 0],
            [0, 465],
            [70, 465],
            [70, 0],
          ],
        },
        makeSweepRoute().segments[1],
      ],
    };

    const completed = new Set<string>();
    let state = createInitialRouteRuntimeState(loopRoute, completed, 0);
    let prevPos: [number, number] | null = null;

    const flyTo = (x: number, y: number) => {
      const out = evaluateRouteGuidanceStep({
        route: loopRoute,
        completedSegmentIds: completed,
        completedPointIds: new Set(),
        prev: state,
        telemetry: makeTelemetry({ x, y }),
        prevPlayerPos: prevPos,
      });
      state = out.next;
      prevPos = [x, y];
      return out;
    };

    // Fly continuously from 0% -> 36% (y = 360)
    expect(flyTo(0, 0).next.phase).toBe('following');
    for (let y = 45; y <= 360; y += 45) {
      const res = flyTo(0, y);
      expect(res.next.phase).toBe('following');
      expect(res.newlyCompletedSegmentId).toBeNull();
    }
    expect(state.highWaterProgress).toBeCloseTo(0.36, 2);

    // Spot a Shiny 45m east (closer to return leg [70, 360] at ~64% and also detour south toward [55, 90] near 91%!)
    const detourSteps: [number, number][] = [
      [25, 360],
      [45, 360],
      [55, 360],
      [55, 310],
      [55, 250],
      [55, 180],
      [55, 110],
      [55, 90], // Only 15m from 91% return leg [70, 90] and 91m (<= 95m!) from segEnd [70, 0]!
      [55, 90], // Circling / catching Shiny for multiple ticks must NOT ratchet onto return leg!
      [55, 90],
      [52, 95],
    ];
    for (const [x, y] of detourSteps) {
      const res = flyTo(x, y);
      expect(res.next.phase).toBe('following');
      expect(res.newlyCompletedSegmentId).toBeNull();
      expect(res.next.highWaterProgress).toBeLessThan(0.55);
    }

    // Now fly back onto outbound leg and legitimately complete around the turnaround 50% -> 75% -> 95% -> 100%
    const finishPath: [number, number][] = [
      [20, 180],
      [5, 270],
      [0, 360],
      [0, 420],
      [0, 465],
      [35, 465],
      [70, 465],
      [70, 390],
      [70, 300],
      [70, 210],
      [70, 120],
      [70, 40],
      [70, 5],
    ];
    let completedId: string | null = null;
    for (const [x, y] of finishPath) {
      const res = flyTo(x, y);
      if (res.newlyCompletedSegmentId) {
        completedId = res.newlyCompletedSegmentId;
        break;
      }
    }
    expect(completedId).toBe('seg-loop');
    expect(state.phase).toBe('need_teleport');
    expect(state.activeSegmentIndex).toBe(1);

    // 2. Exact real Segment 9 (`沐风小径 · 高密速扫`, 231m hairpin, upm = 3.900952) from 13-53-22.mp4!
    const seg09Route: PresetRouteDetail = {
      ...makeSweepRoute(),
      id: 'xysg-seg09-repro',
      unitsPerMeter: 3.900952,
      segments: [
        {
          id: 'seg-09',
          index: 9,
          label: '沐风小径 · 高密速扫',
          startTeleportId: 'worldmap_100.json:201075',
          startTeleportName: '沐风小径·简易节点',
          startTeleportPos: [4455.6, 5230],
          startTeleportLandingPos: [4408.4, 5212.3],
          distanceMeters: 231,
          points: [
            [4408.4, 5212.3],
            [4476.1, 5326.7],
            [4078.8, 5136.5],
            [4031.3, 5459.4],
          ],
        },
        {
          id: 'seg-10',
          index: 10,
          label: '残迹深涧 · 高密速扫',
          startTeleportId: 'worldmap_100.json:201074',
          startTeleportName: '残迹深涧·简易节点',
          startTeleportPos: [3978.7, 6229.9],
          startTeleportLandingPos: [3927.5, 6203.1],
          distanceMeters: 425,
          points: [
            [3927.5, 6203.1],
            [3603.7, 6332.7],
          ],
        },
      ],
    };

    let s9 = createInitialRouteRuntimeState(seg09Route, new Set(), 0);
    let prev9: [number, number] | null = null;
    const step9 = (x: number, y: number) => {
      const out = evaluateRouteGuidanceStep({
        route: seg09Route,
        completedSegmentIds: new Set(),
        completedPointIds: new Set(),
        prev: s9,
        telemetry: makeTelemetry({ x, y }),
        prevPlayerPos: prev9,
      });
      s9 = out.next;
      prev9 = [x, y];
      return out;
    };

    // Takeoff -> P1 -> 36% along P1..P2 ([4304, 5244])
    expect(step9(4408.4, 5212.3).next.phase).toBe('following');
    step9(4476.1, 5326.7);
    step9(4390, 5285);
    step9(4304, 5244);
    expect(s9.highWaterProgress).toBeGreaterThan(0.32);
    expect(s9.highWaterProgress).toBeLessThan(0.42);

    // Detour SW to catch Shiny at (4160, 5385) — closer to 90% return leg AND only 38m from segEnd!
    const shinyCatchTicks: [number, number][] = [
      [4250, 5290],
      [4200, 5340],
      [4160, 5385],
      [4160, 5385],
      [4158, 5387],
      [4162, 5383],
      [4160, 5385],
      [4160, 5385],
    ];
    for (const [x, y] of shinyCatchTicks) {
      const out = step9(x, y);
      expect(out.next.phase).toBe('following');
      expect(out.newlyCompletedSegmentId).toBeNull();
      expect(out.next.highWaterProgress).toBeLessThan(0.55);
    }

    // Finish seg-09 legitimately by rounding P2 -> P3
    const realFinish9: [number, number][] = [
      [4180, 5240],
      [4120, 5170],
      [4078.8, 5136.5],
      [4060, 5260],
      [4045, 5360],
      [4031.3, 5459.4],
    ];
    let done9: string | null = null;
    for (const [x, y] of realFinish9) {
      const out = step9(x, y);
      if (out.newlyCompletedSegmentId) {
        done9 = out.newlyCompletedSegmentId;
        break;
      }
    }
    expect(done9).toBe('seg-09');
  });

  it('Bug 2 Shiny-chase detour: stays in following up to 360m continuously and resumes mid-segment after > 360m detour', () => {
    const route = makeSweepRoute();
    let state: RouteRuntimeState = {
      phase: 'following',
      activeSegmentIndex: 0,
      segmentProgress: 0.5,
      highWaterProgress: 0.55,
      lastEventMessage: '已就位 · 第 1 段 第一段',
    };
    let prevPos: [number, number] = [350, 0];

    const stepCont = (x: number, y: number) => {
      const out = evaluateRouteGuidanceStep({
        route,
        completedSegmentIds: new Set(),
        completedPointIds: new Set(),
        prev: state,
        telemetry: makeTelemetry({ x, y }),
        prevPlayerPos: prevPos,
      });
      state = out.next;
      prevPos = [x, y];
      return out;
    };

    // 1. Continuous Shiny-chase detour out to 280m off-route (> 220m old cap, <= 360m new cap) MUST stay in following!
    for (const y of [70, 140, 210, 260, 280]) {
      const res = stepCont(350, y);
      expect(res.next.phase).toBe('following');
      expect(res.next.activeSegmentIndex).toBe(0);
      expect(res.next.highWaterProgress).toBeCloseTo(0.55, 4);
    }

    // 2. Pushing even further continuously out to 400m (> 360m) transitions to need_teleport WITH resumeHighWater saved!
    stepCont(350, 340);
    expect(state.phase).toBe('following');
    const farOut = stepCont(350, 400);
    expect(farOut.next.phase).toBe('need_teleport');
    expect(farOut.next.activeSegmentIndex).toBe(0);
    expect(farOut.next.resumeHighWater).toBeCloseTo(0.55, 4);

    // 3. Flying back toward the route preserves resumeHighWater across intermediate need_teleport ticks
    const midReturn = stepCont(360, 200);
    expect(midReturn.next.phase).toBe('need_teleport');
    expect(midReturn.next.resumeHighWater).toBeCloseTo(0.55, 4);

    // Stationary/minor tick preserves exact reference (zero churn with resumeHighWater)
    const zeroChurn = stepCont(360, 198);
    expect(zeroChurn.next).toBe(midReturn.next);

    // 4. Re-entering the polyline at 52% (x = 360 on [100..600], y = 20 <= 40m) smoothly resumes following
    // without being blocked by the 20% fresh-segment guard, AND restores highWaterProgress = 0.55!
    stepCont(360, 110);
    const resumed = stepCont(360, 20);
    expect(resumed.next.phase).toBe('following');
    expect(resumed.next.activeSegmentIndex).toBe(0);
    expect(resumed.next.segmentProgress).toBeCloseTo(0.52, 3);
    expect(resumed.next.highWaterProgress).toBeCloseTo(0.55, 3);
    expect(resumed.next.resumeHighWater).toBeUndefined();

    // 5. Teleporting back to start (0%) after a > 360m detour restarts cleanly at highWater = 0
    const afterFarDetour: RouteRuntimeState = {
      phase: 'need_teleport',
      activeSegmentIndex: 0,
      segmentProgress: 0,
      highWaterProgress: 0,
      lastEventMessage: null,
      resumeHighWater: 0.55,
    };
    const restartAtStart = evaluateRouteGuidanceStep({
      route,
      completedSegmentIds: new Set(),
      completedPointIds: new Set(),
      prev: afterFarDetour,
      telemetry: makeTelemetry({ x: 100, y: 0 }),
      prevPlayerPos: [350, 400],
    });
    expect(restartAtStart.next.phase).toBe('following');
    expect(restartAtStart.next.segmentProgress).toBeCloseTo(0, 4);
    expect(restartAtStart.next.highWaterProgress).toBeCloseTo(0, 4);
  });
});
