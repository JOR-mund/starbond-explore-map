import React, { useCallback, useEffect, useRef, useState } from 'react';
import ReactDOM from 'react-dom/client';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Compass,
  LocateFixed,
  MapPin,
  Navigation,
  Route,
  ScanLine,
  SlidersHorizontal,
  Sparkles,
  Square,
} from 'lucide-react';
import {
  OverlayActionPanels,
  type ChosenOverlayFunc,
} from '@/components/map/OverlayActionPanels';
import { OverlayChipoPager } from '@/components/map/OverlayChipoPager';
import { OverlayMiniMap } from '@/components/map/OverlayMiniMap';
import { APP_VERSION } from '@/lib/appVersion';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { atlasApi, isTauriRuntime } from '@/lib/ipc';
import {
  computeOverlayDistance,
  DEFAULT_OVERLAY_ZOOM,
  loadPreviewOverlayContext,
  PREVIEW_DEFAULT_ENABLED_KINDS,
  rebuildPreviewOverlayHud,
  resolveOverlayTelemetry,
  type OverlayLiveTelemetrySlice,
  type PreviewOverlayContext,
} from '@/lib/overlayPayload';
import {
  buildOverlayRoutePayload,
  buildOverlayRouteQuickList,
} from '@/lib/overlayRoutePayload';
import { buildRouteSegmentTeleportHint } from '@/lib/teleportGuidance';
import type {
  AutomationProgressEvent,
  EncounterKind,
  OverlayAction,
  OverlayHudPayload,
  OverlayRoutePayload,
  OverlayTeleportHint,
  PresetRouteDetail,
  ShinySightingEvent,
  TrackingTelemetry,
} from '@/types/atlas';
import '@/styles/globals.css';

interface PreviewSimState {
  mode: 'explore' | 'chipo' | 'route';
  enabledKinds: Record<EncounterKind, boolean>;
  onlyAerial: boolean;
  selectedChipoId: string | null;
  selectedRouteId: string | null;
  routeSegmentIndex: number;
  interactive: boolean;
  zoom: number;
  automation: AutomationProgressEvent | null;
  shinyRadarEnabled: boolean;
  shinySoundEnabled: boolean;
}

const OverlayHud: React.FC = () => {
  const [hud, setHud] = useState<OverlayHudPayload | null>(null);
  const hudRef = useRef<OverlayHudPayload | null>(null);
  hudRef.current = hud;
  const [isOverlayActive, setIsOverlayActive] = useState<boolean>(() => !isTauriRuntime());
  const isOverlayActiveRef = useRef<boolean>(!isTauriRuntime());
  const [zoom, setZoom] = useState<number>(DEFAULT_OVERLAY_ZOOM);
  const [liveTele, setLiveTele] = useState<OverlayLiveTelemetrySlice | null>(null);
  const liveTeleRef = useRef<OverlayLiveTelemetrySlice | null>(null);
  const miniMapWakeRef = useRef<(() => void) | null>(null);
  const lastTeleUiRef = useRef<{
    mapId: string | null;
    effectiveFresh: boolean;
    effectiveStatus: string;
    liveDistance: number | null;
  } | null>(null);
  const [liveShinyEvent, setLiveShinyEvent] = useState<ShinySightingEvent | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [chosenFunc, setChosenFunc] = useState<ChosenOverlayFunc>('none');
  const [localToast, setLocalToast] = useState<string | null>(null);

  const zoomSyncTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const lastWheelZoomAtRef = useRef<number>(0);
  const prevHudModeRef = useRef<'explore' | 'chipo' | 'route' | null>(null);
  const previewCtxRef = useRef<Omit<PreviewOverlayContext, 'hud'> | null>(null);
  const previewSimRef = useRef<PreviewSimState>({
    mode: 'explore',
    enabledKinds: { ...PREVIEW_DEFAULT_ENABLED_KINDS },
    onlyAerial: false,
    selectedChipoId: null,
    selectedRouteId: null,
    routeSegmentIndex: 0,
    interactive: true,
    zoom: 0.55,
    automation: null,
    shinyRadarEnabled: true,
    shinySoundEnabled: false,
  });

  const flashLocalToast = useCallback((msg: string) => {
    setLocalToast(msg);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setLocalToast(null);
      toastTimerRef.current = null;
    }, 2000);
  }, []);

  useEffect(() => {
    let active = true;
    let receivedLiveHud = false;
    let receivedDesktopMode = false;
    let hudUpdateSeq = 0;
    let shinyEventSeq = 0;
    const cleanups: (() => void)[] = [];

    const registerCleanup = (fn: () => void) => {
      if (!active) {
        fn();
      } else {
        cleanups.push(fn);
      }
    };

    const hydrateActiveShiny = async () => {
      if (!isTauriRuntime()) return;
      const seqAtStart = shinyEventSeq;
      try {
        const state = await atlasApi.getShinyRadarState();
        if (!active || !isOverlayActiveRef.current || shinyEventSeq !== seqAtStart) {
          return;
        }
        setLiveShinyEvent(
          state.enabled && state.activeSighting?.active ? state.activeSighting : null,
        );
      } catch {
        // Keep existing state if radar query is transiently unavailable
      }
    };

    const hydrateOverlayHudIfNeeded = async () => {
      if (!isTauriRuntime()) return;
      const seqAtStart = hudUpdateSeq;
      try {
        const initial = await atlasApi.getOverlayHud();
        if (
          !active ||
          !isOverlayActiveRef.current ||
          hudUpdateSeq !== seqAtStart ||
          !initial ||
          !initial.mapId ||
          initial.mapWidth <= 0 ||
          initial.mapHeight <= 0
        ) {
          return;
        }
        setHud(initial);
        if (typeof initial.zoom === 'number' && Number.isFinite(initial.zoom) && initial.zoom > 0) {
          setZoom(initial.zoom);
        }
      } catch {
        // Ignore transient IPC error; live overlay-hud-update events will populate state
      }
    };

    const desktopModeListenPromise = atlasApi.onDesktopModeChanged((mode) => {
      if (!active) return;
      receivedDesktopMode = true;
      const nextActive = mode === 'overlay';
      isOverlayActiveRef.current = nextActive;
      setIsOverlayActive(nextActive);
      if (!nextActive) {
        receivedLiveHud = false;
        hudUpdateSeq += 1;
        hudRef.current = null;
        liveTeleRef.current = null;
        lastTeleUiRef.current = null;
        setHud(null);
        setLiveTele(null);
        setLiveShinyEvent(null);
        setMenuOpen(false);
      } else {
        void hydrateActiveShiny();
        if (!hudRef.current) {
          void hydrateOverlayHudIfNeeded();
        }
      }
    });
    void desktopModeListenPromise.then(registerCleanup);

    const hudListenPromise = atlasApi.onOverlayHudUpdate((payload) => {
      if (!active) return;
      receivedLiveHud = true;
      hudUpdateSeq += 1;
      setHud(payload);
      if (
        Date.now() - lastWheelZoomAtRef.current > 350 &&
        typeof payload.zoom === 'number' &&
        Number.isFinite(payload.zoom) &&
        payload.zoom > 0
      ) {
        setZoom(payload.zoom);
      }
    });
    void hudListenPromise.then(registerCleanup);

    // Subscribe directly to 90ms Rust telemetry so floating mini-map gets 60fps smooth Canvas motion
    // via liveTeleRef while OverlayHud React DOM only re-renders on fresh/status/mapId/integer-distance changes
    void atlasApi
      .onTelemetry((t: TrackingTelemetry) => {
        if (!active || !isOverlayActiveRef.current) return;
        const prevSlice = liveTeleRef.current;
        if (
          prevSlice &&
          prevSlice.mapId === t.mapId &&
          Object.is(prevSlice.x, t.x) &&
          Object.is(prevSlice.y, t.y) &&
          Object.is(prevSlice.heading, t.heading) &&
          prevSlice.isFresh === t.isFresh &&
          prevSlice.statusText === t.statusText
        ) {
          return;
        }
        const nextSlice: OverlayLiveTelemetrySlice = {
          mapId: t.mapId,
          x: t.x,
          y: t.y,
          heading: t.heading,
          isFresh: t.isFresh,
          statusText: t.statusText,
        };
        liveTeleRef.current = nextSlice;
        miniMapWakeRef.current?.();

        const curHud = hudRef.current;
        const nextEff = curHud ? resolveOverlayTelemetry(curHud, nextSlice) : null;
        const nextFresh = nextEff ? nextEff.trackingFresh : nextSlice.isFresh;
        const nextStatus = nextEff ? nextEff.statusText : nextSlice.statusText;
        const nextDist =
          curHud && nextEff
            ? computeOverlayDistance(nextEff.playerX, nextEff.playerY, curHud.targetX, curHud.targetY)
            : null;
        const prevUi = lastTeleUiRef.current;
        if (
          !prevUi ||
          prevUi.mapId !== nextSlice.mapId ||
          prevUi.effectiveFresh !== nextFresh ||
          prevUi.effectiveStatus !== nextStatus ||
          prevUi.liveDistance !== nextDist
        ) {
          lastTeleUiRef.current = {
            mapId: nextSlice.mapId,
            effectiveFresh: nextFresh,
            effectiveStatus: nextStatus,
            liveDistance: nextDist,
          };
          setLiveTele(nextSlice);
        }
      })
      .then(registerCleanup);

    // Subscribe directly to shiny sightings while overlay is active so banner & beacon appear with zero IPC lag
    const shinyListenPromise = atlasApi.onShinySightingUpdated((ev: ShinySightingEvent) => {
      if (!active || !isOverlayActiveRef.current) return;
      shinyEventSeq += 1;
      setLiveShinyEvent(ev);
    });
    void shinyListenPromise.then(registerCleanup);

    const init = async () => {
      // Wait for HUD, desktop-mode & shiny listener registration FIRST so we never miss a live update
      // or overwrite a newer live push with an older/empty initial snapshot.
      try {
        await Promise.all([hudListenPromise, desktopModeListenPromise, shinyListenPromise]);
      } catch {
        return;
      }
      if (!active) return;

      if (isTauriRuntime()) {
        try {
          const visible = await getCurrentWindow().isVisible();
          if (active && !receivedDesktopMode) {
            isOverlayActiveRef.current = visible;
            setIsOverlayActive(visible);
          }
        } catch {
          // Stay safely paused until desktop-mode-changed arrives
        }
        if (active && isOverlayActiveRef.current) {
          void hydrateActiveShiny();
        }
        const seqAtStart = hudUpdateSeq;
        try {
          const initial = await atlasApi.getOverlayHud();
          if (
            !active ||
            receivedLiveHud ||
            hudUpdateSeq !== seqAtStart ||
            (receivedDesktopMode && !isOverlayActiveRef.current) ||
            !initial ||
            !initial.mapId ||
            initial.mapWidth <= 0 ||
            initial.mapHeight <= 0
          ) {
            return;
          }
          setHud(initial);
          if (typeof initial.zoom === 'number' && Number.isFinite(initial.zoom) && initial.zoom > 0) {
            setZoom(initial.zoom);
          }
        } catch {
          // Ignore transient IPC error; live overlay-hud-update events will populate state
        }
      } else {
        const ctx = await loadPreviewOverlayContext();
        if (!active || !ctx || receivedLiveHud) return;
        const { hud: initial, ...baseCtx } = ctx;
        const defaultPreviewRouteId =
          baseCtx.routeCatalog?.routes.find((r) => r.mapId === baseCtx.dataset.map.id)?.id ??
          baseCtx.routeCatalog?.routes[0]?.id ??
          null;
        previewCtxRef.current = baseCtx;
        previewSimRef.current = {
          mode: initial.mode,
          enabledKinds: { ...PREVIEW_DEFAULT_ENABLED_KINDS },
          onlyAerial: initial.onlyAerial,
          selectedChipoId: initial.chipoSpeciesId,
          selectedRouteId: initial.activeRoute?.routeId ?? defaultPreviewRouteId,
          routeSegmentIndex: initial.activeRoute?.activeSegmentIndex ?? 0,
          interactive: initial.interactive,
          zoom: initial.zoom,
          automation: null,
          shinyRadarEnabled: initial.shinyRadarEnabled ?? true,
          shinySoundEnabled: initial.shinySoundEnabled ?? false,
        };
        setHud(initial);
        setZoom(initial.zoom);
      }
    };
    void init();

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setMenuOpen(false);
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    cleanups.push(() => window.removeEventListener('keydown', handleKeyDown));

    return () => {
      active = false;
      for (const fn of cleanups) fn();
      if (zoomSyncTimerRef.current !== null) {
        window.clearTimeout(zoomSyncTimerRef.current);
        zoomSyncTimerRef.current = null;
      }
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
        toastTimerRef.current = null;
      }
    };
  }, []);

  // Synchronize chosenFunc when backend mode changes externally, while preserving initial `功能▾` in explore mode
  useEffect(() => {
    if (!hud) return;
    const prevMode = prevHudModeRef.current;
    if (prevMode === null) {
      if (hud.mode === 'chipo' || hud.mode === 'route') {
        setChosenFunc(hud.mode);
      }
    } else if (prevMode !== hud.mode) {
      setChosenFunc(hud.mode);
    }
    prevHudModeRef.current = hud.mode;
  }, [hud?.mode]);

  // Auto-close dropdown whenever click-through lock is engaged
  useEffect(() => {
    if (hud && !hud.interactive) {
      setMenuOpen(false);
    }
  }, [hud?.interactive]);

  const applyPreviewSim = useCallback((patch: Partial<PreviewSimState>) => {
    const ctx = previewCtxRef.current;
    if (!ctx) return;
    const nextSim: PreviewSimState = {
      ...previewSimRef.current,
      ...patch,
    };
    previewSimRef.current = nextSim;

    let activeRoute: OverlayRoutePayload | null = null;
    let teleportHint: OverlayTeleportHint | null = null;
    let effectiveCtx = ctx;

    if (nextSim.mode === 'route') {
      const routeId =
        nextSim.selectedRouteId ??
        ctx.routeCatalog?.routes.find((r) => r.mapId === ctx.dataset.map.id)?.id ??
        ctx.routeCatalog?.routes[0]?.id ??
        null;
      const detail = routeId ? ctx.routeDetailsById?.[routeId] ?? null : null;
      if (detail && detail.segments.length > 0) {
        const segIdx = Math.max(
          0,
          Math.min(detail.segments.length - 1, Math.floor(nextSim.routeSegmentIndex)),
        );
        const seg = detail.segments[segIdx];
        activeRoute = buildOverlayRoutePayload({
          route: detail,
          completedSegmentIds: [],
          completedPointIds: [],
          runtime: {
            phase: 'need_teleport',
            activeSegmentIndex: segIdx,
            segmentProgress: 0,
            highWaterProgress: 0,
            lastEventMessage: null,
          },
          showRadar100m: true,
        });

        const anchorPos = seg.startTeleportLandingPos ?? seg.startTeleportPos ?? seg.points[0];
        const previewTele: TrackingTelemetry =
          detail.mapId === ctx.dataset.map.id && anchorPos
            ? {
                ...ctx.telemetry,
                x: anchorPos[0] - 28,
                y: anchorPos[1] + 24,
                heading:
                  seg.points.length >= 2
                    ? Math.atan2(
                        seg.points[1][1] - seg.points[0][1],
                        seg.points[1][0] - seg.points[0][0],
                      )
                    : ctx.telemetry.heading,
              }
            : ctx.telemetry;

        effectiveCtx = { ...ctx, telemetry: previewTele };
        teleportHint = buildRouteSegmentTeleportHint({
          route: detail,
          segment: seg,
          targetMapName: detail.mapId === 'tc-101000' ? '弗利斯城邦' : ctx.dataset.map.name,
          dataset: detail.mapId === ctx.dataset.map.id ? ctx.dataset : null,
          telemetry: previewTele,
        });
      }
    }

    const routeQuickList = buildOverlayRouteQuickList({
      catalog: ctx.routeCatalog ?? null,
      progressByRouteId: {},
      currentMapId: ctx.dataset.map.id,
    });

    setHud(
      rebuildPreviewOverlayHud(effectiveCtx, {
        mode: nextSim.mode,
        enabledKinds: nextSim.enabledKinds,
        onlyAerial: nextSim.onlyAerial,
        selectedChipoId: nextSim.selectedChipoId,
        interactive: nextSim.interactive,
        zoom: nextSim.zoom,
        automation: nextSim.automation,
        activeRoute,
        teleportHint,
        routeQuickList,
        shinyRadarEnabled: nextSim.shinyRadarEnabled,
        shinySoundEnabled: nextSim.shinySoundEnabled,
      }),
    );
  }, []);

  const handleWheelZoom = useCallback(
    (nextZoom: number) => {
      lastWheelZoomAtRef.current = Date.now();
      setZoom(nextZoom);
      if (!isTauriRuntime()) {
        applyPreviewSim({ zoom: nextZoom });
        return;
      }
      if (zoomSyncTimerRef.current !== null) {
        window.clearTimeout(zoomSyncTimerRef.current);
      }
      zoomSyncTimerRef.current = window.setTimeout(() => {
        zoomSyncTimerRef.current = null;
        void atlasApi.setOverlayZoom(nextZoom);
      }, 60);
    },
    [applyPreviewSim],
  );

  const handleLockClickThrough = useCallback(() => {
    setMenuOpen(false);
    if (!isTauriRuntime()) {
      applyPreviewSim({ interactive: false });
      flashLocalToast('已锁定鼠标穿透（预览模式下点击右上角可恢复）');
      return;
    }
    void atlasApi.setOverlayInteractive(false).then((applied) => {
      setHud((prev) => (prev ? { ...prev, interactive: applied } : prev));
    });
  }, [applyPreviewSim, flashLocalToast]);

  const handleAction = useCallback(
    (action: OverlayAction) => {
      if (isTauriRuntime()) {
        void atlasApi.dispatchOverlayAction(action);
        if (action.type === 'relocate') {
          flashLocalToast('正在重新定位当前位置…');
        } else if (action.type === 'start_read_account') {
          flashLocalToast('正在读取账号与主线信息…');
        } else if (action.type === 'toggle_shiny_sound') {
          const next = !Boolean(hudRef.current?.shinySoundEnabled);
          setHud((prev) => (prev ? { ...prev, shinySoundEnabled: next } : prev));
          flashLocalToast(next ? '星彩音效：指引时发声' : '星彩音效：静音');
        } else if (action.type === 'toggle_shiny_radar') {
          const next = hudRef.current?.shinyRadarEnabled === false;
          setHud((prev) => (prev ? { ...prev, shinyRadarEnabled: next } : prev));
          flashLocalToast(next ? '已开启星彩奇波雷达' : '已关闭星彩奇波雷达');
        }
        return;
      }

      // Interactive Browser Preview simulation (`http://localhost:1420/overlay.html`)
      const cur = previewSimRef.current;
      const selectPreviewRoute = (routeId: string | null) => {
        const ctx = previewCtxRef.current;
        if (!ctx) return;
        const resolvedId =
          routeId ??
          cur.selectedRouteId ??
          ctx.routeCatalog?.routes.find((r) => r.mapId === ctx.dataset.map.id)?.id ??
          ctx.routeCatalog?.routes[0]?.id ??
          null;
        if (!resolvedId) {
          applyPreviewSim({ mode: 'route' });
          return;
        }
        if (ctx.routeDetailsById?.[resolvedId]) {
          applyPreviewSim({ mode: 'route', selectedRouteId: resolvedId, routeSegmentIndex: 0 });
          return;
        }
        const summary = ctx.routeCatalog?.routes.find((r) => r.id === resolvedId);
        const relPath = summary?.file
          ? summary.file.replace(/^\/+/, '')
          : `routes/${resolvedId.replace(/[^a-zA-Z0-9_-]/g, '')}.json`;
        void fetch(`/assets-3217420/${relPath}`)
          .then((r) => (r.ok ? (r.json() as Promise<PresetRouteDetail>) : null))
          .then((detail) => {
            if (!detail || !previewCtxRef.current) return;
            previewCtxRef.current = {
              ...previewCtxRef.current,
              routeDetailsById: {
                ...(previewCtxRef.current.routeDetailsById ?? {}),
                [detail.id]: detail,
              },
            };
            applyPreviewSim({ mode: 'route', selectedRouteId: detail.id, routeSegmentIndex: 0 });
          })
          .catch(() => {
            flashLocalToast('预览加载路线详情失败');
          });
      };

      switch (action.type) {
        case 'switch_explore':
          applyPreviewSim({ mode: 'explore' });
          break;
        case 'switch_route':
          selectPreviewRoute(cur.selectedRouteId);
          break;
        case 'select_route':
          selectPreviewRoute(action.routeId);
          break;
        case 'step_route_segment': {
          const ctx = previewCtxRef.current;
          const detail =
            cur.selectedRouteId && ctx?.routeDetailsById
              ? ctx.routeDetailsById[cur.selectedRouteId]
              : null;
          const len = detail?.segments.length ?? 0;
          if (len > 0) {
            const nextIdx = ((cur.routeSegmentIndex + action.delta) % len + len) % len;
            applyPreviewSim({ mode: 'route', routeSegmentIndex: nextIdx });
          }
          break;
        }
        case 'toggle_encounter_kind': {
          const nextKinds = {
            ...cur.enabledKinds,
            [action.kind]: !cur.enabledKinds[action.kind],
          };
          applyPreviewSim({ enabledKinds: nextKinds });
          break;
        }
        case 'toggle_only_aerial':
          applyPreviewSim({ onlyAerial: !cur.onlyAerial });
          break;
        case 'select_chipo':
          applyPreviewSim({ mode: 'chipo', selectedChipoId: action.speciesId });
          break;
        case 'relocate':
          flashLocalToast('已触发重新定位 · 实时追踪中');
          break;
        case 'start_catalog_scan':
          applyPreviewSim({
            automation: {
              task: 'catalog_scan',
              running: true,
              stage: '扫描星临图志 24/142 · 识别奖励次数…',
              confirmed: 24,
              total: 142,
              elapsedMs: 3200,
              error: null,
              runId: null,
            },
          });
          break;
        case 'start_read_account':
          flashLocalToast('预览模拟：正在读取账号与主线进度…');
          break;
        case 'stop_automation':
          applyPreviewSim({ automation: null });
          flashLocalToast('已停止当前自动化扫描');
          break;
        case 'toggle_main_window': {
          const rawToggle = hudRef.current?.toggleHotkeyLabel;
          const toggleLabel =
            rawToggle == null
              ? ' (Alt+M)'
              : isHotkeyEnabled(rawToggle)
                ? ` (${formatHotkeyDisplay(rawToggle)})`
                : '';
          flashLocalToast(`预览模拟：展开/隐藏大地图${toggleLabel}`);
          break;
        }
        case 'switch_desktop_mode':
          flashLocalToast(
            action.mode === 'snap_dock'
              ? '预览模拟：切回 L 型停靠模式'
              : `预览模拟：切换桌面形态 (${action.mode})`,
          );
          break;
        case 'toggle_shiny_radar': {
          const next = !cur.shinyRadarEnabled;
          applyPreviewSim({ shinyRadarEnabled: next });
          flashLocalToast(next ? '已开启星彩奇波雷达' : '已关闭星彩奇波雷达');
          break;
        }
        case 'toggle_shiny_sound': {
          const next = !cur.shinySoundEnabled;
          applyPreviewSim({ shinySoundEnabled: next });
          flashLocalToast(next ? '星彩音效：指引时发声' : '星彩音效：静音');
          break;
        }
      }
    },
    [applyPreviewSim, flashLocalToast],
  );

  const handleToggleShinySound = useCallback(() => {
    handleAction({ type: 'toggle_shiny_sound' });
  }, [handleAction]);

  const handleCloseMenu = useCallback(() => {
    setMenuOpen(false);
  }, []);

  const rawToggleHotkey = hud?.toggleHotkeyLabel;
  const toggleHotkeyDisplay =
    rawToggleHotkey == null
      ? 'Alt+M'
      : isHotkeyEnabled(rawToggleHotkey)
        ? formatHotkeyDisplay(rawToggleHotkey)
        : null;
  const guideHotkeyDisplay =
    hud && isHotkeyEnabled(hud.hotkeyLabel) ? formatHotkeyDisplay(hud.hotkeyLabel) : null;

  if (!hud || !hud.mapId || hud.mapWidth <= 0 || hud.mapHeight <= 0) {
    return (
      <div className="w-[340px] p-2">
        <div className="bg-[#0b1220]/92 border border-slate-500/35 shadow-[0_10px_28px_rgba(2,6,23,0.6)] rounded-full px-3.5 py-1.5 inline-flex items-center gap-2 text-xs text-slate-200">
          <Compass className="w-3.5 h-3.5 text-sky-400" />
          <span>
            星原 {APP_VERSION} 悬浮地图就绪
            {toggleHotkeyDisplay ? ` · ${toggleHotkeyDisplay} 呼出大地图` : ''}
          </span>
        </div>
      </div>
    );
  }

  // Authoritatively merge direct 90ms telemetry with HUD snapshot (never leaking cross-map coords or frozen heading)
  const currentLiveTele = liveTeleRef.current ?? liveTele;
  const effectiveTele = resolveOverlayTelemetry(hud, currentLiveTele);
  const effectiveFresh = effectiveTele.trackingFresh;
  const effectiveStatus = effectiveTele.statusText;
  const effectivePlayerX = effectiveTele.playerX;
  const effectivePlayerY = effectiveTele.playerY;
  const effectiveHeading = effectiveTele.playerHeading;
  const liveDistance = currentLiveTele
    ? computeOverlayDistance(effectivePlayerX, effectivePlayerY, hud.targetX, hud.targetY)
    : (computeOverlayDistance(effectivePlayerX, effectivePlayerY, hud.targetX, hud.targetY) ??
      hud.targetDistance);
  if (currentLiveTele) {
    lastTeleUiRef.current = {
      mapId: currentLiveTele.mapId,
      effectiveFresh,
      effectiveStatus,
      liveDistance,
    };
  }

  const hotkeyText = guideHotkeyDisplay
    ? `按 ${guideHotkeyDisplay} 完成`
    : toggleHotkeyDisplay
      ? `按 ${toggleHotkeyDisplay} 切换大地图`
      : '在悬浮窗操作';

  const displayFunc: ChosenOverlayFunc =
    chosenFunc !== 'none'
      ? chosenFunc
      : hud.mode === 'route'
        ? 'route'
        : hud.mode === 'chipo'
          ? 'chipo'
          : 'none';

  const funcButtonMeta = (() => {
    if (displayFunc === 'explore') {
      return {
        label: '奇遇',
        icon: <Compass className="w-3 h-3 text-sky-300 shrink-0" />,
        cls: menuOpen
          ? 'bg-sky-500/35 border-sky-300/80 text-white shadow-[0_0_10px_rgba(56,189,248,0.3)]'
          : 'bg-sky-500/22 border-sky-400/55 text-sky-100 hover:bg-sky-500/30',
      };
    }
    if (displayFunc === 'chipo') {
      return {
        label: '奇波',
        icon: <Sparkles className="w-3 h-3 text-amber-300 shrink-0" />,
        cls: menuOpen
          ? 'bg-amber-500/35 border-amber-300/80 text-white shadow-[0_0_10px_rgba(245,158,11,0.3)]'
          : 'bg-amber-500/22 border-amber-400/55 text-amber-100 hover:bg-amber-500/30',
      };
    }
    if (displayFunc === 'route') {
      return {
        label: '路线',
        icon: <Route className="w-3 h-3 text-cyan-300 shrink-0" />,
        cls: menuOpen
          ? 'bg-cyan-500/35 border-cyan-300/80 text-white shadow-[0_0_10px_rgba(34,211,238,0.3)]'
          : 'bg-cyan-500/22 border-cyan-400/55 text-cyan-100 hover:bg-cyan-500/30',
      };
    }
    return {
      label: '功能',
      icon: <SlidersHorizontal className="w-3 h-3 text-sky-300 shrink-0" />,
      cls: menuOpen
        ? 'bg-sky-500/30 border-sky-400/70 text-white'
        : 'bg-slate-900/75 border-slate-700/80 text-slate-100 hover:border-sky-400/50 hover:text-white',
    };
  })();

  const effectiveToast = localToast ?? hud.toastMessage;
  const locationLabel = hud.areaName ? `${hud.mapName}·${hud.areaName}` : hud.mapName;

  const effectiveActiveShiny: ShinySightingEvent | null = (() => {
    if (hud.shinyRadarEnabled === false) return null;
    const hudShiny = hud.activeShiny?.active ? hud.activeShiny : null;
    if (!liveShinyEvent) return hudShiny;
    if (!liveShinyEvent.active) {
      if (
        hudShiny &&
        hudShiny.id !== liveShinyEvent.id &&
        hudShiny.detectedAtMs > liveShinyEvent.lastSeenMs
      ) {
        return hudShiny;
      }
      return null;
    }
    if (hudShiny && hudShiny.lastSeenMs > liveShinyEvent.lastSeenMs) {
      return hudShiny;
    }
    return liveShinyEvent;
  })();

  return (
    <div className="w-[340px] max-h-[476px] p-2 flex flex-col gap-1.5 overflow-hidden">
      {/* 1. Unified Sleek Top Action Bar (Left: Draggable Location | Right: 3 Clean Actions) */}
      <div
        className={`h-[34px] bg-[#0b1220]/92 border shadow-[0_8px_22px_rgba(2,6,23,0.55)] rounded-full px-2 flex items-center justify-between gap-1.5 shrink-0 transition-colors ${
          hud.interactive ? 'border-sky-400/45' : 'border-slate-500/30'
        }`}
      >
        <div
          data-tauri-drag-region
          title={`${hud.mapName}${hud.areaName ? ` · ${hud.areaName}` : ''}${hud.interactive ? '（按住拖动悬浮窗）' : ''}`}
          className={`flex items-center gap-1.5 min-w-0 flex-1 pl-0.5 ${
            hud.interactive ? 'cursor-grab active:cursor-grabbing' : ''
          }`}
        >
          <span
            data-tauri-drag-region
            className={`w-2 h-2 rounded-full shrink-0 ${
              effectiveFresh
                ? 'bg-emerald-400 shadow-[0_0_8px_#34d399]'
                : 'bg-amber-400 shadow-[0_0_8px_#fbbf24]'
            }`}
          />
          <span
            data-tauri-drag-region
            className="text-[11px] font-semibold text-slate-100 truncate"
          >
            {locationLabel}
          </span>
        </div>

        {hud.interactive ? (
          <div
            onMouseDown={(e) => e.stopPropagation()}
            className="flex items-center gap-1 shrink-0"
          >
            {/* Button 1: 扫图鉴 (turns into red 停止 while automation is running) */}
            {hud.automationRunning ? (
              <button
                type="button"
                onClick={() => handleAction({ type: 'stop_automation' })}
                title="停止当前自动化扫描"
                className="h-6 px-2 rounded-full border border-rose-300/60 bg-rose-500/85 hover:bg-rose-400 text-white text-[10.5px] font-bold flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer"
              >
                <Square className="w-2.5 h-2.5 fill-current shrink-0" />
                <span>停止</span>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => handleAction({ type: 'start_catalog_scan' })}
                title="自动扫描星临图志更新奇波星结进度"
                className="h-6 px-1.5 rounded-full border border-slate-700/80 bg-slate-900/75 hover:bg-sky-500/20 hover:border-sky-400/55 text-slate-200 hover:text-sky-100 text-[10.5px] font-medium flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer"
              >
                <ScanLine className="w-3 h-3 text-sky-400 shrink-0" />
                <span>扫图鉴</span>
              </button>
            )}

            {/* Button 2: 定位 */}
            <button
              type="button"
              onClick={() => handleAction({ type: 'relocate' })}
              title="立即重新定位当前位置"
              className="h-6 px-1.5 rounded-full border border-slate-700/80 bg-slate-900/75 hover:bg-emerald-500/20 hover:border-emerald-400/55 text-slate-200 hover:text-emerald-100 text-[10.5px] font-medium flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer"
            >
              <LocateFixed className="w-3 h-3 text-emerald-400 shrink-0" />
              <span>定位</span>
            </button>

            {/* Button 3: Dynamic Function Selector (功能▾ → 奇遇▾ / 奇波▾ / 路线▾) */}
            <button
              type="button"
              onClick={() => setMenuOpen((v) => !v)}
              title="选择功能模式（奇遇寻找 / 奇波寻找 / 路线引导）与更多设置"
              className={`h-6 px-2 rounded-full border text-[10.5px] font-semibold flex items-center gap-0.5 transition shrink-0 whitespace-nowrap cursor-pointer ${funcButtonMeta.cls}`}
            >
              {funcButtonMeta.icon}
              <span>{funcButtonMeta.label}</span>
              <ChevronDown
                className={`w-2.5 h-2.5 opacity-80 transition-transform shrink-0 ${
                  menuOpen ? 'rotate-180' : ''
                }`}
              />
            </button>
          </div>
        ) : !isTauriRuntime() ? (
          <button
            type="button"
            onClick={() => applyPreviewSim({ interactive: true })}
            title="浏览器预览模式：点击恢复交互"
            className="px-2 py-0.5 rounded-full bg-slate-900/70 border border-slate-700/65 text-[10px] text-slate-300 hover:text-sky-200 hover:border-sky-400/50 font-mono shrink-0 cursor-pointer"
          >
            穿透中{toggleHotkeyDisplay ? ` · ${toggleHotkeyDisplay}` : ''}
          </button>
        ) : (
          <span className="px-2 py-0.5 rounded-full bg-slate-900/65 border border-slate-700/60 text-[10px] text-slate-300 font-mono shrink-0">
            穿透中{toggleHotkeyDisplay ? ` · ${toggleHotkeyDisplay}` : ''}
          </span>
        )}
      </div>

      {/* 2. Floating Helper Mini-Map + Anchored Unified Dropdown Overlay */}
      <div className="relative shrink-0">
        <OverlayMiniMap
          hud={hud}
          liveX={effectivePlayerX}
          liveY={effectivePlayerY}
          liveHeading={effectiveHeading}
          liveFresh={effectiveFresh}
          zoom={zoom}
          onWheelZoom={handleWheelZoom}
          activeShiny={effectiveActiveShiny}
          onToggleShinySound={handleToggleShinySound}
          paused={!isOverlayActive}
          liveTeleRef={liveTeleRef}
          onLiveTeleWakeRef={miniMapWakeRef}
        />

        <OverlayActionPanels
          open={hud.interactive && menuOpen}
          chosenFunc={chosenFunc}
          hud={hud}
          zoom={zoom}
          onClose={handleCloseMenu}
          onChooseFunc={setChosenFunc}
          onAction={handleAction}
          onZoomChange={handleWheelZoom}
          onLockPassThrough={handleLockClickThrough}
        />
      </div>

      {/* 3. Automation Progress Strip (visible while catalog scan / account read is running) */}
      {hud.automationRunning && (
        <div className="h-[24px] bg-sky-950/92 border shadow-[0_8px_20px_rgba(2,6,23,0.5)] rounded-full px-2.5 border-sky-400/50 flex items-center justify-between gap-2 text-[10.5px] leading-none shrink-0">
          <div className="flex items-center gap-1.5 min-w-0 text-sky-200 font-medium">
            <span className="w-1.5 h-1.5 rounded-full bg-sky-400 shadow-[0_0_6px_#38bdf8] shrink-0" />
            <span className="truncate">{hud.automationStage || '自动化扫描执行中…'}</span>
          </div>
          {hud.interactive && (
            <button
              type="button"
              onClick={() => handleAction({ type: 'stop_automation' })}
              className="px-2 py-0.5 rounded-full bg-rose-500/85 hover:bg-rose-400 text-white font-bold text-[9.5px] leading-none shrink-0 transition cursor-pointer"
            >
              停止
            </button>
          )}
        </div>
      )}

      {/* 4. Compact Toast Banner */}
      {effectiveToast && (
        <div className="h-[24px] bg-[#0b1220]/92 border shadow-[0_8px_20px_rgba(2,6,23,0.5)] rounded-full px-3 border-emerald-400/45 flex items-center text-[10.5px] leading-none font-semibold text-emerald-300 shrink-0">
          <span className="truncate">{effectiveToast}</span>
        </div>
      )}

      {/* 5. Bottom Section: Route Card (<=96px) OR Paginated Chipo Strip OR Encounter Guidance Card */}
      {hud.mode === 'route' && hud.activeRoute ? (
        <div
          onMouseDown={(e) => e.stopPropagation()}
          className="bg-[#0b1220]/92 border shadow-[0_10px_26px_rgba(2,6,23,0.6)] rounded-2xl px-2.5 py-2 border-cyan-400/40 flex flex-col gap-1.5 shrink-0 max-h-[96px] overflow-hidden"
        >
          {/* Row 1: Route Name + Phase Pill + Segment Step Controls */}
          <div className="flex items-center justify-between gap-1.5 min-w-0">
            <div className="flex items-center gap-1.5 min-w-0 flex-1">
              <Route className="w-3.5 h-3.5 text-cyan-300 shrink-0" />
              <span className="text-[11.5px] font-bold text-slate-100 truncate">
                {hud.activeRoute.routeName}
              </span>
              <span
                className={`px-1.5 py-0.5 rounded-md border text-[9px] leading-none font-semibold shrink-0 tabular-nums ${
                  hud.activeRoute.phase === 'finished'
                    ? 'bg-emerald-500/18 border-emerald-400/45 text-emerald-200'
                    : hud.activeRoute.phase === 'following'
                      ? 'bg-amber-500/18 border-amber-400/45 text-amber-200'
                      : 'bg-cyan-500/18 border-cyan-400/45 text-cyan-200'
                }`}
              >
                {hud.activeRoute.phase === 'finished'
                  ? '已完'
                  : hud.activeRoute.phase === 'following'
                    ? `跟跑 ${hud.activeRoute.segmentProgressPct}%`
                    : '待传送'}
              </span>
            </div>

            <div className="flex items-center gap-0.5 shrink-0">
              <button
                type="button"
                disabled={!hud.interactive || hud.activeRoute.segmentCount <= 1}
                onClick={() => handleAction({ type: 'step_route_segment', delta: -1 })}
                title="上一段"
                aria-label="上一段"
                className="w-[18px] h-[18px] rounded border border-slate-700/80 bg-slate-900/80 hover:bg-slate-800 hover:border-cyan-400/50 disabled:opacity-35 text-slate-200 flex items-center justify-center transition cursor-pointer"
              >
                <ChevronLeft className="w-3 h-3" />
              </button>
              <span className="min-w-[30px] text-center text-[10px] font-mono text-cyan-200 tabular-nums">
                {hud.activeRoute.activeSegmentIndex + 1}/{hud.activeRoute.segmentCount}
              </span>
              <button
                type="button"
                disabled={!hud.interactive || hud.activeRoute.segmentCount <= 1}
                onClick={() => handleAction({ type: 'step_route_segment', delta: 1 })}
                title="下一段"
                aria-label="下一段"
                className="w-[18px] h-[18px] rounded border border-slate-700/80 bg-slate-900/80 hover:bg-slate-800 hover:border-cyan-400/50 disabled:opacity-35 text-slate-200 flex items-center justify-center transition cursor-pointer"
              >
                <ChevronRight className="w-3 h-3" />
              </button>
            </div>
          </div>

          {/* Row 2: Progress Bar + Active Segment Label / Tip */}
          <div className="flex flex-col gap-1 min-w-0">
            <div className="h-1.5 rounded-full bg-slate-800/90 overflow-hidden">
              <div
                className={`h-full rounded-full transition-all duration-200 ${
                  hud.activeRoute.phase === 'finished'
                    ? 'bg-emerald-400'
                    : 'bg-gradient-to-r from-cyan-400 via-teal-300 to-amber-300'
                }`}
                style={{
                  width: `${Math.max(0, Math.min(100, hud.activeRoute.segmentProgressPct))}%`,
                }}
              />
            </div>
            <div className="text-[10.5px] text-slate-300 truncate leading-tight">
              <span className="font-semibold text-slate-100">
                {hud.activeRoute.activeSegmentLabel}
              </span>
              {(hud.activeRoute.tips || hud.teleportHint?.headline) && (
                <span className="text-slate-400">
                  {' · '}
                  {hud.activeRoute.phase === 'need_teleport' && hud.teleportHint?.headline
                    ? hud.teleportHint.headline
                    : (hud.activeRoute.tips ?? hud.teleportHint?.headline)}
                </span>
              )}
            </div>
          </div>

          {/* Row 3: Footer */}
          <div className="flex items-center justify-between gap-2 text-[10px] text-slate-400 leading-none">
            <span className="truncate">
              {hud.activeRoute.completionMode === 'interact_waypoints'
                ? guideHotkeyDisplay
                  ? `${guideHotkeyDisplay} 打卡`
                  : '手动打卡'
                : '自动跟跑切段'}{' '}
              · {effectiveFresh ? '实时定位' : effectiveStatus}
            </span>
            <span className="text-[9.5px] font-mono text-emerald-300/90 tabular-nums shrink-0">
              今日 {hud.activeRoute.completedCount}/{hud.activeRoute.segmentCount} 段
            </span>
          </div>
        </div>
      ) : hud.mode === 'chipo' ? (
        <OverlayChipoPager
          hud={hud}
          liveDistance={liveDistance}
          hotkeyText={hotkeyText}
          onAction={handleAction}
        />
      ) : hud.targetName ? (
        <div className="bg-[#0b1220]/92 border shadow-[0_10px_26px_rgba(2,6,23,0.6)] rounded-2xl p-2 border-amber-400/35 flex gap-2.5 items-center shrink-0">
          {hud.targetSceneImage && (
            <div className="w-[88px] h-[66px] rounded-xl overflow-hidden shrink-0 relative bg-slate-950/70 border border-slate-700/60">
              <img
                src={hud.targetSceneImage}
                alt={hud.targetName}
                className="w-full h-full object-cover"
              />
              <div className="absolute inset-x-0 bottom-0 h-7 bg-gradient-to-t from-slate-950/90 to-transparent" />
              {liveDistance != null && (
                <div className="absolute right-1 bottom-1 px-1.5 py-0.5 rounded-full bg-amber-400/95 text-slate-950 font-bold text-[9.5px] leading-none tabular-nums flex items-center gap-0.5 shadow">
                  <Navigation className="w-2.5 h-2.5" />
                  <span>{liveDistance}m</span>
                </div>
              )}
            </div>
          )}

          <div className="min-w-0 flex-1 flex flex-col gap-0.5">
            <div className="flex items-center justify-between gap-1.5">
              <span className="text-xs font-bold text-slate-100 truncate flex items-center gap-1 min-w-0">
                <MapPin className="w-3 h-3 text-amber-400 shrink-0" />
                <span className="truncate">{hud.targetName}</span>
              </span>
              <div className="flex items-center gap-1 shrink-0">
                {hud.targetCategory && (
                  <span className="px-1.5 py-0.5 rounded-md border text-[9.5px] leading-none font-medium bg-sky-500/15 border-sky-400/30 text-sky-200">
                    {hud.targetCategory}
                  </span>
                )}
                {!hud.targetSceneImage && liveDistance != null && (
                  <span className="text-[10px] font-bold text-amber-300 tabular-nums">
                    {liveDistance}m
                  </span>
                )}
              </div>
            </div>

            {hud.targetLandmark && (
              <p className="text-[10.5px] text-slate-300 leading-snug line-clamp-2">
                {hud.targetLandmark}
              </p>
            )}

            <div className="pt-0.5 flex items-center justify-between gap-2 text-[10px] text-slate-400">
              <span className="truncate">
                {hotkeyText} · {effectiveFresh ? '实时定位' : effectiveStatus}
              </span>
            </div>
          </div>
        </div>
      ) : (
        <div className="bg-[#0b1220]/92 border border-slate-500/30 shadow-[0_8px_20px_rgba(2,6,23,0.5)] rounded-xl px-3 py-1.5 text-[11px] text-slate-300 truncate shrink-0">
          当前区域已清完或未选目标{toggleHotkeyDisplay ? ` · 按 ${toggleHotkeyDisplay} 切换` : ''}
        </div>
      )}
    </div>
  );
};

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <OverlayHud />
  </React.StrictMode>,
);
