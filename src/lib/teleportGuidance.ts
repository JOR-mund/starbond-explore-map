import type {
  MapDataset,
  MapPoint,
  OverlayTeleportHint,
  PresetRouteDetail,
  RouteSegment,
  TrackingTelemetry,
  WikiFeature,
} from '@/types/atlas';

export const DEFAULT_MAP_SCALES: Record<string, number> = {
  'tc-100000': 3.900952,
  'tc-101000': 3.2768,
};

export const FALLBACK_UNITS_PER_METER = 3.5;

/** Minimum straight-line distance (meters) before suggesting a same-map teleport shortcut */
export const SMART_TELEPORT_MIN_DIRECT_METERS = 260;

/** Minimum net distance saved (meters) required to recommend a same-map teleport */
export const SMART_TELEPORT_MIN_SAVINGS_METERS = 110;

/**
 * Verified playable border/edge portals that lack a separate `teleportLandingId`
 * in the game's raw worldmap data, explicitly whitelisted so raw `world_borthpos.json:*`
 * respawn/quest anchors are NEVER treated as teleports.
 */
export const VERIFIED_BORDER_PORTAL_IDS: ReadonlySet<string> = new Set([
  'worldmap_100.json:201035',
  'worldmap_100.json:201067',
  'worldmap_101.json:200369',
]);

export interface TeleportNodeInfo {
  id: string;
  name: string;
  icon: WikiFeature;
  facilityPos: [number, number];
  landingPos: [number, number];
}

export function resolveUnitsPerMeter(
  mapId?: string | null,
  explicitUnitsPerMeter?: number | null,
): number {
  if (
    typeof explicitUnitsPerMeter === 'number' &&
    Number.isFinite(explicitUnitsPerMeter) &&
    explicitUnitsPerMeter > 0
  ) {
    return explicitUnitsPerMeter;
  }
  if (mapId && Object.prototype.hasOwnProperty.call(DEFAULT_MAP_SCALES, mapId)) {
    return DEFAULT_MAP_SCALES[mapId];
  }
  return FALLBACK_UNITS_PER_METER;
}

const playableTeleportsCache = new WeakMap<MapPoint[], readonly TeleportNodeInfo[]>();

function getPlayableTeleportNodesCached(dataset: MapDataset): readonly TeleportNodeInfo[] {
  const cached = playableTeleportsCache.get(dataset.points);
  if (cached) return cached;

  const byId = new Map<string, MapPoint>();
  for (const p of dataset.points) {
    byId.set(p.id, p);
  }

  const nodes: TeleportNodeInfo[] = [];
  for (const p of dataset.points) {
    if (p.id.startsWith('world_borthpos.json:')) continue;

    const isVerifiedNode =
      (p.icon === 'StarNode' || p.icon === 'SimpleNode') &&
      p.teleportLandingId != null &&
      p.teleportLandingId.length > 0;
    const isWhitelistedPortal = VERIFIED_BORDER_PORTAL_IDS.has(p.id);

    if (!isVerifiedNode && !isWhitelistedPortal) continue;

    const landingPoint = p.teleportLandingId ? byId.get(p.teleportLandingId) : undefined;
    nodes.push({
      id: p.id,
      name: p.name,
      icon: p.icon,
      facilityPos: [p.x, p.y],
      landingPos: landingPoint ? [landingPoint.x, landingPoint.y] : [p.x, p.y],
    });
  }

  playableTeleportsCache.set(dataset.points, nodes);
  return nodes;
}

/**
 * Extracts strictly playable teleport nodes for a map dataset:
 * - `(icon === 'StarNode' || icon === 'SimpleNode') && teleportLandingId != null`
 * - PLUS the explicit 3-entry whitelist of verified border/edge portals
 * - NEVER includes raw `world_borthpos.json:*` respawn or quest spawn anchors.
 *
 * Results are cached per `dataset.points` reference via `WeakMap` and returned as
 * a shallow copy so callers cannot mutate the cache.
 */
export function getPlayableTeleportNodes(dataset: MapDataset): TeleportNodeInfo[] {
  return getPlayableTeleportNodesCached(dataset).slice();
}

export function findNearestPlayableTeleport(
  dataset: MapDataset,
  targetPos: [number, number],
): { node: TeleportNodeInfo; distUnits: number } | null {
  const nodes = getPlayableTeleportNodesCached(dataset);
  if (nodes.length === 0) return null;

  let bestNode = nodes[0];
  let bestDist = Math.hypot(
    targetPos[0] - bestNode.landingPos[0],
    targetPos[1] - bestNode.landingPos[1],
  );

  for (let i = 1; i < nodes.length; i++) {
    const n = nodes[i];
    const d = Math.hypot(targetPos[0] - n.landingPos[0], targetPos[1] - n.landingPos[1]);
    if (d < bestDist) {
      bestDist = d;
      bestNode = n;
    }
  }

  return { node: bestNode, distUnits: bestDist };
}

export interface ComputeSmartTeleportHintParams {
  targetPos: [number, number] | null;
  targetMapId: string;
  targetMapName: string;
  dataset: MapDataset | null;
  telemetry: Pick<TrackingTelemetry, 'mapId' | 'x' | 'y' | 'isFresh'> | null | undefined;
  unitsPerMeter?: number | null;
}

/**
 * Computes an optional smart teleport suggestion for Explore / Chipo guidance:
 * 1. Cross-map (live fresh telemetry on a different map): suggests switching map & nearest playable teleport.
 * 2. Same-map with valid player coords: suggests teleporting ONLY when direct distance >= 260m
 *    AND teleporting saves strictly more than 110m (`afterTeleportDistM + 110 < directDistM`).
 */
export function computeSmartTeleportHint(
  params: ComputeSmartTeleportHintParams,
): OverlayTeleportHint | null {
  const { targetPos, targetMapId, targetMapName, dataset, telemetry, unitsPerMeter } = params;
  if (
    !targetPos ||
    !dataset ||
    !Number.isFinite(targetPos[0]) ||
    !Number.isFinite(targetPos[1])
  ) {
    return null;
  }

  const upm = resolveUnitsPerMeter(targetMapId, unitsPerMeter);
  const nearest = findNearestPlayableTeleport(dataset, targetPos);

  const isCrossMap = Boolean(
    telemetry?.isFresh && telemetry.mapId && telemetry.mapId !== targetMapId,
  );

  if (isCrossMap) {
    if (nearest) {
      const afterTeleportDistMeters = Math.round(nearest.distUnits / upm);
      return {
        reason: 'cross_map',
        targetMapId,
        targetMapName,
        isCrossMap: true,
        teleportId: nearest.node.id,
        teleportName: nearest.node.name,
        facilityPos: nearest.node.facilityPos,
        landingPos: nearest.node.landingPos,
        entryLineTo: targetPos,
        directDistMeters: null,
        afterTeleportDistMeters,
        headline: `切图【${targetMapName}】→ 传送【${nearest.node.name}】`,
      };
    }

    return {
      reason: 'cross_map',
      targetMapId,
      targetMapName,
      isCrossMap: true,
      teleportId: null,
      teleportName: targetMapName,
      facilityPos: null,
      landingPos: null,
      entryLineTo: targetPos,
      directDistMeters: null,
      afterTeleportDistMeters: null,
      headline: `切图【${targetMapName}】`,
    };
  }

  if (!nearest) return null;

  const sameMap = !telemetry?.mapId || telemetry.mapId === targetMapId;
  const hasPlayerCoords = Boolean(
    telemetry &&
      sameMap &&
      typeof telemetry.x === 'number' &&
      Number.isFinite(telemetry.x) &&
      typeof telemetry.y === 'number' &&
      Number.isFinite(telemetry.y),
  );
  if (!hasPlayerCoords) return null;

  const directDistUnits = Math.hypot(targetPos[0] - telemetry!.x!, targetPos[1] - telemetry!.y!);
  const directDistMeters = Math.round(directDistUnits / upm);
  const afterTeleportDistMeters = Math.round(nearest.distUnits / upm);

  if (
    directDistMeters >= SMART_TELEPORT_MIN_DIRECT_METERS &&
    afterTeleportDistMeters + SMART_TELEPORT_MIN_SAVINGS_METERS < directDistMeters
  ) {
    const savedM = directDistMeters - afterTeleportDistMeters;
    return {
      reason: 'faster_teleport',
      targetMapId,
      targetMapName,
      isCrossMap: false,
      teleportId: nearest.node.id,
      teleportName: nearest.node.name,
      facilityPos: nearest.node.facilityPos,
      landingPos: nearest.node.landingPos,
      entryLineTo: targetPos,
      directDistMeters,
      afterTeleportDistMeters,
      headline: `推荐传送 → ${nearest.node.name}（省 ${savedM}m）`,
    };
  }

  return null;
}

export interface BuildRouteSegmentTeleportHintParams {
  route: PresetRouteDetail;
  segment: RouteSegment;
  targetMapName: string;
  dataset?: MapDataset | null;
  telemetry?: Pick<TrackingTelemetry, 'mapId' | 'x' | 'y' | 'isFresh'> | null;
}

/**
 * Builds the teleport hint for starting a preset route segment, resolving
 * exact facility & landing coordinates (cross-checked against `dataset` if available).
 */
export function buildRouteSegmentTeleportHint(
  params: BuildRouteSegmentTeleportHintParams,
): OverlayTeleportHint {
  const { route, segment, targetMapName, dataset = null, telemetry = null } = params;

  const dsNode =
    dataset && segment.startTeleportId
      ? getPlayableTeleportNodesCached(dataset).find((n) => n.id === segment.startTeleportId) ??
        null
      : null;

  const facilityPos: [number, number] | null =
    segment.startTeleportPos ?? dsNode?.facilityPos ?? segment.points[0] ?? null;
  const landingPos: [number, number] | null =
    segment.startTeleportLandingPos ?? dsNode?.landingPos ?? facilityPos;
  const entryLineTo: [number, number] | null = segment.points[0] ?? null;

  const isCrossMap = Boolean(
    telemetry?.isFresh && telemetry.mapId && telemetry.mapId !== route.mapId,
  );
  const upm = resolveUnitsPerMeter(route.mapId, route.unitsPerMeter);

  const sameMap = !isCrossMap && (!telemetry?.mapId || telemetry.mapId === route.mapId);
  const directDistMeters =
    sameMap &&
    entryLineTo &&
    typeof telemetry?.x === 'number' &&
    Number.isFinite(telemetry.x) &&
    typeof telemetry?.y === 'number' &&
    Number.isFinite(telemetry.y)
      ? Math.round(Math.hypot(entryLineTo[0] - telemetry.x, entryLineTo[1] - telemetry.y) / upm)
      : null;

  const afterTeleportDistMeters =
    entryLineTo && landingPos
      ? Math.round(Math.hypot(entryLineTo[0] - landingPos[0], entryLineTo[1] - landingPos[1]) / upm)
      : null;

  const totalSegments = Math.max(1, route.segments.length);
  const headline = isCrossMap
    ? `切图【${targetMapName}】→ 传送【${segment.startTeleportName}】（第 ${segment.index}/${totalSegments} 段）`
    : `传送 → ${segment.startTeleportName}（第 ${segment.index}/${totalSegments} 段）`;

  return {
    reason: 'route_start',
    targetMapId: route.mapId,
    targetMapName,
    isCrossMap,
    teleportId: segment.startTeleportId || null,
    teleportName: segment.startTeleportName,
    facilityPos,
    landingPos,
    entryLineTo,
    directDistMeters,
    afterTeleportDistMeters,
    headline,
  };
}
