import { resolveUnitsPerMeter } from '@/lib/teleportGuidance';
import type {
  MapDataset,
  MapPoint,
  PresetRouteDetail,
  RouteGuidancePhase,
  RouteSegment,
  TrackingTelemetry,
} from '@/types/atlas';

const FOUR_HOURS_MS = 4 * 60 * 60 * 1000;

/** Distance thresholds in game meters for the 3-state route guidance engine */
export const ROUTE_LANDING_RADIUS_M = 60;
export const ROUTE_START_RADIUS_M = 45;
export const ROUTE_POLYLINE_ENTRY_RADIUS_M = 40;
export const ROUTE_POLYLINE_ENTRY_MAX_PROGRESS = 0.2;
export const ROUTE_AUTO_SNAP_NEED_TELEPORT_M = 45;
export const ROUTE_AUTO_SNAP_FOLLOWING_LANDING_M = 40;
export const ROUTE_AUTO_SNAP_FOLLOWING_FAR_M = 140;
export const ROUTE_AUTO_SNAP_MAX_HIGH_WATER = 0.15;
/** Instant abandon radius when teleporting away (or single-shot without prevPlayerPos) */
export const ROUTE_FOLLOWING_TELEPORT_ABANDON_DIST_M = 220;
/** Generous continuous-flight detour radius so chasing a Shiny Chipo never drops `following` */
export const ROUTE_FOLLOWING_ABANDON_DIST_M = 360;
/** Extra forward progress allowance when resuming mid-segment after a far continuous detour */
export const ROUTE_RESUME_ENTRY_LEAD_PROGRESS = 0.12;
export const ROUTE_SNAP_SUPPRESS_CAPTURE_RADIUS_M = 65;
export const ROUTE_SNAP_SUPPRESS_CLEAR_RADIUS_M = 75;
export const ROUTE_REVERSE_APPROACH_MAX_STEP_M = 100;
export const ROUTE_REVERSE_APPROACH_MIN_PROGRESS = 0.08;
export const ROUTE_SWEEP_CORRIDOR_M = 115;
export const ROUTE_SWEEP_COMPLETE_HIGH_WATER = 0.92;
export const ROUTE_SWEEP_COMPLETE_END_RADIUS_M = 95;
export const ROUTE_SWEEP_COMPLETE_TAIL_HIGH_WATER = 0.96;
export const ROUTE_SWEEP_COMPLETE_TAIL_PROGRESS = 0.94;
export const ROUTE_EGG_PASS_RADIUS_M = 18;

/**
 * Returns the daily reset key (`YYYY-MM-DD`) anchored at 04:00 Beijing Time (UTC+8).
 * Shifting UTC timestamps by +4 hours aligns 04:00 BJT (20:00 UTC previous day)
 * exactly onto 00:00 UTC+4 — independent of the host OS timezone and 1:1 identical
 * to Rust `game_day_key_beijing_04`.
 */
export function getGameDayKeyBeijing04(nowMs = Date.now()): string {
  const shifted = new Date(nowMs + FOUR_HOURS_MS);
  const year = shifted.getUTCFullYear();
  const month = String(shifted.getUTCMonth() + 1).padStart(2, '0');
  const day = String(shifted.getUTCDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}

export interface PolylineProjection {
  progress: number;
  distPx: number;
  closestPoint: [number, number];
  totalLenPx: number;
}

/**
 * Projects `(px, py)` onto a 2D polyline, returning normalized progress `[0, 1]`,
 * Euclidean distance in world units (`distPx`), closest point on the polyline,
 * and total polyline length in world units (`totalLenPx`).
 */
export function projectPointToPolyline(
  px: number,
  py: number,
  points: readonly [number, number][],
): PolylineProjection {
  if (points.length === 0) {
    return {
      progress: 0,
      distPx: Number.POSITIVE_INFINITY,
      closestPoint: [px, py],
      totalLenPx: 0,
    };
  }
  if (points.length === 1) {
    const [x0, y0] = points[0];
    return {
      progress: 1,
      distPx: Math.hypot(px - x0, py - y0),
      closestPoint: [x0, y0],
      totalLenPx: 0,
    };
  }

  let totalLenPx = 0;
  const segLens: number[] = new Array(points.length - 1);
  for (let i = 0; i < points.length - 1; i++) {
    const len = Math.hypot(points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]);
    segLens[i] = len;
    totalLenPx += len;
  }

  if (totalLenPx <= 1e-6) {
    const [x0, y0] = points[0];
    return {
      progress: 1,
      distPx: Math.hypot(px - x0, py - y0),
      closestPoint: [x0, y0],
      totalLenPx: 0,
    };
  }

  let bestDistSq = Number.POSITIVE_INFINITY;
  let bestAlong = 0;
  let bestPoint: [number, number] = [points[0][0], points[0][1]];
  let cumLen = 0;

  for (let i = 0; i < points.length - 1; i++) {
    const [ax, ay] = points[i];
    const [bx, by] = points[i + 1];
    const dx = bx - ax;
    const dy = by - ay;
    const lenSq = dx * dx + dy * dy;

    const t =
      lenSq > 1e-9 ? Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / lenSq)) : 0;
    const cx = ax + dx * t;
    const cy = ay + dy * t;
    const distSq = (px - cx) * (px - cx) + (py - cy) * (py - cy);

    if (distSq < bestDistSq) {
      bestDistSq = distSq;
      bestAlong = cumLen + segLens[i] * t;
      bestPoint = [cx, cy];
    }

    cumLen += segLens[i];
  }

  return {
    progress: Math.max(0, Math.min(1, bestAlong / totalLenPx)),
    distPx: Math.sqrt(bestDistSq),
    closestPoint: bestPoint,
    totalLenPx,
  };
}

/**
 * Projects `(px, py)` onto the arc-length prefix `[0, maxProgress]` of a 2D polyline.
 * Sub-segments beyond `maxAlongPx = maxProgress * totalLenPx` are ignored, and the
 * sub-segment crossing `maxAlongPx` is clamped at `tMax = remaining / segLen`.
 * Prevents loop / U-turn polylines from jumping across parallel legs during a detour.
 */
export function projectPointToPolylineWindowed(
  px: number,
  py: number,
  points: readonly [number, number][],
  maxProgress: number,
): PolylineProjection {
  if (points.length === 0) {
    return {
      progress: 0,
      distPx: Number.POSITIVE_INFINITY,
      closestPoint: [px, py],
      totalLenPx: 0,
    };
  }
  if (points.length === 1) {
    const [x0, y0] = points[0];
    return {
      progress: 1,
      distPx: Math.hypot(px - x0, py - y0),
      closestPoint: [x0, y0],
      totalLenPx: 0,
    };
  }

  let totalLenPx = 0;
  const segLens: number[] = new Array(points.length - 1);
  for (let i = 0; i < points.length - 1; i++) {
    const len = Math.hypot(points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]);
    segLens[i] = len;
    totalLenPx += len;
  }

  if (totalLenPx <= 1e-6) {
    const [x0, y0] = points[0];
    return {
      progress: 1,
      distPx: Math.hypot(px - x0, py - y0),
      closestPoint: [x0, y0],
      totalLenPx: 0,
    };
  }

  const clampedMaxProg = Math.max(0, Math.min(1, maxProgress));
  if (clampedMaxProg <= 1e-9) {
    const [x0, y0] = points[0];
    return {
      progress: 0,
      distPx: Math.hypot(px - x0, py - y0),
      closestPoint: [x0, y0],
      totalLenPx,
    };
  }

  const maxAlongPx = clampedMaxProg * totalLenPx;

  let bestDistSq = Number.POSITIVE_INFINITY;
  let bestAlong = 0;
  let bestPoint: [number, number] = [points[0][0], points[0][1]];
  let cumLen = 0;

  for (let i = 0; i < points.length - 1; i++) {
    if (cumLen >= maxAlongPx && i > 0) break;

    const segLen = segLens[i];
    const [ax, ay] = points[i];
    const [bx, by] = points[i + 1];
    const dx = bx - ax;
    const dy = by - ay;
    const lenSq = dx * dx + dy * dy;

    const remaining = maxAlongPx - cumLen;
    const tMax = segLen > 1e-9 ? Math.max(0, Math.min(1, remaining / segLen)) : 0;

    const t =
      lenSq > 1e-9
        ? Math.max(0, Math.min(tMax, ((px - ax) * dx + (py - ay) * dy) / lenSq))
        : 0;
    const cx = ax + dx * t;
    const cy = ay + dy * t;
    const distSq = (px - cx) * (px - cx) + (py - cy) * (py - cy);

    if (distSq < bestDistSq) {
      bestDistSq = distSq;
      bestAlong = cumLen + segLen * t;
      bestPoint = [cx, cy];
    }

    cumLen += segLen;
    if (cumLen >= maxAlongPx) break;
  }

  return {
    progress: Math.max(0, Math.min(clampedMaxProg, bestAlong / totalLenPx)),
    distPx: Math.sqrt(bestDistSq),
    closestPoint: bestPoint,
    totalLenPx,
  };
}

function pointAtPolylineProgress(
  points: readonly [number, number][],
  progress: number,
): [number, number] {
  if (points.length === 0) return [0, 0];
  if (points.length === 1) return [points[0][0], points[0][1]];

  const clamped = Math.max(0, Math.min(1, progress));
  if (clamped <= 0) return [points[0][0], points[0][1]];
  if (clamped >= 1) {
    const last = points[points.length - 1];
    return [last[0], last[1]];
  }

  let totalLen = 0;
  const segLens: number[] = new Array(points.length - 1);
  for (let i = 0; i < points.length - 1; i++) {
    const len = Math.hypot(points[i + 1][0] - points[i][0], points[i + 1][1] - points[i][1]);
    segLens[i] = len;
    totalLen += len;
  }
  if (totalLen <= 1e-6) return [points[0][0], points[0][1]];

  const target = clamped * totalLen;
  let cumLen = 0;
  for (let i = 0; i < points.length - 1; i++) {
    const segLen = segLens[i];
    if (cumLen + segLen >= target && segLen > 1e-9) {
      const t = Math.max(0, Math.min(1, (target - cumLen) / segLen));
      return [
        points[i][0] + (points[i + 1][0] - points[i][0]) * t,
        points[i][1] + (points[i + 1][1] - points[i][1]) * t,
      ];
    }
    cumLen += segLen;
  }

  const last = points[points.length - 1];
  return [last[0], last[1]];
}

function computeWindowedFollowProjection(
  px: number,
  py: number,
  points: readonly [number, number][],
  anchorProgress: number,
  upm: number,
  isContinuousMotion: boolean,
  fullProj: PolylineProjection,
): PolylineProjection {
  if (fullProj.totalLenPx <= 1e-3) return fullProj;

  const anchorPos = pointAtPolylineProgress(points, anchorProgress);
  const anchorDistPx = Math.hypot(px - anchorPos[0], py - anchorPos[1]);
  // Bound forward arc-length advance by Euclidean chord distance from the polyline anchor
  // so sideways detours near a parallel return leg cannot jump across a U-turn/hairpin,
  // while continuous motion also enforces a per-segment curve cap to prevent ratcheting.
  const chordBoundPx = Math.max(24 * upm, anchorDistPx * 1.15 + 10 * upm);
  const maxStepPx = isContinuousMotion
    ? Math.min(chordBoundPx, Math.max(40 * upm, Math.min(220 * upm, fullProj.totalLenPx * 0.22)))
    : chordBoundPx;
  const maxAllowedProgress = Math.min(1, anchorProgress + maxStepPx / fullProj.totalLenPx);
  return projectPointToPolylineWindowed(px, py, points, maxAllowedProgress);
}

export interface RouteRuntimeState {
  phase: RouteGuidancePhase;
  /** 0-based segment array index (0..route.segments.length - 1) */
  activeSegmentIndex: number;
  segmentProgress: number;
  highWaterProgress: number;
  lastEventMessage: string | null;
  /**
   * When true, the next same-map stationary/continuous telemetry tick captures
   * other uncompleted segments within 65m into `suppressedSnapSegmentIds` so
   * standing on a current/shared teleport won't immediately hijack a newly
   * selected or newly advanced segment.
   */
  awaitSnapDeparture?: boolean;
  /**
   * Other segment IDs currently excluded from auto-snap until the player moves
   * > 75m away from their landing and start positions.
   */
  suppressedSnapSegmentIds?: readonly string[];
  /**
   * High-water progress preserved when a continuous off-route detour (> 360m,
   * e.g. chasing a Shiny Chipo) temporarily transitions `following` to `need_teleport`.
   * Permits mid-segment re-entry up to `resumeHighWater + 0.12` instead of locking
   * out the player behind the fresh-segment `<= 0.20` guard.
   */
  resumeHighWater?: number;
}

export interface EvaluateRouteGuidanceInput {
  route: PresetRouteDetail;
  completedSegmentIds: ReadonlySet<string>;
  completedPointIds: ReadonlySet<string>;
  prev: RouteRuntimeState;
  telemetry: TrackingTelemetry;
  eggAutoCompleteOnPass?: boolean;
  dataset?: MapDataset | null;
  /** Previous live same-map player coordinates (kept outside Zustand state to prevent churn) */
  prevPlayerPos?: readonly [number, number] | null;
}

export interface EvaluateRouteGuidanceOutput {
  next: RouteRuntimeState;
  newlyCompletedSegmentId: string | null;
  newlyCompletedPointId: string | null;
  snappedToSegmentIndex: number | null;
  toast: string | null;
}

function areStringArraysEqual(
  a: readonly string[] | undefined,
  b: readonly string[] | undefined,
): boolean {
  const lenA = a?.length ?? 0;
  const lenB = b?.length ?? 0;
  if (lenA !== lenB) return false;
  if (lenA === 0) return true;
  for (let i = 0; i < lenA; i++) {
    if (a![i] !== b![i]) return false;
  }
  return true;
}

function areOptionalProgressEqual(a: number | undefined, b: number | undefined): boolean {
  if (a === undefined && b === undefined) return true;
  if (a === undefined || b === undefined) return false;
  return Math.abs(a - b) < 1e-4;
}

export function isRuntimeEqual(a: RouteRuntimeState, b: RouteRuntimeState): boolean {
  return (
    a.phase === b.phase &&
    a.activeSegmentIndex === b.activeSegmentIndex &&
    Math.abs(a.segmentProgress - b.segmentProgress) < 1e-4 &&
    Math.abs(a.highWaterProgress - b.highWaterProgress) < 1e-4 &&
    a.lastEventMessage === b.lastEventMessage &&
    Boolean(a.awaitSnapDeparture) === Boolean(b.awaitSnapDeparture) &&
    areStringArraysEqual(a.suppressedSnapSegmentIds, b.suppressedSnapSegmentIds) &&
    areOptionalProgressEqual(a.resumeHighWater, b.resumeHighWater)
  );
}

export function getSegmentLandingPos(segment: RouteSegment): [number, number] {
  return segment.startTeleportLandingPos ?? segment.startTeleportPos ?? segment.points[0] ?? [0, 0];
}

export function getSegmentStartPos(segment: RouteSegment): [number, number] {
  return segment.points[0] ?? segment.startTeleportLandingPos ?? segment.startTeleportPos ?? [0, 0];
}

export function getSegmentEndPos(segment: RouteSegment): [number, number] {
  return segment.points[segment.points.length - 1] ?? getSegmentStartPos(segment);
}

const datasetPointPosCache = new WeakMap<MapPoint[], Map<string, [number, number]>>();

function getDatasetPointPosIndex(dataset: MapDataset): Map<string, [number, number]> {
  const cached = datasetPointPosCache.get(dataset.points);
  if (cached) return cached;

  const byId = new Map<string, [number, number]>();
  for (const p of dataset.points) {
    byId.set(p.id, [p.x, p.y]);
  }
  datasetPointPosCache.set(dataset.points, byId);
  return byId;
}

/**
 * Resolves exact world coordinates for each `targetPointIds` entry on a segment:
 * prefers the live `MapDataset` lookup when provided (cached O(1) per `dataset.points`),
 * falling back to segment polyline vertex alignment (`points[k + 1]` when `points[0]` is
 * the teleport landing spot).
 */
export function resolveSegmentTargetPositions(
  segment: RouteSegment,
  dataset?: MapDataset | null,
): Array<{ id: string; pos: [number, number] }> {
  const targetIds = segment.targetPointIds ?? [];
  if (targetIds.length === 0) return [];

  const dsById = dataset ? getDatasetPointPosIndex(dataset) : null;

  return targetIds.map((id, idx) => {
    const fromDs = dsById?.get(id);
    if (fromDs) return { id, pos: fromDs };

    if (segment.points.length === targetIds.length + 1) {
      return { id, pos: segment.points[idx + 1] };
    }
    if (segment.points.length === targetIds.length) {
      return { id, pos: segment.points[idx] };
    }
    const fallbackIdx = Math.min(idx + 1, Math.max(0, segment.points.length - 1));
    return { id, pos: segment.points[fallbackIdx] ?? getSegmentEndPos(segment) };
  });
}

export function findNextUncompletedSegmentIndex(
  route: PresetRouteDetail,
  completedSegmentIds: ReadonlySet<string>,
  afterIndex = -1,
): number | null {
  const len = route.segments.length;
  if (len === 0) return null;

  for (let offset = 1; offset <= len; offset++) {
    const idx = ((afterIndex + offset) % len + len) % len;
    if (!completedSegmentIds.has(route.segments[idx].id)) {
      return idx;
    }
  }
  return null;
}

export function createInitialRouteRuntimeState(
  route: PresetRouteDetail,
  completedSegmentIds: ReadonlySet<string> = new Set(),
  preferredSegmentIndex = 0,
): RouteRuntimeState {
  if (route.segments.length === 0) {
    return {
      phase: 'finished',
      activeSegmentIndex: 0,
      segmentProgress: 1,
      highWaterProgress: 1,
      lastEventMessage: null,
    };
  }

  const clampedPref = Math.max(0, Math.min(route.segments.length - 1, Math.floor(preferredSegmentIndex)));
  if (!completedSegmentIds.has(route.segments[clampedPref].id)) {
    return {
      phase: 'need_teleport',
      activeSegmentIndex: clampedPref,
      segmentProgress: 0,
      highWaterProgress: 0,
      lastEventMessage: null,
    };
  }

  const nextUncompleted = findNextUncompletedSegmentIndex(route, completedSegmentIds, clampedPref);
  if (nextUncompleted === null) {
    return {
      phase: 'finished',
      activeSegmentIndex: clampedPref,
      segmentProgress: 1,
      highWaterProgress: 1,
      lastEventMessage: null,
    };
  }

  return {
    phase: 'need_teleport',
    activeSegmentIndex: nextUncompleted,
    segmentProgress: 0,
    highWaterProgress: 0,
    lastEventMessage: null,
  };
}

function buildCompletionAdvance(
  route: PresetRouteDetail,
  completedSegmentIds: ReadonlySet<string>,
  completedSegment: RouteSegment,
  activeIdx: number,
  newlyCompletedPointId: string | null,
): EvaluateRouteGuidanceOutput {
  const nextCompleted = new Set(completedSegmentIds);
  nextCompleted.add(completedSegment.id);

  const nextIdx = findNextUncompletedSegmentIndex(route, nextCompleted, activeIdx);
  if (nextIdx === null) {
    const toast = `路线【${route.name}】今日已全部完成！`;
    return {
      next: {
        phase: 'finished',
        activeSegmentIndex: activeIdx,
        segmentProgress: 1,
        highWaterProgress: 1,
        lastEventMessage: toast,
      },
      newlyCompletedSegmentId: completedSegment.id,
      newlyCompletedPointId,
      snappedToSegmentIndex: null,
      toast,
    };
  }

  const nextSeg = route.segments[nextIdx];
  const toast = `第 ${completedSegment.index} 段已完成 → 下一段：${nextSeg.startTeleportName}`;
  return {
    next: {
      phase: 'need_teleport',
      activeSegmentIndex: nextIdx,
      segmentProgress: 0,
      highWaterProgress: 0,
      lastEventMessage: toast,
      awaitSnapDeparture: true,
    },
    newlyCompletedSegmentId: completedSegment.id,
    newlyCompletedPointId,
    snappedToSegmentIndex: null,
    toast,
  };
}

function mergeSuppressedIds(
  route: PresetRouteDetail,
  existing: readonly string[] | undefined,
  added: readonly string[],
): readonly string[] | undefined {
  if (added.length === 0) return existing;
  const merged = new Set<string>(existing ?? []);
  for (const id of added) merged.add(id);
  const ordered: string[] = [];
  for (const seg of route.segments) {
    if (merged.has(seg.id)) ordered.push(seg.id);
  }
  return ordered.length > 0 ? ordered : undefined;
}

function isApproachingSegmentInReverse(
  other: RouteSegment,
  prevPlayerPos: readonly [number, number],
  px: number,
  py: number,
  upm: number,
): boolean {
  const prevProj = projectPointToPolyline(prevPlayerPos[0], prevPlayerPos[1], other.points);
  if (prevProj.totalLenPx <= 1e-3) return false;
  if (prevProj.distPx / upm > ROUTE_SWEEP_CORRIDOR_M) return false;
  if (prevProj.progress > ROUTE_REVERSE_APPROACH_MIN_PROGRESS) return true;
  const prevAlongM = (prevProj.progress * prevProj.totalLenPx) / upm;
  if (prevAlongM > ROUTE_AUTO_SNAP_NEED_TELEPORT_M) {
    const currProj = projectPointToPolyline(px, py, other.points);
    if (currProj.progress < prevProj.progress) return true;
  }
  return false;
}

/**
 * Pure 3-state route guidance evaluator (`need_teleport` -> `following` -> `finished`).
 * Upholds the zero-flicker invariant when telemetry is stale or missing coordinates,
 * supports cross-map safety without wiping progress, intentional non-hijacking auto-snap,
 * windowed forward projection during `following` to prevent loop/U-turn false completion,
 * generous 360m continuous detour tolerance (220m on teleport jump) with mid-segment
 * `resumeHighWater` recovery, 115m flight corridor & 95m endpoint completion matching
 * the 100m radar for `sweep_polyline`, and explicit/optional-pass check-in for
 * `interact_waypoints` (Egg Thief).
 */
export function evaluateRouteGuidanceStep(
  input: EvaluateRouteGuidanceInput,
): EvaluateRouteGuidanceOutput {
  const {
    route,
    completedSegmentIds,
    completedPointIds,
    prev,
    telemetry,
    eggAutoCompleteOnPass = false,
    dataset = null,
    prevPlayerPos = null,
  } = input;

  const noop = (candidate: RouteRuntimeState = prev): EvaluateRouteGuidanceOutput => ({
    next: candidate === prev || isRuntimeEqual(prev, candidate) ? prev : candidate,
    newlyCompletedSegmentId: null,
    newlyCompletedPointId: null,
    snappedToSegmentIndex: null,
    toast: null,
  });

  // 1. All segments completed -> finished
  if (
    route.segments.length === 0 ||
    route.segments.every((seg) => completedSegmentIds.has(seg.id))
  ) {
    return noop({
      phase: 'finished',
      activeSegmentIndex: prev.activeSegmentIndex,
      segmentProgress: 1,
      highWaterProgress: 1,
      lastEventMessage: prev.lastEventMessage,
    });
  }

  // 2. Zero-flicker invariant: freeze state when telemetry is stale or missing valid coords
  if (
    !telemetry.isFresh ||
    typeof telemetry.x !== 'number' ||
    !Number.isFinite(telemetry.x) ||
    typeof telemetry.y !== 'number' ||
    !Number.isFinite(telemetry.y)
  ) {
    return noop(prev);
  }

  // Clamp or recover active segment index if it was already marked completed externally
  let activeIdx = Math.max(0, Math.min(route.segments.length - 1, Math.floor(prev.activeSegmentIndex)));
  let phase: RouteGuidancePhase = prev.phase === 'finished' ? 'need_teleport' : prev.phase;
  let segProgress = prev.segmentProgress;
  let highWater = prev.highWaterProgress;
  let recoveredFromCompleted = false;

  if (completedSegmentIds.has(route.segments[activeIdx].id)) {
    const recovered = findNextUncompletedSegmentIndex(route, completedSegmentIds, activeIdx);
    if (recovered === null) {
      return noop({
        phase: 'finished',
        activeSegmentIndex: activeIdx,
        segmentProgress: 1,
        highWaterProgress: 1,
        lastEventMessage: prev.lastEventMessage,
      });
    }
    activeIdx = recovered;
    phase = 'need_teleport';
    segProgress = 0;
    highWater = 0;
    recoveredFromCompleted = true;
  }

  const resumeHighWater = recoveredFromCompleted ? undefined : prev.resumeHighWater;

  // 3. Different map -> transition to need_teleport without wiping completed segments
  if (telemetry.mapId && telemetry.mapId !== route.mapId) {
    return noop({
      phase: 'need_teleport',
      activeSegmentIndex: activeIdx,
      segmentProgress: segProgress,
      highWaterProgress: highWater,
      lastEventMessage: prev.lastEventMessage,
      ...(resumeHighWater !== undefined ? { resumeHighWater } : {}),
    });
  }

  const upm = resolveUnitsPerMeter(route.mapId, route.unitsPerMeter);
  const px = telemetry.x;
  const py = telemetry.y;
  const distM = (ax: number, ay: number, bx: number, by: number): number =>
    Math.hypot(ax - bx, ay - by) / upm;

  const hasPrevPos =
    prevPlayerPos != null &&
    Number.isFinite(prevPlayerPos[0]) &&
    Number.isFinite(prevPlayerPos[1]);
  const stepDistM = hasPrevPos ? distM(prevPlayerPos[0], prevPlayerPos[1], px, py) : null;
  const didTeleportJump = stepDistM !== null && stepDistM >= ROUTE_REVERSE_APPROACH_MAX_STEP_M;
  const isContinuousMotion = stepDistM !== null && stepDistM < ROUTE_REVERSE_APPROACH_MAX_STEP_M;

  // Maintain suppressed auto-snap segments (65m capture on fresh selection/advance, 75m release)
  const shouldCaptureDeparture =
    Boolean(prev.awaitSnapDeparture || recoveredFromCompleted) && !didTeleportJump;
  const prevSuppressed = new Set<string>(prev.suppressedSnapSegmentIds ?? []);
  const nextSuppressedList: string[] = [];
  for (let i = 0; i < route.segments.length; i++) {
    if (i === activeIdx) continue;
    const seg = route.segments[i];
    if (completedSegmentIds.has(seg.id)) continue;

    const wasSuppressed = prevSuppressed.has(seg.id);
    if (!wasSuppressed && !shouldCaptureDeparture) continue;

    const oLanding = getSegmentLandingPos(seg);
    const oStart = getSegmentStartPos(seg);
    const d = Math.min(
      distM(px, py, oLanding[0], oLanding[1]),
      distM(px, py, oStart[0], oStart[1]),
    );

    if (wasSuppressed) {
      if (d <= ROUTE_SNAP_SUPPRESS_CLEAR_RADIUS_M) {
        nextSuppressedList.push(seg.id);
      }
    } else if (shouldCaptureDeparture && d <= ROUTE_SNAP_SUPPRESS_CAPTURE_RADIUS_M) {
      nextSuppressedList.push(seg.id);
    }
  }
  const nextSuppressed: readonly string[] | undefined =
    nextSuppressedList.length > 0 ? nextSuppressedList : undefined;
  const nextSuppressedSet = nextSuppressed ? new Set(nextSuppressed) : null;

  const activeSeg = route.segments[activeIdx];
  const landingPos = getSegmentLandingPos(activeSeg);
  const segStart = getSegmentStartPos(activeSeg);
  const segEnd = getSegmentEndPos(activeSeg);
  const proj = projectPointToPolyline(px, py, activeSeg.points);
  const projDistM = proj.distPx / upm;

  // 4. Phase: need_teleport
  if (phase === 'need_teleport') {
    const maxEntryProgress = Math.max(
      ROUTE_POLYLINE_ENTRY_MAX_PROGRESS,
      Math.min(1, (resumeHighWater ?? 0) + ROUTE_RESUME_ENTRY_LEAD_PROGRESS),
    );
    const entryProj =
      resumeHighWater !== undefined
        ? projectPointToPolylineWindowed(px, py, activeSeg.points, maxEntryProgress)
        : proj;
    const entryProjDistM = entryProj.distPx / upm;

    const nearActiveLanding = distM(px, py, landingPos[0], landingPos[1]) <= ROUTE_LANDING_RADIUS_M;
    const nearActiveStart = distM(px, py, segStart[0], segStart[1]) <= ROUTE_START_RADIUS_M;
    // Trap 3 fix: fresh segments only enter via polyline near start (<= 20%), never mid/tail brush-by;
    // after a continuous off-route detour (`resumeHighWater` preserved), allow resuming up to `resumeHighWater + 12%`.
    const nearActiveLine =
      entryProjDistM <= ROUTE_POLYLINE_ENTRY_RADIUS_M && entryProj.progress <= maxEntryProgress;

    if (nearActiveLanding || nearActiveStart || nearActiveLine) {
      const startProj =
        resumeHighWater !== undefined
          ? entryProj
          : projectPointToPolylineWindowed(px, py, activeSeg.points, maxEntryProgress);
      const startProg = Math.max(0, Math.min(1, startProj.progress));
      const restoredHighWater =
        resumeHighWater !== undefined && !(startProg <= 0.05 && (nearActiveLanding || nearActiveStart))
          ? Math.max(startProg, Math.min(resumeHighWater, startProg + ROUTE_RESUME_ENTRY_LEAD_PROGRESS))
          : startProg;
      const toast = `已就位 · 第 ${activeSeg.index} 段 ${activeSeg.label}`;
      return {
        next: {
          phase: 'following',
          activeSegmentIndex: activeIdx,
          segmentProgress: startProg,
          highWaterProgress: restoredHighWater,
          lastEventMessage: toast,
          ...(nextSuppressed ? { suppressedSnapSegmentIds: nextSuppressed } : {}),
        },
        newlyCompletedSegmentId: null,
        newlyCompletedPointId: null,
        snappedToSegmentIndex: null,
        toast,
      };
    }

    // Self-healing auto-snap: check if player landed near ANY OTHER uncompleted segment
    // (respecting suppressedSnapSegmentIds and anti-reverse-finish guard)
    let snapIdx: number | null = null;
    let bestSnapDistM = ROUTE_AUTO_SNAP_NEED_TELEPORT_M;
    const reverseSuppressedIds: string[] = [];
    for (let i = 0; i < route.segments.length; i++) {
      if (i === activeIdx) continue;
      const other = route.segments[i];
      if (completedSegmentIds.has(other.id)) continue;
      if (nextSuppressedSet?.has(other.id)) continue;
      const oLanding = getSegmentLandingPos(other);
      const oStart = getSegmentStartPos(other);
      const d = Math.min(
        distM(px, py, oLanding[0], oLanding[1]),
        distM(px, py, oStart[0], oStart[1]),
      );
      if (d <= ROUTE_AUTO_SNAP_NEED_TELEPORT_M) {
        if (
          isContinuousMotion &&
          prevPlayerPos &&
          isApproachingSegmentInReverse(other, prevPlayerPos, px, py, upm)
        ) {
          reverseSuppressedIds.push(other.id);
          continue;
        }
        if (d <= bestSnapDistM) {
          bestSnapDistM = d;
          snapIdx = i;
        }
      }
    }

    const finalSuppressed = mergeSuppressedIds(route, nextSuppressed, reverseSuppressedIds);

    if (snapIdx !== null) {
      const snappedSeg = route.segments[snapIdx];
      const snapProj = projectPointToPolyline(px, py, snappedSeg.points);
      const toast = `已自动切至第 ${snappedSeg.index} 段 · ${snappedSeg.label}`;
      return {
        next: {
          phase: 'following',
          activeSegmentIndex: snapIdx,
          segmentProgress: snapProj.progress,
          highWaterProgress: snapProj.progress,
          lastEventMessage: toast,
          ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
        },
        newlyCompletedSegmentId: null,
        newlyCompletedPointId: null,
        snappedToSegmentIndex: snapIdx,
        toast,
      };
    }

    return noop({
      phase: 'need_teleport',
      activeSegmentIndex: activeIdx,
      segmentProgress: segProgress,
      highWaterProgress: highWater,
      lastEventMessage: prev.lastEventMessage,
      ...(resumeHighWater !== undefined ? { resumeHighWater } : {}),
      ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
    });
  }

  // 5. Phase: following
  // Self-healing snap if barely started (< 15%) and player teleported onto another uncompleted segment's landing
  const curMinDistM = Math.min(
    distM(px, py, landingPos[0], landingPos[1]),
    distM(px, py, segStart[0], segStart[1]),
    projDistM,
  );
  const reverseSuppressedIds: string[] = [];
  if (highWater < ROUTE_AUTO_SNAP_MAX_HIGH_WATER && curMinDistM > ROUTE_AUTO_SNAP_FOLLOWING_FAR_M) {
    let snapIdx: number | null = null;
    let bestSnapDistM = ROUTE_AUTO_SNAP_FOLLOWING_LANDING_M;
    for (let i = 0; i < route.segments.length; i++) {
      if (i === activeIdx) continue;
      const other = route.segments[i];
      if (completedSegmentIds.has(other.id)) continue;
      if (nextSuppressedSet?.has(other.id)) continue;
      const oLanding = getSegmentLandingPos(other);
      const d = distM(px, py, oLanding[0], oLanding[1]);
      if (d <= ROUTE_AUTO_SNAP_FOLLOWING_LANDING_M) {
        if (
          isContinuousMotion &&
          prevPlayerPos &&
          isApproachingSegmentInReverse(other, prevPlayerPos, px, py, upm)
        ) {
          reverseSuppressedIds.push(other.id);
          continue;
        }
        if (d <= bestSnapDistM) {
          bestSnapDistM = d;
          snapIdx = i;
        }
      }
    }

    if (snapIdx !== null) {
      const snappedSeg = route.segments[snapIdx];
      const snapProj = projectPointToPolyline(px, py, snappedSeg.points);
      const finalSuppressed = mergeSuppressedIds(route, nextSuppressed, reverseSuppressedIds);
      const toast = `已自动切至第 ${snappedSeg.index} 段 · ${snappedSeg.label}`;
      return {
        next: {
          phase: 'following',
          activeSegmentIndex: snapIdx,
          segmentProgress: snapProj.progress,
          highWaterProgress: snapProj.progress,
          lastEventMessage: toast,
          ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
        },
        newlyCompletedSegmentId: null,
        newlyCompletedPointId: null,
        snappedToSegmentIndex: snapIdx,
        toast,
      };
    }
  }

  const finalSuppressed = mergeSuppressedIds(route, nextSuppressed, reverseSuppressedIds);
  const anchorProgress = Math.max(segProgress, highWater);
  const followProj = computeWindowedFollowProjection(
    px,
    py,
    activeSeg.points,
    anchorProgress,
    upm,
    isContinuousMotion,
    proj,
  );
  const followProjDistM = followProj.distPx / upm;
  const abandonDistM = isContinuousMotion
    ? ROUTE_FOLLOWING_ABANDON_DIST_M
    : ROUTE_FOLLOWING_TELEPORT_ABANDON_DIST_M;

  // Branch by completionMode
  if (route.completionMode === 'sweep_polyline') {
    let nextHighWater = highWater;
    let nextSegProgress = segProgress;
    if (followProjDistM <= ROUTE_SWEEP_CORRIDOR_M) {
      nextHighWater = Math.max(highWater, followProj.progress);
      nextSegProgress = followProj.progress;
    }

    const endDistM = distM(px, py, segEnd[0], segEnd[1]);
    const completedByEndRadius =
      nextHighWater >= ROUTE_SWEEP_COMPLETE_HIGH_WATER &&
      endDistM <= ROUTE_SWEEP_COMPLETE_END_RADIUS_M;
    const completedByTailCorridor =
      nextHighWater >= ROUTE_SWEEP_COMPLETE_TAIL_HIGH_WATER &&
      followProjDistM <= ROUTE_SWEEP_CORRIDOR_M &&
      followProj.progress >= ROUTE_SWEEP_COMPLETE_TAIL_PROGRESS;

    if (completedByEndRadius || completedByTailCorridor) {
      return buildCompletionAdvance(route, completedSegmentIds, activeSeg, activeIdx, null);
    }

    // Escape hatch back to need_teleport: instant at > 220m on teleport jump (Trap 1),
    // generous 360m on continuous flight (preserving resumeHighWater for mid-segment re-entry)
    if (curMinDistM > abandonDistM) {
      const savedResume = isContinuousMotion && nextHighWater > 0 ? nextHighWater : undefined;
      return noop({
        phase: 'need_teleport',
        activeSegmentIndex: activeIdx,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
        ...(savedResume !== undefined ? { resumeHighWater: savedResume } : {}),
        ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
      });
    }

    return noop({
      phase: 'following',
      activeSegmentIndex: activeIdx,
      segmentProgress: nextSegProgress,
      highWaterProgress: nextHighWater,
      lastEventMessage: prev.lastEventMessage,
      ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
    });
  }

  // completionMode === 'interact_waypoints' (Egg Thief)
  const targets = resolveSegmentTargetPositions(activeSeg, dataset);
  const remainingTargets = targets.filter((t) => !completedPointIds.has(t.id));

  if (targets.length > 0 && remainingTargets.length === 0) {
    return buildCompletionAdvance(route, completedSegmentIds, activeSeg, activeIdx, null);
  }

  const doneCount = targets.length - remainingTargets.length;
  const basePointRatio = targets.length > 0 ? doneCount / targets.length : 0;
  const liveProgress =
    followProjDistM <= ROUTE_SWEEP_CORRIDOR_M
      ? Math.max(basePointRatio, followProj.progress)
      : Math.max(basePointRatio, segProgress);
  const nextHighWater = Math.max(highWater, liveProgress);

  if (eggAutoCompleteOnPass && remainingTargets.length > 0) {
    let hitTarget: { id: string; pos: [number, number] } | null = null;
    let bestHitDistM = ROUTE_EGG_PASS_RADIUS_M;
    for (const target of remainingTargets) {
      const d = distM(px, py, target.pos[0], target.pos[1]);
      if (d <= bestHitDistM) {
        bestHitDistM = d;
        hitTarget = target;
      }
    }

    if (hitTarget) {
      if (remainingTargets.length === 1) {
        return buildCompletionAdvance(
          route,
          completedSegmentIds,
          activeSeg,
          activeIdx,
          hitTarget.id,
        );
      }

      const nextDoneRatio = (doneCount + 1) / targets.length;
      const toast = `已自动打卡蛋点（本段剩余 ${remainingTargets.length - 1} 处）`;
      return {
        next: {
          phase: 'following',
          activeSegmentIndex: activeIdx,
          segmentProgress: Math.max(nextDoneRatio, liveProgress),
          highWaterProgress: Math.max(nextHighWater, nextDoneRatio),
          lastEventMessage: toast,
          ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
        },
        newlyCompletedSegmentId: null,
        newlyCompletedPointId: hitTarget.id,
        snappedToSegmentIndex: null,
        toast,
      };
    }
  }

  // Escape hatch back to need_teleport: instant at > 220m on teleport jump (Trap 1),
  // generous 360m on continuous flight (preserving resumeHighWater for mid-segment re-entry)
  if (curMinDistM > abandonDistM) {
    const savedResume = isContinuousMotion && nextHighWater > 0 ? nextHighWater : undefined;
    return noop({
      phase: 'need_teleport',
      activeSegmentIndex: activeIdx,
      segmentProgress: 0,
      highWaterProgress: 0,
      lastEventMessage: null,
      ...(savedResume !== undefined ? { resumeHighWater: savedResume } : {}),
      ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
    });
  }

  return noop({
    phase: 'following',
    activeSegmentIndex: activeIdx,
    segmentProgress: liveProgress,
    highWaterProgress: nextHighWater,
    lastEventMessage: prev.lastEventMessage,
    ...(finalSuppressed ? { suppressedSnapSegmentIds: finalSuppressed } : {}),
  });
}
