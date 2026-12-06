import { resolveLocalFileSrc } from '@/lib/ipc';
import { buildOverlayRouteQuickList } from '@/lib/overlayRoutePayload';
import { getPlayableTeleportNodes } from '@/lib/teleportGuidance';
import { getChipoSpawns, isPointCompleted } from '@/stores/atlasStore';
import {
  assetUrl,
  ENCOUNTER_META,
  pointEncounterKind,
  pointInArea,
  ROUTE_CATEGORY_META,
  type AutomationProgressEvent,
  type ChipoCatalogFile,
  type ChipoSpecies,
  type EffectiveChipoProgress,
  type EncounterKind,
  type ExplorationArea,
  type MapCatalogFile,
  type MapDataset,
  type MapPoint,
  type NavSection,
  type OverlayChipoQuickItem,
  type OverlayHudPayload,
  type OverlayMapMarker,
  type OverlayOverviewArea,
  type OverlayOverviewTeleport,
  type OverlayRoutePayload,
  type OverlayRouteQuickItem,
  type OverlayTeleportHint,
  type PointProgressRecord,
  type PresetRouteDetail,
  type RouteCatalogFile,
  type ShinySightingEvent,
  type TrackingTelemetry,
} from '@/types/atlas';

export const DEFAULT_OVERLAY_ZOOM = 0.5;
export const OVERLAY_MIN_ZOOM = 0.22;
export const OVERLAY_MAX_ZOOM = 1.25;
export const DEFAULT_OVERLAY_MAX_MARKERS = 220;

export const ALL_ENCOUNTER_KINDS: EncounterKind[] = [
  'ChipoPuzzle',
  'ExplorationChallenge',
  'Umi',
  'Astraxiom',
  'FixedChest',
  'Reading',
];

export function formatChipoStarbondLabel(
  progress: EffectiveChipoProgress | undefined,
  species: ChipoSpecies | null,
): string | null {
  if (!species) return null;
  if (species.rewardGoal === 0 || progress?.status === 'no_reward') {
    return '无星结奖励';
  }
  if (progress?.status === 'completed') {
    return `星结已满 ${species.rewardGoal}/${species.rewardGoal}`;
  }
  if (progress?.status === 'remaining' && progress.remaining != null) {
    const caught = progress.caught ?? Math.max(0, species.rewardGoal - progress.remaining);
    return `星结 ${caught}/${species.rewardGoal} · 剩 ${progress.remaining} 次`;
  }
  if (progress?.status === 'undiscovered') {
    return `未发现 · 剩 ${species.rewardGoal} 次`;
  }
  return `星结待核对 · 上限 ${species.rewardGoal} 次`;
}

export function buildOverlayChipoQuickList(
  chipoCatalog: ChipoCatalogFile | null | undefined,
  chipoProgress: Record<string, EffectiveChipoProgress> | null | undefined,
  dataset: MapDataset | null | undefined,
): OverlayChipoQuickItem[] {
  if (!chipoCatalog) return [];

  const spawnSpeciesIds = new Set<string>();
  if (dataset) {
    for (const p of dataset.points) {
      for (const id of p.chipoIds) spawnSpeciesIds.add(id);
      for (const id of p.conditionalChipos) spawnSpeciesIds.add(id);
    }
  }

  const ranked = chipoCatalog.items.map((sp, catalogIndex) => {
    const prog = chipoProgress?.[sp.id];
    const goal = sp.rewardGoal;
    const isNoReward = goal === 0 || prog?.status === 'no_reward';
    let remaining: number | null;
    if (isNoReward) {
      remaining = null;
    } else if (prog?.status === 'completed') {
      remaining = 0;
    } else if (prog?.status === 'remaining' && prog.remaining != null) {
      remaining = prog.remaining;
    } else if (prog?.status === 'undiscovered' && goal > 0) {
      remaining = goal;
    } else {
      remaining = null;
    }

    const needsStarbonds =
      !isNoReward &&
      goal > 0 &&
      (prog?.status === 'undiscovered' || (remaining !== null && remaining > 0));

    const item: OverlayChipoQuickItem = {
      id: sp.id,
      name: sp.name,
      number: sp.number,
      portrait: sp.portrait,
      remaining,
      goal: isNoReward ? 0 : goal,
      hasSpawnsInCurrentMap: spawnSpeciesIds.has(sp.id),
      isFavorite: Boolean(prog?.isFavorite),
    };

    return { item, needsStarbonds, catalogIndex };
  });

  ranked.sort((a, b) => {
    if (a.item.hasSpawnsInCurrentMap !== b.item.hasSpawnsInCurrentMap) {
      return a.item.hasSpawnsInCurrentMap ? -1 : 1;
    }
    if (a.item.isFavorite !== b.item.isFavorite) {
      return a.item.isFavorite ? -1 : 1;
    }
    if (a.needsStarbonds !== b.needsStarbonds) {
      return a.needsStarbonds ? -1 : 1;
    }
    return a.catalogIndex - b.catalogIndex;
  });

  return ranked.map((entry) => entry.item);
}

export function isTeleportPoint(p: MapPoint): boolean {
  return p.icon === 'StarNode' || p.icon === 'SimpleNode' || p.icon === 'TeleportPortal';
}

export function buildOverlayOverviewAreas(dataset: MapDataset): OverlayOverviewArea[] {
  const maxW = Number.isFinite(dataset.map.width) && dataset.map.width > 0 ? dataset.map.width : 0;
  const maxH = Number.isFinite(dataset.map.height) && dataset.map.height > 0 ? dataset.map.height : 0;
  const clampX = (v: number) => Math.max(0, Math.min(maxW, v));
  const clampY = (v: number) => Math.max(0, Math.min(maxH, v));

  const out: OverlayOverviewArea[] = [];
  for (const area of dataset.areas) {
    if (!area.name || !area.outline || area.outline.length === 0) continue;
    let sumX = 0;
    let sumY = 0;
    let count = 0;
    for (const vertex of area.outline) {
      if (!vertex || !Number.isFinite(vertex[0]) || !Number.isFinite(vertex[1])) continue;
      sumX += clampX(vertex[0]);
      sumY += clampY(vertex[1]);
      count += 1;
    }
    if (count === 0) continue;
    out.push({
      name: area.name,
      cx: clampX(sumX / count),
      cy: clampY(sumY / count),
    });
  }
  return out;
}

export function buildOverlayOverviewTeleports(dataset: MapDataset): OverlayOverviewTeleport[] {
  return getPlayableTeleportNodes(dataset).map((node) => ({
    id: node.id,
    name: node.name,
    x: node.facilityPos[0],
    y: node.facilityPos[1],
  }));
}

export function computeOverlayDistance(
  px: number | null,
  py: number | null,
  tx: number | null,
  ty: number | null,
): number | null {
  if (
    typeof px !== 'number' ||
    typeof py !== 'number' ||
    typeof tx !== 'number' ||
    typeof ty !== 'number' ||
    !Number.isFinite(px) ||
    !Number.isFinite(py) ||
    !Number.isFinite(tx) ||
    !Number.isFinite(ty)
  ) {
    return null;
  }
  return Math.round(Math.hypot(tx - px, ty - py));
}

export interface OverlayLiveTelemetrySlice {
  mapId: string | null;
  x: number | null;
  y: number | null;
  heading: number | null;
  isFresh: boolean;
  statusText: string;
}

export interface EffectiveOverlayTelemetry {
  playerX: number | null;
  playerY: number | null;
  playerHeading: number | null;
  trackingFresh: boolean;
  statusText: string;
}

/**
 * Authoritatively merges 90ms live telemetry with the current HUD snapshot:
 * - When no live telemetry has arrived yet, uses the HUD snapshot.
 * - When live telemetry is on a DIFFERENT map than `hud.mapId`, explicitly nulls
 *   player coords/heading and sets `trackingFresh = false` (never falls back to stale HUD coords).
 * - When live telemetry matches `hud.mapId`, uses `liveTele` authoritatively (including null heading).
 */
export function resolveOverlayTelemetry(
  hud: Pick<
    OverlayHudPayload,
    'mapId' | 'playerX' | 'playerY' | 'playerHeading' | 'trackingFresh' | 'statusText'
  >,
  liveTele: OverlayLiveTelemetrySlice | null,
): EffectiveOverlayTelemetry {
  if (!liveTele) {
    return {
      playerX: hud.playerX,
      playerY: hud.playerY,
      playerHeading: hud.playerHeading,
      trackingFresh: hud.trackingFresh,
      statusText: hud.statusText,
    };
  }
  const teleMatchesMap = !liveTele.mapId || liveTele.mapId === hud.mapId;
  if (!teleMatchesMap) {
    return {
      playerX: null,
      playerY: null,
      playerHeading: null,
      trackingFresh: false,
      statusText: liveTele.statusText || hud.statusText,
    };
  }
  return {
    playerX: liveTele.x,
    playerY: liveTele.y,
    playerHeading: liveTele.heading,
    trackingFresh: liveTele.isFresh,
    statusText: liveTele.statusText,
  };
}

export function resolveOverlaySceneImage(
  target: MapPoint | null,
  customImages: Record<string, string>,
): string | null {
  if (!target) return null;
  const custom = customImages[target.id];
  if (custom) {
    return resolveLocalFileSrc(custom);
  }
  if (target.sceneImage) {
    return assetUrl(target.sceneImage);
  }
  return null;
}

export interface BuildOverlayMarkersParams {
  dataset: MapDataset;
  pointProgress: Record<string, PointProgressRecord>;
  isChipoMode: boolean;
  isRouteMode?: boolean;
  navSection: NavSection;
  enabledKinds: Record<EncounterKind, boolean>;
  activeArea: ExplorationArea | null;
  onlyAerial: boolean;
  selectedChipo: ChipoSpecies | null;
  chipoAllRegions: boolean;
  chipoCompletedRoutes: Record<string, string[]>;
  activeTarget: MapPoint | null;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  playerX: number | null;
  playerY: number | null;
  maxMarkers?: number;
}

export interface OverlayMarkersResult {
  markers: OverlayMapMarker[];
  remainingCount: number;
}

export function buildOverlayMarkers(params: BuildOverlayMarkersParams): OverlayMarkersResult {
  const {
    dataset,
    pointProgress,
    isChipoMode,
    isRouteMode = false,
    navSection,
    enabledKinds,
    activeArea,
    onlyAerial,
    selectedChipo,
    chipoAllRegions,
    chipoCompletedRoutes,
    activeTarget,
    activeRoute = null,
    teleportHint = null,
    playerX,
    playerY,
    maxMarkers = DEFAULT_OVERLAY_MAX_MARKERS,
  } = params;

  const primaryMarkers: OverlayMapMarker[] = [];
  const teleportMarkers: OverlayMapMarker[] = [];
  const primaryIds = new Set<string>();
  const pointsById = new Map<string, MapPoint>();
  for (const p of dataset.points) {
    pointsById.set(p.id, p);
  }

  const routeTargetIdList = activeRoute?.targetPointIds ?? [];
  const routeTargetIdSet = new Set<string>(routeTargetIdList);
  const pinnedTeleportId =
    teleportHint?.teleportId &&
    (!teleportHint.targetMapId || teleportHint.targetMapId === dataset.map.id)
      ? teleportHint.teleportId
      : null;

  if (isRouteMode) {
    const isEggRoute = activeRoute?.category === 'egg_thief';
    const targetMarkerKind = isEggRoute ? 'EggTarget' : 'RouteTarget';
    const targetMarkerColor = isEggRoute ? '#ec4899' : '#f59e0b';

    for (const id of routeTargetIdList) {
      if (primaryIds.has(id)) continue;
      const pt = pointsById.get(id);
      if (!pt) continue;
      primaryIds.add(pt.id);
      primaryMarkers.push({
        id: pt.id,
        x: pt.x,
        y: pt.y,
        color: targetMarkerColor,
        kind: targetMarkerKind,
        isTarget: activeTarget?.id === pt.id,
        isConditional: false,
        isAerial: Boolean(pointProgress[pt.id]?.isAerial),
      });
    }

    for (const p of dataset.points) {
      if (primaryIds.has(p.id)) continue;
      if (isTeleportPoint(p)) {
        teleportMarkers.push({
          id: p.id,
          x: p.x,
          y: p.y,
          color: '#38bdf8',
          kind: 'Teleport',
          isTarget: activeTarget?.id === p.id,
          isConditional: false,
          isAerial: false,
        });
      }
    }
  } else if (isChipoMode) {
    if (selectedChipo) {
      const routeKey = `${dataset.map.id}:${selectedChipo.id}`;
      const chipoArea = navSection === 'favorites' || chipoAllRegions ? null : activeArea;
      let spawns = getChipoSpawns(
        dataset,
        selectedChipo,
        chipoArea,
        chipoCompletedRoutes[routeKey] ?? [],
      );
      if (spawns.all.length === 0 && chipoArea) {
        spawns = getChipoSpawns(
          dataset,
          selectedChipo,
          null,
          chipoCompletedRoutes[routeKey] ?? [],
        );
      }

      for (const sp of spawns.remaining) {
        if (primaryIds.has(sp.id)) continue;
        primaryIds.add(sp.id);
        const isConditional =
          spawns.habitatOnly || sp.conditionalChipos.includes(selectedChipo.id);
        primaryMarkers.push({
          id: sp.id,
          x: sp.x,
          y: sp.y,
          color: isConditional ? '#a78bfa' : '#f59e0b',
          kind: 'ChipoSpawn',
          isTarget: activeTarget?.id === sp.id,
          isConditional,
          isAerial: Boolean(pointProgress[sp.id]?.isAerial),
        });
      }
    }

    for (const p of dataset.points) {
      if (primaryIds.has(p.id)) continue;
      if (isPointCompleted(p, pointProgress) && p.id !== pinnedTeleportId) continue;
      if (isTeleportPoint(p)) {
        teleportMarkers.push({
          id: p.id,
          x: p.x,
          y: p.y,
          color: '#38bdf8',
          kind: 'Teleport',
          isTarget: activeTarget?.id === p.id,
          isConditional: false,
          isAerial: false,
        });
      }
    }
  } else {
    for (const p of dataset.points) {
      if (isPointCompleted(p, pointProgress) && p.id !== pinnedTeleportId) continue;
      if (isTeleportPoint(p)) {
        teleportMarkers.push({
          id: p.id,
          x: p.x,
          y: p.y,
          color: '#38bdf8',
          kind: 'Teleport',
          isTarget: activeTarget?.id === p.id,
          isConditional: false,
          isAerial: false,
        });
        continue;
      }

      const kind = pointEncounterKind(p);
      if (!kind || !enabledKinds[kind]) continue;
      if (activeArea) {
        if (kind === 'FixedChest' || kind === 'Reading') {
          if (!pointInArea(activeArea, p.x, p.y)) continue;
        } else if (p.areaId !== activeArea.id) {
          continue;
        }
      }
      const isAerial = Boolean(pointProgress[p.id]?.isAerial);
      if (onlyAerial && !isAerial) continue;

      primaryIds.add(p.id);
      primaryMarkers.push({
        id: p.id,
        x: p.x,
        y: p.y,
        color: ENCOUNTER_META[kind].color,
        kind,
        isTarget: activeTarget?.id === p.id,
        isConditional: false,
        isAerial,
      });
    }
  }

  // Count non-Teleport active markers BEFORE capping
  const remainingCount =
    isRouteMode && activeRoute && primaryMarkers.length === 0
      ? Math.max(0, activeRoute.segmentCount - activeRoute.completedCount)
      : primaryMarkers.length;

  const pinnedIds = new Set<string>(routeTargetIdSet);
  if (pinnedTeleportId) pinnedIds.add(pinnedTeleportId);

  let targetMarker: OverlayMapMarker | null = null;
  const pinnedMap = new Map<string, OverlayMapMarker>();
  const nonTargetPrimary: OverlayMapMarker[] = [];
  const nonTargetTeleports: OverlayMapMarker[] = [];

  for (const m of primaryMarkers) {
    if (activeTarget && m.id === activeTarget.id) {
      targetMarker = { ...m, isTarget: true };
    } else if (pinnedIds.has(m.id)) {
      pinnedMap.set(m.id, m);
    } else {
      nonTargetPrimary.push(m);
    }
  }

  for (const m of teleportMarkers) {
    if (activeTarget && m.id === activeTarget.id) {
      if (!targetMarker) {
        targetMarker = { ...m, isTarget: true };
      }
    } else if (pinnedIds.has(m.id)) {
      if (!pinnedMap.has(m.id)) {
        pinnedMap.set(m.id, m);
      }
    } else {
      nonTargetTeleports.push(m);
    }
  }

  // Guarantee activeTarget is present with isTarget: true even if filtered out
  if (activeTarget && !targetMarker) {
    const encounterKind = pointEncounterKind(activeTarget);
    const isConditional =
      !isRouteMode && isChipoMode && selectedChipo
        ? activeTarget.conditionalChipos.includes(selectedChipo.id)
        : false;
    const isEggRoute = isRouteMode && activeRoute?.category === 'egg_thief';
    const kind = isRouteMode
      ? isEggRoute
        ? 'EggTarget'
        : 'RouteTarget'
      : isChipoMode
        ? 'ChipoSpawn'
        : encounterKind ?? (isTeleportPoint(activeTarget) ? 'Teleport' : 'Target');
    const color = isRouteMode
      ? isEggRoute
        ? '#ec4899'
        : '#f59e0b'
      : isChipoMode
        ? isConditional
          ? '#a78bfa'
          : '#f59e0b'
        : encounterKind
          ? ENCOUNTER_META[encounterKind].color
          : isTeleportPoint(activeTarget)
            ? '#38bdf8'
            : '#f59e0b';
    targetMarker = {
      id: activeTarget.id,
      x: activeTarget.x,
      y: activeTarget.y,
      color,
      kind,
      isTarget: true,
      isConditional,
      isAerial: Boolean(pointProgress[activeTarget.id]?.isAerial),
    };
  }

  // Guarantee pinned teleportHint & route targetPointIds are NEVER dropped by maxMarkers
  if (
    pinnedTeleportId &&
    targetMarker?.id !== pinnedTeleportId &&
    !pinnedMap.has(pinnedTeleportId)
  ) {
    const tpPt = pointsById.get(pinnedTeleportId);
    const pos: [number, number] | null = tpPt
      ? [tpPt.x, tpPt.y]
      : teleportHint?.facilityPos ?? null;
    if (pos) {
      pinnedMap.set(pinnedTeleportId, {
        id: pinnedTeleportId,
        x: pos[0],
        y: pos[1],
        color: '#38bdf8',
        kind: 'Teleport',
        isTarget: false,
        isConditional: false,
        isAerial: false,
      });
    }
  }

  if (routeTargetIdList.length > 0) {
    const isEggRoute = activeRoute?.category === 'egg_thief';
    for (const id of routeTargetIdList) {
      if (targetMarker?.id === id || pinnedMap.has(id)) continue;
      const pt = pointsById.get(id);
      if (!pt) continue;
      pinnedMap.set(id, {
        id: pt.id,
        x: pt.x,
        y: pt.y,
        color: isEggRoute ? '#ec4899' : '#f59e0b',
        kind: isEggRoute ? 'EggTarget' : 'RouteTarget',
        isTarget: false,
        isConditional: false,
        isAerial: Boolean(pointProgress[pt.id]?.isAerial),
      });
    }
  }

  const refX =
    typeof playerX === 'number' && Number.isFinite(playerX)
      ? playerX
      : activeTarget?.x ?? dataset.map.width / 2;
  const refY =
    typeof playerY === 'number' && Number.isFinite(playerY)
      ? playerY
      : activeTarget?.y ?? dataset.map.height / 2;

  const distSq = (m: OverlayMapMarker) => {
    const dx = m.x - refX;
    const dy = m.y - refY;
    return dx * dx + dy * dy;
  };

  nonTargetPrimary.sort((a, b) => distSq(a) - distSq(b));
  nonTargetTeleports.sort((a, b) => distSq(a) - distSq(b));
  const sortedNonTargets = [...nonTargetPrimary, ...nonTargetTeleports];

  const reservedMarkers: OverlayMapMarker[] = [...pinnedMap.values()];
  if (targetMarker) {
    reservedMarkers.push(targetMarker);
  }

  const limit = Math.max(0, Math.floor(maxMarkers));
  let markers: OverlayMapMarker[];
  if (limit === 0) {
    markers = [];
  } else if (reservedMarkers.length >= limit) {
    markers = reservedMarkers.slice(reservedMarkers.length - limit);
  } else if (reservedMarkers.length > 0) {
    markers = [...sortedNonTargets.slice(0, limit - reservedMarkers.length), ...reservedMarkers];
  } else {
    markers = sortedNonTargets.slice(0, limit);
  }

  return { markers, remainingCount };
}

export interface BuildOverlayHudPayloadParams {
  dataset: MapDataset;
  pointProgress: Record<string, PointProgressRecord>;
  customImages: Record<string, string>;
  telemetry: TrackingTelemetry;
  isChipoMode: boolean;
  isRouteMode?: boolean;
  navSection: NavSection;
  enabledKinds: Record<EncounterKind, boolean>;
  activeArea: ExplorationArea | null;
  onlyAerial: boolean;
  selectedChipo: ChipoSpecies | null;
  chipoAllRegions: boolean;
  chipoCompletedRoutes: Record<string, string[]>;
  activeTarget: MapPoint | null;
  hotkeyLabel: string;
  toggleHotkeyLabel?: string;
  toastMessage: string | null;
  interactive?: boolean;
  zoom?: number;
  maxMarkers?: number;
  chipoCatalog?: ChipoCatalogFile | null;
  chipoProgress?: Record<string, EffectiveChipoProgress> | null;
  automation?: AutomationProgressEvent | null;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  routeQuickList?: OverlayRouteQuickItem[];
  activeShiny?: ShinySightingEvent | null;
  shinyRadarEnabled?: boolean;
  shinySoundEnabled?: boolean;
}

export function buildOverlayHudPayload(params: BuildOverlayHudPayloadParams): OverlayHudPayload {
  const {
    dataset,
    pointProgress,
    customImages,
    telemetry,
    isChipoMode,
    isRouteMode = false,
    navSection,
    enabledKinds,
    activeArea,
    onlyAerial,
    selectedChipo,
    chipoAllRegions,
    chipoCompletedRoutes,
    activeTarget,
    hotkeyLabel,
    toggleHotkeyLabel = 'Alt+M',
    toastMessage,
    interactive = false,
    zoom = DEFAULT_OVERLAY_ZOOM,
    maxMarkers = DEFAULT_OVERLAY_MAX_MARKERS,
    chipoCatalog = null,
    chipoProgress = null,
    automation = null,
    activeRoute = null,
    teleportHint = null,
    routeQuickList = [],
    activeShiny = null,
    shinyRadarEnabled = true,
    shinySoundEnabled = false,
  } = params;

  const sameMap = !telemetry.mapId || telemetry.mapId === dataset.map.id;
  const playerX =
    sameMap && typeof telemetry.x === 'number' && Number.isFinite(telemetry.x)
      ? telemetry.x
      : null;
  const playerY =
    sameMap && typeof telemetry.y === 'number' && Number.isFinite(telemetry.y)
      ? telemetry.y
      : null;
  const playerHeading =
    sameMap && typeof telemetry.heading === 'number' && Number.isFinite(telemetry.heading)
      ? telemetry.heading
      : null;

  const { markers, remainingCount } = buildOverlayMarkers({
    dataset,
    pointProgress,
    isChipoMode,
    isRouteMode,
    navSection,
    enabledKinds,
    activeArea,
    onlyAerial,
    selectedChipo,
    chipoAllRegions,
    chipoCompletedRoutes,
    activeTarget,
    activeRoute,
    teleportHint,
    playerX,
    playerY,
    maxMarkers,
  });

  const targetKind = activeTarget ? pointEncounterKind(activeTarget) : null;
  const targetName = isRouteMode
    ? activeTarget?.name ?? activeRoute?.activeSegmentLabel ?? null
    : activeTarget
      ? isChipoMode && selectedChipo
        ? `${selectedChipo.name} 刷新点`
        : activeTarget.name
      : null;
  const targetCategory = isRouteMode
    ? activeRoute
      ? ROUTE_CATEGORY_META[activeRoute.category].fullLabel
      : null
    : activeTarget
      ? isChipoMode
        ? '奇波刷新点'
        : targetKind
          ? ENCOUNTER_META[targetKind].label
          : null
      : null;

  const safeZoom =
    typeof zoom === 'number' && Number.isFinite(zoom)
      ? Math.max(OVERLAY_MIN_ZOOM, Math.min(OVERLAY_MAX_ZOOM, zoom))
      : DEFAULT_OVERLAY_ZOOM;

  const enabledKindList = ALL_ENCOUNTER_KINDS.filter((kind) => Boolean(enabledKinds[kind]));
  const activeChipo = !isRouteMode && isChipoMode ? selectedChipo : null;
  const chipoPortraitSheet = chipoCatalog ? assetUrl(chipoCatalog.spriteSheet) : null;
  const chipoQuickList = buildOverlayChipoQuickList(chipoCatalog, chipoProgress, dataset);
  const automationRunning = Boolean(automation?.running);
  const automationStage = automationRunning ? (automation?.stage || null) : null;
  const mode: OverlayHudPayload['mode'] = isRouteMode
    ? 'route'
    : isChipoMode
      ? 'chipo'
      : 'explore';
  const overviewAreas = buildOverlayOverviewAreas(dataset);
  const overviewTeleports = buildOverlayOverviewTeleports(dataset);

  return {
    mapId: dataset.map.id,
    mapName: dataset.map.name,
    mapWidth: dataset.map.width,
    mapHeight: dataset.map.height,
    overviewImage: dataset.map.overviewImage ? assetUrl(dataset.map.overviewImage) : null,
    tileGrid: dataset.map.tileGrid,
    tileBaseUrl: dataset.map.tileGrid ? assetUrl(`maps/tiles/${dataset.map.id}`) : null,
    areaName: activeArea?.name ?? null,
    trackingFresh: sameMap && telemetry.isFresh,
    statusText: telemetry.statusText,
    playerX,
    playerY,
    playerHeading,
    targetX: activeTarget?.x ?? null,
    targetY: activeTarget?.y ?? null,
    targetName,
    targetCategory,
    targetDistance: computeOverlayDistance(
      playerX,
      playerY,
      activeTarget?.x ?? null,
      activeTarget?.y ?? null,
    ),
    targetLandmark: activeTarget?.landmark ?? null,
    targetSceneImage: resolveOverlaySceneImage(activeTarget, customImages),
    hotkeyLabel,
    toggleHotkeyLabel,
    toastMessage,
    markers,
    remainingCount,
    interactive,
    zoom: safeZoom,
    mode,
    enabledKinds: enabledKindList,
    onlyAerial: Boolean(onlyAerial),
    chipoSpeciesId: activeChipo?.id ?? null,
    chipoName: activeChipo?.name ?? null,
    chipoPortrait: activeChipo?.portrait ?? null,
    chipoPortraitSheet,
    chipoStarbondLabel: activeChipo
      ? formatChipoStarbondLabel(chipoProgress?.[activeChipo.id], activeChipo)
      : null,
    chipoQuickList,
    automationRunning,
    automationStage,
    activeRoute,
    teleportHint,
    routeQuickList,
    overviewAreas,
    overviewTeleports,
    activeShiny,
    shinyRadarEnabled,
    shinySoundEnabled,
  };
}

export const PREVIEW_DEFAULT_ENABLED_KINDS: Record<EncounterKind, boolean> = {
  ChipoPuzzle: true,
  ExplorationChallenge: true,
  Umi: true,
  Astraxiom: true,
  FixedChest: false,
  Reading: false,
};

export interface PreviewOverlayContext {
  dataset: MapDataset;
  area: ExplorationArea | null;
  chipoCatalog: ChipoCatalogFile | null;
  chipoProgress: Record<string, EffectiveChipoProgress>;
  routeCatalog?: RouteCatalogFile | null;
  routeDetailsById?: Record<string, PresetRouteDetail>;
  telemetry: TrackingTelemetry;
  defaultExploreTarget: MapPoint | null;
  hud: OverlayHudPayload;
}

export interface PreviewOverlayOverrides {
  mode?: 'explore' | 'chipo' | 'route';
  enabledKinds?: Record<EncounterKind, boolean>;
  onlyAerial?: boolean;
  selectedChipoId?: string | null;
  interactive?: boolean;
  zoom?: number;
  toastMessage?: string | null;
  automation?: AutomationProgressEvent | null;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  routeQuickList?: OverlayRouteQuickItem[];
  activeShiny?: ShinySightingEvent | null;
  shinyRadarEnabled?: boolean;
  shinySoundEnabled?: boolean;
}

function buildPreviewChipoProgress(
  chipoCatalog: ChipoCatalogFile | null,
  dataset: MapDataset,
): Record<string, EffectiveChipoProgress> {
  if (!chipoCatalog) return {};
  const localIds = new Set<string>();
  for (const p of dataset.points) {
    for (const id of p.chipoIds) localIds.add(id);
    for (const id of p.conditionalChipos) localIds.add(id);
  }

  const progress: Record<string, EffectiveChipoProgress> = {};
  let localRank = 0;

  for (const sp of chipoCatalog.items) {
    const goal = sp.rewardGoal;
    const isLocal = localIds.has(sp.id);

    if (goal === 0) {
      progress[sp.id] = {
        speciesId: sp.id,
        status: 'no_reward',
        remaining: null,
        caught: null,
        goal: 0,
        source: 'static_config',
        isFavorite: false,
        accountVerified: true,
        needsStarbonds: false,
        breakdown: [],
      };
      continue;
    }

    if (isLocal) {
      const slot = localRank++;
      if (slot === 0) {
        const rem = Math.min(2, goal);
        progress[sp.id] = {
          speciesId: sp.id,
          status: 'remaining',
          remaining: rem,
          caught: Math.max(0, goal - rem),
          goal,
          source: 'catalog_scan',
          isFavorite: true,
          accountVerified: true,
          needsStarbonds: true,
          breakdown: [],
        };
      } else if (slot === 1) {
        const rem = Math.min(3, goal);
        progress[sp.id] = {
          speciesId: sp.id,
          status: 'remaining',
          remaining: rem,
          caught: Math.max(0, goal - rem),
          goal,
          source: 'live_reward',
          isFavorite: true,
          accountVerified: true,
          needsStarbonds: true,
          breakdown: [],
        };
      } else if (slot === 2) {
        progress[sp.id] = {
          speciesId: sp.id,
          status: 'completed',
          remaining: 0,
          caught: goal,
          goal,
          source: 'catalog_scan',
          isFavorite: false,
          accountVerified: true,
          needsStarbonds: false,
          breakdown: [],
        };
      } else if (slot % 3 === 0) {
        const rem = Math.min(1, goal);
        progress[sp.id] = {
          speciesId: sp.id,
          status: 'remaining',
          remaining: rem,
          caught: Math.max(0, goal - rem),
          goal,
          source: 'catalog_scan',
          isFavorite: false,
          accountVerified: true,
          needsStarbonds: true,
          breakdown: [],
        };
      } else if (slot % 3 === 1) {
        progress[sp.id] = {
          speciesId: sp.id,
          status: 'undiscovered',
          remaining: null,
          caught: null,
          goal,
          source: 'catalog_scan',
          isFavorite: false,
          accountVerified: true,
          needsStarbonds: true,
          breakdown: [],
        };
      } else {
        progress[sp.id] = {
          speciesId: sp.id,
          status: 'completed',
          remaining: 0,
          caught: goal,
          goal,
          source: 'catalog_scan',
          isFavorite: false,
          accountVerified: true,
          needsStarbonds: false,
          breakdown: [],
        };
      }
    } else {
      progress[sp.id] = {
        speciesId: sp.id,
        status: 'undiscovered',
        remaining: null,
        caught: null,
        goal,
        source: 'none',
        isFavorite: false,
        accountVerified: true,
        needsStarbonds: true,
        breakdown: [],
      };
    }
  }

  return progress;
}

export function rebuildPreviewOverlayHud(
  ctx: Omit<PreviewOverlayContext, 'hud'>,
  overrides: PreviewOverlayOverrides = {},
): OverlayHudPayload {
  const mode = overrides.mode ?? 'explore';
  const isRouteMode = mode === 'route';
  const isChipoMode = mode === 'chipo';
  const enabledKinds = overrides.enabledKinds ?? PREVIEW_DEFAULT_ENABLED_KINDS;
  const onlyAerial = overrides.onlyAerial ?? false;
  const selectedChipo =
    overrides.selectedChipoId && ctx.chipoCatalog
      ? ctx.chipoCatalog.items.find((sp) => sp.id === overrides.selectedChipoId) ?? null
      : null;

  const px = ctx.telemetry.x ?? ctx.dataset.map.width / 2;
  const py = ctx.telemetry.y ?? ctx.dataset.map.height / 2;

  let activeTarget: MapPoint | null = null;
  if (isRouteMode) {
    const firstRouteTargetId = overrides.activeRoute?.targetPointIds?.[0] ?? null;
    if (firstRouteTargetId) {
      activeTarget = ctx.dataset.points.find((p) => p.id === firstRouteTargetId) ?? null;
    }
  } else if (isChipoMode && selectedChipo) {
    let spawns = getChipoSpawns(ctx.dataset, selectedChipo, ctx.area, []);
    if (spawns.all.length === 0 && ctx.area) {
      spawns = getChipoSpawns(ctx.dataset, selectedChipo, null, []);
    }
    const candidates = [...spawns.remaining].sort((a, b) => {
      const ca = a.conditionalChipos.includes(selectedChipo.id) ? 1 : 0;
      const cb = b.conditionalChipos.includes(selectedChipo.id) ? 1 : 0;
      if (ca !== cb) return ca - cb;
      return Math.hypot(a.x - px, a.y - py) - Math.hypot(b.x - px, b.y - py);
    });
    activeTarget = candidates[0] ?? null;
  } else if (!isChipoMode) {
    const defaultKind = ctx.defaultExploreTarget ? pointEncounterKind(ctx.defaultExploreTarget) : null;
    if (ctx.defaultExploreTarget && defaultKind && enabledKinds[defaultKind] && !onlyAerial) {
      activeTarget = ctx.defaultExploreTarget;
    } else {
      let bestDist = Infinity;
      for (const p of ctx.dataset.points) {
        const kind = pointEncounterKind(p);
        if (!kind || !enabledKinds[kind]) continue;
        if (ctx.area) {
          if (kind === 'FixedChest' || kind === 'Reading') {
            if (!pointInArea(ctx.area, p.x, p.y)) continue;
          } else if (p.areaId !== ctx.area.id) {
            continue;
          }
        }
        if (onlyAerial) continue;
        const d = Math.hypot(p.x - px, p.y - py);
        if (d < bestDist) {
          bestDist = d;
          activeTarget = p;
        }
      }
    }
  }

  return buildOverlayHudPayload({
    dataset: ctx.dataset,
    pointProgress: {},
    customImages: {},
    telemetry: ctx.telemetry,
    isChipoMode,
    isRouteMode,
    navSection: isRouteMode ? 'routes' : isChipoMode ? 'chipo' : 'explore',
    enabledKinds,
    activeArea: ctx.area,
    onlyAerial,
    selectedChipo,
    chipoAllRegions: false,
    chipoCompletedRoutes: {},
    activeTarget,
    hotkeyLabel: 'F7',
    toggleHotkeyLabel: 'Alt+M',
    toastMessage: overrides.toastMessage ?? null,
    interactive: overrides.interactive ?? true,
    zoom: overrides.zoom ?? 0.55,
    chipoCatalog: ctx.chipoCatalog,
    chipoProgress: ctx.chipoProgress,
    automation: overrides.automation ?? null,
    activeRoute: overrides.activeRoute ?? null,
    teleportHint: overrides.teleportHint ?? null,
    routeQuickList:
      overrides.routeQuickList ??
      buildOverlayRouteQuickList({
        catalog: ctx.routeCatalog ?? null,
        progressByRouteId: {},
        currentMapId: ctx.dataset.map.id,
      }),
    activeShiny: overrides.activeShiny ?? null,
    shinyRadarEnabled: overrides.shinyRadarEnabled ?? true,
    shinySoundEnabled: overrides.shinySoundEnabled ?? false,
  });
}

/**
 * Browser-only live preview context loader for `/overlay.html` when running outside Tauri.
 * Loads real bundled `tc-100000` (新芽山谷), Chipo catalog & preset route assets so the floating mini-map,
 * dynamic top bar, Chipo quick-picker, route polylines, teleport pill, and guidance card can all be verified interactively in Chrome.
 */
export async function loadPreviewOverlayContext(): Promise<PreviewOverlayContext | null> {
  try {
    const [catalog, dataset, chipoCatalog, routeCatalog] = await Promise.all([
      fetch('/assets-3217420/maps/catalog.json').then((r) => {
        if (!r.ok) throw new Error(`catalog HTTP ${r.status}`);
        return r.json() as Promise<MapCatalogFile>;
      }),
      fetch('/assets-3217420/maps/tc-100000.json').then((r) => {
        if (!r.ok) throw new Error(`map HTTP ${r.status}`);
        return r.json() as Promise<MapDataset>;
      }),
      fetch('/assets-3217420/chipo/catalog.json')
        .then((r) => (r.ok ? (r.json() as Promise<ChipoCatalogFile>) : null))
        .catch(() => null),
      fetch('/assets-3217420/routes/catalog.json')
        .then((r) => (r.ok ? (r.json() as Promise<RouteCatalogFile>) : null))
        .catch(() => null),
    ]);

    const catalogEntry = catalog.maps.find((m) => m.id === dataset.map.id);
    const mergedDataset: MapDataset = catalogEntry
      ? { ...dataset, map: { ...dataset.map, ...catalogEntry } }
      : dataset;

    const routeDetailsById: Record<string, PresetRouteDetail> = {};
    const defaultRoute =
      routeCatalog?.routes.find((r) => r.mapId === mergedDataset.map.id) ??
      routeCatalog?.routes[0] ??
      null;
    if (defaultRoute) {
      const detail = await fetch(`/assets-3217420/${defaultRoute.file.replace(/^\/+/, '')}`)
        .then((r) => (r.ok ? (r.json() as Promise<PresetRouteDetail>) : null))
        .catch(() => null);
      if (detail) {
        routeDetailsById[detail.id] = detail;
      }
    }

    const previewArea =
      mergedDataset.areas.find((a) => a.name === '倚风林地') ?? mergedDataset.areas[0] ?? null;

    const areaEncounters = mergedDataset.points.filter((p) => {
      const kind = pointEncounterKind(p);
      if (!kind || !PREVIEW_DEFAULT_ENABLED_KINDS[kind]) return false;
      if (previewArea && p.areaId !== previewArea.id) return false;
      return true;
    });

    const withScene = areaEncounters.filter((p) => Boolean(p.sceneImage));
    const candidatePool = withScene.length > 0 ? withScene : areaEncounters;

    // Choose a realistic point with rich surrounding encounters for a vibrant mini-map preview
    let target: MapPoint | null = candidatePool[0] ?? null;
    let bestNeighbors = -1;
    for (const p of candidatePool) {
      let neighbors = 0;
      for (const q of areaEncounters) {
        if (Math.hypot(q.x - p.x, q.y - p.y) <= 350) neighbors += 1;
      }
      if (neighbors > bestNeighbors) {
        bestNeighbors = neighbors;
        target = p;
      }
    }

    const playerX = target ? target.x - 45 : mergedDataset.map.width / 2;
    const playerY = target ? target.y + 35 : mergedDataset.map.height / 2;
    const heading = target ? Math.atan2(target.y - playerY, target.x - playerX) : -0.6;

    const previewTelemetry: TrackingTelemetry = {
      connected: true,
      gameStatus: '浏览器实时预览',
      trackingActive: true,
      isFresh: true,
      isLoadingScreen: false,
      mapId: mergedDataset.map.id,
      x: playerX,
      y: playerY,
      heading,
      miniScale: 2.27,
      matchScore: 0.96,
      statusText: '实时定位',
      activeAnchorName: null,
      activeAccountHash: null,
      accountVerified: true,
    };

    const chipoProgress = buildPreviewChipoProgress(chipoCatalog, mergedDataset);
    const baseCtx = {
      dataset: mergedDataset,
      area: previewArea,
      chipoCatalog,
      chipoProgress,
      routeCatalog,
      routeDetailsById,
      telemetry: previewTelemetry,
      defaultExploreTarget: target,
    };

    return {
      ...baseCtx,
      hud: rebuildPreviewOverlayHud(baseCtx, {
        mode: 'explore',
        enabledKinds: { ...PREVIEW_DEFAULT_ENABLED_KINDS },
        onlyAerial: false,
        selectedChipoId: null,
        interactive: true,
        zoom: 0.55,
      }),
    };
  } catch {
    return null;
  }
}

export async function loadPreviewOverlayHud(): Promise<OverlayHudPayload | null> {
  const ctx = await loadPreviewOverlayContext();
  return ctx?.hud ?? null;
}
