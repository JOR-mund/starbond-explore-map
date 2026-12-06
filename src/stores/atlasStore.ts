import { create } from 'zustand';
import {
  DEFAULT_HOTKEYS,
  findHotkeyConflict,
  formatHotkeyDisplay,
  HOTKEY_SLOT_LABELS,
  isHotkeyEnabled,
} from '@/lib/hotkeys';
import { atlasApi, isTauriRuntime, resolveLocalFileSrc } from '@/lib/ipc';
import { useRouteStore } from '@/stores/routeStore';
import {
  type AccountProfile,
  type AutomationProgressEvent,
  type CalibrationLandmark,
  type ChipoAreaRosterFile,
  type ChipoCatalogFile,
  type ChipoSpecies,
  type DesktopMode,
  type DockLayoutState,
  type EffectiveChipoProgress,
  type ElevationStatus,
  type EncounterKind,
  type ExplorationArea,
  type HotkeyBindings,
  type MapCatalogFile,
  type MapDataset,
  type MapPoint,
  type NavSection,
  type PointProgressRecord,
  type RecognitionState,
  type ResetProgressScope,
  type ScanRunSummary,
  type TrackingTelemetry,
  pointInArea,
  setAssetBaseUrl,
} from '@/types/atlas';

function formatErrorDetail(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

// Module-level async race & one-shot synchronization guards
let loadMapSeq = 0;
let pendingSyncToPlayerMap = false;
let bootstrapPromise: Promise<void> | null = null;
let liveDockReceived = false;
let liveModeReceived = false;
let liveTelemetryReceived = false;
let customImageVersions: Record<string, number> = {};

function applyCustomImageVersions(
  mapId: string,
  rawImages: Record<string, string>,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [pointId, path] of Object.entries(rawImages)) {
    const version = customImageVersions[`${mapId}::${pointId}`];
    out[pointId] = version ? resolveLocalFileSrc(path, version) : path;
  }
  return out;
}

export function resetAtlasStoreInternalsForTest(): void {
  loadMapSeq = 0;
  pendingSyncToPlayerMap = false;
  bootstrapPromise = null;
  liveDockReceived = false;
  liveModeReceived = false;
  liveTelemetryReceived = false;
  customImageVersions = {};
}

export interface ToastNotice {
  id: string;
  title: string;
  detail?: string;
  tone: 'info' | 'success' | 'warning' | 'error';
  undoAction?: () => Promise<void>;
}

interface AtlasState {
  initialized: boolean;
  loadingMap: boolean;
  theme: 'dark' | 'light';
  desktopMode: DesktopMode;
  overlayInteractive: boolean;
  dockLayout: DockLayoutState;
  navSection: NavSection;
  drawerOpen: boolean;

  maps: MapCatalogFile | null;
  currentMapId: string;
  dataset: MapDataset | null;
  pointProgress: Record<string, PointProgressRecord>;
  customImages: Record<string, string>;

  chipoCatalog: ChipoCatalogFile | null;
  areaRoster: ChipoAreaRosterFile | null;
  chipoProgress: Record<string, EffectiveChipoProgress>;
  activeArchiveRunId: string | null;

  account: AccountProfile | null;
  accounts: AccountProfile[];
  elevation: ElevationStatus | null;
  ocrState: RecognitionState;
  scanRuns: ScanRunSummary[];
  guideHotkey: string;
  toggleHotkey: string;
  stopHotkey: string;
  telemetry: TrackingTelemetry;
  autoRegion: boolean;

  // Explore filters
  selectedAreaMode: 'follow' | 'all' | number;
  activeAreaId: number | null;
  enabledKinds: Record<EncounterKind, boolean>;
  guideNearest: boolean;
  onlyAerial: boolean;
  showWikiBasePoints: boolean;
  aerialPickMode: boolean;
  selectedPointId: string | null;

  // Chipo filters & route
  chipoQuery: string;
  chipoPendingOnly: boolean;
  chipoAllRegions: boolean;
  selectedChipoId: string | null;
  selectedSpawnPointId: string | null;
  chipoCompletedRoutes: Record<string, string[]>;

  // Modals & Automation
  calibrationOpen: boolean;
  calibrationLandmarks: CalibrationLandmark[];
  pendingMiniLandmark: { x: number; y: number } | null;
  recoveryModalOpen: boolean;
  hotkeyModalOpen: boolean;
  dataModalMode: 'restore' | 'reset' | null;
  pendingRestorePath: string | null;
  lightboxImage: { src: string; title: string; subtitle?: string } | null;
  automation: AutomationProgressEvent | null;
  toasts: ToastNotice[];
  mapFocusRequest: { x: number; y: number; seq: number } | null;
  followPlayerSeq: number;

  // Actions
  bootstrap: () => Promise<void>;
  loadMap: (mapId: string, syncBackendTracking?: boolean) => Promise<void>;
  loadMapProgressOnly: () => Promise<void>;
  refreshChipoProgress: (archiveRunId?: string | null) => Promise<void>;
  setNavSection: (section: NavSection) => void;
  activateExploreAutoLocate: () => Promise<void>;
  setDrawerOpen: (open: boolean) => void;
  toggleTheme: () => Promise<void>;
  setDesktopMode: (mode: DesktopMode) => Promise<void>;
  setDesktopModeState: (mode: DesktopMode) => void;
  setOverlayInteractiveState: (v: boolean) => void;
  toggleOverlayInteractive: () => Promise<void>;
  setDockLayout: (layout: DockLayoutState) => void;
  openHotkeyModal: () => void;
  closeHotkeyModal: () => void;
  setHotkeys: (bindings: HotkeyBindings) => Promise<boolean>;
  setGuideHotkey: (hotkey: string) => Promise<void>;

  setSelectedAreaMode: (mode: 'follow' | 'all' | number) => void;
  toggleEncounterKind: (kind: EncounterKind) => void;
  setGuideNearest: (v: boolean) => void;
  setOnlyAerial: (v: boolean) => void;
  setShowWikiBasePoints: (v: boolean) => void;
  setAerialPickMode: (v: boolean) => void;
  selectPoint: (pointId: string | null) => void;

  completePoint: (point: MapPoint, completed?: boolean) => Promise<void>;
  undoPoint: (onlyAutomatic?: boolean) => Promise<void>;
  restoreAutomaticPoint: (pointKey: string) => Promise<void>;
  togglePointAerial: (point: MapPoint) => Promise<void>;
  setCustomPointPhoto: (pointId: string, sourcePath: string) => Promise<void>;
  importWikiBackup: (filePath: string) => Promise<void>;

  setChipoQuery: (q: string) => void;
  setChipoPendingOnly: (v: boolean) => void;
  setChipoAllRegions: (v: boolean) => void;
  selectChipo: (speciesId: string | null) => Promise<void>;
  selectSpawnPoint: (pointId: string | null) => void;
  completeCurrentChipoSpawn: (pointId: string) => void;
  undoChipoSpawn: () => void;
  resetChipoRoute: () => void;
  toggleFavoriteChipo: (speciesId: string) => Promise<void>;
  setManualChipoCaught: (speciesId: string, caught: number | null) => Promise<void>;

  connectGame: () => Promise<void>;
  locatePlayerNow: (forceRelocate?: boolean) => Promise<void>;
  toggleTracking: () => Promise<void>;
  setAutoRegion: (v: boolean) => Promise<void>;
  triggerRelocate: (anchorPointId?: string | null) => Promise<void>;
  updateTelemetry: (t: TrackingTelemetry) => void;
  setAutomationEvent: (ev: AutomationProgressEvent) => void;

  setCalibrationOpen: (open: boolean) => void;
  setPendingMiniLandmark: (pt: { x: number; y: number } | null) => void;
  addCalibrationMapPoint: (x: number, y: number) => void;
  clearCalibrationLandmarks: () => void;
  applyCalibration: () => Promise<void>;

  setRecoveryModalOpen: (open: boolean) => void;
  openResetModal: () => void;
  openRestoreConfirm: (filePath: string) => void;
  closeDataModal: () => void;
  refreshElevationStatus: () => Promise<void>;
  relaunchAsAdmin: () => Promise<void>;
  exportProgressBackup: (filePath: string) => Promise<boolean>;
  importProgressBackup: (filePath: string) => Promise<boolean>;
  resetProgress: (scope: ResetProgressScope) => Promise<boolean>;
  setLightboxImage: (img: { src: string; title: string; subtitle?: string } | null) => void;
  requestMapFocus: (x: number, y: number) => void;
  pushToast: (toast: Omit<ToastNotice, 'id'>) => void;
  dismissToast: (id: string) => void;
  updateAccountLevels: (star: number | null, home: number | null) => Promise<void>;
}

function isTelemetryEqual(a: TrackingTelemetry, b: TrackingTelemetry): boolean {
  return (
    a.connected === b.connected &&
    a.gameStatus === b.gameStatus &&
    a.trackingActive === b.trackingActive &&
    a.isFresh === b.isFresh &&
    a.isLoadingScreen === b.isLoadingScreen &&
    a.mapId === b.mapId &&
    Object.is(a.x, b.x) &&
    Object.is(a.y, b.y) &&
    Object.is(a.heading, b.heading) &&
    Object.is(a.miniScale, b.miniScale) &&
    Object.is(a.matchScore, b.matchScore) &&
    a.statusText === b.statusText &&
    a.activeAnchorName === b.activeAnchorName &&
    a.activeAccountHash === b.activeAccountHash &&
    a.accountVerified === b.accountVerified &&
    (a.clientWidth ?? null) === (b.clientWidth ?? null) &&
    (a.clientHeight ?? null) === (b.clientHeight ?? null) &&
    (a.resolutionTier ?? null) === (b.resolutionTier ?? null)
  );
}

function computeActiveAreaId(
  dataset: MapDataset | null,
  selectedAreaMode: 'follow' | 'all' | number,
  telemetry: TrackingTelemetry,
): number | null {
  return resolveActiveArea(dataset, selectedAreaMode, telemetry)?.id ?? null;
}

const DEFAULT_TELEMETRY: TrackingTelemetry = {
  connected: false,
  gameStatus: '等待连接游戏',
  trackingActive: false,
  isFresh: false,
  isLoadingScreen: false,
  mapId: 'tc-100000',
  x: null,
  y: null,
  heading: null,
  miniScale: null,
  matchScore: null,
  statusText: '未开启定位',
  activeAnchorName: null,
  activeAccountHash: null,
  accountVerified: false,
  clientWidth: null,
  clientHeight: null,
  resolutionTier: null,
};

export const useAtlasStore = create<AtlasState>((set, get) => ({
  initialized: false,
  loadingMap: false,
  theme: 'dark',
  desktopMode: 'standalone',
  overlayInteractive: false,
  dockLayout: {
    docked: false,
    leftWidth: 420,
    topHeight: 244,
    gameWidth: 0,
    gameHeight: 0,
  },
  navSection: 'explore',
  drawerOpen: true,

  maps: null,
  currentMapId: 'tc-100000',
  dataset: null,
  pointProgress: {},
  customImages: {},

  chipoCatalog: null,
  areaRoster: null,
  chipoProgress: {},
  activeArchiveRunId: null,

  account: null,
  accounts: [],
  elevation: null,
  ocrState: 'ready',
  scanRuns: [],
  guideHotkey: DEFAULT_HOTKEYS.guideHotkey,
  toggleHotkey: DEFAULT_HOTKEYS.toggleHotkey,
  stopHotkey: DEFAULT_HOTKEYS.stopHotkey,
  telemetry: DEFAULT_TELEMETRY,
  autoRegion: true,

  selectedAreaMode: 'follow',
  activeAreaId: null,
  enabledKinds: {
    ChipoPuzzle: true,
    ExplorationChallenge: true,
    Umi: true,
    Astraxiom: true,
    FixedChest: false,
    Reading: false,
  },
  guideNearest: true,
  onlyAerial: false,
  showWikiBasePoints: false,
  aerialPickMode: false,
  selectedPointId: null,

  chipoQuery: '',
  chipoPendingOnly: true,
  chipoAllRegions: false,
  selectedChipoId: null,
  selectedSpawnPointId: null,
  chipoCompletedRoutes: {},

  calibrationOpen: false,
  calibrationLandmarks: [],
  pendingMiniLandmark: null,
  recoveryModalOpen: false,
  hotkeyModalOpen: false,
  dataModalMode: null,
  pendingRestorePath: null,
  lightboxImage: null,
  automation: null,
  toasts: [],
  mapFocusRequest: null,
  followPlayerSeq: 0,

  bootstrap: async () => {
    if (get().initialized) return;
    if (bootstrapPromise) return bootstrapPromise;

    const task = (async () => {
      const data = await atlasApi.getBootstrapData();
      if (isTauriRuntime() && data.assetsRoot) {
        setAssetBaseUrl(resolveLocalFileSrc(data.assetsRoot));
      }
      const effectiveTelemetryMapId = liveTelemetryReceived
        ? get().telemetry.mapId
        : data.telemetry.mapId;
      const validTelemetryMap = effectiveTelemetryMapId
        ? data.maps.maps.find((m) => m.id === effectiveTelemetryMapId)?.id
        : undefined;
      const initialMap =
        validTelemetryMap ??
        data.maps.maps.find((m) => m.id === 'tc-100000')?.id ??
        data.maps.maps[0]?.id ??
        'tc-100000';
      if (typeof document !== 'undefined') {
        document.documentElement.classList.toggle('dark', data.theme !== 'light');
      }
      set((s) => {
        const nextDesktopMode = liveModeReceived ? s.desktopMode : data.desktopMode;
        const nextOverlayInteractive = liveModeReceived
          ? s.overlayInteractive
          : data.desktopMode === 'overlay';
        const nextDockLayout =
          liveDockReceived || s.dockLayout.docked
            ? s.dockLayout
            : (data.dockLayout ?? s.dockLayout);
        const nextTelemetry = liveTelemetryReceived ? s.telemetry : data.telemetry;
        return {
          initialized: true,
          maps: data.maps,
          chipoCatalog: data.chipoCatalog,
          areaRoster: data.areaRoster,
          account: data.account,
          accounts: data.accounts,
          elevation: data.elevation ?? null,
          ocrState: data.ocrState,
          desktopMode: nextDesktopMode,
          overlayInteractive: nextOverlayInteractive,
          dockLayout: nextDockLayout,
          scanRuns: data.scanRuns,
          telemetry: nextTelemetry,
          activeAreaId: computeActiveAreaId(s.dataset, s.selectedAreaMode, nextTelemetry),
          guideHotkey: data.guideHotkey,
          toggleHotkey: data.toggleHotkey ?? DEFAULT_HOTKEYS.toggleHotkey,
          stopHotkey: data.stopHotkey ?? DEFAULT_HOTKEYS.stopHotkey,
          theme: data.theme === 'light' ? 'light' : 'dark',
          currentMapId: initialMap,
        };
      });
      await Promise.all([get().loadMap(initialMap, false), get().refreshChipoProgress(null)]);
    })().finally(() => {
      if (bootstrapPromise === task) {
        bootstrapPromise = null;
      }
    });

    bootstrapPromise = task;
    return task;
  },

  loadMap: async (mapId: string, syncBackendTracking = true) => {
    const seq = ++loadMapSeq;
    const mapChanged = mapId !== get().currentMapId;
    set({
      loadingMap: true,
      currentMapId: mapId,
      selectedPointId: null,
      selectedSpawnPointId: null,
      ...(mapChanged ? { calibrationLandmarks: [], pendingMiniLandmark: null } : {}),
    });
    try {
      const bundle = await atlasApi.getMapBundle(mapId);
      if (seq !== loadMapSeq) return;
      const progMap: Record<string, PointProgressRecord> = {};
      for (const r of bundle.progress) {
        progMap[r.pointKey] = r;
      }
      const nextAreaMode = bundle.dataset.areas.length > 0 ? 'follow' : 'all';
      set((s) => ({
        dataset: bundle.dataset,
        pointProgress: progMap,
        customImages: applyCustomImageVersions(mapId, bundle.customImages),
        loadingMap: false,
        selectedAreaMode: nextAreaMode,
        activeAreaId: computeActiveAreaId(bundle.dataset, nextAreaMode, s.telemetry),
      }));
      if (syncBackendTracking) {
        await atlasApi.setTrackingConfig(get().telemetry.trackingActive, get().autoRegion, mapId);
      }
    } catch (err) {
      if (seq !== loadMapSeq) return;
      set({ loadingMap: false });
      get().pushToast({ title: '地图加载失败', detail: String(err), tone: 'error' });
    }
  },

  loadMapProgressOnly: async () => {
    const targetMapId = get().currentMapId;
    const startSeq = loadMapSeq;
    try {
      const bundle = await atlasApi.getMapBundle(targetMapId);
      if (get().currentMapId !== targetMapId || loadMapSeq !== startSeq) return;
      const progMap: Record<string, PointProgressRecord> = {};
      for (const r of bundle.progress) {
        progMap[r.pointKey] = r;
      }
      set((s) => {
        let nextSelectedPointId = s.selectedPointId;
        if (nextSelectedPointId && s.dataset) {
          const selectedPt = s.dataset.points.find((p) => p.id === nextSelectedPointId);
          if (selectedPt && isPointCompleted(selectedPt, progMap)) {
            nextSelectedPointId = null;
          }
        }
        return {
          pointProgress: progMap,
          customImages: applyCustomImageVersions(targetMapId, bundle.customImages),
          selectedPointId: nextSelectedPointId,
        };
      });
    } catch {
      // Keep current map progress on transient failure
    }
  },

  refreshChipoProgress: async (archiveRunId) => {
    const runId = archiveRunId === undefined ? get().activeArchiveRunId : archiveRunId;
    const list = await atlasApi.getChipoProgressList(runId);
    const rec: Record<string, EffectiveChipoProgress> = {};
    for (const item of list) rec[item.speciesId] = item;
    set({ chipoProgress: rec, activeArchiveRunId: runId });
  },

  setNavSection: (section) => {
    set({
      navSection: section,
      drawerOpen: true,
      aerialPickMode: false,
      chipoPendingOnly: section === 'favorites' ? false : get().chipoPendingOnly,
    });
  },

  activateExploreAutoLocate: async () => {
    set((s) => ({
      navSection: 'explore',
      drawerOpen: true,
      aerialPickMode: false,
      followPlayerSeq: s.followPlayerSeq + 1,
    }));
    try {
      let tele = get().telemetry;
      if (!tele.connected) {
        tele = await atlasApi.connectGame();
        set((s) => ({
          telemetry: tele,
          activeAreaId: computeActiveAreaId(s.dataset, s.selectedAreaMode, tele),
        }));
      }
      if (!tele.trackingActive) {
        await atlasApi.setTrackingConfig(true, get().autoRegion, get().currentMapId);
        set((s) => ({ telemetry: { ...s.telemetry, trackingActive: true } }));
      }
      await atlasApi.triggerRelocate(null);
    } catch {
      // Game may not be running yet; still switch to Explore cleanly
    }
  },

  setDrawerOpen: (open) => set({ drawerOpen: open }),

  toggleTheme: async () => {
    const next = get().theme === 'dark' ? 'light' : 'dark';
    if (typeof document !== 'undefined') {
      document.documentElement.classList.toggle('dark', next === 'dark');
    }
    set({ theme: next });
    await atlasApi.saveSetting('theme', next);
  },

  setDesktopMode: async (mode) => {
    try {
      const applied = await atlasApi.setDesktopMode(mode);
      liveModeReceived = true;
      set({
        desktopMode: applied,
        overlayInteractive: applied === 'overlay',
      });
      const toggleHint = isHotkeyEnabled(get().toggleHotkey)
        ? ` · 按 ${formatHotkeyDisplay(get().toggleHotkey)} 随时呼出大地图`
        : '';
      const labels: Record<DesktopMode, string> = {
        standalone: '展开全幅大地图模式',
        overlay: `悬浮辅助地图模式（主窗已收起${toggleHint}）`,
        snap_dock: 'L 型并排停靠模式（左纯图 + 上功能区 + 右下 16:9 游戏）',
      };
      get().pushToast({ title: `已切换至${labels[applied]}`, tone: 'info' });
    } catch (err) {
      get().pushToast({ title: '切换桌面形态失败', detail: String(err), tone: 'warning' });
    }
  },

  setDesktopModeState: (mode) => {
    liveModeReceived = true;
    set((s) => ({
      desktopMode: mode,
      overlayInteractive:
        mode === 'overlay'
          ? s.desktopMode === 'overlay'
            ? s.overlayInteractive
            : true
          : false,
    }));
  },

  setOverlayInteractiveState: (v) => set({ overlayInteractive: v }),

  toggleOverlayInteractive: async () => {
    try {
      const next = !get().overlayInteractive;
      const applied = await atlasApi.setOverlayInteractive(next);
      set({ overlayInteractive: applied });
      get().pushToast({
        title: applied
          ? '悬浮地图已解锁：可拖动移动与滚轮缩放'
          : '悬浮地图已锁定穿透：鼠标不遮挡游戏操作',
        tone: 'info',
      });
    } catch (err) {
      get().pushToast({
        title: '切换悬浮地图交互状态失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
    }
  },

  setDockLayout: (layout) => {
    liveDockReceived = true;
    set({ dockLayout: layout });
  },

  openHotkeyModal: () => set({ hotkeyModalOpen: true }),
  closeHotkeyModal: () => set({ hotkeyModalOpen: false }),

  setHotkeys: async (bindings) => {
    try {
      const applied = await atlasApi.setHotkeys(bindings);
      set({
        guideHotkey: applied.guideHotkey,
        toggleHotkey: applied.toggleHotkey,
        stopHotkey: applied.stopHotkey,
      });
      get().pushToast({
        title: '全局快捷键已保存并生效',
        detail: `完成 ${formatHotkeyDisplay(applied.guideHotkey)} · 大地图 ${formatHotkeyDisplay(applied.toggleHotkey)} · 急停 ${formatHotkeyDisplay(applied.stopHotkey)}`,
        tone: 'success',
      });
      return true;
    } catch (err) {
      get().pushToast({
        title: '保存快捷键失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
      return false;
    }
  },

  setGuideHotkey: async (hotkey) => {
    const { toggleHotkey, stopHotkey } = get();
    const conflict = findHotkeyConflict(
      { guideHotkey: hotkey, toggleHotkey, stopHotkey },
      'guideHotkey',
      hotkey,
    );
    if (conflict) {
      get().pushToast({
        title: '快捷键冲突',
        detail: `${formatHotkeyDisplay(hotkey)} 已被「${HOTKEY_SLOT_LABELS[conflict]}」占用，请在自定义快捷键中修改`,
        tone: 'warning',
      });
      return;
    }
    try {
      const applied = await atlasApi.setHotkeys({
        guideHotkey: hotkey,
        toggleHotkey,
        stopHotkey,
      });
      set({
        guideHotkey: applied.guideHotkey,
        toggleHotkey: applied.toggleHotkey,
        stopHotkey: applied.stopHotkey,
      });
      get().pushToast({
        title:
          applied.guideHotkey === 'disabled'
            ? '已关闭引导快捷键'
            : `引导快捷键已更新为 ${formatHotkeyDisplay(applied.guideHotkey)}`,
        tone: 'info',
      });
    } catch (err) {
      get().pushToast({
        title: '更新引导快捷键失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
    }
  },

  setSelectedAreaMode: (mode) =>
    set((s) => ({
      selectedAreaMode: mode,
      activeAreaId: computeActiveAreaId(s.dataset, mode, s.telemetry),
    })),

  toggleEncounterKind: (kind) =>
    set((s) => ({ enabledKinds: { ...s.enabledKinds, [kind]: !s.enabledKinds[kind] } })),

  setGuideNearest: (v) => set({ guideNearest: v }),
  setOnlyAerial: (v) => set({ onlyAerial: v }),
  setShowWikiBasePoints: (v) => set({ showWikiBasePoints: v }),
  setAerialPickMode: (v) => set({ aerialPickMode: v }),
  selectPoint: (pointId) => set({ selectedPointId: pointId }),

  completePoint: async (point, completed = true) => {
    const mapId = get().currentMapId;
    const undo = await atlasApi.setPointCompleted(mapId, point.id, point.name, completed);
    await get().loadMapProgressOnly();
    if (completed) {
      set((s) => ({ selectedPointId: s.selectedPointId === point.id ? null : s.selectedPointId }));
      get().pushToast({
        title: `已完成 · ${point.name}`,
        tone: 'success',
        undoAction: undo
          ? async () => {
              await atlasApi.undoLastPoint(false);
              await get().loadMapProgressOnly();
            }
          : undefined,
      });
    }
  },

  undoPoint: async (onlyAutomatic) => {
    const undone = await atlasApi.undoLastPoint(onlyAutomatic);
    if (undone) {
      await get().loadMapProgressOnly();
      get().pushToast({ title: `已撤销 · ${undone.label}`, tone: 'info' });
    } else {
      get().pushToast({ title: '暂无可撤销的完成记录', tone: 'warning' });
    }
  },

  restoreAutomaticPoint: async (pointKey) => {
    const ok = await atlasApi.restoreAutomaticPoint(get().currentMapId, pointKey);
    if (ok) {
      await get().loadMapProgressOnly();
      get().pushToast({ title: '已恢复为未完成，该点将暂停自动完成', tone: 'success' });
    }
  },

  togglePointAerial: async (point) => {
    const enabled = await atlasApi.togglePointAerial(get().currentMapId, point.id);
    await get().loadMapProgressOnly();
    get().pushToast({
      title: `${enabled ? '已标注空中奇遇' : '已取消空中标注'} · ${point.name}`,
      tone: 'info',
    });
  },

  setCustomPointPhoto: async (pointId, sourcePath) => {
    const mapId = get().currentMapId;
    try {
      const saved = await atlasApi.saveCustomScenePhoto(mapId, pointId, sourcePath);
      const versionKey = `${mapId}::${pointId}`;
      const version = Math.max(Date.now(), (customImageVersions[versionKey] ?? 0) + 1);
      customImageVersions[versionKey] = version;
      const bustedSrc = resolveLocalFileSrc(saved, version);
      if (get().currentMapId === mapId) {
        set((s) => ({ customImages: { ...s.customImages, [pointId]: bustedSrc } }));
      }
      get().pushToast({ title: '已更新个人点位配图', tone: 'success' });
    } catch (err) {
      get().pushToast({
        title: '更换点位配图失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
    }
  },

  importWikiBackup: async (filePath) => {
    try {
      const count = await atlasApi.importWikiProgress(filePath);
      await get().loadMapProgressOnly();
      get().pushToast({
        title: 'Wiki 进度导入成功',
        detail: `本次合并了 ${count} 条完成记录`,
        tone: 'success',
      });
    } catch (err) {
      get().pushToast({ title: '导入失败', detail: String(err), tone: 'error' });
    }
  },

  setChipoQuery: (q) => set({ chipoQuery: q }),
  setChipoPendingOnly: (v) => set({ chipoPendingOnly: v }),
  setChipoAllRegions: (v) => set({ chipoAllRegions: v }),

  selectChipo: async (speciesId) => {
    const targetSpeciesId = speciesId;
    set({ selectedChipoId: speciesId, selectedSpawnPointId: null });
    if (!speciesId) return;
    const sp = get().chipoCatalog?.items.find((i) => i.id === speciesId);
    if (!sp) return;
    const curMap = get().currentMapId;
    const ds = get().dataset;
    const tele = get().telemetry;
    const hasPlayerPos = tele.x != null && tele.y != null;
    const playerMap = hasPlayerPos ? tele.mapId : null;

    const speciesExistsInMap = (mapId: string) =>
      (mapId === curMap && Boolean(ds?.points.some((p) => p.chipoIds.includes(speciesId)))) ||
      sp.spawnRegions.includes(mapId) ||
      sp.regions.includes(mapId) ||
      sp.habitats.some((h) => h.map === mapId);

    // If the player is actively located and this Chipo spawns on the player's current map,
    // automatically return/keep the map centered on the player character ("以角色为主").
    if (playerMap && speciesExistsInMap(playerMap)) {
      if (curMap !== playerMap) {
        await get().loadMap(playerMap, false);
        if (get().selectedChipoId !== targetSpeciesId) return;
      }
      set((s) => ({
        mapFocusRequest: null,
        followPlayerSeq: s.followPlayerSeq + 1,
      }));
      return;
    }

    const hasHere =
      ds?.points.some((p) => p.chipoIds.includes(speciesId)) ||
      sp.habitats.some((h) => h.map === curMap);
    if (!hasHere) {
      const targetMap = sp.spawnRegions[0] ?? sp.regions[0];
      if (targetMap && targetMap !== curMap) {
        // View-only map switch: never wipe backend live tracking or fight autoRegion!
        await get().loadMap(targetMap, false);
        if (get().selectedChipoId !== targetSpeciesId) return;
      }
    }
    const st = get();
    if (st.selectedChipoId !== targetSpeciesId) return;
    const afterDs = st.dataset;
    if (!afterDs) return;
    // If we are on the player's map with a live position, keep camera on the player
    if (
      st.telemetry.x != null &&
      st.telemetry.y != null &&
      st.telemetry.mapId === afterDs.map.id
    ) {
      set((s) => ({
        mapFocusRequest: null,
        followPlayerSeq: s.followPlayerSeq + 1,
      }));
      return;
    }
    const activeArea =
      st.navSection === 'favorites' || st.chipoAllRegions
        ? null
        : resolveActiveArea(afterDs, st.selectedAreaMode, st.telemetry);
    const routeKey = `${afterDs.map.id}:${speciesId}`;
    const completed = st.chipoCompletedRoutes[routeKey] ?? [];
    let spawns = getChipoSpawns(afterDs, sp, activeArea, completed);
    if (spawns.remaining.length === 0 && activeArea) {
      // Fallback to entire current map if current subregion has no spawns
      spawns = getChipoSpawns(afterDs, sp, null, completed);
    }
    // Cross-map branch: never contaminate distance sort with another map's telemetry coordinates
    const sameMap = st.telemetry.mapId === afterDs.map.id;
    const refX = sameMap && st.telemetry.x != null ? st.telemetry.x : afterDs.map.width / 2;
    const refY = sameMap && st.telemetry.y != null ? st.telemetry.y : afterDs.map.height / 2;
    const candidates = [...spawns.remaining].sort((a, b) => {
      const ca = a.conditionalChipos.includes(speciesId) ? 1 : 0;
      const cb = b.conditionalChipos.includes(speciesId) ? 1 : 0;
      if (ca !== cb) return ca - cb;
      return Math.hypot(a.x - refX, a.y - refY) - Math.hypot(b.x - refX, b.y - refY);
    });
    const bestSpawn = candidates[0] ?? spawns.all[0];
    if (bestSpawn) {
      get().requestMapFocus(bestSpawn.x, bestSpawn.y);
    }
  },

  selectSpawnPoint: (pointId) => set({ selectedSpawnPointId: pointId }),

  completeCurrentChipoSpawn: (pointId) => {
    const { currentMapId, selectedChipoId, chipoCompletedRoutes } = get();
    if (!selectedChipoId) return;
    const key = `${currentMapId}:${selectedChipoId}`;
    const list = [...(chipoCompletedRoutes[key] ?? [])];
    if (!list.includes(pointId)) list.push(pointId);
    set({
      chipoCompletedRoutes: { ...chipoCompletedRoutes, [key]: list },
      selectedSpawnPointId: null,
    });
    get().pushToast({ title: '已标记本轮刷新点，指引下一处', tone: 'success' });
  },

  undoChipoSpawn: () => {
    const { currentMapId, selectedChipoId, chipoCompletedRoutes } = get();
    if (!selectedChipoId) return;
    const key = `${currentMapId}:${selectedChipoId}`;
    const list = [...(chipoCompletedRoutes[key] ?? [])];
    const popped = list.pop();
    if (!popped) return;
    set({
      chipoCompletedRoutes: { ...chipoCompletedRoutes, [key]: list },
      selectedSpawnPointId: popped,
    });
  },

  resetChipoRoute: () => {
    const { currentMapId, selectedChipoId, chipoCompletedRoutes } = get();
    if (!selectedChipoId) return;
    const key = `${currentMapId}:${selectedChipoId}`;
    const next = { ...chipoCompletedRoutes };
    delete next[key];
    set({ chipoCompletedRoutes: next, selectedSpawnPointId: null });
    get().pushToast({ title: '已重置当前奇波捕捉路线', tone: 'info' });
  },

  toggleFavoriteChipo: async (speciesId) => {
    const fav = await atlasApi.toggleFavoriteChipo(speciesId);
    await get().refreshChipoProgress();
    get().pushToast({ title: fav ? '已加入收藏' : '已取消收藏', tone: 'info' });
  },

  setManualChipoCaught: async (speciesId, caught) => {
    await atlasApi.setManualChipoCaught(speciesId, caught);
    await get().refreshChipoProgress();
    get().pushToast({
      title: caught === null ? '已清除手动修正，恢复自动读数' : `已保存手动星结次数：${caught}/5`,
      tone: 'success',
    });
  },

  connectGame: async () => {
    try {
      const tele = await atlasApi.connectGame();
      set((s) => ({
        telemetry: tele,
        activeAreaId: computeActiveAreaId(s.dataset, s.selectedAreaMode, tele),
      }));
      await atlasApi.setTrackingConfig(true, get().autoRegion, get().currentMapId);
      await atlasApi.triggerRelocate(null);
      set((s) => ({
        telemetry: { ...s.telemetry, trackingActive: true },
        followPlayerSeq: s.followPlayerSeq + 1,
      }));
      get().pushToast({ title: tele.gameStatus, detail: '已自动开启实时小地图定位', tone: 'success' });
      void get().refreshElevationStatus();
    } catch (err) {
      get().pushToast({ title: '连接游戏失败', detail: String(err), tone: 'warning' });
      void get().refreshElevationStatus();
    }
  },

  locatePlayerNow: async (forceRelocate = false) => {
    try {
      let tele = get().telemetry;
      if (!tele.connected) {
        tele = await atlasApi.connectGame();
        set((s) => ({
          telemetry: tele,
          activeAreaId: computeActiveAreaId(s.dataset, s.selectedAreaMode, tele),
        }));
      }
      if (!tele.trackingActive) {
        await atlasApi.setTrackingConfig(true, get().autoRegion, tele.mapId ?? get().currentMapId);
        set((s) => ({ telemetry: { ...s.telemetry, trackingActive: true } }));
      }
      // First switch view back to the player's actual region if currently inspecting another map
      if (tele.mapId && tele.mapId !== get().currentMapId) {
        await get().loadMap(tele.mapId, false);
      }
      // Independently trigger a fresh relocate when forced or coordinates are stale/missing
      if (forceRelocate || !tele.isFresh || tele.x == null || tele.y == null) {
        pendingSyncToPlayerMap = true;
        await atlasApi.triggerRelocate(null);
      }
      set((s) => ({ mapFocusRequest: null, followPlayerSeq: s.followPlayerSeq + 1 }));
    } catch (err) {
      pendingSyncToPlayerMap = false;
      get().pushToast({ title: '定位失败，请确认游戏已打开', detail: String(err), tone: 'warning' });
    }
  },

  toggleTracking: async () => {
    const next = !get().telemetry.trackingActive;
    await atlasApi.setTrackingConfig(next, get().autoRegion, get().currentMapId);
    if (next) {
      await atlasApi.triggerRelocate(null);
    }
    set((s) => ({
      telemetry: { ...s.telemetry, trackingActive: next },
      followPlayerSeq: next ? s.followPlayerSeq + 1 : s.followPlayerSeq,
    }));
  },

  setAutoRegion: async (v) => {
    set({ autoRegion: v });
    await atlasApi.setTrackingConfig(get().telemetry.trackingActive, v, get().currentMapId);
  },

  triggerRelocate: async (anchorPointId) => {
    if (anchorPointId) {
      await atlasApi.setTrackingConfig(true, get().autoRegion, get().currentMapId);
    }
    await atlasApi.triggerRelocate(anchorPointId ?? null);
    set((s) => ({
      telemetry: { ...s.telemetry, trackingActive: true },
      followPlayerSeq: s.followPlayerSeq + 1,
    }));
    get().pushToast({
      title: anchorPointId ? '正在该传送锚点附近重定位…' : '正在全图自动重定位…',
      tone: 'info',
    });
  },

  updateTelemetry: (t) => {
    liveTelemetryReceived = true;
    const st = get();
    const prev = st.telemetry;
    if (!isTelemetryEqual(prev, t)) {
      const areaInputChanged =
        !Object.is(t.x, prev.x) ||
        !Object.is(t.y, prev.y) ||
        t.mapId !== prev.mapId ||
        t.isFresh !== prev.isFresh;
      const nextActiveAreaId = areaInputChanged
        ? computeActiveAreaId(st.dataset, st.selectedAreaMode, t)
        : st.activeAreaId;
      set(
        nextActiveAreaId !== st.activeAreaId
          ? { telemetry: t, activeAreaId: nextActiveAreaId }
          : { telemetry: t },
      );
    }

    const wantsPendingSync = pendingSyncToPlayerMap && t.isFresh && Boolean(t.mapId);
    if (wantsPendingSync) {
      pendingSyncToPlayerMap = false;
    }

    // Auto-switch map when either a user-requested locate returns fresh coords on another map,
    // or the player genuinely changed regions in-game with autoRegion enabled.
    const regionChangedInGame =
      t.isFresh &&
      Boolean(t.mapId) &&
      t.mapId !== prev.mapId &&
      t.mapId !== get().currentMapId;
    if (
      t.mapId &&
      t.mapId !== get().currentMapId &&
      (wantsPendingSync || (regionChangedInGame && get().autoRegion))
    ) {
      void get().loadMap(t.mapId, false);
    }

    if (t.activeAccountHash && t.activeAccountHash !== prev.activeAccountHash) {
      const switchedHash = t.activeAccountHash;
      void get().refreshChipoProgress(null);
      void get().loadMapProgressOnly();
      void atlasApi
        .getBootstrapData()
        .then((b) => {
          if (get().telemetry.activeAccountHash !== switchedHash) return;
          set({
            account: b.account,
            accounts: b.accounts,
            scanRuns: b.scanRuns,
          });
        })
        .catch(() => {
          // Keep current account metadata on transient failure
        });
    }
  },

  setAutomationEvent: (ev) => {
    set({ automation: ev });
    if (!ev.running) {
      void get().refreshChipoProgress(null);
      void atlasApi.listScanRuns().then((scanRuns) => set({ scanRuns }));
      void atlasApi.getBootstrapData().then((b) => set({ account: b.account }));
    }
  },

  setCalibrationOpen: (open) =>
    set({ calibrationOpen: open, calibrationLandmarks: [], pendingMiniLandmark: null }),

  setPendingMiniLandmark: (pt) => set({ pendingMiniLandmark: pt }),

  addCalibrationMapPoint: (x, y) => {
    const pending = get().pendingMiniLandmark;
    if (!pending) return;
    set((s) => ({
      calibrationLandmarks: [...s.calibrationLandmarks, { from: pending, to: { x, y } }],
      pendingMiniLandmark: null,
    }));
  },

  clearCalibrationLandmarks: () => set({ calibrationLandmarks: [], pendingMiniLandmark: null }),

  applyCalibration: async () => {
    const { currentMapId, calibrationLandmarks } = get();
    try {
      const err = await atlasApi.applyManualCalibration(currentMapId, calibrationLandmarks);
      set({ calibrationLandmarks: [], pendingMiniLandmark: null });
      get().pushToast({
        title: `手动校准成功（拟合误差 ${err.toFixed(2)} px）`,
        tone: 'success',
      });
    } catch (e) {
      get().pushToast({ title: '校准失败', detail: String(e), tone: 'error' });
    }
  },

  setRecoveryModalOpen: (open) => set({ recoveryModalOpen: open }),
  openResetModal: () => set({ dataModalMode: 'reset', pendingRestorePath: null }),
  openRestoreConfirm: (filePath) => set({ dataModalMode: 'restore', pendingRestorePath: filePath }),
  closeDataModal: () => set({ dataModalMode: null, pendingRestorePath: null }),

  refreshElevationStatus: async () => {
    try {
      const elevation = await atlasApi.getElevationStatus();
      set({ elevation });
    } catch {
      // Ignore transient elevation probe errors
    }
  },

  relaunchAsAdmin: async () => {
    try {
      await atlasApi.relaunchAsAdmin();
    } catch (err) {
      get().pushToast({
        title: '提权重启未完成',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
    }
  },

  exportProgressBackup: async (filePath) => {
    try {
      const summary = await atlasApi.exportProgressBackup(filePath);
      get().pushToast({
        title: '进度备份导出成功',
        detail: `已导出 ${summary.accountsCount} 账号 · ${summary.pointsCount} 点位 · ${summary.chiposCount} 奇波 · ${summary.scanRunsCount} 扫描档案`,
        tone: 'success',
      });
      return true;
    } catch (err) {
      get().pushToast({
        title: '导出进度备份失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
      return false;
    }
  },

  importProgressBackup: async (filePath) => {
    try {
      const summary = await atlasApi.importProgressBackup(filePath);
      const bootstrapData = await atlasApi.getBootstrapData().catch(() => null);
      if (bootstrapData) {
        const nextTheme = bootstrapData.theme === 'light' ? 'light' : 'dark';
        if (typeof document !== 'undefined') {
          document.documentElement.classList.toggle('dark', nextTheme !== 'light');
        }
        set({
          account: bootstrapData.account,
          accounts: bootstrapData.accounts,
          scanRuns: bootstrapData.scanRuns,
          theme: nextTheme,
          guideHotkey: bootstrapData.guideHotkey,
          toggleHotkey: bootstrapData.toggleHotkey ?? DEFAULT_HOTKEYS.toggleHotkey,
          stopHotkey: bootstrapData.stopHotkey ?? DEFAULT_HOTKEYS.stopHotkey,
          elevation: bootstrapData.elevation ?? get().elevation,
        });
      }
      set({
        activeArchiveRunId: null,
        selectedPointId: null,
        selectedSpawnPointId: null,
        chipoCompletedRoutes: {},
        dataModalMode: null,
        pendingRestorePath: null,
      });
      await Promise.all([
        get().loadMapProgressOnly(),
        get().refreshChipoProgress(null),
        useRouteStore.getState().refreshProgressForAccount().catch(() => {}),
      ]);
      get().pushToast({
        title: '进度备份恢复成功',
        detail: `已恢复 ${summary.accountsCount} 账号 · ${summary.pointsCount} 点位 · ${summary.chiposCount} 奇波 · ${summary.scanRunsCount} 扫描档案`,
        tone: 'success',
      });
      return true;
    } catch (err) {
      get().pushToast({
        title: '恢复进度备份失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
      return false;
    }
  },

  resetProgress: async (scope) => {
    try {
      const summary = await atlasApi.resetProgress(scope);
      const [scanRuns, bootstrapData] = await Promise.all([
        atlasApi.listScanRuns().catch(() => null),
        atlasApi.getBootstrapData().catch(() => null),
        get().loadMapProgressOnly(),
        scope === 'points_only' ? Promise.resolve() : get().refreshChipoProgress(null),
        scope === 'all'
          ? useRouteStore.getState().refreshProgressForAccount().catch(() => {})
          : Promise.resolve(),
      ]);
      set((s) => ({
        scanRuns: scanRuns ?? bootstrapData?.scanRuns ?? s.scanRuns,
        account: bootstrapData?.account ?? s.account,
        accounts: bootstrapData?.accounts ?? s.accounts,
        guideHotkey: bootstrapData?.guideHotkey ?? s.guideHotkey,
        toggleHotkey: bootstrapData
          ? (bootstrapData.toggleHotkey ?? DEFAULT_HOTKEYS.toggleHotkey)
          : s.toggleHotkey,
        stopHotkey: bootstrapData
          ? (bootstrapData.stopHotkey ?? DEFAULT_HOTKEYS.stopHotkey)
          : s.stopHotkey,
        activeArchiveRunId: scope === 'points_only' ? s.activeArchiveRunId : null,
        selectedPointId: scope === 'chipo_only' ? s.selectedPointId : null,
        selectedSpawnPointId: scope === 'points_only' ? s.selectedSpawnPointId : null,
        chipoCompletedRoutes: scope === 'points_only' ? s.chipoCompletedRoutes : {},
        activeAreaId: computeActiveAreaId(s.dataset, s.selectedAreaMode, s.telemetry),
        dataModalMode: null,
        pendingRestorePath: null,
      }));
      const detail =
        scope === 'points_only'
          ? `已清空 ${summary.clearedPoints} 处探索点位记录`
          : scope === 'chipo_only'
            ? `已清空 ${summary.clearedChipos} 条奇波记录 · ${summary.clearedScanRuns} 份扫描档案`
            : `已清空 ${summary.clearedPoints} 处点位 · ${summary.clearedChipos} 条奇波 · ${summary.clearedScanRuns} 份扫描档案`;
      get().pushToast({
        title: '本地进度已重置',
        detail,
        tone: 'success',
      });
      return true;
    } catch (err) {
      get().pushToast({
        title: '重置进度失败',
        detail: formatErrorDetail(err),
        tone: 'warning',
      });
      return false;
    }
  },

  setLightboxImage: (img) => set({ lightboxImage: img }),
  requestMapFocus: (x, y) =>
    set((s) => ({ mapFocusRequest: { x, y, seq: (s.mapFocusRequest?.seq ?? 0) + 1 } })),

  pushToast: (toast) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { ...toast, id }] }));
    globalThis.setTimeout(() => {
      get().dismissToast(id);
    }, 5200);
  },

  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  updateAccountLevels: async (star, home) => {
    const updated = await atlasApi.updateAccountLevels(star, home);
    set({ account: updated });
    get().pushToast({ title: '等级已手动保存', tone: 'success' });
  },
}));

// ---- Derived selectors (pure functions) ----

export function isPointCompleted(
  p: MapPoint,
  progressMap: Record<string, PointProgressRecord>,
): boolean {
  const direct = progressMap[p.id];
  if (direct && direct.status !== 'uncompleted') return true;
  if (p.icon !== 'FixedChest' && p.icon !== 'Reading') {
    for (const k of p.keys) {
      const r = progressMap[k];
      if (r && r.status !== 'uncompleted') return true;
    }
  }
  return false;
}

export function findAreaById(
  dataset: MapDataset | null,
  areaId: number | null,
): ExplorationArea | null {
  if (!dataset || areaId == null) return null;
  return dataset.areas.find((a) => a.id === areaId) ?? null;
}

export function resolveActiveArea(
  dataset: MapDataset | null,
  selectedAreaMode: 'follow' | 'all' | number,
  telemetry: TrackingTelemetry,
): ExplorationArea | null {
  if (!dataset || dataset.areas.length === 0 || selectedAreaMode === 'all') return null;
  if (typeof selectedAreaMode === 'number') {
    return dataset.areas.find((a) => a.id === selectedAreaMode) ?? null;
  }
  if (
    telemetry.x != null &&
    telemetry.y != null &&
    (!telemetry.mapId || telemetry.mapId === dataset.map.id)
  ) {
    return dataset.areas.find((a) => pointInArea(a, telemetry.x!, telemetry.y!)) ?? null;
  }
  return null;
}

export function getChipoSpawns(
  dataset: MapDataset | null,
  species: ChipoSpecies | null,
  area: ExplorationArea | null,
  completedRouteIds: string[],
): { all: MapPoint[]; remaining: MapPoint[]; habitatOnly: boolean } {
  if (!dataset || !species) return { all: [], remaining: [], habitatOnly: false };
  const inArea = (p: MapPoint) => !area || pointInArea(area, p.x, p.y);
  const direct = dataset.points.filter((p) => p.chipoIds.includes(species.id) && inArea(p));
  if (direct.length > 0) {
    const remaining = direct.filter((p) => !completedRouteIds.includes(p.id));
    return { all: direct, remaining, habitatOnly: false };
  }
  const habAnchors = new Set(
    species.habitats.filter((h) => h.map === dataset.map.id).map((h) => h.anchor),
  );
  const habPoints = dataset.points.filter((p) => habAnchors.has(p.id) && inArea(p));
  return { all: habPoints, remaining: habPoints, habitatOnly: habPoints.length > 0 };
}
