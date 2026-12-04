import { invoke, convertFileSrc } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AccountProfile,
  AutoCompletionEvent,
  AutomationProgressEvent,
  BootstrapPayload,
  CalibrationLandmark,
  ChipoAreaRosterFile,
  ChipoCatalogFile,
  DesktopMode,
  DockLayoutState,
  EffectiveChipoProgress,
  LiveRewardEvent,
  MapCatalogFile,
  MapDataBundle,
  MapDataset,
  OverlayHudPayload,
  PointProgressRecord,
  ScanRunSummary,
  TrackingTelemetry,
  UndoPointEntry,
} from '@/types/atlas';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export function resolveLocalFileSrc(pathOrAsset: string): string {
  if (pathOrAsset.startsWith('/assets-') || pathOrAsset.startsWith('http')) {
    return pathOrAsset;
  }
  if (isTauriRuntime()) {
    return convertFileSrc(pathOrAsset);
  }
  return pathOrAsset;
}

// Browser-preview localStorage fallback so UI can also be verified in Vite browser mode
const LS_POINTS = 'starbond_atlas_preview_points_v2';
const LS_CHIPOS = 'starbond_atlas_preview_chipos_v2';

function loadPreviewPoints(): Record<string, PointProgressRecord> {
  try {
    return JSON.parse(localStorage.getItem(LS_POINTS) || '{}');
  } catch {
    return {};
  }
}

function savePreviewPoints(map: Record<string, PointProgressRecord>) {
  try {
    localStorage.setItem(LS_POINTS, JSON.stringify(map));
  } catch {
    // ignore
  }
}

function loadPreviewChipos(): Record<string, { caught: number | null; fav: boolean }> {
  try {
    return JSON.parse(localStorage.getItem(LS_CHIPOS) || '{}');
  } catch {
    return {};
  }
}

function savePreviewChipos(map: Record<string, { caught: number | null; fav: boolean }>) {
  try {
    localStorage.setItem(LS_CHIPOS, JSON.stringify(map));
  } catch {
    // ignore
  }
}

let cachedChipoCatalog: ChipoCatalogFile | null = null;

export const atlasApi = {
  async getBootstrapData(): Promise<BootstrapPayload> {
    if (isTauriRuntime()) {
      return invoke<BootstrapPayload>('get_bootstrap_data');
    }
    const [maps, chipoCatalog, areaRoster] = await Promise.all([
      fetch('/assets-3217420/maps/catalog.json').then((r) => r.json() as Promise<MapCatalogFile>),
      fetch('/assets-3217420/chipo/catalog.json').then((r) => r.json() as Promise<ChipoCatalogFile>),
      fetch('/assets-3217420/chipo/area-roster.json').then((r) => r.json() as Promise<ChipoAreaRosterFile>),
    ]);
    cachedChipoCatalog = chipoCatalog;
    return {
      maps,
      chipoCatalog,
      areaRoster,
      account: {
        accountHash: 'local',
        alias: '本地预览档',
        starLevel: 32,
        homeLevel: 24,
        mainStoryTitle: '狼的指引',
        mainStoryObjective: '前往倚风林地调查星脉波动',
        hasStoryImage: false,
        updatedAt: Date.now(),
      },
      accounts: [],
      ocrState: 'ready',
      desktopMode: 'standalone',
      scanRuns: [],
      telemetry: {
        connected: false,
        gameStatus: '浏览器预览模式（桌面端自动连游戏）',
        trackingActive: false,
        isFresh: false,
        isLoadingScreen: false,
        mapId: 'tc-100000',
        x: 3840,
        y: 7450,
        heading: -0.6,
        miniScale: 2.27,
        matchScore: 0.94,
        statusText: '离线预览',
        activeAnchorName: null,
        activeAccountHash: null,
        accountVerified: false,
      },
      guideHotkey: 'F7',
      theme: 'dark',
    };
  },

  async getMapBundle(mapId: string): Promise<MapDataBundle> {
    if (isTauriRuntime()) {
      return invoke<MapDataBundle>('get_map_bundle', { mapId });
    }
    const dataset = (await fetch(`/assets-3217420/maps/${mapId}.json`).then((r) => r.json())) as MapDataset;
    const saved = Object.values(loadPreviewPoints()).filter((p) => p.mapId === mapId);
    return { dataset, progress: saved, customImages: {} };
  },

  async getChipoProgressList(archiveRunId?: string | null): Promise<EffectiveChipoProgress[]> {
    if (isTauriRuntime()) {
      return invoke<EffectiveChipoProgress[]>('get_chipo_progress_list', {
        archiveRunId: archiveRunId ?? null,
      });
    }
    const cat =
      cachedChipoCatalog ??
      ((await fetch('/assets-3217420/chipo/catalog.json').then((r) => r.json())) as ChipoCatalogFile);
    cachedChipoCatalog = cat;
    const saved = loadPreviewChipos();
    return cat.items.map((sp) => {
      const rec = saved[sp.id];
      const goal = sp.rewardGoal;
      if (goal === 0) {
        return {
          speciesId: sp.id,
          status: 'no_reward',
          remaining: null,
          caught: null,
          goal: 0,
          source: 'static_config',
          isFavorite: rec?.fav ?? false,
          accountVerified: false,
          needsStarbonds: false,
          breakdown: [],
        };
      }
      if (rec && rec.caught !== null) {
        const rem = Math.max(0, goal - rec.caught);
        return {
          speciesId: sp.id,
          status: rem === 0 ? 'completed' : 'remaining',
          remaining: rem,
          caught: rec.caught,
          goal,
          source: 'manual_override',
          isFavorite: rec.fav,
          accountVerified: false,
          needsStarbonds: rem > 0,
          breakdown: [
            {
              source: 'manual_override',
              label: '手动修正',
              description: `已计 ${rec.caught}/${goal} · 剩 ${rem} 次`,
            },
          ],
        };
      }
      return {
        speciesId: sp.id,
        status: 'undiscovered',
        remaining: null,
        caught: null,
        goal,
        source: 'none',
        isFavorite: rec?.fav ?? false,
        accountVerified: false,
        needsStarbonds: true,
        breakdown: [],
      };
    });
  },

  async setPointCompleted(
    mapId: string,
    pointKey: string,
    label: string,
    completed: boolean,
  ): Promise<UndoPointEntry | null> {
    if (isTauriRuntime()) {
      return invoke<UndoPointEntry | null>('set_point_completed', {
        mapId,
        pointKey,
        label,
        completed,
      });
    }
    const all = loadPreviewPoints();
    const k = `${mapId}::${pointKey}`;
    const prev = all[k]?.status ?? 'uncompleted';
    all[k] = {
      mapId,
      pointKey,
      status: completed ? 'manual' : 'uncompleted',
      ignoreAutoComplete: all[k]?.ignoreAutoComplete ?? false,
      isAerial: all[k]?.isAerial ?? false,
      customLabel: null,
      customX: null,
      customY: null,
      customAngle: null,
      customScale: null,
      customTemplateB64: null,
      updatedAt: Date.now(),
    };
    savePreviewPoints(all);
    return {
      id: Date.now(),
      accountHash: 'local',
      mapId,
      pointKey,
      previousStatus: prev,
      label,
      isAutomatic: false,
    };
  },

  async undoLastPoint(onlyAutomatic?: boolean): Promise<UndoPointEntry | null> {
    if (isTauriRuntime()) {
      return invoke<UndoPointEntry | null>('undo_last_point', {
        onlyAutomatic: onlyAutomatic ?? null,
      });
    }
    return null;
  },

  async restoreAutomaticPoint(mapId: string, pointKey: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke<boolean>('restore_automatic_point', { mapId, pointKey });
    }
    return false;
  },

  async togglePointAerial(mapId: string, pointKey: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke<boolean>('toggle_point_aerial', { mapId, pointKey });
    }
    const all = loadPreviewPoints();
    const k = `${mapId}::${pointKey}`;
    const next = !(all[k]?.isAerial ?? false);
    all[k] = {
      mapId,
      pointKey,
      status: all[k]?.status ?? 'uncompleted',
      ignoreAutoComplete: false,
      isAerial: next,
      customLabel: null,
      customX: null,
      customY: null,
      customAngle: null,
      customScale: null,
      customTemplateB64: null,
      updatedAt: Date.now(),
    };
    savePreviewPoints(all);
    return next;
  },

  async importWikiProgress(filePath: string): Promise<number> {
    return invoke<number>('import_wiki_progress', { filePath });
  },

  async saveCustomScenePhoto(mapId: string, pointId: string, sourcePath: string): Promise<string> {
    return invoke<string>('save_custom_scene_photo', { mapId, pointId, sourcePath });
  },

  async toggleFavoriteChipo(speciesId: string): Promise<boolean> {
    if (isTauriRuntime()) {
      return invoke<boolean>('toggle_favorite_chipo', { speciesId });
    }
    const all = loadPreviewChipos();
    const cur = all[speciesId] ?? { caught: null, fav: false };
    cur.fav = !cur.fav;
    all[speciesId] = cur;
    savePreviewChipos(all);
    return cur.fav;
  },

  async setManualChipoCaught(speciesId: string, caught: number | null): Promise<void> {
    if (isTauriRuntime()) {
      return invoke('set_manual_chipo_caught', { speciesId, caught });
    }
    const all = loadPreviewChipos();
    const cur = all[speciesId] ?? { caught: null, fav: false };
    cur.caught = caught;
    all[speciesId] = cur;
    savePreviewChipos(all);
  },

  async updateAccountLevels(starLevel: number | null, homeLevel: number | null): Promise<AccountProfile> {
    return invoke<AccountProfile>('update_account_levels', { starLevel, homeLevel });
  },

  async getStoryImageB64(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>('get_story_image_b64');
  },

  async listScanRuns(): Promise<ScanRunSummary[]> {
    if (!isTauriRuntime()) return [];
    return invoke<ScanRunSummary[]>('list_scan_runs');
  },

  async saveSetting(key: string, value: string): Promise<void> {
    if (isTauriRuntime()) {
      return invoke('save_setting', { key, value });
    }
    localStorage.setItem(`starbond_setting_${key}`, value);
  },

  async connectGame(): Promise<TrackingTelemetry> {
    return invoke<TrackingTelemetry>('connect_game');
  },

  async disconnectGame(): Promise<void> {
    return invoke('disconnect_game');
  },

  async setTrackingConfig(enabled: boolean, autoRegion: boolean, mapId?: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke('set_tracking_config', { enabled, autoRegion, mapId: mapId ?? null });
  },

  async triggerRelocate(anchorPointId?: string | null): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke('trigger_relocate', { anchorPointId: anchorPointId ?? null });
  },

  async getMinimapPreview(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>('get_minimap_preview');
  },

  async applyManualCalibration(mapId: string, landmarks: CalibrationLandmark[]): Promise<number> {
    return invoke<number>('apply_manual_calibration', { mapId, landmarks });
  },

  async registerCustomEncounter(
    mapId: string,
    miniX: number,
    miniY: number,
    label?: string | null,
  ): Promise<string> {
    return invoke<string>('register_custom_encounter', {
      mapId,
      miniX,
      miniY,
      label: label ?? null,
    });
  },

  async startReadAccountInfo(): Promise<void> {
    return invoke('start_read_account_info');
  },

  async startCatalogScan(supplementRunId?: string | null): Promise<void> {
    return invoke('start_catalog_scan', { supplementRunId: supplementRunId ?? null });
  },

  async stopAutomation(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke('stop_automation');
  },

  async setDesktopMode(mode: DesktopMode): Promise<DesktopMode> {
    if (!isTauriRuntime()) return mode;
    return invoke<DesktopMode>('set_desktop_mode', { mode });
  },

  async moveToGameDesktop(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>('move_to_game_desktop');
  },

  async syncOverlayHud(payload: OverlayHudPayload): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke('sync_overlay_hud', { payload });
  },

  async getOverlayHud(): Promise<OverlayHudPayload | null> {
    if (!isTauriRuntime()) return null;
    return invoke<OverlayHudPayload>('get_overlay_hud');
  },

  async toggleMainWindowVisibility(): Promise<boolean> {
    if (!isTauriRuntime()) return true;
    return invoke<boolean>('toggle_main_window_visibility');
  },

  async fetchRemoteTile(mapId: string, z: number, x: number, y: number): Promise<string> {
    if (isTauriRuntime()) {
      const localPath = await invoke<string>('fetch_remote_tile', { mapId, z, x, y });
      return convertFileSrc(localPath);
    }
    throw new Error('offline-preview');
  },

  async onTelemetry(cb: (t: TrackingTelemetry) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<TrackingTelemetry>('tracking-telemetry', (e) => cb(e.payload));
  },

  async onAutoComplete(cb: (e: AutoCompletionEvent) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<AutoCompletionEvent>('encounter-auto-completed', (e) => cb(e.payload));
  },

  async onLiveReward(cb: (e: LiveRewardEvent) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<LiveRewardEvent>('live-reward-detected', (e) => cb(e.payload));
  },

  async onAutomationProgress(cb: (e: AutomationProgressEvent) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<AutomationProgressEvent>('automation-progress', (e) => cb(e.payload));
  },

  async onOverlayHudUpdate(cb: (e: OverlayHudPayload) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<OverlayHudPayload>('overlay-hud-update', (e) => cb(e.payload));
  },

  async onDockLayoutChanged(cb: (layout: DockLayoutState) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<DockLayoutState>('dock-layout-changed', (e) => cb(e.payload));
  },

  async onDesktopModeChanged(cb: (mode: DesktopMode) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<DesktopMode>('desktop-mode-changed', (e) => cb(e.payload));
  },
};
