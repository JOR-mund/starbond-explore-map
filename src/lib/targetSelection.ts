import { getChipoSpawns, isPointCompleted } from '@/stores/atlasStore';
import {
  pointEncounterKind,
  pointInArea,
  type ChipoSpecies,
  type EncounterKind,
  type ExplorationArea,
  type MapDataset,
  type MapPoint,
  type NavSection,
  type PointProgressRecord,
  type TrackingTelemetry,
} from '@/types/atlas';

export interface ResolveGuidedTargetParams {
  dataset: MapDataset | null;
  isChipoMode: boolean;
  navSection: NavSection;
  selectedChipo: ChipoSpecies | null;
  chipoAllRegions: boolean;
  activeArea: ExplorationArea | null;
  chipoCompletedRoutes: Record<string, string[]>;
  selectedSpawnPointId: string | null;
  telemetry: Pick<TrackingTelemetry, 'mapId' | 'x' | 'y'>;
  guideNearest: boolean;
  enabledKinds: Record<EncounterKind, boolean>;
  pointProgress: Record<string, PointProgressRecord>;
  onlyAerial: boolean;
}

export interface GuidedTargetResolution {
  guidedTarget: MapPoint | null;
  guidedChipoHabitatOnly: boolean;
}

export function resolveGuidedTarget(params: ResolveGuidedTargetParams): GuidedTargetResolution {
  const {
    dataset,
    isChipoMode,
    navSection,
    selectedChipo,
    chipoAllRegions,
    activeArea,
    chipoCompletedRoutes,
    selectedSpawnPointId,
    telemetry,
    guideNearest,
    enabledKinds,
    pointProgress,
    onlyAerial,
  } = params;

  if (!dataset) return { guidedTarget: null, guidedChipoHabitatOnly: false };

  const sameMap = telemetry.mapId === dataset.map.id;
  const playerX = sameMap && telemetry.x != null ? telemetry.x : null;
  const playerY = sameMap && telemetry.y != null ? telemetry.y : null;

  if (isChipoMode) {
    if (!selectedChipo) return { guidedTarget: null, guidedChipoHabitatOnly: false };
    const area = navSection === 'favorites' || chipoAllRegions ? null : activeArea;
    const routeKey = `${dataset.map.id}:${selectedChipo.id}`;
    let spawns = getChipoSpawns(
      dataset,
      selectedChipo,
      area,
      chipoCompletedRoutes[routeKey] ?? [],
    );
    if (spawns.all.length === 0 && area) {
      spawns = getChipoSpawns(
        dataset,
        selectedChipo,
        null,
        chipoCompletedRoutes[routeKey] ?? [],
      );
    }
    if (selectedSpawnPointId) {
      const picked = spawns.remaining.find((p) => p.id === selectedSpawnPointId);
      if (picked) {
        return { guidedTarget: picked, guidedChipoHabitatOnly: spawns.habitatOnly };
      }
    }
    const candidates = [...spawns.remaining].sort((a, b) => {
      const ca = a.conditionalChipos.includes(selectedChipo.id) ? 1 : 0;
      const cb = b.conditionalChipos.includes(selectedChipo.id) ? 1 : 0;
      if (ca !== cb) return ca - cb;
      if (playerX != null && playerY != null) {
        return (
          Math.hypot(a.x - playerX, a.y - playerY) -
          Math.hypot(b.x - playerX, b.y - playerY)
        );
      }
      return 0;
    });
    return {
      guidedTarget: candidates[0] ?? null,
      guidedChipoHabitatOnly: spawns.habitatOnly,
    };
  }

  if (!guideNearest) return { guidedTarget: null, guidedChipoHabitatOnly: false };

  const px = playerX ?? dataset.map.width / 2;
  const py = playerY ?? dataset.map.height / 2;
  let best: MapPoint | null = null;
  let bestDist = Infinity;
  for (const p of dataset.points) {
    const kind = pointEncounterKind(p);
    if (!kind || !enabledKinds[kind]) continue;
    if (isPointCompleted(p, pointProgress)) continue;
    if (activeArea) {
      if (kind === 'FixedChest' || kind === 'Reading') {
        if (!pointInArea(activeArea, p.x, p.y)) continue;
      } else if (p.areaId !== activeArea.id) {
        continue;
      }
    }
    if (onlyAerial && !pointProgress[p.id]?.isAerial) continue;
    const d = Math.hypot(p.x - px, p.y - py);
    if (d < bestDist) {
      bestDist = d;
      best = p;
    }
  }
  return { guidedTarget: best, guidedChipoHabitatOnly: false };
}

export function isActionableEncounterPoint(
  point: MapPoint | null,
  pointProgress: Record<string, PointProgressRecord>,
): boolean {
  if (!point) return false;
  return pointEncounterKind(point) != null && !isPointCompleted(point, pointProgress);
}

/**
 * In Explore mode, prefer the user-selected point for active guidance / F7 completion
 * ONLY if it is an actionable uncompleted encounter; otherwise fall back to guidedTarget.
 */
export function resolveActionableExploreTarget(
  selectedPoint: MapPoint | null,
  guidedTarget: MapPoint | null,
  pointProgress: Record<string, PointProgressRecord>,
): MapPoint | null {
  if (isActionableEncounterPoint(selectedPoint, pointProgress)) {
    return selectedPoint;
  }
  if (isActionableEncounterPoint(guidedTarget, pointProgress)) {
    return guidedTarget;
  }
  return null;
}

export function canQuickCompleteTarget(params: {
  isChipoMode: boolean;
  activeTarget: MapPoint | null;
  guidedChipoHabitatOnly: boolean;
  pointProgress: Record<string, PointProgressRecord>;
}): boolean {
  const { isChipoMode, activeTarget, guidedChipoHabitatOnly, pointProgress } = params;
  if (!activeTarget) return false;
  if (isChipoMode) {
    return !guidedChipoHabitatOnly;
  }
  return isActionableEncounterPoint(activeTarget, pointProgress);
}
