export type ShinyAlertChannel = 'minimap' | 'world3d' | 'both';

export type ShinyWorld3dPrecheckMode = 'on_demand' | 'always_3d';

export interface ShinySightingEvent {
  id: string;
  active: boolean;
  isNewAlert: boolean;
  channel: ShinyAlertChannel;
  confidence: number;
  mapId: string | null;
  worldX: number | null;
  worldY: number | null;
  minimapDx: number | null;
  minimapDy: number | null;
  compassDir: string | null;
  distanceMeters: number | null;
  worldScreenX: number | null;
  worldScreenY: number | null;
  detectedAtMs: number;
  lastSeenMs: number;
}

export interface ShinyRadarState {
  enabled: boolean;
  activeSighting: ShinySightingEvent | null;
  world3dPrecheckMode?: ShinyWorld3dPrecheckMode;
}

export interface ShinyHistoryEntry {
  id: string;
  mapId: string | null;
  mapName: string;
  areaName: string | null;
  worldX: number | null;
  worldY: number | null;
  compassDir: string | null;
  distanceMeters: number | null;
  channel: ShinyAlertChannel;
  detectedAtMs: number;
}

export const SHINY_CHANNEL_LABELS: Record<ShinyAlertChannel, string> = {
  minimap: '小地图',
  world3d: '3D视野',
  both: '双通道',
};

export function formatShinyCompassLabel(compassDir: string | null | undefined): string | null {
  if (!compassDir) return null;
  const trimmed = compassDir.trim();
  if (!trimmed) return null;
  if (
    trimmed.endsWith('方') ||
    trimmed.endsWith('侧') ||
    trimmed === '附近' ||
    trimmed === '脚下'
  ) {
    return trimmed;
  }
  return `${trimmed}方`;
}

export function formatShinyLocationSummary(
  sighting: Pick<ShinySightingEvent, 'compassDir' | 'distanceMeters' | 'channel'>,
  compact = false,
): string {
  const dir = formatShinyCompassLabel(sighting.compassDir);
  const dist =
    typeof sighting.distanceMeters === 'number' && Number.isFinite(sighting.distanceMeters)
      ? Math.max(0, Math.round(sighting.distanceMeters))
      : null;

  if (dir && dist != null) {
    return compact ? `${dir} ${dist}m` : `${dir} 约 ${dist}m`;
  }
  if (dir) {
    return dir;
  }
  if (dist != null) {
    return compact ? `约${dist}m` : `约 ${dist}m`;
  }
  if (sighting.channel === 'world3d') {
    return compact ? '3D视野' : '3D 视野发现';
  }
  return '附近发现';
}
