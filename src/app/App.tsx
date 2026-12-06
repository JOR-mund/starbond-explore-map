import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { CheckCircle2, RotateCcw } from 'lucide-react';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { atlasApi } from '@/lib/ipc';
import {
  buildOverlayChipoQuickList,
  buildOverlayHudPayload,
  buildOverlayOverviewAreas,
  buildOverlayOverviewTeleports,
  DEFAULT_OVERLAY_ZOOM,
} from '@/lib/overlayPayload';
import {
  buildOverlayRoutePayload,
  buildOverlayRouteQuickList,
} from '@/lib/overlayRoutePayload';
import { createInitialRouteRuntimeState } from '@/lib/routeGuidance';
import {
  buildRouteSegmentTeleportHint,
  computeSmartTeleportHint,
} from '@/lib/teleportGuidance';
import {
  canQuickCompleteTarget,
  resolveActionableExploreTarget,
  resolveGuidedTarget,
} from '@/lib/targetSelection';
import {
  findAreaById,
  isPointCompleted,
  resolveActiveArea,
  useAtlasStore,
} from '@/stores/atlasStore';
import { useRouteStore } from '@/stores/routeStore';
import { useShinyStore } from '@/stores/shinyStore';
import {
  assetUrl,
  pointEncounterKind,
  pointInArea,
  type MapDataset,
  type MapPoint,
  type OverlayRoutePayload,
  type OverlayTeleportHint,
  type TrackingTelemetry,
} from '@/types/atlas';
import { AtlasCanvas } from '@/components/map/AtlasCanvas';
import { TopLeftCommandCard } from '@/components/workstation/TopLeftCommandCard';
import { TopStatusBar } from '@/components/workstation/TopStatusBar';
import { ExploreRibbon } from '@/components/workstation/ExploreRibbon';
import { ChipoRibbon } from '@/components/workstation/ChipoRibbon';
import { RouteGuideRibbon } from '@/components/workstation/RouteGuideRibbon';
import { SyncCalibrationRibbon } from '@/components/workstation/SyncCalibrationRibbon';
import { HotkeySettingsModal } from '@/components/common/HotkeySettingsModal';
import {
  LightboxAndToasts,
  ProgressDataModal,
  RecoveryModal,
} from '@/components/common/ModalsAndToasts';

export const App: React.FC = () => {
  const bootstrap = useAtlasStore((s) => s.bootstrap);
  const maps = useAtlasStore((s) => s.maps);
  const navSection = useAtlasStore((s) => s.navSection);
  const dataset = useAtlasStore((s) => s.dataset);
  const loadMap = useAtlasStore((s) => s.loadMap);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const customImages = useAtlasStore((s) => s.customImages);
  const enabledKinds = useAtlasStore((s) => s.enabledKinds);
  const guideNearest = useAtlasStore((s) => s.guideNearest);
  const onlyAerial = useAtlasStore((s) => s.onlyAerial);
  const activeAreaId = useAtlasStore((s) => s.activeAreaId);
  const selectedPointId = useAtlasStore((s) => s.selectedPointId);
  const activeAccountHash = useAtlasStore((s) => s.telemetry.activeAccountHash);
  const telemetryMapId = useAtlasStore((s) => s.telemetry.mapId);
  const telemetryIsFresh = useAtlasStore((s) => s.telemetry.isFresh);
  const overlayStatusText = useAtlasStore((s) =>
    s.desktopMode === 'overlay' ? s.telemetry.statusText : '',
  );
  const teleBucketX = useAtlasStore((s) => {
    const relevant =
      !s.telemetry.mapId ||
      s.dataset?.map.id === s.telemetry.mapId ||
      s.navSection === 'routes';
    if (!relevant || s.telemetry.x == null || !Number.isFinite(s.telemetry.x)) return null;
    return Math.round(s.telemetry.x / 16);
  });
  const teleBucketY = useAtlasStore((s) => {
    const relevant =
      !s.telemetry.mapId ||
      s.dataset?.map.id === s.telemetry.mapId ||
      s.navSection === 'routes';
    if (!relevant || s.telemetry.y == null || !Number.isFinite(s.telemetry.y)) return null;
    return Math.round(s.telemetry.y / 16);
  });
  const overlayPosBucketX = useAtlasStore((s) => {
    if (s.desktopMode !== 'overlay') return null;
    if (!s.dataset || s.telemetry.mapId !== s.dataset.map.id || s.telemetry.x == null) return null;
    return Math.floor(s.telemetry.x / 160);
  });
  const overlayPosBucketY = useAtlasStore((s) => {
    if (s.desktopMode !== 'overlay') return null;
    if (!s.dataset || s.telemetry.mapId !== s.dataset.map.id || s.telemetry.y == null) return null;
    return Math.floor(s.telemetry.y / 160);
  });
  const chipoCatalog = useAtlasStore((s) => s.chipoCatalog);
  const chipoProgress = useAtlasStore((s) => s.chipoProgress);
  const automation = useAtlasStore((s) => s.automation);
  const selectedChipoId = useAtlasStore((s) => s.selectedChipoId);
  const selectedSpawnPointId = useAtlasStore((s) => s.selectedSpawnPointId);
  const chipoCompletedRoutes = useAtlasStore((s) => s.chipoCompletedRoutes);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const toggleHotkey = useAtlasStore((s) => s.toggleHotkey);
  const desktopMode = useAtlasStore((s) => s.desktopMode);
  const setDesktopModeState = useAtlasStore((s) => s.setDesktopModeState);
  const setOverlayInteractiveState = useAtlasStore((s) => s.setOverlayInteractiveState);
  const dockLayout = useAtlasStore((s) => s.dockLayout);
  const setDockLayout = useAtlasStore((s) => s.setDockLayout);
  const updateTelemetry = useAtlasStore((s) => s.updateTelemetry);
  const setAutomationEvent = useAtlasStore((s) => s.setAutomationEvent);
  const refreshChipoProgress = useAtlasStore((s) => s.refreshChipoProgress);
  const completePoint = useAtlasStore((s) => s.completePoint);
  const undoPoint = useAtlasStore((s) => s.undoPoint);
  const completeCurrentChipoSpawn = useAtlasStore((s) => s.completeCurrentChipoSpawn);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const routeCatalog = useRouteStore((s) => s.catalog);
  const routeDetailsById = useRouteStore((s) => s.detailsById);
  const selectedRouteId = useRouteStore((s) => s.selectedRouteId);
  const routeProgressById = useRouteStore((s) => s.progressByRouteId);
  const routePhase = useRouteStore((s) => s.runtime?.phase ?? null);
  const routeActiveSegmentIndex = useRouteStore((s) => s.runtime?.activeSegmentIndex ?? null);
  const routeSegmentProgressPct = useRouteStore((s) =>
    s.runtime
      ? s.runtime.phase === 'finished'
        ? 100
        : Math.round(Math.max(0, Math.min(1, s.runtime.segmentProgress)) * 100)
      : null,
  );
  const showRadar100m = useRouteStore((s) => s.showRadar100m);
  const onlyUncompletedSegments = useRouteStore((s) => s.onlyUncompletedSegments);

  const activeShiny = useShinyStore((s) => s.activeSighting);
  const dismissedShinyId = useShinyStore((s) => s.dismissedSightingId);
  const shinyRadarEnabled = useShinyStore((s) => s.radarEnabled);
  const shinySoundEnabled = useShinyStore((s) => s.soundEnabled);

  const [overlayToast, setOverlayToast] = useState<string | null>(null);
  const overlayToastTimerRef = useRef<number | null>(null);
  const overlayZoomRef = useRef<number>(DEFAULT_OVERLAY_ZOOM);
  const prevAccountHashRef = useRef<string | null | undefined>(undefined);
  const hotkeyTargetRef = useRef<{
    guidedTarget: MapPoint | null;
    guidedChipoHabitatOnly: boolean;
    selectedPoint: MapPoint | null;
    pointProgress: typeof pointProgress;
  }>({
    guidedTarget: null,
    guidedChipoHabitatOnly: false,
    selectedPoint: null,
    pointProgress,
  });

  const flashOverlay = useCallback((msg: string) => {
    setOverlayToast(msg);
    if (overlayToastTimerRef.current !== null) {
      window.clearTimeout(overlayToastTimerRef.current);
    }
    overlayToastTimerRef.current = window.setTimeout(() => {
      setOverlayToast(null);
      overlayToastTimerRef.current = null;
    }, 2600);
  }, []);

  useEffect(() => {
    return () => {
      if (overlayToastTimerRef.current !== null) {
        window.clearTimeout(overlayToastTimerRef.current);
        overlayToastTimerRef.current = null;
      }
    };
  }, []);

  useEffect(() => {
    void bootstrap();
    void useRouteStore.getState().ensureLoaded();
    void useShinyStore.getState().initShinyRadar();
  }, [bootstrap]);

  // Refresh daily route progress whenever verified active account switches
  useEffect(() => {
    if (prevAccountHashRef.current === undefined) {
      prevAccountHashRef.current = activeAccountHash;
      return;
    }
    if (prevAccountHashRef.current !== activeAccountHash) {
      prevAccountHashRef.current = activeAccountHash;
      void useRouteStore.getState().refreshProgressForAccount();
    }
  }, [activeAccountHash]);

  // Invariant #3: Suppress automatic encounter completion while actively guiding a route
  useEffect(() => {
    const active = navSection === 'routes';
    useRouteStore.setState({ guidanceActive: active });
    void atlasApi.setRouteGuidanceActive(active).catch(() => {});
    return () => {
      if (active) {
        useRouteStore.setState({ guidanceActive: false });
        void atlasApi.setRouteGuidanceActive(false).catch(() => {});
      }
    };
  }, [navSection]);

  // Evaluate 3-state route guidance on live telemetry updates via Zustand subscription (zero App root re-render)
  useEffect(() => {
    if (navSection !== 'routes') return;
    const evaluate = (tele: TrackingTelemetry, ds: MapDataset | null) => {
      const res = useRouteStore.getState().applyTelemetry(tele, ds);
      if (res.toast) {
        pushToast({ title: res.toast, tone: res.completedSegmentId ? 'success' : 'info' });
        flashOverlay(res.toast);
      }
    };
    const initial = useAtlasStore.getState();
    evaluate(initial.telemetry, initial.dataset);
    let prevTele = initial.telemetry;
    return useAtlasStore.subscribe((state) => {
      if (state.telemetry === prevTele) return;
      prevTele = state.telemetry;
      evaluate(state.telemetry, state.dataset);
    });
  }, [navSection, pushToast, flashOverlay]);

  // Subscribe to real-time Rust events (including native global hotkeys)
  useEffect(() => {
    let disposed = false;
    const cleanups: (() => void)[] = [];
    const registerCleanup = (promise: Promise<() => void>) => {
      void promise.then((fn) => {
        if (disposed) {
          fn();
        } else {
          cleanups.push(fn);
        }
      });
    };
    registerCleanup(
      atlasApi.onTelemetry((t) => {
        if (disposed) return;
        updateTelemetry(t);
      }),
    );
    registerCleanup(
      atlasApi.onDockLayoutChanged((l) => {
        if (disposed) return;
        setDockLayout(l);
      }),
    );
    registerCleanup(
      atlasApi.onDesktopModeChanged((m) => {
        if (disposed) return;
        setDesktopModeState(m);
      }),
    );
    registerCleanup(
      atlasApi.onOverlayHudUpdate((payload) => {
        if (disposed) return;
        if (typeof payload.zoom === 'number' && Number.isFinite(payload.zoom) && payload.zoom > 0) {
          overlayZoomRef.current = payload.zoom;
        }
        if (useAtlasStore.getState().overlayInteractive !== payload.interactive) {
          setOverlayInteractiveState(payload.interactive);
        }
      }),
    );
    registerCleanup(
      atlasApi.onOverlayAction((action) => {
        if (disposed) return;
        const st = useAtlasStore.getState();
        switch (action.type) {
          case 'switch_explore':
            void st.activateExploreAutoLocate();
            break;
          case 'switch_route':
            st.setNavSection('routes');
            void useRouteStore
              .getState()
              .ensureLoaded()
              .then(async () => {
                if (disposed) return;
                const rs = useRouteStore.getState();
                const curDetail = rs.selectedRouteId ? rs.detailsById[rs.selectedRouteId] : null;
                if (curDetail && curDetail.mapId !== useAtlasStore.getState().currentMapId) {
                  await useAtlasStore.getState().loadMap(curDetail.mapId, false);
                }
              });
            break;
          case 'select_route':
            st.setNavSection('routes');
            void useRouteStore
              .getState()
              .ensureLoaded()
              .then(async () => {
                if (disposed) return;
                const detail = await useRouteStore.getState().selectRoute(action.routeId);
                if (disposed || !detail) return;
                if (detail.mapId !== useAtlasStore.getState().currentMapId) {
                  await useAtlasStore.getState().loadMap(detail.mapId, false);
                }
              });
            break;
          case 'step_route_segment':
            if (st.navSection !== 'routes') {
              st.setNavSection('routes');
            }
            useRouteStore.getState().stepSegment(action.delta);
            break;
          case 'toggle_encounter_kind':
            st.toggleEncounterKind(action.kind);
            break;
          case 'toggle_only_aerial':
            st.setOnlyAerial(!st.onlyAerial);
            break;
          case 'select_chipo':
            if (st.navSection !== 'chipo' && st.navSection !== 'favorites') {
              st.setNavSection('chipo');
            }
            void st.selectChipo(action.speciesId);
            break;
          case 'relocate':
            void st.locatePlayerNow(true);
            break;
          case 'start_catalog_scan':
            void atlasApi.startCatalogScan(null).catch((err) => {
              if (disposed) return;
              const detail = String(err);
              flashOverlay(`扫图鉴失败：${detail}`);
              useAtlasStore.getState().pushToast({
                title: '启动图鉴扫描失败',
                detail,
                tone: 'warning',
              });
            });
            break;
          case 'start_read_account':
            void atlasApi.startReadAccountInfo().catch((err) => {
              if (disposed) return;
              const detail = String(err);
              flashOverlay(`读账号失败：${detail}`);
              useAtlasStore.getState().pushToast({
                title: '读取账号信息失败',
                detail,
                tone: 'warning',
              });
            });
            break;
          case 'stop_automation':
            void atlasApi.stopAutomation();
            break;
          case 'toggle_main_window':
            void atlasApi.toggleMainWindowVisibility();
            break;
          case 'switch_desktop_mode':
            void st.setDesktopMode(action.mode).then(() => {
              if (disposed) return;
              if (action.mode !== 'overlay' && useAtlasStore.getState().desktopMode === 'overlay') {
                flashOverlay('切换模式失败，请确认游戏窗口已打开');
              }
            });
            break;
          case 'toggle_shiny_radar':
            void useShinyStore.getState().toggleRadarEnabled();
            break;
          case 'toggle_shiny_sound':
            useShinyStore.getState().toggleSoundEnabled();
            break;
        }
      }),
    );
    registerCleanup(
      atlasApi.onShinySightingUpdated((ev) => {
        if (disposed) return;
        const st = useAtlasStore.getState();
        const mapName =
          (ev.mapId ? st.maps?.maps.find((m) => m.id === ev.mapId)?.name : null) ??
          (ev.mapId && st.dataset?.map.id === ev.mapId ? st.dataset.map.name : null) ??
          st.dataset?.map.name ??
          ev.mapId ??
          '未知地图';
        let areaName: string | null = null;
        if (st.dataset && (!ev.mapId || st.dataset.map.id === ev.mapId)) {
          const cachedAreaName =
            findAreaById(st.dataset, st.activeAreaId)?.name ??
            resolveActiveArea(st.dataset, st.selectedAreaMode, st.telemetry)?.name ??
            null;
          if (
            ev.worldX != null &&
            ev.worldY != null &&
            Number.isFinite(ev.worldX) &&
            Number.isFinite(ev.worldY)
          ) {
            areaName =
              st.dataset.areas.find((a) => pointInArea(a, ev.worldX!, ev.worldY!))?.name ??
              cachedAreaName;
          } else {
            areaName = cachedAreaName;
          }
        }
        useShinyStore.getState().applySightingEvent(ev, {
          isGuidanceMode: st.navSection === 'routes',
          mapName,
          areaName,
        });
      }),
    );
    registerCleanup(
      atlasApi.onAutoComplete((ev) => {
        if (disposed) return;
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
      }),
    );
    registerCleanup(
      atlasApi.onLiveReward((ev) => {
        if (disposed) return;
        void refreshChipoProgress();
        pushToast({
          title: `实时星结更新 · ${ev.speciesName}`,
          detail: `剩余 ${ev.remaining} 次${ev.accountVerified ? '' : '（账号待核对）'}`,
          tone: 'success',
        });
      }),
    );
    registerCleanup(
      atlasApi.onAutomationProgress((ev) => {
        if (disposed) return;
        setAutomationEvent(ev);
        if (!ev.running && ev.error && useAtlasStore.getState().desktopMode === 'overlay') {
          flashOverlay(`扫描异常：${ev.error}`);
        }
      }),
    );
    registerCleanup(
      atlasApi.onHotkeyCompleteTarget((hotkey) => {
        if (disposed) return;
        const hotkeyDisplay = formatHotkeyDisplay(hotkey);
        const st = useAtlasStore.getState();
        const {
          guidedTarget: latestGuided,
          guidedChipoHabitatOnly: latestHabitatOnly,
          selectedPoint: latestSelected,
          pointProgress: latestProgress,
        } = hotkeyTargetRef.current;

        if (st.navSection === 'routes') {
          const rs = useRouteStore.getState();
          const detail = rs.selectedRouteId ? rs.detailsById[rs.selectedRouteId] : null;
          if (!detail || detail.segments.length === 0) {
            st.pushToast({
              title: `快捷键 ${hotkeyDisplay}：当前未选择可用路线`,
              tone: 'info',
            });
            return;
          }
          if (rs.runtime?.phase === 'finished') {
            const msg = `路线【${detail.name}】今日已全部完成`;
            st.pushToast({ title: msg, tone: 'success' });
            flashOverlay(msg);
            return;
          }
          if (detail.completionMode === 'interact_waypoints') {
            const sameRouteMap = st.telemetry.mapId === detail.mapId;
            const playerPos: [number, number] | null =
              sameRouteMap && st.telemetry.x != null && st.telemetry.y != null
                ? [st.telemetry.x, st.telemetry.y]
                : null;
            void rs.completeActiveEggPoint(st.dataset, playerPos).then((res) => {
              if (disposed || !res.toast) return;
              st.pushToast({ title: res.toast, tone: 'success' });
              flashOverlay(res.toast);
            });
          } else {
            const activeIdx = Math.max(
              0,
              Math.min(detail.segments.length - 1, rs.runtime?.activeSegmentIndex ?? 0),
            );
            const activeSeg = detail.segments[activeIdx];
            void rs.markSegmentCompleted(activeSeg.id, true).then(() => {
              if (disposed) return;
              const msg =
                useRouteStore.getState().runtime?.lastEventMessage ??
                `已完成第 ${activeSeg.index} 段`;
              st.pushToast({ title: msg, tone: 'success' });
              flashOverlay(msg);
            });
          }
          return;
        }

        if (st.navSection === 'chipo' || st.navSection === 'favorites') {
          if (latestGuided) {
            if (latestHabitatOnly) {
              st.pushToast({
                title: '该奇波为栖息地参考点，无固定刷新路线',
                tone: 'info',
              });
              flashOverlay('该奇波为栖息地参考点，无固定刷新路线');
            } else {
              st.completeCurrentChipoSpawn(latestGuided.id);
              flashOverlay(`已完成奇波点 · ${latestGuided.name}`);
            }
          } else {
            st.pushToast({
              title: `快捷键 ${hotkeyDisplay}：当前无待完成的奇波刷新点`,
              tone: 'info',
            });
          }
          return;
        }

        const target = resolveActionableExploreTarget(
          latestSelected,
          latestGuided,
          latestProgress,
        );
        if (target && pointEncounterKind(target)) {
          void st.completePoint(target, true);
          flashOverlay(`已完成 · ${target.name}`);
        } else {
          st.pushToast({
            title: `快捷键 ${hotkeyDisplay}：当前无待完成的指引奇遇点`,
            tone: 'info',
          });
        }
      }),
    );

    return () => {
      disposed = true;
      for (const fn of cleanups) fn();
    };
  }, [
    updateTelemetry,
    setDockLayout,
    setDesktopModeState,
    setOverlayInteractiveState,
    refreshChipoProgress,
    setAutomationEvent,
    pushToast,
    flashOverlay,
  ]);

  const activeArea = useMemo(
    () => findAreaById(dataset, activeAreaId),
    [dataset, activeAreaId],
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
  const isRouteMode = navSection === 'routes';

  const activeRouteDetail = selectedRouteId ? (routeDetailsById[selectedRouteId] ?? null) : null;
  const activeRouteProgress = selectedRouteId ? routeProgressById[selectedRouteId] : undefined;

  // Stage 1: Heavy route geometry & RDP simplification (ZERO dependency on 1% segmentProgress ticks!)
  const baseRoutePayload = useMemo<OverlayRoutePayload | null>(() => {
    if (!isRouteMode || !activeRouteDetail) return null;
    const fallbackRuntime =
      routePhase === null || routeActiveSegmentIndex === null
        ? createInitialRouteRuntimeState(
            activeRouteDetail,
            new Set(activeRouteProgress?.completedSegmentIds ?? []),
            activeRouteProgress?.activeSegmentIndex ?? 0,
          )
        : null;
    const effectivePhase = routePhase ?? fallbackRuntime!.phase;
    const effectiveSegIdx = routeActiveSegmentIndex ?? fallbackRuntime!.activeSegmentIndex;
    return buildOverlayRoutePayload({
      route: activeRouteDetail,
      completedSegmentIds: activeRouteProgress?.completedSegmentIds ?? [],
      completedPointIds: activeRouteProgress?.completedPointIds ?? [],
      runtime: {
        phase: effectivePhase,
        activeSegmentIndex: effectiveSegIdx,
        segmentProgress: effectivePhase === 'finished' ? 1 : 0,
        highWaterProgress: effectivePhase === 'finished' ? 1 : 0,
        lastEventMessage: null,
      },
      showRadar100m,
    });
  }, [
    isRouteMode,
    activeRouteDetail,
    activeRouteProgress?.completedSegmentIds,
    activeRouteProgress?.completedPointIds,
    activeRouteProgress?.activeSegmentIndex,
    routePhase,
    routeActiveSegmentIndex,
    showRadar100m,
  ]);

  // Stage 2: O(1) progress percentage update without re-running recursive RDP on otherSegments
  const activeRoutePayload = useMemo<OverlayRoutePayload | null>(() => {
    if (!baseRoutePayload) return null;
    const pct =
      baseRoutePayload.phase === 'finished'
        ? 100
        : (routeSegmentProgressPct ?? baseRoutePayload.segmentProgressPct);
    if (baseRoutePayload.segmentProgressPct === pct) return baseRoutePayload;
    return {
      ...baseRoutePayload,
      segmentProgressPct: pct,
    };
  }, [baseRoutePayload, routeSegmentProgressPct]);

  const routeQuickList = useMemo(
    () =>
      desktopMode === 'overlay'
        ? buildOverlayRouteQuickList({
            catalog: routeCatalog,
            progressByRouteId: routeProgressById,
            currentMapId: dataset?.map.id ?? null,
          })
        : [],
    [desktopMode, routeCatalog, routeProgressById, dataset?.map.id],
  );

  const overlayChipoQuickList = useMemo(
    () =>
      desktopMode === 'overlay'
        ? buildOverlayChipoQuickList(chipoCatalog, chipoProgress, dataset)
        : [],
    [desktopMode, chipoCatalog, chipoProgress, dataset],
  );
  const overlayChipoPortraitSheet = useMemo(
    () => (desktopMode === 'overlay' && chipoCatalog ? assetUrl(chipoCatalog.spriteSheet) : null),
    [desktopMode, chipoCatalog],
  );
  const overlayOverviewAreas = useMemo(
    () => (desktopMode === 'overlay' && dataset ? buildOverlayOverviewAreas(dataset) : []),
    [desktopMode, dataset],
  );
  const overlayOverviewTeleports = useMemo(
    () => (desktopMode === 'overlay' && dataset ? buildOverlayOverviewTeleports(dataset) : []),
    [desktopMode, dataset],
  );

  const sameMapTelemetry = Boolean(dataset && telemetryMapId === dataset.map.id);

  // Quantize telemetry coordinates to 16 world-unit buckets (~4-5m) for heavy point-table
  // nearest-target & teleport-threshold memos so 90ms micro-jitter never triggers 12k-point rescans.
  // Live player cursor, route progression (`applyTelemetry`), and subregion detection stay full precision.
  const teleCoordRelevant =
    sameMapTelemetry ||
    !telemetryMapId ||
    Boolean(isRouteMode && activeRouteDetail && telemetryMapId === activeRouteDetail.mapId);
  const quantizedTelemetry = useMemo(
    () => ({
      mapId: telemetryMapId,
      isFresh: telemetryIsFresh,
      x: teleCoordRelevant && teleBucketX != null ? teleBucketX * 16 : null,
      y: teleCoordRelevant && teleBucketY != null ? teleBucketY * 16 : null,
    }),
    [telemetryMapId, telemetryIsFresh, teleCoordRelevant, teleBucketX, teleBucketY],
  );

  const routeActiveTarget = useMemo<MapPoint | null>(() => {
    if (
      !isRouteMode ||
      !activeRouteDetail ||
      !baseRoutePayload ||
      !dataset ||
      activeRouteDetail.mapId !== dataset.map.id ||
      baseRoutePayload.targetPointIds.length === 0
    ) {
      return null;
    }
    const targetIdSet = new Set(baseRoutePayload.targetPointIds);
    const candidates = dataset.points.filter((p) => targetIdSet.has(p.id));
    if (candidates.length === 0) return null;
    if (sameMapTelemetry && quantizedTelemetry.x != null && quantizedTelemetry.y != null) {
      const px = quantizedTelemetry.x;
      const py = quantizedTelemetry.y;
      candidates.sort((a, b) => Math.hypot(a.x - px, a.y - py) - Math.hypot(b.x - px, b.y - py));
    }
    return candidates[0];
  }, [
    isRouteMode,
    activeRouteDetail,
    baseRoutePayload,
    dataset,
    sameMapTelemetry,
    quantizedTelemetry.x,
    quantizedTelemetry.y,
  ]);

  // Compute nearest guided target (Encounter mode, Chipo Spawn mode, or Route egg waypoint)
  const { guidedTarget, guidedChipoHabitatOnly } = useMemo(() => {
    if (isRouteMode) {
      return { guidedTarget: routeActiveTarget, guidedChipoHabitatOnly: false };
    }
    return resolveGuidedTarget({
      dataset,
      isChipoMode,
      navSection,
      selectedChipo,
      chipoAllRegions,
      activeArea,
      chipoCompletedRoutes,
      selectedSpawnPointId,
      telemetry: quantizedTelemetry,
      guideNearest,
      enabledKinds,
      pointProgress,
      onlyAerial,
    });
  }, [
    isRouteMode,
    routeActiveTarget,
    dataset,
    isChipoMode,
    selectedChipo,
    navSection,
    chipoAllRegions,
    activeArea,
    chipoCompletedRoutes,
    selectedSpawnPointId,
    quantizedTelemetry.mapId,
    quantizedTelemetry.x,
    quantizedTelemetry.y,
    guideNearest,
    enabledKinds,
    pointProgress,
    onlyAerial,
  ]);

  // Keep latest target ref synchronized for native Rust global hotkeys without re-registering shortcuts
  hotkeyTargetRef.current = {
    guidedTarget,
    guidedChipoHabitatOnly,
    selectedPoint,
    pointProgress,
  };

  // Actionable target for Overlay HUD, F7 hotkey, and bottom quick-complete bar:
  // ExploreRibbon still inspects `selectedPoint` directly, while actionable flows ignore teleports / completed points.
  const activeTarget = isRouteMode
    ? routeActiveTarget
    : isChipoMode
      ? guidedTarget
      : resolveActionableExploreTarget(selectedPoint, guidedTarget, pointProgress);
  const canQuickComplete = isRouteMode
    ? false
    : canQuickCompleteTarget({
        isChipoMode,
        activeTarget,
        guidedChipoHabitatOnly,
        pointProgress,
      });

  // Unified smart & route teleport guidance hint
  const teleportHint = useMemo<OverlayTeleportHint | null>(() => {
    if (isRouteMode) {
      if (!activeRouteDetail || !baseRoutePayload || baseRoutePayload.phase !== 'need_teleport') {
        return null;
      }
      const seg = activeRouteDetail.segments[baseRoutePayload.activeSegmentIndex];
      if (!seg) return null;
      const targetMapName =
        maps?.maps.find((m) => m.id === activeRouteDetail.mapId)?.name ??
        (dataset?.map.id === activeRouteDetail.mapId ? dataset.map.name : activeRouteDetail.mapId);
      return buildRouteSegmentTeleportHint({
        route: activeRouteDetail,
        segment: seg,
        targetMapName,
        dataset: dataset?.map.id === activeRouteDetail.mapId ? dataset : null,
        telemetry: quantizedTelemetry,
      });
    }

    if (
      (navSection === 'explore' || navSection === 'chipo' || navSection === 'favorites') &&
      dataset &&
      activeTarget
    ) {
      return computeSmartTeleportHint({
        targetPos: [activeTarget.x, activeTarget.y],
        targetMapId: dataset.map.id,
        targetMapName: dataset.map.name,
        dataset,
        telemetry: quantizedTelemetry,
      });
    }

    return null;
  }, [
    isRouteMode,
    activeRouteDetail,
    baseRoutePayload,
    maps,
    dataset,
    navSection,
    activeTarget,
    quantizedTelemetry,
  ]);

  const handleLocateTeleport = useCallback(() => {
    if (!teleportHint) return;
    const focusPos =
      teleportHint.facilityPos ?? teleportHint.landingPos ?? teleportHint.entryLineTo;
    if (
      teleportHint.targetMapId &&
      teleportHint.targetMapId !== useAtlasStore.getState().currentMapId
    ) {
      void loadMap(teleportHint.targetMapId, false).then(() => {
        if (focusPos) {
          useAtlasStore.getState().requestMapFocus(focusPos[0], focusPos[1]);
        }
      });
    } else if (focusPos) {
      requestMapFocus(focusPos[0], focusPos[1]);
    }
  }, [teleportHint, loadMap, requestMapFocus]);

  const handleSelectRouteSegment = useCallback((index: number) => {
    useRouteStore.getState().selectSegment(index);
  }, []);

  const handleLocateShiny = useCallback(() => {
    const sighting = useShinyStore.getState().activeSighting;
    if (!sighting || sighting.worldX == null || sighting.worldY == null) return;
    const wx = sighting.worldX;
    const wy = sighting.worldY;
    if (sighting.mapId && sighting.mapId !== useAtlasStore.getState().currentMapId) {
      void loadMap(sighting.mapId, false).then(() => {
        useAtlasStore.getState().requestMapFocus(wx, wy);
      });
    } else {
      requestMapFocus(wx, wy);
    }
  }, [loadMap, requestMapFocus]);

  const handleToggleShinySound = useCallback(() => {
    useShinyStore.getState().toggleSoundEnabled();
  }, []);

  const handleDismissShinyBanner = useCallback(() => {
    useShinyStore.getState().dismissBanner();
  }, []);

  // Guard map alignment so foreign-map route geometry is never drawn on the wrong map canvas
  const overlayRoutePayload = useMemo<OverlayRoutePayload | null>(() => {
    if (!activeRoutePayload || !activeRouteDetail || !dataset) return null;
    if (activeRouteDetail.mapId === dataset.map.id) return activeRoutePayload;
    return {
      ...activeRoutePayload,
      currentPoints: [],
      otherSegments: [],
      targetPointIds: [],
    };
  }, [activeRoutePayload, activeRouteDetail, dataset]);

  const canvasActiveRoute =
    isRouteMode && activeRouteDetail && dataset && activeRouteDetail.mapId === dataset.map.id
      ? activeRoutePayload
      : null;
  const canvasTeleportHint =
    teleportHint && dataset && teleportHint.targetMapId === dataset.map.id ? teleportHint : null;

  // Latest route, teleport & shiny refs so sync effects stay free of 90ms telemetry churn
  const overlayRouteRef = useRef(overlayRoutePayload);
  overlayRouteRef.current = overlayRoutePayload;
  const teleportHintRef = useRef(teleportHint);
  teleportHintRef.current = teleportHint;
  const activeShinyRef = useRef(activeShiny);
  activeShinyRef.current = activeShiny;

  const overlayRouteSyncKey = overlayRoutePayload
    ? `${overlayRoutePayload.routeId}|${overlayRoutePayload.phase}|${overlayRoutePayload.activeSegmentIndex}|${overlayRoutePayload.completedCount}|${Math.floor(overlayRoutePayload.segmentProgressPct / 2)}|${overlayRoutePayload.showRadar100m}|${overlayRoutePayload.targetPointIds.length}`
    : '';
  const teleportHintSyncKey = teleportHint
    ? `${teleportHint.reason}|${teleportHint.targetMapId}|${teleportHint.teleportId ?? ''}|${teleportHint.isCrossMap}`
    : '';
  // Overlay window receives live shiny coords directly via `shiny-sighting-updated` Tauri events
  const shinySyncKey = `${shinyRadarEnabled ? 1 : 0}|${shinySoundEnabled ? 1 : 0}|${
    activeShiny?.active ? `${activeShiny.id}|1` : '0'
  }`;

  // Sync HUD payload ONLY while in Overlay mode (zero non-overlay 71KB pre-warm overhead;
  // switching into Overlay mode triggers this effect immediately in <5ms)
  useEffect(() => {
    if (desktopMode !== 'overlay' || !dataset) return;
    const st = useAtlasStore.getState();
    const basePayload = buildOverlayHudPayload({
      dataset,
      pointProgress,
      customImages,
      telemetry: st.telemetry,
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
      hotkeyLabel: isHotkeyEnabled(guideHotkey) ? guideHotkey : 'disabled',
      toggleHotkeyLabel: isHotkeyEnabled(toggleHotkey) ? toggleHotkey : 'disabled',
      toastMessage: overlayToast,
      interactive: st.overlayInteractive,
      zoom: overlayZoomRef.current,
      chipoCatalog: null,
      chipoProgress,
      automation,
      activeRoute: overlayRouteRef.current,
      teleportHint: teleportHintRef.current,
      routeQuickList,
      activeShiny: activeShinyRef.current,
      shinyRadarEnabled,
      shinySoundEnabled,
    });
    void atlasApi.syncOverlayHud({
      ...basePayload,
      chipoPortraitSheet: overlayChipoPortraitSheet,
      chipoQuickList: overlayChipoQuickList,
      overviewAreas: overlayOverviewAreas,
      overviewTeleports: overlayOverviewTeleports,
    });
  }, [
    desktopMode,
    dataset,
    pointProgress,
    customImages,
    activeArea,
    telemetryMapId,
    telemetryIsFresh,
    overlayStatusText,
    overlayPosBucketX,
    overlayPosBucketY,
    isChipoMode,
    isRouteMode,
    navSection,
    enabledKinds,
    onlyAerial,
    selectedChipo,
    chipoAllRegions,
    chipoCompletedRoutes,
    activeTarget,
    guideHotkey,
    toggleHotkey,
    overlayToast,
    overlayChipoPortraitSheet,
    overlayChipoQuickList,
    overlayOverviewAreas,
    overlayOverviewTeleports,
    chipoProgress,
    automation,
    overlayRouteSyncKey,
    teleportHintSyncKey,
    routeQuickList,
    shinySyncKey,
  ]);

  const isDocked = dockLayout.docked;
  const topHeight = isDocked ? Math.max(220, dockLayout.topHeight) : 244;
  const leftWidth = isDocked ? Math.max(360, dockLayout.leftWidth) : 344;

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
          <ExploreRibbon
            guidedTarget={guidedTarget}
            inspectedPoint={selectedPoint}
            teleportHint={teleportHint}
            onLocateTeleport={handleLocateTeleport}
          />
        )}
        {navSection === 'chipo' && (
          <ChipoRibbon
            favoritesOnly={false}
            guidedSpawn={guidedTarget}
            teleportHint={teleportHint}
            onLocateTeleport={handleLocateTeleport}
          />
        )}
        {navSection === 'routes' && (
          <RouteGuideRibbon
            teleportHint={teleportHint}
            onLocateTeleport={handleLocateTeleport}
            onFlashOverlay={flashOverlay}
          />
        )}
        {navSection === 'favorites' && (
          <ChipoRibbon
            favoritesOnly={true}
            guidedSpawn={guidedTarget}
            teleportHint={teleportHint}
            onLocateTeleport={handleLocateTeleport}
          />
        )}
        {navSection === 'scanner' && <SyncCalibrationRibbon />}
      </section>

      {/* Bottom-Left (or Full Bottom Width when Expanded): 100% Pure Unobstructed Map Canvas */}
      <main
        className={`relative min-w-0 min-h-0 overflow-hidden ${
          isDocked ? 'border-r border-[var(--border-subtle)]' : 'col-span-2'
        }`}
      >
        <AtlasCanvas
          guidedTarget={guidedTarget}
          inspectorOpen={false}
          activeRoute={canvasActiveRoute}
          teleportHint={canvasTeleportHint}
          onlyUncompletedSegments={onlyUncompletedSegments}
          onSelectRouteSegment={handleSelectRouteSegment}
          activeShiny={activeShiny}
          shinyBannerVisible={Boolean(activeShiny?.active && dismissedShinyId !== activeShiny.id)}
          shinySoundEnabled={shinySoundEnabled}
          onLocateShiny={handleLocateShiny}
          onToggleShinySound={handleToggleShinySound}
          onDismissShinyBanner={handleDismissShinyBanner}
        />

        {/* Slim Bottom-Left Quick Action Bar (Zero obstruction over the map!) */}
        {activeTarget && canQuickComplete && (
          <div className="absolute left-3 bottom-3 z-20 astral-glass rounded-full px-3 py-1.5 flex items-center gap-2 max-w-[calc(100%-76px)]">
            <span className="text-xs font-semibold text-[var(--text-primary)] truncate max-w-[180px]">
              {isChipoMode && selectedChipo
                ? `${selectedChipo.name} · 刷新点`
                : activeTarget.name}
            </span>
            <button
              onClick={() => {
                if (isChipoMode) {
                  if (guidedChipoHabitatOnly) {
                    pushToast({
                      title: '该奇波为栖息地参考点，无固定刷新路线',
                      tone: 'info',
                    });
                    return;
                  }
                  completeCurrentChipoSpawn(activeTarget.id);
                } else if (
                  pointEncounterKind(activeTarget) &&
                  !isPointCompleted(activeTarget, pointProgress)
                ) {
                  void completePoint(activeTarget, true);
                }
              }}
              className="h-6 px-2.5 rounded-full bg-gradient-to-r from-sky-500 to-teal-400 text-slate-950 font-bold text-[11px] flex items-center gap-1 shrink-0 cursor-pointer"
            >
              <CheckCircle2 className="w-3 h-3" />
              完成{isHotkeyEnabled(guideHotkey) ? ` ${formatHotkeyDisplay(guideHotkey)}` : ''}
            </button>
            {!isChipoMode && (
              <button
                onClick={() => void undoPoint()}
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

      <HotkeySettingsModal />
      <RecoveryModal />
      <ProgressDataModal />
      <LightboxAndToasts />
    </div>
  );
};
