export type RouteCategory = 'quick_sweep' | 'full_coverage' | 'hot_combo' | 'egg_thief';

export type RouteCompletionMode = 'sweep_polyline' | 'interact_waypoints';

export type RouteGuidancePhase = 'need_teleport' | 'following' | 'finished';

export interface MapScaleSpec {
  unitsPerMeter: number;
  rideRadiusM: number;
  walkRadiusM: number;
}

export interface RouteAttribution {
  author: string;
  sourceUrl?: string | null;
  license?: string | null;
}

export interface PresetRouteSummary {
  id: string;
  mapId: string;
  category: RouteCategory;
  completionMode: RouteCompletionMode;
  name: string;
  shortDesc: string;
  segmentCount: number;
  distanceMeters: number;
  estimatedMinutes: number;
  coveragePct?: number | null;
  targetCount?: number | null;
  attribution?: RouteAttribution | null;
  file: string;
}

export interface RouteCatalogFile {
  schemaVersion: string;
  packageVersion: string;
  mapScales: Record<string, MapScaleSpec>;
  routes: PresetRouteSummary[];
}

export interface RouteSegment {
  id: string;
  /** 1-based ordinal from route JSON (1..segmentCount) */
  index: number;
  label: string;
  startTeleportId: string;
  startTeleportName: string;
  startTeleportPos: [number, number];
  startTeleportLandingPos?: [number, number] | null;
  distanceMeters: number;
  points: [number, number][];
  targetPointIds?: string[];
  tips?: string | null;
}

export interface PresetRouteDetail {
  schemaVersion: string;
  id: string;
  mapId: string;
  category: RouteCategory;
  completionMode: RouteCompletionMode;
  name: string;
  shortDesc: string;
  unitsPerMeter: number;
  distanceMeters: number;
  estimatedMinutes: number;
  coveragePct?: number | null;
  targetCount?: number | null;
  attribution?: RouteAttribution | null;
  segments: RouteSegment[];
}

export interface RouteProgressRecord {
  accountHash: string;
  routeId: string;
  dayKey: string;
  completedSegmentIds: string[];
  completedPointIds: string[];
  /** 0-based segment array index (0..segmentCount - 1) */
  activeSegmentIndex: number;
  updatedAt: number;
}

export interface OverlayRouteQuickItem {
  id: string;
  mapId: string;
  category: RouteCategory;
  name: string;
  segmentCount: number;
  distanceMeters: number;
  completedCount: number;
}

export interface OverlayRouteOtherSegment {
  /** 0-based segment array index (0..segmentCount - 1), aligned with activeSegmentIndex */
  index: number;
  completed: boolean;
  points: [number, number][];
}

export interface OverlayRoutePayload {
  routeId: string;
  routeName: string;
  category: RouteCategory;
  completionMode: RouteCompletionMode;
  unitsPerMeter: number;
  phase: RouteGuidancePhase;
  /** 0-based segment array index (0..segmentCount - 1) */
  activeSegmentIndex: number;
  activeSegmentLabel: string;
  segmentCount: number;
  completedCount: number;
  segmentProgressPct: number;
  showRadar100m: boolean;
  currentPoints: [number, number][];
  otherSegments: OverlayRouteOtherSegment[];
  targetPointIds: string[];
  tips: string | null;
}

export type TeleportHintReason = 'route_start' | 'cross_map' | 'faster_teleport';

export interface OverlayTeleportHint {
  reason: TeleportHintReason;
  targetMapId: string;
  targetMapName: string;
  isCrossMap: boolean;
  teleportId: string | null;
  teleportName: string;
  facilityPos: [number, number] | null;
  landingPos: [number, number] | null;
  entryLineTo: [number, number] | null;
  directDistMeters: number | null;
  afterTeleportDistMeters: number | null;
  headline: string;
}

export interface OverlayOverviewArea {
  name: string;
  cx: number;
  cy: number;
}

export interface OverlayOverviewTeleport {
  id: string;
  name: string;
  x: number;
  y: number;
}

export interface RouteCategoryMeta {
  label: string;
  fullLabel: string;
  color: string;
  bgColor: string;
  borderColor: string;
}

export const ROUTE_CATEGORY_META: Record<RouteCategory, RouteCategoryMeta> = {
  quick_sweep: {
    label: '速扫',
    fullLabel: '日常速扫',
    color: '#38bdf8',
    bgColor: 'rgba(56, 189, 248, 0.14)',
    borderColor: 'rgba(56, 189, 248, 0.4)',
  },
  full_coverage: {
    label: '全图',
    fullLabel: '全图拉网',
    color: '#2dd4bf',
    bgColor: 'rgba(45, 212, 191, 0.14)',
    borderColor: 'rgba(45, 212, 191, 0.4)',
  },
  hot_combo: {
    label: '热门',
    fullLabel: '热门组合',
    color: '#f59e0b',
    bgColor: 'rgba(245, 158, 11, 0.14)',
    borderColor: 'rgba(245, 158, 11, 0.4)',
  },
  egg_thief: {
    label: '偷蛋',
    fullLabel: '每日偷蛋',
    color: '#ec4899',
    bgColor: 'rgba(236, 72, 153, 0.14)',
    borderColor: 'rgba(236, 72, 153, 0.4)',
  },
};
