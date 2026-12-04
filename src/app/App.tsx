import React, { useEffect, useMemo } from 'react';
import { register, unregisterAll } from '@tauri-apps/plugin-global-shortcut';
import { CheckCircle2, RotateCcw } from 'lucide-react';
import { atlasApi, isTauriRuntime } from '@/lib/ipc';
import {
  getChipoSpawns,
  isPointCompleted,
  resolveActiveArea,
  useAtlasStore,
} from '@/stores/atlasStore';
import {
  assetUrl,
  ENCOUNTER_META,
  pointEncounterKind,
  pointInArea,
  type MapPoint,
} from '@/types/atlas';
import { AtlasCanvas } from '@/components/map/AtlasCanvas';
import { TopLeftCommandCard } from '@/components/workstation/TopLeftCommandCard';
import { TopStatusBar } from '@/components/workstation/TopStatusBar';
import { ExploreRibbon } from '@/components/workstation/ExploreRibbon';
import { ChipoRibbon } from '@/components/workstation/ChipoRibbon';
import { SyncCalibrationRibbon } from '@/components/workstation/SyncCalibrationRibbon';
import { LightboxAndToasts, RecoveryModal } from '@/components/common/ModalsAndToasts';

export const App: React.FC = () => {
  const initialized = useAtlasStore((s) => s.initialized);
  const bootstrap = useAtlasStore((s) => s.bootstrap);
  const navSection = useAtlasStore((s) => s.navSection);
  const dataset = useAtlasStore((s) => s.dataset);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const enabledKinds = useAtlasStore((s) => s.enabledKinds);
  const guideNearest = useAtlasStore((s) => s.guideNearest);
  const onlyAerial = useAtlasStore((s) => s.onlyAerial);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const selectedPointId = useAtlasStore((s) => s.selectedPointId);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const chipoCatalog = useAtlasStore((s) => s.chipoCatalog);
  const selectedChipoId = useAtlasStore((s) => s.selectedChipoId);
  const selectedSpawnPointId = useAtlasStore((s) => s.selectedSpawnPointId);
  const chipoCompletedRoutes = useAtlasStore((s) => s.chipoCompletedRoutes);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const desktopMode = useAtlasStore((s) => s.desktopMode);
  const setDesktopModeState = useAtlasStore((s) => s.setDesktopModeState);
  const dockLayout = useAtlasStore((s) => s.dockLayout);
  const setDockLayout = useAtlasStore((s) => s.setDockLayout);
  const updateTelemetry = useAtlasStore((s) => s.updateTelemetry);
  const setAutomationEvent = useAtlasStore((s) => s.setAutomationEvent);
  const refreshChipoProgress = useAtlasStore((s) => s.refreshChipoProgress);
  const completePoint = useAtlasStore((s) => s.completePoint);
  const undoPoint = useAtlasStore((s) => s.undoPoint);
  const completeCurrentChipoSpawn = useAtlasStore((s) => s.completeCurrentChipoSpawn);
  const pushToast = useAtlasStore((s) => s.pushToast);

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  // Subscribe to real-time Rust events
  useEffect(() => {
    const cleanups: (() => void)[] = [];
    void atlasApi.onTelemetry((t) => updateTelemetry(t)).then((fn) => cleanups.push(fn));
    void atlasApi.onDockLayoutChanged((l) => setDockLayout(l)).then((fn) => cleanups.push(fn));
    void atlasApi
      .onDesktopModeChanged((m) => setDesktopModeState(m))
      .then((fn) => cleanups.push(fn));
    void atlasApi
      .onAutoComplete((ev) => {
        const st = useAtlasStore.getState();
        if (ev.mapId === st.currentMapId) {
          void st.loadMapProgressOnly();
        }
        pushToast({
          title: `自动完成 · ${ev.label}`,
          detail: ev.reason,
          tone: 'success',
          undoAction: async () => {
            await useAtlasStore.getState().undoPoint(true);
          },
        });
      })
      .then((fn) => cleanups.push(fn));
    void atlasApi
      .onLiveReward((ev) => {
        void refreshChipoProgress();
        pushToast({
          title: `实时星结更新 · ${ev.speciesName}`,
          detail: `剩余 ${ev.remaining} 次${ev.accountVerified ? '' : '（账号待核对）'}`,
          tone: 'success',
        });
      })
      .then((fn) => cleanups.push(fn));
    void atlasApi
      .onAutomationProgress((ev) => setAutomationEvent(ev))
      .then((fn) => cleanups.push(fn));

    return () => {
      for (const fn of cleanups) fn();
    };
  }, [
    updateTelemetry,
    setDockLayout,
    setDesktopModeState,
    refreshChipoProgress,
    setAutomationEvent,
    pushToast,
  ]);

  const activeArea = useMemo(
    () => resolveActiveArea(dataset, selectedAreaMode, telemetry),
    [dataset, selectedAreaMode, telemetry],
  );

  const selectedPoint = useMemo(
    () => dataset?.points.find((p) => p.id === selectedPointId) ?? null,
    [dataset, selectedPointId],
  );

  const selectedChipo = useMemo(
    () => chipoCatalog?.items.find((i) => i.id === selectedChipoId) ?? null,
    [chipoCatalog, selectedChipoId],
  );

  const isChipoMode = navSection === 'chipo' || navSection === 'favorites';

  // Compute nearest guided target (Encounter mode or Chipo Spawn mode)
  const guidedTarget: MapPoint | null = useMemo(() => {
    if (!dataset) return null;
    if (isChipoMode) {
      if (!selectedChipo) return null;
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
        if (picked) return picked;
      }
      const candidates = [...spawns.remaining].sort((a, b) => {
        const ca = a.conditionalChipos.includes(selectedChipo.id) ? 1 : 0;
        const cb = b.conditionalChipos.includes(selectedChipo.id) ? 1 : 0;
        if (ca !== cb) return ca - cb;
        if (telemetry.x != null && telemetry.y != null) {
          return (
            Math.hypot(a.x - telemetry.x, a.y - telemetry.y) -
            Math.hypot(b.x - telemetry.x, b.y - telemetry.y)
          );
        }
        return 0;
      });
      return candidates[0] ?? null;
    }

    if (!guideNearest) return null;
    const px = telemetry.x ?? dataset.map.width / 2;
    const py = telemetry.y ?? dataset.map.height / 2;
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
    return best;
  }, [
    dataset,
    isChipoMode,
    selectedChipo,
    navSection,
    chipoAllRegions,
    activeArea,
    chipoCompletedRoutes,
    selectedSpawnPointId,
    telemetry.x,
    telemetry.y,
    guideNearest,
    enabledKinds,
    pointProgress,
    onlyAerial,
  ]);

  // Global Hotkeys (F7 complete current target, Alt+M toggle Overlay/Main window)
  useEffect(() => {
    if (!isTauriRuntime() || !initialized) return;
    let disposed = false;

    const bind = async () => {
      try {
        await unregisterAll();
        if (disposed) return;
        await register('Alt+M', (ev) => {
          if (ev.state === 'Pressed') {
            void atlasApi.toggleMainWindowVisibility();
          }
        });
        if (guideHotkey && guideHotkey !== 'None' && guideHotkey !== 'disabled') {
          await register(guideHotkey, (ev) => {
            if (ev.state !== 'Pressed') return;
            const st = useAtlasStore.getState();
            if (st.navSection === 'chipo' || st.navSection === 'favorites') {
              if (guidedTarget) st.completeCurrentChipoSpawn(guidedTarget.id);
            } else {
              const target = selectedPoint ?? guidedTarget;
              if (target && pointEncounterKind(target)) {
                void st.completePoint(target, true);
              }
            }
          });
        }
      } catch {
        // Hotkey may already be held by another app
      }
    };

    void bind();
    return () => {
      disposed = true;
      void unregisterAll();
    };
  }, [initialized, guideHotkey, guidedTarget, selectedPoint]);

  // Sync HUD payload to independent transparent Overlay window
  useEffect(() => {
    if (desktopMode !== 'overlay' || !dataset) return;
    const inspectTarget = isChipoMode ? guidedTarget : selectedPoint ?? guidedTarget;
    const kind = inspectTarget ? pointEncounterKind(inspectTarget) : null;
    const dist =
      inspectTarget && telemetry.x != null && telemetry.y != null
        ? Math.round(Math.hypot(inspectTarget.x - telemetry.x, inspectTarget.y - telemetry.y))
        : null;

    void atlasApi.syncOverlayHud({
      mapName: dataset.map.name,
      areaName: activeArea?.name ?? null,
      trackingFresh: telemetry.isFresh,
      statusText: telemetry.statusText,
      targetName:
        isChipoMode && selectedChipo
          ? `${selectedChipo.name} 刷新点`
          : inspectTarget?.name ?? null,
      targetCategory: isChipoMode ? '奇波刷新点' : kind ? ENCOUNTER_META[kind].label : null,
      targetDistance: dist,
      targetLandmark: inspectTarget?.landmark ?? null,
      targetSceneImage: inspectTarget?.sceneImage ? assetUrl(inspectTarget.sceneImage) : null,
      hotkeyLabel: guideHotkey,
      toastMessage: null,
    });
  }, [
    desktopMode,
    dataset,
    activeArea,
    telemetry,
    isChipoMode,
    selectedChipo,
    selectedPoint,
    guidedTarget,
    guideHotkey,
  ]);

  const isDocked = dockLayout.docked;
  const topHeight = isDocked ? Math.max(220, dockLayout.topHeight) : 244;
  const leftWidth = isDocked ? Math.max(360, dockLayout.leftWidth) : 344;
  const activeTarget = isChipoMode ? guidedTarget : selectedPoint ?? guidedTarget;

  return (
    <div
      className="w-screen h-screen overflow-hidden grid bg-[var(--bg-canvas)] text-[var(--text-primary)]"
      style={{
        gridTemplateColumns: `${leftWidth}px minmax(0, 1fr)`,
        gridTemplateRows: `${topHeight}px minmax(0, 1fr)`,
      }}
    >
      {/* Top-Left: Classic Account + Navigation Command Card */}
      <TopLeftCommandCard />

      {/* Top-Right: Status Bar + Horizontal Function Ribbon & Always-Visible Scene Photo */}
      <section className="min-w-0 h-full astral-chrome border-b flex flex-col overflow-hidden">
        <TopStatusBar />
        {navSection === 'explore' && (
          <ExploreRibbon guidedTarget={guidedTarget} inspectedPoint={selectedPoint} />
        )}
        {navSection === 'chipo' && (
          <ChipoRibbon favoritesOnly={false} guidedSpawn={guidedTarget} />
        )}
        {navSection === 'favorites' && (
          <ChipoRibbon favoritesOnly={true} guidedSpawn={guidedTarget} />
        )}
        {navSection === 'scanner' && <SyncCalibrationRibbon />}
      </section>

      {/* Bottom-Left (or Full Bottom Width when Expanded): 100% Pure Unobstructed Map Canvas */}
      <main
        className={`relative min-w-0 min-h-0 overflow-hidden ${
          isDocked ? 'border-r border-[var(--border-subtle)]' : 'col-span-2'
        }`}
      >
        <AtlasCanvas guidedTarget={guidedTarget} inspectorOpen={false} />

        {/* Slim Bottom-Left Quick Action Bar (Zero obstruction over the map!) */}
        {activeTarget && (
          <div className="absolute left-3 bottom-3 z-20 astral-glass rounded-full px-3 py-1.5 flex items-center gap-2 max-w-[calc(100%-76px)]">
            <span className="text-xs font-semibold text-[var(--text-primary)] truncate max-w-[180px]">
              {isChipoMode && selectedChipo
                ? `${selectedChipo.name} · 刷新点`
                : activeTarget.name}
            </span>
            <button
              onClick={() => {
                if (isChipoMode) completeCurrentChipoSpawn(activeTarget.id);
                else if (pointEncounterKind(activeTarget)) void completePoint(activeTarget, true);
              }}
              className="h-6 px-2.5 rounded-full bg-gradient-to-r from-sky-500 to-teal-400 text-slate-950 font-bold text-[11px] flex items-center gap-1 shrink-0 cursor-pointer"
            >
              <CheckCircle2 className="w-3 h-3" />
              完成{guideHotkey && guideHotkey !== 'disabled' ? ` ${guideHotkey}` : ''}
            </button>
            {!isChipoMode && (
              <button
                onClick={() => void undoPoint(false)}
                title="撤销上次完成"
                className="w-6 h-6 rounded-full astral-subtle flex items-center justify-center shrink-0 cursor-pointer"
              >
                <RotateCcw className="w-3 h-3" />
              </button>
            )}
          </div>
        )}
      </main>

      {/* Bottom-Right: When docked, physically cut out via Win32 SetWindowRgn so 16:9 game shines through directly! */}
      {isDocked && <div className="pointer-events-none bg-transparent" />}

      <RecoveryModal />
      <LightboxAndToasts />
    </div>
  );
};
