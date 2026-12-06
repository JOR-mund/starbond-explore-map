import { create } from 'zustand';
import { atlasApi } from '@/lib/ipc';
import { playShinyAlertChime, shouldPlayShinySound } from '@/lib/shinyAlertSound';
import type {
  ShinyAlertChannel,
  ShinyHistoryEntry,
  ShinySightingEvent,
  ShinyWorld3dPrecheckMode,
} from '@/types/atlas';

export const SHINY_SOUND_STORAGE_KEY = 'starbond.shinySoundEnabled.v1';
export const MAX_SHINY_HISTORY = 50;

function loadPersistedSoundEnabled(): boolean {
  try {
    if (typeof localStorage === 'undefined') return false;
    return localStorage.getItem(SHINY_SOUND_STORAGE_KEY) === 'true';
  } catch {
    return false;
  }
}

function savePersistedSoundEnabled(enabled: boolean): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(SHINY_SOUND_STORAGE_KEY, enabled ? 'true' : 'false');
  } catch {
    // ignore storage quota / restricted environment errors
  }
}

function mergeChannels(
  prev: ShinyAlertChannel,
  next: ShinyAlertChannel,
): ShinyAlertChannel {
  if (prev === 'both' || next === 'both') return 'both';
  if (prev !== next) return 'both';
  return next;
}

export interface ApplyShinySightingMeta {
  isGuidanceMode: boolean;
  mapName?: string;
  areaName?: string | null;
  onPlaySound?: () => void;
}

export interface ShinyStoreState {
  radarEnabled: boolean;
  world3dPrecheckMode: ShinyWorld3dPrecheckMode;
  soundEnabled: boolean;
  activeSighting: ShinySightingEvent | null;
  dismissedSightingId: string | null;
  history: ShinyHistoryEntry[];

  initShinyRadar: () => Promise<void>;
  toggleRadarEnabled: () => Promise<boolean>;
  toggleSoundEnabled: () => boolean;
  applySightingEvent: (ev: ShinySightingEvent, meta: ApplyShinySightingMeta) => void;
  dismissBanner: () => void;
  clearHistory: () => void;
}

export const useShinyStore = create<ShinyStoreState>((set, get) => ({
  radarEnabled: true,
  world3dPrecheckMode: 'on_demand',
  soundEnabled: loadPersistedSoundEnabled(),
  activeSighting: null,
  dismissedSightingId: null,
  history: [],

  async initShinyRadar() {
    try {
      const state = await atlasApi.getShinyRadarState();
      const world3dPrecheckMode: ShinyWorld3dPrecheckMode =
        state.world3dPrecheckMode === 'always_3d' ? 'always_3d' : 'on_demand';
      set({
        radarEnabled: Boolean(state.enabled),
        world3dPrecheckMode,
        activeSighting:
          state.enabled && state.activeSighting?.active ? state.activeSighting : null,
      });
    } catch {
      // keep safe defaults if backend radar command is unavailable
    }
  },

  async toggleRadarEnabled() {
    const next = !get().radarEnabled;
    set(
      next
        ? { radarEnabled: true }
        : { radarEnabled: false, activeSighting: null, dismissedSightingId: null },
    );
    try {
      const applied = await atlasApi.setShinyRadarEnabled(next);
      set(
        applied
          ? { radarEnabled: true }
          : { radarEnabled: false, activeSighting: null, dismissedSightingId: null },
      );
      return applied;
    } catch {
      // Revert optimistic state on IPC failure
      set({ radarEnabled: !next });
      return !next;
    }
  },

  toggleSoundEnabled() {
    const next = !get().soundEnabled;
    savePersistedSoundEnabled(next);
    set({ soundEnabled: next });
    return next;
  },

  applySightingEvent(ev, meta) {
    const st = get();

    if (!ev.active) {
      const nextDismissed = st.dismissedSightingId === ev.id ? null : st.dismissedSightingId;
      if (st.activeSighting === null && nextDismissed === st.dismissedSightingId) {
        return;
      }
      set({
        activeSighting: null,
        dismissedSightingId: nextDismissed,
      });
      return;
    }

    const existingIdx = st.history.findIndex((entry) => entry.id === ev.id);
    const cleanedMapName = meta.mapName?.trim() || '';
    let nextHistory: ShinyHistoryEntry[] = st.history;

    if (existingIdx >= 0) {
      const prev = st.history[existingIdx];
      const nextMapId = ev.mapId ?? prev.mapId;
      const nextMapName = cleanedMapName || prev.mapName;
      const nextAreaName = meta.areaName ?? prev.areaName;
      const nextWorldX = ev.worldX ?? prev.worldX;
      const nextWorldY = ev.worldY ?? prev.worldY;
      const nextCompassDir = ev.compassDir ?? prev.compassDir;
      const nextDistanceMeters = ev.distanceMeters ?? prev.distanceMeters;
      const nextChannel = mergeChannels(prev.channel, ev.channel);

      const firstWorldLock =
        (prev.worldX == null && nextWorldX != null) ||
        (prev.worldY == null && nextWorldY != null);
      const distanceChanged =
        (prev.distanceMeters == null) !== (nextDistanceMeters == null) ||
        (prev.distanceMeters != null &&
          nextDistanceMeters != null &&
          Math.abs(nextDistanceMeters - prev.distanceMeters) >= 3);
      const metaChanged =
        nextMapId !== prev.mapId ||
        nextMapName !== prev.mapName ||
        nextAreaName !== prev.areaName ||
        nextChannel !== prev.channel ||
        nextCompassDir !== prev.compassDir;

      if (metaChanged || distanceChanged || firstWorldLock) {
        const updated: ShinyHistoryEntry = {
          id: prev.id,
          mapId: nextMapId,
          mapName: nextMapName,
          areaName: nextAreaName,
          worldX: nextWorldX,
          worldY: nextWorldY,
          compassDir: nextCompassDir,
          distanceMeters: nextDistanceMeters,
          channel: nextChannel,
          detectedAtMs: prev.detectedAtMs,
        };
        nextHistory = [...st.history];
        nextHistory[existingIdx] = updated;
      }
    } else {
      const created: ShinyHistoryEntry = {
        id: ev.id,
        mapId: ev.mapId,
        mapName: cleanedMapName || ev.mapId || '未知地图',
        areaName: meta.areaName ?? null,
        worldX: ev.worldX,
        worldY: ev.worldY,
        compassDir: ev.compassDir,
        distanceMeters: ev.distanceMeters,
        channel: ev.channel,
        detectedAtMs: ev.detectedAtMs,
      };
      nextHistory = [created, ...st.history].slice(0, MAX_SHINY_HISTORY);
    }

    const nextDismissed =
      ev.isNewAlert || (st.dismissedSightingId !== null && st.dismissedSightingId !== ev.id)
        ? null
        : st.dismissedSightingId;

    set(
      nextHistory === st.history
        ? {
            activeSighting: ev,
            dismissedSightingId: nextDismissed,
          }
        : {
            activeSighting: ev,
            dismissedSightingId: nextDismissed,
            history: nextHistory,
          },
    );

    if (
      shouldPlayShinySound({
        active: ev.active,
        isNewAlert: ev.isNewAlert,
        soundEnabled: st.soundEnabled,
        isGuidanceMode: meta.isGuidanceMode,
      })
    ) {
      (meta.onPlaySound ?? playShinyAlertChime)();
    }
  },

  dismissBanner() {
    const cur = get().activeSighting;
    if (!cur) return;
    set({ dismissedSightingId: cur.id });
  },

  clearHistory() {
    set({ history: [] });
  },
}));

export function resetShinyStoreForTest(): void {
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.removeItem(SHINY_SOUND_STORAGE_KEY);
    }
  } catch {
    // ignore
  }
  useShinyStore.setState({
    radarEnabled: true,
    world3dPrecheckMode: 'on_demand',
    soundEnabled: false,
    activeSighting: null,
    dismissedSightingId: null,
    history: [],
  });
}
