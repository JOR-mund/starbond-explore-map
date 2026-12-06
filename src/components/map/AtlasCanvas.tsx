import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Crosshair, Layers, LocateFixed, Minus, Plus, Compass } from 'lucide-react';
import { ShinyAlertBanner } from '@/components/common/ShinyAlertBanner';
import { MapTakeoffOverviewCard } from '@/components/map/MapTakeoffOverviewCard';
import {
  drawRouteAndTeleportLayer,
  hitTestRouteSegmentBadge,
  type RouteSegmentBadgeTarget,
} from '@/components/map/routeCanvasLayer';
import { drawShinyBeacon } from '@/components/map/shinyCanvasLayer';
import { atlasApi } from '@/lib/ipc';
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
  type OverlayRoutePayload,
  type OverlayTeleportHint,
  type ShinySightingEvent,
  type WikiFeature,
} from '@/types/atlas';

const DEFAULT_EXPLORE_ZOOM = 1.52;
const MAX_REMOTE_TILES = 96;
const BURST_MIN_INTERVAL_MS = 15.2; // ~60fps cap (prevents 144/165/240Hz GPU waste)
const ANIM_INTERVAL_MS = 50; // ~20fps smooth idle animation
const DEFAULT_BURST_MS = 280;

function isDrawableImage(img: HTMLImageElement | null | undefined): img is HTMLImageElement {
  return Boolean(img && img.complete && img.naturalWidth > 0);
}

function releaseImage(img: HTMLImageElement | null | undefined): void {
  if (!img) return;
  img.onload = null;
  img.onerror = null;
  img.src = '';
}

function clampCameraToMap(
  cam: { cx: number; cy: number; zoom: number },
  mapWidth: number,
  mapHeight: number,
  viewW: number,
  viewH: number,
): void {
  const halfX = Math.min(mapWidth / 2, viewW / (2 * cam.zoom));
  const halfY = Math.min(mapHeight / 2, viewH / (2 * cam.zoom));
  cam.cx = Math.max(halfX * 0.4, Math.min(mapWidth - halfX * 0.4, cam.cx));
  cam.cy = Math.max(halfY * 0.4, Math.min(mapHeight - halfY * 0.4, cam.cy));
}

const PIN_FILES: Partial<Record<WikiFeature, string>> = {
  ChipoPuzzle: 'icons/kibo-puzzle.png',
  ExplorationChallenge: 'icons/challenge.png',
  Umi: 'icons/wumi.png',
  Astraxiom: 'icons/astraxiom.png',
  StarNode: 'icons/teleport-star-blue.png',
  SimpleNode: 'icons/teleport-simple-blue.png',
  TeleportPortal: 'icons/teleport-portal.png',
};

function unitsPerTile(zoom: number): number {
  return 256 * Math.pow(2, 7 - zoom);
}

function clipGuideLine(
  sx: number,
  sy: number,
  tx: number,
  ty: number,
  w: number,
  h: number,
): [number, number] {
  const pad = 16;
  if (tx >= pad && tx <= w - pad && ty >= pad && ty <= h - pad) return [tx, ty];
  const dx = tx - sx;
  const dy = ty - sy;
  let ratio = 1;
  if (tx < pad && dx < 0) ratio = Math.min(ratio, (pad - sx) / dx);
  if (tx > w - pad && dx > 0) ratio = Math.min(ratio, (w - pad - sx) / dx);
  if (ty < pad && dy < 0) ratio = Math.min(ratio, (pad - sy) / dy);
  if (ty > h - pad && dy > 0) ratio = Math.min(ratio, (h - pad - sy) / dy);
  ratio = Math.max(0, ratio);
  return [sx + dx * ratio, sy + dy * ratio];
}

/**
 * Isolated coordinate pill subscribing ONLY to formatted rounded coordinates & anchor name
 * so 11Hz telemetry updates never force React re-renders of the full `AtlasCanvas` tree.
 */
const AtlasCoordBadge: React.FC<{
  mapId: string;
  mapName: string;
  activeAreaName: string | null;
}> = React.memo(({ mapId, mapName, activeAreaName }) => {
  const coordText = useAtlasStore((s) => {
    const t = s.telemetry;
    if (t.mapId !== mapId || t.x == null || t.y == null) return '';
    return `(${Math.round(t.x)}, ${Math.round(t.y)})`;
  });
  const anchorName = useAtlasStore((s) => {
    const t = s.telemetry;
    return t.mapId === mapId ? (t.activeAnchorName ?? '') : '';
  });

  return (
    <div className="pointer-events-none absolute left-3 top-3 z-10 rounded-full px-3 py-1 flex items-center gap-1.5 text-xs text-[var(--text-secondary)] tabular-nums bg-white/94 dark:bg-[#0d1422]/92 border border-[var(--border-subtle)] shadow-[var(--glass-shadow)]">
      <Crosshair className="w-3.5 h-3.5 text-sky-500 dark:text-sky-400" />
      <span className="font-semibold text-[var(--text-primary)]">{mapName}</span>
      {activeAreaName && (
        <span className="text-teal-600 dark:text-teal-300">· {activeAreaName}</span>
      )}
      {coordText && <span className="text-[var(--text-muted)]">{coordText}</span>}
      {anchorName && (
        <span className="text-amber-600 dark:text-amber-300">· {anchorName}</span>
      )}
    </div>
  );
});

export interface AtlasCanvasProps {
  guidedTarget: MapPoint | null;
  inspectorOpen?: boolean;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  onlyUncompletedSegments?: boolean;
  onSelectRouteSegment?: (index: number) => void;
  activeShiny?: ShinySightingEvent | null;
  shinyBannerVisible?: boolean;
  shinySoundEnabled?: boolean;
  onLocateShiny?: () => void;
  onToggleShinySound?: () => void;
  onDismissShinyBanner?: () => void;
}

export const AtlasCanvas: React.FC<AtlasCanvasProps> = React.memo(({
  guidedTarget,
  inspectorOpen = false,
  activeRoute = null,
  teleportHint = null,
  onlyUncompletedSegments = false,
  onSelectRouteSegment,
  activeShiny = null,
  shinyBannerVisible = false,
  shinySoundEnabled = false,
  onLocateShiny,
  onToggleShinySound,
  onDismissShinyBanner,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const routeLayerRef = useRef({
    activeRoute,
    teleportHint,
    onlyUncompletedSegments,
    onSelectRouteSegment,
  });
  routeLayerRef.current = {
    activeRoute,
    teleportHint,
    onlyUncompletedSegments,
    onSelectRouteSegment,
  };

  const dataset = useAtlasStore((s) => s.dataset);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const navSection = useAtlasStore((s) => s.navSection);
  const enabledKinds = useAtlasStore((s) => s.enabledKinds);
  const onlyAerial = useAtlasStore((s) => s.onlyAerial);
  const showWikiBasePoints = useAtlasStore((s) => s.showWikiBasePoints);
  const aerialPickMode = useAtlasStore((s) => s.aerialPickMode);
  const selectedPointId = useAtlasStore((s) => s.selectedPointId);
  const selectPoint = useAtlasStore((s) => s.selectPoint);
  const togglePointAerial = useAtlasStore((s) => s.togglePointAerial);
  // Returns the existing ExplorationArea reference from dataset.areas -> 0 React re-renders while moving inside the same subregion (Invariant #4 preserved)
  const activeArea = useAtlasStore((s) =>
    resolveActiveArea(s.dataset, s.selectedAreaMode, s.telemetry),
  );
  // Primitive boolean only changes on tracking connect/pause/menu, never at 11Hz
  const telemetryIsFresh = useAtlasStore((s) => s.telemetry.isFresh);
  const chipoCatalog = useAtlasStore((s) => s.chipoCatalog);
  const selectedChipoId = useAtlasStore((s) => s.selectedChipoId);
  const selectedSpawnPointId = useAtlasStore((s) => s.selectedSpawnPointId);
  const selectSpawnPoint = useAtlasStore((s) => s.selectSpawnPoint);
  const chipoCompletedRoutes = useAtlasStore((s) => s.chipoCompletedRoutes);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const locatePlayerNow = useAtlasStore((s) => s.locatePlayerNow);
  const calibrationOpen = useAtlasStore((s) => s.calibrationOpen);
  const calibrationLandmarks = useAtlasStore((s) => s.calibrationLandmarks);
  const pendingMiniLandmark = useAtlasStore((s) => s.pendingMiniLandmark);
  const addCalibrationMapPoint = useAtlasStore((s) => s.addCalibrationMapPoint);
  const mapFocusRequest = useAtlasStore((s) => s.mapFocusRequest);
  const followPlayerSeq = useAtlasStore((s) => s.followPlayerSeq);
  const setShowWikiBasePoints = useAtlasStore((s) => s.setShowWikiBasePoints);
  const theme = useAtlasStore((s) => s.theme);
  const initialized = useAtlasStore((s) => s.initialized);

  const [followPlayer, setFollowPlayer] = useState(true);
  const followPlayerRef = useRef(followPlayer);
  followPlayerRef.current = followPlayer;
  const [layerMenuOpen, setLayerMenuOpen] = useState(false);

  // Mutable camera state for smooth rAF rendering without React re-renders per frame
  const cameraRef = useRef({
    cx: 4096,
    cy: 4096,
    zoom: DEFAULT_EXPLORE_ZOOM,
    dragging: false,
    didDrag: false,
    dragStartX: 0,
    dragStartY: 0,
    startCx: 4096,
    startCy: 4096,
    initializedMapId: '',
  });

  // Image caches (with full retry, frame-stamped LRU cap & explicit GPU texture release)
  type RemoteTileEntry = {
    status: 'loading' | 'ready' | 'failed';
    img?: HTMLImageElement;
    attempts: number;
    retryAfter: number;
    permanent: boolean;
    lastUsedMs: number;
    lastUsedFrame: number;
    lastVisibleFrame: number;
  };
  const overviewImgRef = useRef<HTMLImageElement | null>(null);
  const overviewTilesRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const remoteTilesRef = useRef<Map<string, RemoteTileEntry>>(new Map());
  const inFlightTilesRef = useRef(0);
  const frameStampRef = useRef(0);
  const prevDesiredFrameRef = useRef(-1);
  const retryTimersRef = useRef<Set<ReturnType<typeof setTimeout>>>(new Set());
  const activeMapIdRef = useRef('');
  const pinIconsRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const portraitSheetRef = useRef<HTMLImageElement | null>(null);
  const markDirtyRef = useRef<((burstMs?: number) => void) | null>(null);
  const overviewWakeRef = useRef<(() => void) | null>(null);
  const overviewPlayerPosRef = useRef<[number, number] | null>(null);

  const registerOverviewWake = useCallback((wake: (() => void) | null) => {
    overviewWakeRef.current = wake;
  }, []);

  const clearRetryTimers = useCallback(() => {
    for (const tid of retryTimersRef.current) {
      clearTimeout(tid);
    }
    retryTimersRef.current.clear();
  }, []);

  const releaseAllRemoteTiles = useCallback(() => {
    for (const entry of remoteTilesRef.current.values()) {
      releaseImage(entry.img);
      entry.img = undefined;
    }
    remoteTilesRef.current.clear();
    prevDesiredFrameRef.current = -1;
  }, []);

  // Load pin icons & portrait sheet once assetBaseUrl is resolved by bootstrap()
  useEffect(() => {
    if (!initialized) return;
    pinIconsRef.current.clear();
    portraitSheetRef.current = null;
    for (const [feat, rel] of Object.entries(PIN_FILES)) {
      if (!rel) continue;
      const img = new Image();
      img.src = assetUrl(rel);
      img.onload = () => {
        pinIconsRef.current.set(feat, img);
        markDirtyRef.current?.(0);
      };
    }
    const sheet = new Image();
    sheet.src = assetUrl('chipo/portraits.png');
    sheet.onload = () => {
      portraitSheetRef.current = sheet;
      markDirtyRef.current?.(0);
    };
  }, [initialized]);

  // Load base map overview or minZoom tiles when map changes
  useEffect(() => {
    let cancelled = false;
    clearRetryTimers();
    releaseImage(overviewImgRef.current);
    overviewImgRef.current = null;
    for (const img of overviewTilesRef.current.values()) {
      releaseImage(img);
    }
    overviewTilesRef.current.clear();
    releaseAllRemoteTiles();

    const curTelemetry = useAtlasStore.getState().telemetry;
    if (!dataset) {
      activeMapIdRef.current = '';
      overviewPlayerPosRef.current = null;
      markDirtyRef.current?.(0);
      return () => {
        cancelled = true;
      };
    }
    activeMapIdRef.current = dataset.map.id;
    overviewPlayerPosRef.current =
      curTelemetry.mapId === dataset.map.id &&
      curTelemetry.x != null &&
      curTelemetry.y != null &&
      Number.isFinite(curTelemetry.x) &&
      Number.isFinite(curTelemetry.y)
        ? [curTelemetry.x, curTelemetry.y]
        : null;

    const map = dataset.map;
    if (cameraRef.current.initializedMapId !== map.id) {
      const isFirstMapInit = cameraRef.current.initializedMapId === '';
      if (curTelemetry.mapId === map.id && curTelemetry.x != null && curTelemetry.y != null) {
        cameraRef.current.cx = curTelemetry.x;
        cameraRef.current.cy = curTelemetry.y;
      } else {
        cameraRef.current.cx = map.width / 2;
        cameraRef.current.cy = map.height / 2;
      }
      if (isFirstMapInit) {
        cameraRef.current.zoom = DEFAULT_EXPLORE_ZOOM;
      }
      cameraRef.current.initializedMapId = map.id;
    }

    if (map.overviewImage) {
      const img = new Image();
      img.onload = () => {
        if (cancelled || activeMapIdRef.current !== map.id) {
          releaseImage(img);
          return;
        }
        overviewImgRef.current = img;
        markDirtyRef.current?.(DEFAULT_BURST_MS);
        overviewWakeRef.current?.();
      };
      img.src = assetUrl(map.overviewImage);
    } else if (map.tileGrid) {
      const { zoom, left, right, top, bottom } = map.tileGrid;
      for (let ty = top; ty <= bottom; ty++) {
        for (let tx = left; tx <= right; tx++) {
          const key = `${map.id}/${zoom}/${tx}/${ty}`;
          const img = new Image();
          img.onload = () => {
            if (cancelled || activeMapIdRef.current !== map.id) {
              releaseImage(img);
              return;
            }
            overviewTilesRef.current.set(key, img);
            markDirtyRef.current?.(DEFAULT_BURST_MS);
            overviewWakeRef.current?.();
          };
          img.src = assetUrl(`maps/tiles/${map.id}/${zoom}/${tx}_${ty}.png`);
        }
      }
    }

    markDirtyRef.current?.(DEFAULT_BURST_MS);
    overviewWakeRef.current?.();

    return () => {
      cancelled = true;
    };
  }, [dataset, clearRetryTimers, releaseAllRemoteTiles]);

  // Release cached GPU tile textures & retry timers on unmount
  useEffect(() => {
    return () => {
      clearRetryTimers();
      releaseImage(overviewImgRef.current);
      overviewImgRef.current = null;
      for (const img of overviewTilesRef.current.values()) {
        releaseImage(img);
      }
      overviewTilesRef.current.clear();
      releaseAllRemoteTiles();
    };
  }, [clearRetryTimers, releaseAllRemoteTiles]);

  const lastFocusSeqRef = useRef<number>(0);

  // Focus requests (pan only — NEVER forcibly change the user's current zoom level,
  // and never re-apply an already-handled focus request when dataset switches)
  useEffect(() => {
    if (!mapFocusRequest || !dataset) return;
    if (mapFocusRequest.seq === lastFocusSeqRef.current) return;
    lastFocusSeqRef.current = mapFocusRequest.seq;
    followPlayerRef.current = false;
    setFollowPlayer(false);
    cameraRef.current.cx = mapFocusRequest.x;
    cameraRef.current.cy = mapFocusRequest.y;
    markDirtyRef.current?.(DEFAULT_BURST_MS);
    overviewWakeRef.current?.();
  }, [mapFocusRequest, dataset]);

  // Auto-follow player trigger when clicking Explore (pan only — preserve current zoom)
  useEffect(() => {
    if (followPlayerSeq === 0) return;
    followPlayerRef.current = true;
    setFollowPlayer(true);
    const t = useAtlasStore.getState().telemetry;
    const sameMap = Boolean(dataset && t.mapId === dataset.map.id);
    if (sameMap && t.x != null && t.y != null) {
      cameraRef.current.cx = t.x;
      cameraRef.current.cy = t.y;
      markDirtyRef.current?.(DEFAULT_BURST_MS);
      overviewWakeRef.current?.();
    }
  }, [followPlayerSeq, dataset]);

  // Snap camera immediately when user toggles followPlayer ON or closes calibration
  useEffect(() => {
    if (!followPlayer || calibrationOpen || !dataset) return;
    const t = useAtlasStore.getState().telemetry;
    if (t.isFresh && t.mapId === dataset.map.id && t.x != null && t.y != null) {
      cameraRef.current.cx = t.x;
      cameraRef.current.cy = t.y;
      markDirtyRef.current?.(DEFAULT_BURST_MS);
      overviewWakeRef.current?.();
    }
  }, [followPlayer, calibrationOpen, dataset]);

  const selectedChipo = useMemo(
    () => chipoCatalog?.items.find((i) => i.id === selectedChipoId) ?? null,
    [chipoCatalog, selectedChipoId],
  );

  const isChipoMode = navSection === 'chipo' || navSection === 'favorites';
  const isRouteMode = navSection === 'routes';

  const chipoSpawns = useMemo(() => {
    if (!isChipoMode || !dataset || !selectedChipo) {
      return { all: [] as MapPoint[], remaining: [] as MapPoint[], habitatOnly: false };
    }
    const key = `${dataset.map.id}:${selectedChipo.id}`;
    const chipoArea = navSection === 'favorites' || chipoAllRegions ? null : activeArea;
    const scoped = getChipoSpawns(dataset, selectedChipo, chipoArea, chipoCompletedRoutes[key] ?? []);
    if (scoped.all.length === 0 && chipoArea) {
      return getChipoSpawns(dataset, selectedChipo, null, chipoCompletedRoutes[key] ?? []);
    }
    return scoped;
  }, [isChipoMode, navSection, chipoAllRegions, dataset, selectedChipo, activeArea, chipoCompletedRoutes]);

  // Pre-filter visible points so paint loop stays ultra-fast
  const visiblePoints = useMemo(() => {
    if (!dataset) return [] as MapPoint[];
    const out: MapPoint[] = [];
    for (const p of dataset.points) {
      const done = isPointCompleted(p, pointProgress);
      if (done) continue;
      if (p.icon === 'StarNode' || p.icon === 'SimpleNode' || p.icon === 'TeleportPortal') {
        out.push(p);
        continue;
      }
      if (isChipoMode || isRouteMode) {
        if (showWikiBasePoints && p.icon === 'None') out.push(p);
        continue;
      }
      const kind = pointEncounterKind(p);
      if (kind) {
        if (!enabledKinds[kind]) continue;
        if (activeArea) {
          if (p.icon === 'FixedChest' || p.icon === 'Reading') {
            if (!pointInArea(activeArea, p.x, p.y)) continue;
          } else if (p.areaId !== activeArea.id) {
            continue;
          }
        }
        if (onlyAerial && !pointProgress[p.id]?.isAerial) continue;
        out.push(p);
      } else if (showWikiBasePoints) {
        out.push(p);
      }
    }
    return out;
  }, [dataset, pointProgress, isChipoMode, isRouteMode, enabledKinds, activeArea, onlyAerial, showWikiBasePoints]);

  // Synchronously updated ref read by the on-demand rAF loop (telemetry updated imperatively via store.subscribe)
  const renderStateRef = useRef({
    dataset,
    visiblePoints,
    activeArea,
    guidedTarget,
    selectedPointId,
    selectedSpawnPointId,
    selectedChipo,
    isChipoMode,
    chipoSpawns,
    pointProgress,
    telemetry: useAtlasStore.getState().telemetry,
    calibrationOpen,
    calibrationLandmarks,
    theme,
    activeShiny,
  });
  renderStateRef.current.dataset = dataset;
  renderStateRef.current.visiblePoints = visiblePoints;
  renderStateRef.current.activeArea = activeArea;
  renderStateRef.current.guidedTarget = guidedTarget;
  renderStateRef.current.selectedPointId = selectedPointId;
  renderStateRef.current.selectedSpawnPointId = selectedSpawnPointId;
  renderStateRef.current.selectedChipo = selectedChipo;
  renderStateRef.current.isChipoMode = isChipoMode;
  renderStateRef.current.chipoSpawns = chipoSpawns;
  renderStateRef.current.pointProgress = pointProgress;
  renderStateRef.current.calibrationOpen = calibrationOpen;
  renderStateRef.current.calibrationLandmarks = calibrationLandmarks;
  renderStateRef.current.theme = theme;
  renderStateRef.current.activeShiny = activeShiny;

  // Wake canvas immediately whenever React-level visual props/state change
  useEffect(() => {
    markDirtyRef.current?.(DEFAULT_BURST_MS);
  }, [
    dataset,
    visiblePoints,
    activeArea,
    guidedTarget,
    selectedPointId,
    selectedSpawnPointId,
    selectedChipo,
    isChipoMode,
    chipoSpawns,
    pointProgress,
    calibrationOpen,
    calibrationLandmarks,
    theme,
    activeShiny,
    activeRoute,
    teleportHint,
    onlyUncompletedSegments,
    inspectorOpen,
  ]);

  // Imperative 11Hz telemetry subscription: pushes straight to renderStateRef & wakes rAF with 0 React re-renders
  useEffect(() => {
    let prev = useAtlasStore.getState().telemetry;
    renderStateRef.current.telemetry = prev;

    const unsubscribe = useAtlasStore.subscribe((state) => {
      const next = state.telemetry;
      if (next === prev) return;
      const moved =
        next.mapId !== prev.mapId ||
        next.x !== prev.x ||
        next.y !== prev.y ||
        next.heading !== prev.heading ||
        next.isFresh !== prev.isFresh;
      prev = next;
      renderStateRef.current.telemetry = next;
      if (!moved) return;

      const curDataset = renderStateRef.current.dataset;
      const sameMap = Boolean(curDataset && next.mapId === curDataset.map.id);
      const nextPos: [number, number] | null =
        sameMap &&
        next.x != null &&
        next.y != null &&
        Number.isFinite(next.x) &&
        Number.isFinite(next.y)
          ? [next.x, next.y]
          : null;

      const prevPos = overviewPlayerPosRef.current;
      const posChanged =
        (prevPos === null) !== (nextPos === null) ||
        (prevPos !== null &&
          nextPos !== null &&
          (Math.abs(prevPos[0] - nextPos[0]) >= 0.5 || Math.abs(prevPos[1] - nextPos[1]) >= 0.5));
      overviewPlayerPosRef.current = nextPos;

      if (
        followPlayerRef.current &&
        !renderStateRef.current.calibrationOpen &&
        next.isFresh &&
        nextPos !== null
      ) {
        cameraRef.current.cx = nextPos[0];
        cameraRef.current.cy = nextPos[1];
      }

      markDirtyRef.current?.(DEFAULT_BURST_MS);
      if (posChanged) {
        overviewWakeRef.current?.();
      }
    });

    return unsubscribe;
  }, []);

  // Dual-speed / on-demand resilient rAF scheduler:
  // - Active interaction / burst (280ms) -> capped at 60fps (>=15.2ms floor)
  // - Settled with visible animated layers (shiny/route/guidedTarget/teleportHint) -> 20fps (50ms)
  // - document.hidden or completely stationary with 0 animated layers -> 0fps sleep
  useEffect(() => {
    let rafId = 0;
    let sleepTimerId: ReturnType<typeof setTimeout> | null = null;
    let disposed = false;
    let dirty = true;
    let burstUntilMs = performance.now() + DEFAULT_BURST_MS;
    let lastPaintMs = 0;
    let lastPaintedAnimated = false;

    const cancelScheduled = () => {
      if (rafId !== 0) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      if (sleepTimerId !== null) {
        clearTimeout(sleepTimerId);
        sleepTimerId = null;
      }
    };

    const hasVisibleAnimation = (): boolean => {
      const rs = renderStateRef.current;
      const rl = routeLayerRef.current;
      if (!rs.dataset) return false;
      if (rs.guidedTarget) return true;
      if (
        rs.activeShiny?.active &&
        rs.activeShiny.mapId === rs.dataset.map.id &&
        rs.activeShiny.worldX != null &&
        rs.activeShiny.worldY != null
      ) {
        return true;
      }
      if (rl.teleportHint && (rl.teleportHint.facilityPos || rl.teleportHint.entryLineTo)) {
        return true;
      }
      if (
        rl.activeRoute &&
        rl.activeRoute.currentPoints.length >= 2 &&
        (rl.activeRoute.phase === 'following' ||
          rl.activeRoute.phase === 'need_teleport' ||
          rl.activeRoute.segmentProgressPct < 100)
      ) {
        return true;
      }
      return false;
    };

    const markDirty = (burstMs = DEFAULT_BURST_MS) => {
      dirty = true;
      if (burstMs > 0) {
        burstUntilMs = Math.max(burstUntilMs, performance.now() + burstMs);
      }
      if (disposed || document.hidden) return;
      if (sleepTimerId !== null) {
        clearTimeout(sleepTimerId);
        sleepTimerId = null;
      }
      if (rafId === 0) {
        rafId = requestAnimationFrame(tick);
      }
    };

    markDirtyRef.current = markDirty;

    const scheduleRetryWake = (delayMs: number) => {
      const tid = setTimeout(() => {
        retryTimersRef.current.delete(tid);
        if (!disposed) {
          markDirty(DEFAULT_BURST_MS);
        }
      }, delayMs + 40);
      retryTimersRef.current.add(tid);
    };

    const paintFrame = (ts: number, animateIdleEffects: boolean) => {
      const canvas = canvasRef.current;
      const container = containerRef.current;
      if (!canvas || !container) return;

      const dpr = window.devicePixelRatio || 1;
      const w = container.clientWidth;
      const h = container.clientHeight;
      if (w <= 0 || h <= 0) return;

      const targetW = Math.floor(w * dpr);
      const targetH = Math.floor(h * dpr);
      if (canvas.width !== targetW || canvas.height !== targetH) {
        canvas.width = targetW;
        canvas.height = targetH;
      }
      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      const {
        dataset: curDataset,
        visiblePoints: curVisiblePoints,
        activeArea: curActiveArea,
        guidedTarget: curGuidedTarget,
        selectedPointId: curSelectedPointId,
        selectedSpawnPointId: curSelectedSpawnPointId,
        selectedChipo: curSelectedChipo,
        isChipoMode: curIsChipoMode,
        chipoSpawns: curChipoSpawns,
        pointProgress: curPointProgress,
        telemetry: curTelemetry,
        calibrationOpen: curCalibrationOpen,
        calibrationLandmarks: curCalibrationLandmarks,
        theme: curTheme,
        activeShiny: curActiveShiny,
      } = renderStateRef.current;

      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.save();
      try {
        ctx.scale(dpr, dpr);

        // Background
        ctx.fillStyle = curTheme === 'dark' ? '#0B101B' : '#DFE9F3';
        ctx.fillRect(0, 0, w, h);

        if (!curDataset) {
          ctx.fillStyle = '#94A3B8';
          ctx.font = '600 14px Inter, Microsoft YaHei UI';
          ctx.textAlign = 'center';
          ctx.fillText('正在载入星原世界底图…', w / 2, h / 2);
          return;
        }

        const map = curDataset.map;
        const cam = cameraRef.current;
        clampCameraToMap(cam, map.width, map.height, w, h);

        const toScreenX = (wx: number) => w / 2 + (wx - cam.cx) * cam.zoom;
        const toScreenY = (wy: number) => h / 2 + (wy - cam.cy) * cam.zoom;
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = 'medium';

        // 1. Base map & HD tile pyramid layer (frustum-culled + zero overdraw when desiredZ is 100% ready)
        if (map.overviewImage && isDrawableImage(overviewImgRef.current)) {
          const dx = toScreenX(0);
          const dy = toScreenY(0);
          ctx.drawImage(
            overviewImgRef.current,
            dx,
            dy,
            map.width * cam.zoom,
            map.height * cam.zoom,
          );
        } else if (map.tileGrid) {
          const vl = Math.max(0, cam.cx - w / (2 * cam.zoom));
          const vr = Math.min(map.width - 1, cam.cx + w / (2 * cam.zoom));
          const vt = Math.max(0, cam.cy - h / (2 * cam.zoom));
          const vb = Math.min(map.height - 1, cam.cy + h / (2 * cam.zoom));

          const desiredZ = Math.max(
            map.minZoom,
            Math.min(
              map.maxZoom,
              Math.round(7 + Math.log2(cam.zoom * Math.min(Math.max(dpr, 1), 2))),
            ),
          );
          const useRemoteHd = desiredZ > map.minZoom && Boolean(map.tileUrl);

          let stride = 0;
          let tLeft = 0;
          let tRight = -1;
          let tTop = 0;
          let tBottom = -1;
          let allDesiredReady = false;

          if (useRemoteHd) {
            stride = unitsPerTile(desiredZ);
            const minIdx = -Math.ceil(map.width / (2 * stride));
            const maxIdx = Math.ceil(map.width / (2 * stride)) - 1;
            tLeft = Math.max(minIdx, Math.floor((vl - map.width / 2) / stride));
            tRight = Math.min(maxIdx, Math.floor((vr - map.width / 2) / stride));
            tTop = Math.max(minIdx, Math.floor((vt - map.height / 2) / stride));
            tBottom = Math.min(maxIdx, Math.floor((vb - map.height / 2) / stride));

            if (tLeft <= tRight && tTop <= tBottom) {
              allDesiredReady = true;
              outerCheck: for (let ty = tTop; ty <= tBottom; ty++) {
                for (let tx = tLeft; tx <= tRight; tx++) {
                  const e = remoteTilesRef.current.get(`${map.id}/${desiredZ}/${tx}/${ty}`);
                  if (!e || e.status !== 'ready' || !isDrawableImage(e.img)) {
                    allDesiredReady = false;
                    break outerCheck;
                  }
                }
              }
            }
          }

          // Skip base z=4 tiles when desiredZ > minZoom already covers 100% of the viewport
          if (!allDesiredReady) {
            const { zoom: baseZ, left, right, top, bottom } = map.tileGrid;
            const baseStride = unitsPerTile(baseZ);
            const bLeft = Math.max(left, Math.floor((vl - map.width / 2) / baseStride));
            const bRight = Math.min(right, Math.floor((vr - map.width / 2) / baseStride));
            const bTop = Math.max(top, Math.floor((vt - map.height / 2) / baseStride));
            const bBottom = Math.min(bottom, Math.floor((vb - map.height / 2) / baseStride));
            const baseDrawSize = baseStride * cam.zoom + 0.8;
            for (let ty = bTop; ty <= bBottom; ty++) {
              for (let tx = bLeft; tx <= bRight; tx++) {
                const img = overviewTilesRef.current.get(`${map.id}/${baseZ}/${tx}/${ty}`);
                if (!isDrawableImage(img)) continue;
                const wx = map.width / 2 + tx * baseStride;
                const wy = map.height / 2 + ty * baseStride;
                ctx.drawImage(img, toScreenX(wx), toScreenY(wy), baseDrawSize, baseDrawSize);
              }
            }
          }

          if (useRemoteHd) {
            const nowMs = Date.now();
            const frameStamp = ++frameStampRef.current;
            const prevFrameStamp = prevDesiredFrameRef.current;

            // Only paint intermediate cached fallbackZ layers while desiredZ still has loading/missing tiles
            if (!allDesiredReady) {
              for (let fallbackZ = map.minZoom + 1; fallbackZ < desiredZ; fallbackZ++) {
                const fStride = unitsPerTile(fallbackZ);
                const fMin = -Math.ceil(map.width / (2 * fStride));
                const fMax = Math.ceil(map.width / (2 * fStride)) - 1;
                const ftL = Math.max(fMin, Math.floor((vl - map.width / 2) / fStride));
                const ftR = Math.min(fMax, Math.floor((vr - map.width / 2) / fStride));
                const ftT = Math.max(fMin, Math.floor((vt - map.height / 2) / fStride));
                const ftB = Math.min(fMax, Math.floor((vb - map.height / 2) / fStride));
                const fDrawSize = fStride * cam.zoom + 0.8;
                for (let ty = ftT; ty <= ftB; ty++) {
                  for (let tx = ftL; tx <= ftR; tx++) {
                    const fKey = `${map.id}/${fallbackZ}/${tx}/${ty}`;
                    const fEntry = remoteTilesRef.current.get(fKey);
                    if (fEntry?.status === 'ready' && isDrawableImage(fEntry.img)) {
                      fEntry.lastUsedMs = nowMs;
                      fEntry.lastUsedFrame = frameStamp;
                      const wx = map.width / 2 + tx * fStride;
                      const wy = map.height / 2 + ty * fStride;
                      ctx.drawImage(
                        fEntry.img,
                        toScreenX(wx),
                        toScreenY(wy),
                        fDrawSize,
                        fDrawSize,
                      );
                    }
                  }
                }
              }
            }

            const triggerTileFetch = (entry: RemoteTileEntry, tx: number, ty: number) => {
              if (inFlightTilesRef.current >= 6) return;
              const reqMapId = map.id;
              entry.status = 'loading';
              entry.attempts += 1;
              entry.lastUsedMs = Date.now();
              inFlightTilesRef.current += 1;
              void atlasApi
                .fetchRemoteTile(reqMapId, desiredZ, tx, ty)
                .then((url) => {
                  if (activeMapIdRef.current !== reqMapId) {
                    inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                    return;
                  }
                  const img = new Image();
                  img.onload = () => {
                    inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                    if (activeMapIdRef.current !== reqMapId) {
                      releaseImage(img);
                      return;
                    }
                    entry.status = 'ready';
                    entry.img = img;
                    entry.lastUsedMs = Date.now();
                    markDirty(DEFAULT_BURST_MS);
                  };
                  img.onerror = () => {
                    inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                    releaseImage(img);
                    if (activeMapIdRef.current !== reqMapId) return;
                    entry.status = 'failed';
                    const retryDelayMs = 1800 * Math.pow(2, Math.min(2, entry.attempts - 1));
                    entry.retryAfter = Date.now() + retryDelayMs;
                    if (entry.attempts < 3) {
                      scheduleRetryWake(retryDelayMs);
                    }
                  };
                  img.src = url;
                })
                .catch((err) => {
                  inFlightTilesRef.current = Math.max(0, inFlightTilesRef.current - 1);
                  if (activeMapIdRef.current !== reqMapId) return;
                  const msg = String(err ?? '');
                  entry.status = 'failed';
                  if (msg.includes('PERMANENT:') || msg.includes('offline-preview')) {
                    entry.permanent = true;
                  } else {
                    const retryDelayMs = 1800 * Math.pow(2, Math.min(2, entry.attempts - 1));
                    entry.retryAfter = Date.now() + retryDelayMs;
                    if (entry.attempts < 3) {
                      scheduleRetryWake(retryDelayMs);
                    }
                  }
                });
            };

            const drawSize = stride * cam.zoom + 0.8;
            for (let ty = tTop; ty <= tBottom; ty++) {
              for (let tx = tLeft; tx <= tRight; tx++) {
                const key = `${map.id}/${desiredZ}/${tx}/${ty}`;
                let entry = remoteTilesRef.current.get(key);
                if (!entry) {
                  entry = {
                    status: 'failed',
                    attempts: 0,
                    retryAfter: 0,
                    permanent: false,
                    lastUsedMs: nowMs,
                    lastUsedFrame: frameStamp,
                    lastVisibleFrame: frameStamp,
                  };
                  remoteTilesRef.current.set(key, entry);
                  triggerTileFetch(entry, tx, ty);
                } else {
                  const reEnteredViewport = entry.lastVisibleFrame !== prevFrameStamp;
                  entry.lastUsedMs = nowMs;
                  entry.lastUsedFrame = frameStamp;
                  entry.lastVisibleFrame = frameStamp;
                  if (entry.status === 'ready' && isDrawableImage(entry.img)) {
                    const wx = map.width / 2 + tx * stride;
                    const wy = map.height / 2 + ty * stride;
                    ctx.drawImage(entry.img, toScreenX(wx), toScreenY(wy), drawSize, drawSize);
                  } else if (entry.status === 'failed' && !entry.permanent) {
                    // Re-entering viewport resets transient failure budget
                    if (reEnteredViewport) {
                      entry.attempts = 0;
                      entry.retryAfter = 0;
                    }
                    if (entry.attempts < 3 && nowMs >= entry.retryAfter) {
                      triggerTileFetch(entry, tx, ty);
                    }
                  }
                }
              }
            }
            prevDesiredFrameRef.current = frameStamp;

            // Evict least-recently-used off-screen tiles & explicitly release Chromium GPU textures
            if (remoteTilesRef.current.size > MAX_REMOTE_TILES) {
              const evictCandidates: Array<[string, RemoteTileEntry]> = [];
              for (const pair of remoteTilesRef.current) {
                const v = pair[1];
                if (v.lastUsedFrame === frameStamp || v.status === 'loading') continue;
                evictCandidates.push(pair);
              }
              evictCandidates.sort((a, b) => a[1].lastUsedMs - b[1].lastUsedMs);
              const excess = remoteTilesRef.current.size - MAX_REMOTE_TILES;
              for (let i = 0; i < excess && i < evictCandidates.length; i++) {
                const [k, v] = evictCandidates[i];
                releaseImage(v.img);
                v.img = undefined;
                remoteTilesRef.current.delete(k);
              }
            }
          }
        }

        // 2. Active subregion glowing polygon outline (2-pass translucent outer glow, zero shadowBlur)
        if (curActiveArea && curActiveArea.outline.length >= 3) {
          ctx.save();
          ctx.beginPath();
          curActiveArea.outline.forEach(([ox, oy], i) => {
            const sx = toScreenX(ox);
            const sy = toScreenY(oy);
            if (i === 0) ctx.moveTo(sx, sy);
            else ctx.lineTo(sx, sy);
          });
          ctx.closePath();
          ctx.fillStyle = 'rgba(45, 212, 191, 0.09)';
          ctx.fill();
          ctx.lineJoin = 'round';
          ctx.strokeStyle = 'rgba(56, 189, 248, 0.24)';
          ctx.lineWidth = Math.max(5.5, Math.min(9.5, 6 / Math.max(cam.zoom, 0.65)));
          ctx.stroke();
          ctx.strokeStyle = 'rgba(56, 189, 248, 0.88)';
          ctx.lineWidth = 2.2;
          ctx.stroke();
          ctx.restore();
        }

        // 3. Markers inside viewport
        const pinSize = cam.zoom < 0.16 ? 24 : cam.zoom < 0.35 ? 30 : 34;
        const viewPad = 60;

        for (const p of curVisiblePoints) {
          const sx = toScreenX(p.x);
          const sy = toScreenY(p.y);
          if (sx < -viewPad || sx > w + viewPad || sy < -viewPad || sy > h + viewPad) continue;

          if (p.icon === 'None') {
            ctx.beginPath();
            ctx.arc(sx, sy, p.id === curSelectedPointId ? 6 : 2.5, 0, Math.PI * 2);
            ctx.fillStyle =
              p.id === curSelectedPointId ? '#F5B942' : 'rgba(226, 232, 240, 0.65)';
            ctx.fill();
            continue;
          }

          const isSelected = p.id === curSelectedPointId;
          const isGuided = curGuidedTarget?.id === p.id;
          const isHighlighted = isSelected || isGuided;
          const isTeleport =
            p.icon === 'StarNode' || p.icon === 'SimpleNode' || p.icon === 'TeleportPortal';
          const iconImg = pinIconsRef.current.get(p.icon);
          const r = (isSelected ? pinSize + 4 : pinSize) / 2;

          if (!isTeleport) {
            // Sleek dark-teal astral medallion behind encounter/collectible icons (zero shadowBlur)
            ctx.save();
            const kind = pointEncounterKind(p);
            const metaColor = kind ? ENCOUNTER_META[kind].color : '#38bdf8';
            if (isHighlighted) {
              ctx.beginPath();
              ctx.arc(sx, sy, r + 4.8, 0, Math.PI * 2);
              ctx.fillStyle = 'rgba(245, 185, 66, 0.24)';
              ctx.fill();
              ctx.beginPath();
              ctx.arc(sx, sy, r + 2.2, 0, Math.PI * 2);
              ctx.fillStyle = 'rgba(245, 185, 66, 0.42)';
              ctx.fill();
            } else {
              ctx.beginPath();
              ctx.arc(sx, sy, r + 1.6, 0, Math.PI * 2);
              ctx.fillStyle = 'rgba(2, 6, 23, 0.68)';
              ctx.fill();
            }
            ctx.beginPath();
            ctx.arc(sx, sy, r, 0, Math.PI * 2);
            ctx.fillStyle =
              p.icon === 'FixedChest'
                ? 'rgba(120, 63, 18, 0.92)'
                : p.icon === 'Reading'
                  ? 'rgba(67, 56, 148, 0.92)'
                  : 'rgba(13, 42, 58, 0.92)';
            ctx.fill();
            ctx.lineWidth = isSelected ? 2.5 : 1.5;
            ctx.strokeStyle = isSelected ? '#F5B942' : metaColor;
            ctx.stroke();
            ctx.restore();
          }

          if (isDrawableImage(iconImg)) {
            const drawS = isTeleport ? r * 2.1 : r * 1.38;
            ctx.drawImage(iconImg, sx - drawS / 2, sy - drawS / 2, drawS, drawS);
          } else if (p.icon === 'FixedChest' || p.icon === 'Reading') {
            // Crisp vector chest / book glyph
            ctx.save();
            ctx.strokeStyle = '#FFFFFF';
            ctx.lineWidth = 1.6;
            ctx.lineJoin = 'round';
            const u = r * 0.48;
            if (p.icon === 'Reading') {
              ctx.beginPath();
              ctx.moveTo(sx - u * 1.1, sy - u * 0.8);
              ctx.lineTo(sx, sy - u * 0.45);
              ctx.lineTo(sx + u * 1.1, sy - u * 0.8);
              ctx.lineTo(sx + u * 1.1, sy + u * 0.65);
              ctx.lineTo(sx, sy + u);
              ctx.lineTo(sx - u * 1.1, sy + u * 0.65);
              ctx.closePath();
              ctx.stroke();
              ctx.beginPath();
              ctx.moveTo(sx, sy - u * 0.45);
              ctx.lineTo(sx, sy + u);
              ctx.stroke();
            } else {
              ctx.strokeRect(sx - u * 1.1, sy - u * 0.75, u * 2.2, u * 1.5);
              ctx.beginPath();
              ctx.moveTo(sx - u * 1.1, sy - u * 0.15);
              ctx.lineTo(sx + u * 1.1, sy - u * 0.15);
              ctx.moveTo(sx, sy - u * 0.15);
              ctx.lineTo(sx, sy + u * 0.35);
              ctx.stroke();
            }
            ctx.restore();
          }

          // Aerial badge
          if (curPointProgress[p.id]?.isAerial) {
            ctx.save();
            ctx.fillStyle = '#F5B942';
            ctx.beginPath();
            ctx.roundRect(sx + r * 0.4, sy - r * 1.15, 16, 15, 4);
            ctx.fill();
            ctx.fillStyle = '#0B101B';
            ctx.font = '700 10px Inter, Microsoft YaHei UI';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText('空', sx + r * 0.4 + 8, sy - r * 1.15 + 8);
            ctx.restore();
          }
        }

        // 4. Chipo Spawn Markers (with crisp portrait sprites!)
        if (curIsChipoMode && curSelectedChipo && curChipoSpawns.remaining.length > 0) {
          const sheet = portraitSheetRef.current;
          const portrait = curSelectedChipo.portrait;
          const spawnR = cam.zoom < 0.18 ? 16 : 21;

          curChipoSpawns.remaining.forEach((sp, idx) => {
            const sx = toScreenX(sp.x);
            const sy = toScreenY(sp.y);
            if (sx < -40 || sx > w + 40 || sy < -40 || sy > h + 40) return;

            const isTarget =
              curGuidedTarget?.id === sp.id || curSelectedSpawnPointId === sp.id;
            const isConditional =
              curChipoSpawns.habitatOnly ||
              sp.conditionalChipos.includes(curSelectedChipo.id);

            ctx.save();
            if (isTarget) {
              ctx.beginPath();
              ctx.arc(sx, sy, spawnR + 5.6, 0, Math.PI * 2);
              ctx.fillStyle = 'rgba(245, 185, 66, 0.24)';
              ctx.fill();
              ctx.beginPath();
              ctx.arc(sx, sy, spawnR + 2.8, 0, Math.PI * 2);
              ctx.fillStyle = 'rgba(245, 185, 66, 0.46)';
              ctx.fill();
            } else {
              ctx.beginPath();
              ctx.arc(sx, sy, spawnR + 1.8, 0, Math.PI * 2);
              ctx.fillStyle = 'rgba(2, 6, 23, 0.72)';
              ctx.fill();
            }
            ctx.beginPath();
            ctx.arc(sx, sy, spawnR, 0, Math.PI * 2);
            ctx.fillStyle = isConditional
              ? 'rgba(13, 25, 42, 0.72)'
              : 'rgba(14, 116, 144, 0.92)';
            ctx.fill();

            if (isDrawableImage(sheet) && portrait) {
              ctx.save();
              ctx.beginPath();
              ctx.arc(sx, sy, spawnR - 2.5, 0, Math.PI * 2);
              ctx.clip();
              ctx.drawImage(
                sheet,
                portrait.x,
                portrait.y,
                portrait.w,
                portrait.h,
                sx - spawnR + 2,
                sy - spawnR + 2,
                (spawnR - 2) * 2,
                (spawnR - 2) * 2,
              );
              ctx.restore();
            } else {
              ctx.fillStyle = '#FFFFFF';
              ctx.font = '700 12px Inter';
              ctx.textAlign = 'center';
              ctx.textBaseline = 'middle';
              ctx.fillText(String(idx + 1), sx, sy);
            }

            ctx.beginPath();
            ctx.arc(sx, sy, spawnR, 0, Math.PI * 2);
            if (isConditional) ctx.setLineDash([4, 3]);
            ctx.lineWidth = isTarget ? 3 : 2;
            ctx.strokeStyle = isTarget ? '#F5B942' : '#E2E8F0';
            ctx.stroke();
            ctx.restore();
          });
        }

        // 5. Animated flowing guide line + target beacon ring (2-pass glow, zero shadowBlur)
        const hasPlayer =
          curTelemetry.mapId === map.id && curTelemetry.x != null && curTelemetry.y != null;
        if (curGuidedTarget) {
          const tx = toScreenX(curGuidedTarget.x);
          const ty = toScreenY(curGuidedTarget.y);

          const pulse = 1 + 0.14 * Math.sin(ts / 260);
          const beaconR = (curIsChipoMode ? 26 : pinSize / 2 + 7) * pulse;
          ctx.save();
          ctx.beginPath();
          ctx.arc(tx, ty, beaconR, 0, Math.PI * 2);
          ctx.strokeStyle = 'rgba(245, 185, 66, 0.30)';
          ctx.lineWidth = 6.5;
          ctx.stroke();
          ctx.strokeStyle = '#F5B942';
          ctx.lineWidth = 2.5;
          ctx.stroke();
          ctx.restore();

          if (hasPlayer) {
            const px = toScreenX(curTelemetry.x!);
            const py = toScreenY(curTelemetry.y!);
            const [ex, ey] = clipGuideLine(px, py, tx, ty, w, h);
            const dist = Math.hypot(ex - px, ey - py);
            if (dist >= 10) {
              ctx.save();
              ctx.beginPath();
              ctx.moveTo(px, py);
              ctx.lineTo(ex, ey);
              ctx.strokeStyle = 'rgba(11, 16, 27, 0.72)';
              ctx.lineWidth = 4.5;
              ctx.stroke();

              ctx.beginPath();
              ctx.setLineDash([8, 6]);
              ctx.lineDashOffset = -(ts / 35) % 14;
              ctx.moveTo(px, py);
              ctx.lineTo(ex, ey);
              ctx.strokeStyle = '#F5B942';
              ctx.lineWidth = 2.4;
              ctx.stroke();

              // Arrowhead
              const ux = (ex - px) / dist;
              const uy = (ey - py) / dist;
              const head = Math.min(12, dist);
              ctx.setLineDash([]);
              ctx.beginPath();
              ctx.moveTo(ex, ey);
              ctx.lineTo(ex - head * ux + 5 * uy, ey - head * uy - 5 * ux);
              ctx.lineTo(ex - head * ux - 5 * uy, ey - head * uy + 5 * ux);
              ctx.closePath();
              ctx.fillStyle = '#F5B942';
              ctx.fill();
              ctx.restore();
            }
          }
        }

        // 6. Calibration landmarks
        if (curCalibrationOpen) {
          curCalibrationLandmarks.forEach((lm, idx) => {
            const sx = toScreenX(lm.to.x);
            const sy = toScreenY(lm.to.y);
            ctx.save();
            ctx.beginPath();
            ctx.arc(sx, sy, 11, 0, Math.PI * 2);
            ctx.fillStyle = '#F5B942';
            ctx.fill();
            ctx.strokeStyle = '#0B101B';
            ctx.lineWidth = 2;
            ctx.stroke();
            ctx.fillStyle = '#0B101B';
            ctx.font = '700 12px Inter';
            ctx.textAlign = 'center';
            ctx.textBaseline = 'middle';
            ctx.fillText(String(idx + 1), sx, sy);
            ctx.restore();
          });
        }

        // 6.5 Preset route polyline, 100m radar & teleport pulse ring layer
        const {
          activeRoute: curActiveRoute,
          teleportHint: curTeleportHint,
          onlyUncompletedSegments: curOnlyUncompleted,
        } = routeLayerRef.current;
        if (curActiveRoute || curTeleportHint) {
          drawRouteAndTeleportLayer(ctx, {
            toScreen: (wx, wy) => [toScreenX(wx), toScreenY(wy)],
            scalePxPerWorld: cam.zoom,
            nowMs: ts,
            compact: false,
            activeRoute: curActiveRoute,
            teleportHint: curTeleportHint,
            playerPos: hasPlayer ? [curTelemetry.x!, curTelemetry.y!] : null,
            onlyUncompleted: curOnlyUncompleted,
          });
        }

        // 7. Player position & golden directional arrow (zero shadowBlur)
        if (hasPlayer) {
          const px = toScreenX(curTelemetry.x!);
          const py = toScreenY(curTelemetry.y!);
          ctx.save();
          if (curTelemetry.isFresh) {
            if (animateIdleEffects) {
              const wave = (ts % 1800) / 1800;
              ctx.beginPath();
              ctx.arc(px, py, 10 + wave * 22, 0, Math.PI * 2);
              ctx.strokeStyle = `rgba(56, 189, 248, ${(1 - wave) * 0.55})`;
              ctx.lineWidth = 2;
              ctx.stroke();
            } else {
              // Clean resting cyan aura when entering 0fps stationary sleep
              ctx.beginPath();
              ctx.arc(px, py, 13, 0, Math.PI * 2);
              ctx.strokeStyle = 'rgba(56, 189, 248, 0.28)';
              ctx.lineWidth = 1.8;
              ctx.stroke();
            }
          }
          if (curTelemetry.isFresh && curTelemetry.heading != null) {
            const ang = curTelemetry.heading;
            const cos = Math.cos(ang);
            const sin = Math.sin(ang);
            ctx.beginPath();
            ctx.moveTo(px + cos * 16, py + sin * 16);
            ctx.lineTo(px - cos * 9 - sin * 9, py - sin * 9 + cos * 9);
            ctx.lineTo(px - cos * 4, py - sin * 4);
            ctx.lineTo(px - cos * 9 + sin * 9, py - sin * 9 - cos * 9);
            ctx.closePath();
            ctx.lineJoin = 'round';
            ctx.strokeStyle = 'rgba(245, 185, 66, 0.34)';
            ctx.lineWidth = 5.5;
            ctx.stroke();
            ctx.fillStyle = '#F5B942';
            ctx.fill();
            ctx.strokeStyle = '#FFFBEB';
            ctx.lineWidth = 1.8;
            ctx.stroke();
          } else {
            ctx.beginPath();
            ctx.arc(px, py, 7, 0, Math.PI * 2);
            ctx.fillStyle = curTelemetry.isFresh ? '#38BDF8' : '#64748B';
            ctx.fill();
            ctx.strokeStyle = '#0B101B';
            ctx.lineWidth = 2.5;
            ctx.stroke();
          }
          ctx.restore();
        }

        // 7.5 Live Shiny Chipo iridescent beacon
        if (
          curActiveShiny?.active &&
          curActiveShiny.mapId === map.id &&
          curActiveShiny.worldX != null &&
          curActiveShiny.worldY != null &&
          Number.isFinite(curActiveShiny.worldX) &&
          Number.isFinite(curActiveShiny.worldY)
        ) {
          const bx = toScreenX(curActiveShiny.worldX);
          const by = toScreenY(curActiveShiny.worldY);
          if (bx >= -80 && bx <= w + 80 && by >= -80 && by <= h + 80) {
            drawShinyBeacon(ctx, {
              sx: bx,
              sy: by,
              distanceMeters: curActiveShiny.distanceMeters,
              compassDir: curActiveShiny.compassDir,
              nowMs: ts,
              compact: false,
            });
          }
        }
      } finally {
        ctx.restore();
      }
    };

    const tick = (ts: number) => {
      rafId = 0;
      if (disposed || document.hidden) return;

      const now = performance.now();
      const inBurst = cameraRef.current.dragging || now < burstUntilMs;
      const animated = hasVisibleAnimation();

      if (lastPaintMs > 0) {
        const elapsed = now - lastPaintMs;
        if (inBurst || dirty) {
          if (elapsed < BURST_MIN_INTERVAL_MS) {
            rafId = requestAnimationFrame(tick);
            return;
          }
        } else if (!animated) {
          if (lastPaintedAnimated) {
            // Paint one final clean stationary frame so resting player aura never freezes mid-ripple
            lastPaintMs = now;
            lastPaintedAnimated = false;
            try {
              paintFrame(ts, false);
            } catch {
              // Swallow transient canvas/image errors on final resting paint
            }
          }
          return;
        } else if (elapsed < ANIM_INTERVAL_MS - 2) {
          const waitMs = Math.max(4, Math.floor(ANIM_INTERVAL_MS - elapsed - 4));
          sleepTimerId = setTimeout(() => {
            sleepTimerId = null;
            if (!disposed && !document.hidden && rafId === 0) {
              rafId = requestAnimationFrame(tick);
            }
          }, waitMs);
          return;
        }
      }

      dirty = false;
      lastPaintMs = now;
      const paintAnimated = inBurst || animated;
      lastPaintedAnimated = paintAnimated;

      try {
        paintFrame(ts, paintAnimated);
      } catch {
        // Swallow transient canvas/image errors so the scheduler never stalls permanently
      } finally {
        if (!disposed && !document.hidden) {
          const afterNow = performance.now();
          const stillBurst = dirty || cameraRef.current.dragging || afterNow < burstUntilMs;
          if (stillBurst) {
            if (rafId === 0) {
              rafId = requestAnimationFrame(tick);
            }
          } else if (hasVisibleAnimation()) {
            // Settled with visible animated elements -> smooth 20fps (50ms) with low-wakeup timer
            if (sleepTimerId === null && rafId === 0) {
              const spent = afterNow - lastPaintMs;
              const waitMs = Math.max(8, Math.floor(ANIM_INTERVAL_MS - spent - 6));
              sleepTimerId = setTimeout(() => {
                sleepTimerId = null;
                if (!disposed && !document.hidden && rafId === 0) {
                  rafId = requestAnimationFrame(tick);
                }
              }, waitMs);
            }
          } else if (lastPaintedAnimated) {
            // Burst expired during this frame while wave was animated -> schedule 1 final clean resting frame
            if (rafId === 0) {
              rafId = requestAnimationFrame(tick);
            }
          }
          // Otherwise: completely stationary & zero animated layers -> 0fps sleep!
        }
      }
    };

    const handleVisibility = () => {
      if (document.hidden) {
        cancelScheduled();
      } else {
        markDirty(DEFAULT_BURST_MS);
      }
    };

    const handleWakeEvent = () => {
      markDirty(DEFAULT_BURST_MS);
    };

    let resizeObserver: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined' && containerRef.current) {
      resizeObserver = new ResizeObserver(() => {
        markDirty(DEFAULT_BURST_MS);
        overviewWakeRef.current?.();
      });
      resizeObserver.observe(containerRef.current);
    }

    markDirty(DEFAULT_BURST_MS);
    document.addEventListener('visibilitychange', handleVisibility);
    window.addEventListener('focus', handleWakeEvent);
    window.addEventListener('resize', handleWakeEvent);
    return () => {
      disposed = true;
      markDirtyRef.current = null;
      resizeObserver?.disconnect();
      document.removeEventListener('visibilitychange', handleVisibility);
      window.removeEventListener('focus', handleWakeEvent);
      window.removeEventListener('resize', handleWakeEvent);
      cancelScheduled();
    };
  }, []);

  const screenToWorld = (clientX: number, clientY: number) => {
    const rect = canvasRef.current!.getBoundingClientRect();
    const sx = clientX - rect.left;
    const sy = clientY - rect.top;
    const cam = cameraRef.current;
    return {
      x: cam.cx + (sx - rect.width / 2) / cam.zoom,
      y: cam.cy + (sy - rect.height / 2) / cam.zoom,
      sx,
      sy,
      w: rect.width,
      h: rect.height,
    };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    markDirtyRef.current?.(DEFAULT_BURST_MS);
    if (e.button !== 0 || !dataset) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const cam = cameraRef.current;
    cam.dragging = true;
    cam.didDrag = false;
    cam.dragStartX = e.clientX;
    cam.dragStartY = e.clientY;
    cam.startCx = cam.cx;
    cam.startCy = cam.cy;
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const cam = cameraRef.current;
    if (!cam.dragging || !dataset) return;
    markDirtyRef.current?.(DEFAULT_BURST_MS);
    const dx = e.clientX - cam.dragStartX;
    const dy = e.clientY - cam.dragStartY;
    if (!cam.didDrag && Math.abs(dx) + Math.abs(dy) <= 4) return;
    cam.didDrag = true;
    followPlayerRef.current = false;
    setFollowPlayer(false);
    cam.cx = cam.startCx - dx / cam.zoom;
    cam.cy = cam.startCy - dy / cam.zoom;
    overviewWakeRef.current?.();
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const cam = cameraRef.current;
    if (!cam.dragging) return;
    cam.dragging = false;
    markDirtyRef.current?.(DEFAULT_BURST_MS);
    overviewWakeRef.current?.();
    if (cam.didDrag || !dataset) return;

    const { x, y, sx, sy, w, h } = screenToWorld(e.clientX, e.clientY);
    if (x < 0 || y < 0 || x >= dataset.map.width || y >= dataset.map.height) return;

    if (calibrationOpen && pendingMiniLandmark) {
      addCalibrationMapPoint(x, y);
      return;
    }

    // Route segment badge picking (before falling through to point hit-testing)
    const {
      activeRoute: curActiveRoute,
      onlyUncompletedSegments: curOnlyUncompleted,
      onSelectRouteSegment: curSelectSegment,
    } = routeLayerRef.current;
    if (!calibrationOpen && curActiveRoute && curSelectSegment) {
      const badgeTargets: RouteSegmentBadgeTarget[] = [
        ...(curActiveRoute.currentPoints.length > 0
          ? [
              {
                index: curActiveRoute.activeSegmentIndex,
                completed: false,
                points: curActiveRoute.currentPoints,
              },
            ]
          : []),
        ...curActiveRoute.otherSegments.map((seg) => ({
          index: seg.index,
          completed: seg.completed,
          points: seg.points,
        })),
      ];
      const hitSegmentIdx = hitTestRouteSegmentBadge(
        sx,
        sy,
        badgeTargets,
        (wx, wy) => [w / 2 + (wx - cam.cx) * cam.zoom, h / 2 + (wy - cam.cy) * cam.zoom],
        { onlyUncompleted: curOnlyUncompleted },
      );
      if (hitSegmentIdx !== null) {
        curSelectSegment(hitSegmentIdx);
        return;
      }
    }

    // Chipo spawn picking
    if (isChipoMode && chipoSpawns.remaining.length > 0) {
      const hitRadius = 24 / cam.zoom;
      let best: MapPoint | null = null;
      let bestDist = hitRadius;
      for (const sp of chipoSpawns.remaining) {
        const d = Math.hypot(sp.x - x, sp.y - y);
        if (d < bestDist) {
          bestDist = d;
          best = sp;
        }
      }
      if (best) {
        selectSpawnPoint(best.id);
        return;
      }
    }

    // Normal marker picking
    const hitRadius = 20 / cam.zoom;
    let best: MapPoint | null = null;
    let bestDist = hitRadius;
    for (const p of visiblePoints) {
      const d = Math.hypot(p.x - x, p.y - y);
      if (d < bestDist) {
        bestDist = d;
        best = p;
      }
    }

    if (aerialPickMode) {
      if (best && pointEncounterKind(best)) {
        void togglePointAerial(best);
      }
      return;
    }

    selectPoint(best ? best.id : null);
  };

  const zoomAt = (factor: number, clientX?: number, clientY?: number) => {
    markDirtyRef.current?.(DEFAULT_BURST_MS);
    const rect = canvasRef.current?.getBoundingClientRect();
    if (!rect || !dataset) return;
    const sx = clientX != null ? clientX - rect.left : rect.width / 2;
    const sy = clientY != null ? clientY - rect.top : rect.height / 2;
    const cam = cameraRef.current;
    const wxBefore = cam.cx + (sx - rect.width / 2) / cam.zoom;
    const wyBefore = cam.cy + (sy - rect.height / 2) / cam.zoom;
    cam.zoom = Math.max(0.05, Math.min(4.5, cam.zoom * factor));
    const wxAfter = cam.cx + (sx - rect.width / 2) / cam.zoom;
    const wyAfter = cam.cy + (sy - rect.height / 2) / cam.zoom;
    cam.cx += wxBefore - wxAfter;
    cam.cy += wyBefore - wyAfter;
    overviewWakeRef.current?.();
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    const factor = Math.pow(1.18, -e.deltaY / 120);
    zoomAt(factor, e.clientX, e.clientY);
  };

  const resetPointerDrag = () => {
    const cam = cameraRef.current;
    cam.dragging = false;
    cam.didDrag = false;
  };

  const centerOnPlayer = () => {
    followPlayerRef.current = true;
    setFollowPlayer(true);
    const t = useAtlasStore.getState().telemetry;
    if (t.x != null && t.y != null && t.mapId === dataset?.map.id) {
      cameraRef.current.cx = t.x;
      cameraRef.current.cy = t.y;
      markDirtyRef.current?.(DEFAULT_BURST_MS);
      overviewWakeRef.current?.();
    }
    void locatePlayerNow(false);
  };

  const getViewportBounds = useCallback(() => {
    const container = containerRef.current;
    if (!container || !dataset) return null;
    const w = container.clientWidth;
    const h = container.clientHeight;
    const cam = cameraRef.current;
    if (w <= 0 || h <= 0 || cam.zoom <= 0) return null;
    const halfW = w / (2 * cam.zoom);
    const halfH = h / (2 * cam.zoom);
    return {
      minX: Math.max(0, cam.cx - halfW),
      minY: Math.max(0, cam.cy - halfH),
      maxX: Math.min(dataset.map.width, cam.cx + halfW),
      maxY: Math.min(dataset.map.height, cam.cy + halfH),
    };
  }, [dataset]);

  const panToWorld = useCallback(
    (wx: number, wy: number) => {
      if (!dataset || !Number.isFinite(wx) || !Number.isFinite(wy)) return;
      followPlayerRef.current = false;
      setFollowPlayer(false);
      cameraRef.current.cx = Math.max(0, Math.min(dataset.map.width, wx));
      cameraRef.current.cy = Math.max(0, Math.min(dataset.map.height, wy));
      markDirtyRef.current?.(DEFAULT_BURST_MS);
      overviewWakeRef.current?.();
    },
    [dataset],
  );

  const showTakeoffOverview = Boolean(
    dataset &&
      teleportHint &&
      (!teleportHint.targetMapId || teleportHint.targetMapId === dataset.map.id),
  );
  const modeBannerActive = aerialPickMode || (calibrationOpen && pendingMiniLandmark);

  return (
    <div ref={containerRef} className="@container relative w-full h-full overflow-hidden">
      <canvas
        ref={canvasRef}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={resetPointerDrag}
        onLostPointerCapture={resetPointerDrag}
        onWheel={handleWheel}
        className={`w-full h-full block ${
          calibrationOpen && pendingMiniLandmark
            ? 'cursor-crosshair'
            : aerialPickMode
              ? 'cursor-cell'
              : 'cursor-grab active:cursor-grabbing'
        }`}
      />

      {/* Live Shiny Chipo iridescent alert banner (left-aligned clear of top-right red takeoff card when shown; centered otherwise) */}
      {activeShiny?.active && shinyBannerVisible && (
        <div
          className={`absolute z-20 ${
            showTakeoffOverview
              ? `left-3 ${modeBannerActive ? 'top-14' : 'top-12'} ${
                  inspectorOpen
                    ? 'right-[216px] max-w-[calc(100%-228px)] @[820px]:right-[536px] @[820px]:max-w-[calc(100%-548px)]'
                    : 'right-[216px] max-w-[calc(100%-228px)]'
                } flex justify-start pointer-events-none`
              : `left-1/2 -translate-x-1/2 max-w-[calc(100%-24px)] ${
                  modeBannerActive ? 'top-14' : 'top-11 @[760px]:top-3'
                }`
          }`}
        >
          <ShinyAlertBanner
            variant="canvas"
            sighting={activeShiny}
            soundEnabled={shinySoundEnabled}
            avoidTopRightCard={showTakeoffOverview}
            onLocate={
              activeShiny.worldX != null && activeShiny.worldY != null ? onLocateShiny : undefined
            }
            onToggleSound={onToggleShinySound}
            onDismiss={onDismissShinyBanner}
          />
        </div>
      )}

      {/* Mode banner when picking aerial or calibration point */}
      {(aerialPickMode || (calibrationOpen && pendingMiniLandmark)) && (
        <div className="pointer-events-none absolute top-4 left-1/2 -translate-x-1/2 z-20 px-4 py-2 rounded-full flex items-center gap-2 text-xs font-medium text-amber-700 dark:text-amber-300 bg-white/95 dark:bg-[#0d1422]/94 border border-amber-500/45 shadow-[var(--glass-shadow)]">
          <Compass className="w-3.5 h-3.5 animate-spin" />
          {aerialPickMode
            ? '空中奇遇标注模式：点击地图上的奇遇图标即可切换「空」标记'
            : '请点击地图上与小地图刚选地标完全对应的同一固定点'}
        </div>
      )}

      {/* Bottom-right floating map controls (shifts clear of right inspector so buttons are never occluded) */}
      <div
        className={`absolute bottom-4 z-20 flex flex-col items-end gap-2 transition-[right] duration-200 ${
          inspectorOpen ? 'right-[332px]' : 'right-4'
        }`}
      >
        {layerMenuOpen && (
          <div className="rounded-xl p-3 w-48 space-y-2 text-xs bg-white/95 dark:bg-[#0d1422]/95 border border-[var(--border-subtle)] shadow-[var(--glass-shadow)]">
            <div className="font-semibold text-[var(--text-primary)]">地图叠加图层</div>
            <label className="flex items-center justify-between cursor-pointer py-1">
              <span className="text-[var(--text-secondary)]">显示 Wiki 基础小点</span>
              <input
                type="checkbox"
                checked={showWikiBasePoints}
                onChange={(e) => setShowWikiBasePoints(e.target.checked)}
                className="accent-sky-500"
              />
            </label>
            <label className="flex items-center justify-between cursor-pointer py-1">
              <span className="text-[var(--text-secondary)]">自动跟随角色视野</span>
              <input
                type="checkbox"
                checked={followPlayer}
                onChange={(e) => {
                  followPlayerRef.current = e.target.checked;
                  setFollowPlayer(e.target.checked);
                }}
                className="accent-sky-500"
              />
            </label>
          </div>
        )}

        <div className="rounded-2xl p-1.5 flex flex-col gap-1 bg-white/94 dark:bg-[#0d1422]/92 border border-[var(--border-subtle)] shadow-[var(--glass-shadow)]">
          <button
            onClick={() => zoomAt(1.3)}
            title="放大地图"
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-sky-500/15 text-[var(--text-primary)] transition cursor-pointer"
          >
            <Plus className="w-4 h-4" />
          </button>
          <button
            onClick={() => zoomAt(1 / 1.3)}
            title="缩小地图"
            className="w-9 h-9 rounded-xl flex items-center justify-center hover:bg-sky-500/15 text-[var(--text-primary)] transition cursor-pointer"
          >
            <Minus className="w-4 h-4" />
          </button>
          <div className="h-px bg-[var(--border-subtle)] mx-1.5" />
          <button
            onClick={centerOnPlayer}
            title="回到角色位置（若未定位则自动重新识别）"
            className={`w-9 h-9 rounded-xl flex items-center justify-center transition cursor-pointer ${
              followPlayer && telemetryIsFresh
                ? 'bg-sky-500/20 text-sky-600 dark:text-sky-300'
                : 'hover:bg-sky-500/15 text-[var(--text-primary)]'
            }`}
          >
            <LocateFixed className="w-4 h-4" />
          </button>
          <button
            onClick={() => setLayerMenuOpen((v) => !v)}
            title="图层选项"
            className={`w-9 h-9 rounded-xl flex items-center justify-center transition cursor-pointer ${
              layerMenuOpen
                ? 'bg-sky-500/20 text-sky-600 dark:text-sky-300'
                : 'hover:bg-sky-500/15 text-[var(--text-primary)]'
            }`}
          >
            <Layers className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Top-Right Whole-Map Takeoff Thumbnail Card (auto-shown on teleport suggestions, click-to-pan) */}
      {dataset && (
        <MapTakeoffOverviewCard
          dataset={dataset}
          overviewImgRef={overviewImgRef}
          overviewTilesRef={overviewTilesRef}
          activeRoute={activeRoute}
          teleportHint={teleportHint}
          playerPosRef={overviewPlayerPosRef}
          registerWake={registerOverviewWake}
          getViewportBounds={getViewportBounds}
          onPanToWorld={panToWorld}
          inspectorOpen={inspectorOpen}
        />
      )}

      {/* Subtle top-left region / coordinate badge (isolated memo sub-component, zero AtlasCanvas 11Hz churn) */}
      {dataset && (
        <AtlasCoordBadge
          mapId={dataset.map.id}
          mapName={dataset.map.name}
          activeAreaName={activeArea?.name ?? null}
        />
      )}
    </div>
  );
});
