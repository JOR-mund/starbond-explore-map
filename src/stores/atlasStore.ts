import { create } from 'zustand';
import { atlasApi, isTauriRuntime, resolveLocalFileSrc } from '@/lib/ipc';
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
  type EncounterKind,
  type ExplorationArea,
  type MapCatalogFile,
  type MapDataset,
  type MapPoint,
  type NavSection,
  type PointProgressRecord,
  type RecognitionState,
  type ScanRunSummary,
  type TrackingTelemetry,
  pointInArea,
  setAssetBaseUrl,
} from '@/types/atlas';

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
  ocrState: RecognitionState;
  scanRuns: ScanRunSummary[];
  guideHotkey: string;
  telemetry: TrackingTelemetry;
  autoRegion: boolean;

  // Explore filters
  selectedAreaMode: 'follow' | 'all' | number;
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
  setDockLayout: (layout: DockLayoutState) => void;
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
  setLightboxImage: (img: { src: string; title: string; subtitle?: string } | null) => void;
  requestMapFocus: (x: number, y: number) => void;
  pushToast: (toast: Omit<ToastNotice, 'id'>) => void;
  dismissToast: (id: string) => void;
  updateAccountLevels: (star: number | null, home: number | null) => Promise<void>;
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
};

export const useAtlasStore = create<AtlasState>((set, get) => ({
  initialized: false,
  loadingMap: false,
  theme: 'dark',
  desktopMode: 'standalone',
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
  ocrState: 'ready',
  scanRuns: [],
  guideHotkey: 'F7',
  telemetry: DEFAULT_TELEMETRY,
  autoRegion: true,

  selectedAreaMode: 'follow',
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
  lightboxImage: null,
  automation: null,
  toasts: [],
  mapFocusRequest: null,
  followPlayerSeq: 0,

  bootstrap: async () => {
    const data = await atlasApi.getBootstrapData();
    if (isTauriRuntime() && data.assetsRoot) {
      setAssetBaseUrl(resolveLocalFileSrc(data.assetsRoot));
    }
    const initialMap = data.maps.maps.find((m) => m.id === 'tc-100000')?.id ?? data.maps.maps[0]?.id ?? 'tc-100000';
    document.documentElement.classList.toggle('dark', data.theme !== 'light');
    set({
      initialized: true,
      maps: data.maps,
      chipoCatalog: data.chipoCatalog,
      areaRoster: data.areaRoster,
      account: data.account,
      ocrState: data.ocrState,
      desktopMode: data.desktopMode,
      dockLayout: data.dockLayout ?? get().dockLayout,
      scanRuns: data.scanRuns,
      telemetry: data.telemetry,
      guideHotkey: data.guideHotkey,
      theme: data.theme === 'light' ? 'light' : 'dark',
      currentMapId: initialMap,
    });
    await Promise.all([get().loadMap(initialMap, false), get().refreshChipoProgress(null)]);
  },

  loadMap: async (mapId: string, syncBackendTracking = true) => {
    set({ loadingMap: true, currentMapId: mapId, selectedPointId: null, selectedSpawnPointId: null });
    try {
      const bundle = await atlasApi.getMapBundle(mapId);
      const progMap: Record<string, PointProgressRecord> = {};
      for (const r of bundle.progress) {
        progMap[r.pointKey] = r;
      }
      set({
        dataset: bundle.dataset,
        pointProgress: progMap,
        customImages: bundle.customImages,
        loadingMap: false,
        selectedAreaMode: bundle.dataset.areas.length > 0 ? 'follow' : 'all',
      });
      if (syncBackendTracking) {
        await atlasApi.setTrackingConfig(get().telemetry.trackingActive, get().autoRegion, mapId);
      }
    } catch (err) {
      set({ loadingMap: false });
      get().pushToast({ title: '地图加载失败', detail: String(err), tone: 'error' });
    }
  },

  loadMapProgressOnly: async () => {
    const mapId = get().currentMapId;
    try {
      const bundle = await atlasApi.getMapBundle(mapId);
      const progMap: Record<string, PointProgressRecord> = {};
      for (const r of bundle.progress) {
        progMap[r.pointKey] = r;
      }
      set({
        pointProgress: progMap,
        customImages: bundle.customImages,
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
        set({ telemetry: tele });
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
    document.documentElement.classList.toggle('dark', next === 'dark');
    set({ theme: next });
    await atlasApi.saveSetting('theme', next);
  },

  setDesktopMode: async (mode) => {
    try {
      const applied = await atlasApi.setDesktopMode(mode);
      set({ desktopMode: applied });
      const labels: Record<DesktopMode, string> = {
        standalone: '展开全幅大地图模式',
        overlay: '悬浮 HUD 模式（Alt+M 呼出/收起大地图）',
        snap_dock: 'L 型并排停靠模式（左纯图 + 上功能区 + 右下 16:9 游戏）',
      };
      get().pushToast({ title: `已切换至${labels[applied]}`, tone: 'info' });
    } catch (err) {
      get().pushToast({ title: '切换桌面形态失败', detail: String(err), tone: 'warning' });
    }
  },

  setDesktopModeState: (mode) => set({ desktopMode: mode }),

  setDockLayout: (layout) => set({ dockLayout: layout }),

  setGuideHotkey: async (hotkey) => {
    set({ guideHotkey: hotkey });
    await atlasApi.saveSetting('guide_hotkey', hotkey);
    get().pushToast({
      title: hotkey === 'disabled' ? '已关闭引导快捷键' : `引导快捷键已更新为 ${hotkey}`,
      tone: 'info',
    });
  },

  setSelectedAreaMode: (mode) => set({ selectedAreaMode: mode }),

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
    const saved = await atlasApi.saveCustomScenePhoto(get().currentMapId, pointId, sourcePath);
    set((s) => ({ customImages: { ...s.customImages, [pointId]: saved } }));
    get().pushToast({ title: '已更新个人点位配图', tone: 'success' });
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
    set({ selectedChipoId: speciesId, selectedSpawnPointId: null });
    if (!speciesId) return;
    const sp = get().chipoCatalog?.items.find((i) => i.id === speciesId);
    if (!sp) return;
    const curMap = get().currentMapId;
    const ds = get().dataset;
    const hasHere =
      ds?.points.some((p) => p.chipoIds.includes(speciesId)) ||
      sp.habitats.some((h) => h.map === curMap);
    if (!hasHere) {
      const targetMap = sp.spawnRegions[0] ?? sp.regions[0];
      if (targetMap && targetMap !== curMap) {
        // View-only map switch: never wipe backend live tracking or fight autoRegion!
        await get().loadMap(targetMap, false);
      }
    }
    const st = get();
    const afterDs = st.dataset;
    if (!afterDs) return;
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
    const candidates = [...spawns.remaining].sort((a, b) => {
      const ca = a.conditionalChipos.includes(speciesId) ? 1 : 0;
      const cb = b.conditionalChipos.includes(speciesId) ? 1 : 0;
      if (ca !== cb) return ca - cb;
      if (st.telemetry.x != null && st.telemetry.y != null) {
        return (
          Math.hypot(a.x - st.telemetry.x, a.y - st.telemetry.y) -
          Math.hypot(b.x - st.telemetry.x, b.y - st.telemetry.y)
        );
      }
      return 0;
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
      set({ telemetry: tele });
      await atlasApi.setTrackingConfig(true, get().autoRegion, get().currentMapId);
      await atlasApi.triggerRelocate(null);
      set((s) => ({
        telemetry: { ...s.telemetry, trackingActive: true },
        followPlayerSeq: s.followPlayerSeq + 1,
      }));
      get().pushToast({ title: tele.gameStatus, detail: '已自动开启实时小地图定位', tone: 'success' });
    } catch (err) {
      get().pushToast({ title: '连接游戏失败', detail: String(err), tone: 'warning' });
    }
  },

  locatePlayerNow: async (forceRelocate = false) => {
    try {
      let tele = get().telemetry;
      if (!tele.connected) {
        tele = await atlasApi.connectGame();
        set({ telemetry: tele });
      }
      if (!tele.trackingActive) {
        await atlasApi.setTrackingConfig(true, get().autoRegion, tele.mapId ?? get().currentMapId);
        set((s) => ({ telemetry: { ...s.telemetry, trackingActive: true } }));
      }
      if (forceRelocate || !tele.isFresh || tele.x == null || tele.y == null) {
        await atlasApi.triggerRelocate(null);
      } else if (tele.mapId && tele.mapId !== get().currentMapId) {
        // Return map view to the player's actual region without wiping backend tracking
        await get().loadMap(tele.mapId, false);
      }
      set((s) => ({ followPlayerSeq: s.followPlayerSeq + 1 }));
    } catch (err) {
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
    const prev = get().telemetry;
    set({ telemetry: t });
    // Only auto-switch map when the player genuinely changed regions in-game (not while user inspects another map!)
    const regionChangedInGame =
      t.isFresh &&
      Boolean(t.mapId) &&
      t.mapId !== prev.mapId &&
      t.mapId !== get().currentMapId;
    if (regionChangedInGame && get().autoRegion && t.mapId) {
      void get().loadMap(t.mapId, false);
    }
    if (t.activeAccountHash && t.activeAccountHash !== prev.activeAccountHash) {
      void get().refreshChipoProgress();
      void get().loadMapProgressOnly();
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
      set({ calibrationOpen: false, calibrationLandmarks: [], pendingMiniLandmark: null });
      get().pushToast({
        title: `手动校准成功（拟合误差 ${err.toFixed(2)} px）`,
        tone: 'success',
      });
    } catch (e) {
      get().pushToast({ title: '校准失败', detail: String(e), tone: 'error' });
    }
  },

  setRecoveryModalOpen: (open) => set({ recoveryModalOpen: open }),
  setLightboxImage: (img) => set({ lightboxImage: img }),
  requestMapFocus: (x, y) =>
    set((s) => ({ mapFocusRequest: { x, y, seq: (s.mapFocusRequest?.seq ?? 0) + 1 } })),

  pushToast: (toast) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { ...toast, id }] }));
    window.setTimeout(() => {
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

export function resolveActiveArea(
  dataset: MapDataset | null,
  selectedAreaMode: 'follow' | 'all' | number,
  telemetry: TrackingTelemetry,
): ExplorationArea | null {
  if (!dataset || dataset.areas.length === 0 || selectedAreaMode === 'all') return null;
  if (typeof selectedAreaMode === 'number') {
    return dataset.areas.find((a) => a.id === selectedAreaMode) ?? null;
  }
  if (telemetry.isFresh && telemetry.x != null && telemetry.y != null) {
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
