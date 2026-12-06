import { resolveUnitsPerMeter } from '@/lib/teleportGuidance';
import type { RouteRuntimeState } from '@/lib/routeGuidance';
import type {
  OverlayRouteOtherSegment,
  OverlayRoutePayload,
  OverlayRouteQuickItem,
  PresetRouteDetail,
  RouteCatalogFile,
  RouteProgressRecord,
} from '@/types/atlas';

function perpendicularDistSq(
  pt: [number, number],
  a: [number, number],
  b: [number, number],
): number {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const lenSq = dx * dx + dy * dy;
  if (lenSq <= 1e-9) {
    const ex = pt[0] - a[0];
    const ey = pt[1] - a[1];
    return ex * ex + ey * ey;
  }
  const t = Math.max(0, Math.min(1, ((pt[0] - a[0]) * dx + (pt[1] - a[1]) * dy) / lenSq));
  const cx = a[0] + dx * t;
  const cy = a[1] + dy * t;
  const ex = pt[0] - cx;
  const ey = pt[1] - cy;
  return ex * ex + ey * ey;
}

function rdpIndices(
  points: readonly [number, number][],
  start: number,
  end: number,
  tolSq: number,
  keep: Uint8Array,
): void {
  if (end - start <= 1) return;
  let maxDistSq = -1;
  let splitIdx = -1;
  const a = points[start];
  const b = points[end];
  for (let i = start + 1; i < end; i++) {
    const dSq = perpendicularDistSq(points[i], a, b);
    if (dSq > maxDistSq) {
      maxDistSq = dSq;
      splitIdx = i;
    }
  }
  if (maxDistSq > tolSq && splitIdx !== -1) {
    keep[splitIdx] = 1;
    rdpIndices(points, start, splitIdx, tolSq, keep);
    rdpIndices(points, splitIdx, end, tolSq, keep);
  }
}

/**
 * Lightweight polyline simplifier (Ramer-Douglas-Peucker + uniform cap fallback)
 * used for non-active `otherSegments` so 90ms IPC payloads remain compact while
 * preserving exact start/end vertices.
 */
export function simplifyPolyline(
  points: readonly [number, number][],
  maxPoints = 24,
  tolerance = 14,
): [number, number][] {
  if (points.length <= 2) {
    return points.map(([x, y]) => [x, y]);
  }

  const keep = new Uint8Array(points.length);
  keep[0] = 1;
  keep[points.length - 1] = 1;
  rdpIndices(points, 0, points.length - 1, tolerance * tolerance, keep);

  let reduced: [number, number][] = [];
  for (let i = 0; i < points.length; i++) {
    if (keep[i]) {
      reduced.push([points[i][0], points[i][1]]);
    }
  }

  const cap = Math.max(2, Math.floor(maxPoints));
  if (reduced.length > cap) {
    const sampled: [number, number][] = [];
    const lastIdx = reduced.length - 1;
    for (let k = 0; k < cap; k++) {
      const idx = Math.round((k * lastIdx) / (cap - 1));
      sampled.push(reduced[idx]);
    }
    reduced = sampled;
  }

  return reduced;
}

export interface BuildOverlayRoutePayloadParams {
  route: PresetRouteDetail;
  completedSegmentIds: ReadonlySet<string> | readonly string[];
  completedPointIds?: ReadonlySet<string> | readonly string[];
  runtime: RouteRuntimeState;
  showRadar100m: boolean;
}

/**
 * Assembles the compact `OverlayRoutePayload` synced to the floating mini-map
 * and consumed by `drawRouteAndTeleportLayer` on both `AtlasCanvas` and `OverlayMiniMap`.
 */
export function buildOverlayRoutePayload(
  params: BuildOverlayRoutePayloadParams,
): OverlayRoutePayload {
  const { route, completedSegmentIds, completedPointIds, runtime, showRadar100m } = params;

  const completedSegSet =
    completedSegmentIds instanceof Set ? completedSegmentIds : new Set(completedSegmentIds);
  const completedPtSet =
    completedPointIds == null
      ? new Set<string>()
      : completedPointIds instanceof Set
        ? completedPointIds
        : new Set(completedPointIds);

  const segmentCount = route.segments.length;
  const activeIdx =
    segmentCount > 0
      ? Math.max(0, Math.min(segmentCount - 1, Math.floor(runtime.activeSegmentIndex)))
      : 0;
  const activeSeg = route.segments[activeIdx] ?? null;

  let completedCount = 0;
  for (const seg of route.segments) {
    if (completedSegSet.has(seg.id)) completedCount += 1;
  }

  const segmentProgressPct =
    runtime.phase === 'finished'
      ? 100
      : Math.round(Math.max(0, Math.min(1, runtime.segmentProgress)) * 100);

  const currentPoints: [number, number][] = activeSeg
    ? activeSeg.points.map(([x, y]) => [x, y])
    : [];

  const otherSegments: OverlayRouteOtherSegment[] = [];
  for (let i = 0; i < segmentCount; i++) {
    if (i === activeIdx) continue;
    const seg = route.segments[i];
    otherSegments.push({
      index: i,
      completed: completedSegSet.has(seg.id),
      points: simplifyPolyline(seg.points),
    });
  }

  const targetPointIds =
    runtime.phase === 'finished'
      ? []
      : (activeSeg?.targetPointIds ?? []).filter((id) => !completedPtSet.has(id));

  return {
    routeId: route.id,
    routeName: route.name,
    category: route.category,
    completionMode: route.completionMode,
    unitsPerMeter: resolveUnitsPerMeter(route.mapId, route.unitsPerMeter),
    phase: runtime.phase,
    activeSegmentIndex: activeIdx,
    activeSegmentLabel: activeSeg?.label ?? route.name,
    segmentCount,
    completedCount,
    segmentProgressPct,
    showRadar100m: Boolean(showRadar100m),
    currentPoints,
    otherSegments,
    targetPointIds,
    tips: activeSeg?.tips ?? null,
  };
}

export interface BuildOverlayRouteQuickListParams {
  catalog: RouteCatalogFile | null | undefined;
  progressByRouteId: Record<string, RouteProgressRecord> | null | undefined;
  currentMapId?: string | null;
}

/**
 * Builds the quick-switcher route list for the floating overlay HUD, ordering
 * current-map routes first while preserving catalog order within each group.
 */
export function buildOverlayRouteQuickList(
  params: BuildOverlayRouteQuickListParams,
): OverlayRouteQuickItem[] {
  const { catalog, progressByRouteId, currentMapId = null } = params;
  if (!catalog || catalog.routes.length === 0) return [];

  const indexed = catalog.routes.map((r, catalogIndex) => {
    const rec = progressByRouteId?.[r.id];
    const completedCount = Math.min(r.segmentCount, rec?.completedSegmentIds.length ?? 0);
    const item: OverlayRouteQuickItem = {
      id: r.id,
      mapId: r.mapId,
      category: r.category,
      name: r.name,
      segmentCount: r.segmentCount,
      distanceMeters: r.distanceMeters,
      completedCount,
    };
    return {
      item,
      onCurrentMap: Boolean(currentMapId && r.mapId === currentMapId),
      catalogIndex,
    };
  });

  indexed.sort((a, b) => {
    if (a.onCurrentMap !== b.onCurrentMap) {
      return a.onCurrentMap ? -1 : 1;
    }
    return a.catalogIndex - b.catalogIndex;
  });

  return indexed.map((entry) => entry.item);
}
