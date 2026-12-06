import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Crosshair, Map as MapIcon, Minus } from 'lucide-react';
import {
  computeWholeMapThumbnailLayout,
  drawWholeMapDynamicOverlay,
  drawWholeMapStaticBase,
  type OverviewViewportRect,
} from '@/components/map/overviewMiniLayer';
import { shortTeleportLabel } from '@/lib/mapOverviewBounds';
import {
  buildOverlayOverviewAreas,
  buildOverlayOverviewTeleports,
} from '@/lib/overlayPayload';
import { useAtlasStore } from '@/stores/atlasStore';
import type {
  MapDataset,
  OverlayRoutePayload,
  OverlayTeleportHint,
} from '@/types/atlas';

export interface MapTakeoffOverviewCardProps {
  dataset: MapDataset;
  overviewImgRef: React.RefObject<HTMLImageElement | null>;
  overviewTilesRef: React.RefObject<Map<string, HTMLImageElement>>;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  playerPos?: [number, number] | null;
  /** Optional ref for live player coordinates so 11Hz telemetry updates cause zero React re-renders */
  playerPosRef?: React.RefObject<[number, number] | null>;
  /** Optional wake-callback registration so parent canvas can wake 0fps sleep on tile load / pan / move */
  registerWake?: (wake: (() => void) | null) => void;
  getViewportBounds: () => OverviewViewportRect | null;
  onPanToWorld: (wx: number, wy: number) => void;
  inspectorOpen?: boolean;
}

const THUMB_WIDTH_PX = 196;
const THUMB_HEIGHT_PX = 164;
const BURST_MIN_INTERVAL_MS = 15.2;
const RED_PULSE_INTERVAL_MS = 50; // 20fps smooth radar pulse

function isDrawableImage(img: HTMLImageElement | null | undefined): img is HTMLImageElement {
  return Boolean(img && img.complete && img.naturalWidth > 0);
}

function buildTeleportHintKey(hint: OverlayTeleportHint | null | undefined): string {
  if (!hint) return '';
  const fx = hint.facilityPos?.[0] != null ? Math.round(hint.facilityPos[0]) : '';
  const fy = hint.facilityPos?.[1] != null ? Math.round(hint.facilityPos[1]) : '';
  const stableHeadline = hint.reason === 'faster_teleport' ? '' : hint.headline;
  return `${hint.reason}|${hint.targetMapId}|${hint.teleportId ?? ''}|${hint.teleportName}|${stableHeadline}|${fx},${fy}`;
}

export const MapTakeoffOverviewCard: React.FC<MapTakeoffOverviewCardProps> = React.memo(({
  dataset,
  overviewImgRef,
  overviewTilesRef,
  activeRoute = null,
  teleportHint = null,
  playerPos = null,
  playerPosRef,
  registerWake,
  getViewportBounds,
  onPanToWorld,
  inspectorOpen = false,
}) => {
  const isDark = useAtlasStore((s) => s.theme === 'dark');

  const matchedTeleportHint =
    teleportHint &&
    (!teleportHint.targetMapId || teleportHint.targetMapId === dataset.map.id)
      ? teleportHint
      : null;

  const hintKey = buildTeleportHintKey(matchedTeleportHint);

  // Auto-shown whenever teleportHint != null; compact pill when idle
  const [collapsed, setCollapsed] = useState<boolean>(() => !matchedTeleportHint);
  const userOpenedNeutralRef = useRef<boolean>(false);
  const prevHintKeyRef = useRef<string>(hintKey);

  useEffect(() => {
    const prevKey = prevHintKeyRef.current;
    prevHintKeyRef.current = hintKey;
    if (hintKey && hintKey !== prevKey) {
      // A new teleport suggestion arrived (or next route segment) -> auto-reopen
      userOpenedNeutralRef.current = false;
      setCollapsed(false);
    } else if (!hintKey && prevKey && !userOpenedNeutralRef.current) {
      // Teleport suggestion cleared (e.g. arrived / started following) -> return to unobtrusive pill
      setCollapsed(true);
    }
  }, [hintKey]);

  const overviewAreas = useMemo(() => buildOverlayOverviewAreas(dataset), [dataset]);
  const overviewTeleports = useMemo(() => buildOverlayOverviewTeleports(dataset), [dataset]);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const staticCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const staticCacheKeyRef = useRef<string>('');
  const draggingThumbRef = useRef<boolean>(false);
  const markDirtyRef = useRef<(() => void) | null>(null);

  const stateRef = useRef({
    dataset,
    overviewAreas,
    overviewTeleports,
    activeRoute,
    teleportHint: matchedTeleportHint,
    playerPos,
    playerPosRef,
    getViewportBounds,
    isDark,
  });
  stateRef.current = {
    dataset,
    overviewAreas,
    overviewTeleports,
    activeRoute,
    teleportHint: matchedTeleportHint,
    playerPos,
    playerPosRef,
    getViewportBounds,
    isDark,
  };

  // Wake on-demand renderer whenever props/theme change while expanded
  useEffect(() => {
    if (!collapsed) {
      markDirtyRef.current?.();
    }
  }, [
    collapsed,
    dataset,
    overviewAreas,
    overviewTeleports,
    activeRoute,
    matchedTeleportHint,
    playerPos,
    isDark,
  ]);

  // Dual-speed / on-demand HiDPI renderer:
  // - Collapsed or document.hidden -> 0fps (offscreen cache freed on collapse)
  // - Expanded with red pulsing teleportHint -> 20fps (50ms interval)
  // - Expanded neutral overview (no red pulse) -> 0fps sleep, wakes on demand
  useEffect(() => {
    if (collapsed) {
      if (staticCanvasRef.current) {
        staticCanvasRef.current.width = 0;
        staticCanvasRef.current.height = 0;
        staticCanvasRef.current = null;
      }
      staticCacheKeyRef.current = '';
      registerWake?.(null);
      return;
    }

    let rafId = 0;
    let sleepTimerId: ReturnType<typeof setTimeout> | null = null;
    let disposed = false;
    let dirty = true;
    let lastPaintMs = 0;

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

    const hasPulseAnimation = (): boolean => {
      const hint = stateRef.current.teleportHint;
      return Boolean(hint && (hint.facilityPos || hint.entryLineTo));
    };

    const markDirty = () => {
      dirty = true;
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
    registerWake?.(markDirty);

    const paintFrame = (ts: number) => {
      const canvas = canvasRef.current;
      if (!canvas) return;

      const dpr = window.devicePixelRatio || 1;
      const w = canvas.clientWidth || THUMB_WIDTH_PX;
      const h = canvas.clientHeight || THUMB_HEIGHT_PX;
      if (w <= 0 || h <= 0) return;

      const targetW = Math.floor(w * dpr);
      const targetH = Math.floor(h * dpr);
      if (canvas.width !== targetW || canvas.height !== targetH) {
        canvas.width = targetW;
        canvas.height = targetH;
      }

      const ctx = canvas.getContext('2d');
      if (!ctx) return;

      const cur = stateRef.current;
      const map = cur.dataset.map;
      const livePlayerPos = cur.playerPosRef ? cur.playerPosRef.current : cur.playerPos;

      const layout = computeWholeMapThumbnailLayout({
        viewW: w,
        viewH: h,
        mapWidth: map.width,
        mapHeight: map.height,
        overviewTeleports: cur.overviewTeleports,
        activeRoute: cur.activeRoute,
        teleportHint: cur.teleportHint,
        playerPos: livePlayerPos,
      });

      // Count loaded base imagery so static offscreen cache invalidates as tiles finish loading
      let tilesLoadedVersion = 0;
      if (map.overviewImage) {
        tilesLoadedVersion = isDrawableImage(overviewImgRef.current) ? 1 : 0;
      } else if (map.tileGrid) {
        const { zoom: baseZ, left, right, top, bottom } = map.tileGrid;
        const tilesMap = overviewTilesRef.current;
        for (let ty = top; ty <= bottom; ty++) {
          for (let tx = left; tx <= right; tx++) {
            if (isDrawableImage(tilesMap.get(`${map.id}/${baseZ}/${tx}/${ty}`))) {
              tilesLoadedVersion += 1;
            }
          }
        }
      }

      const b = layout.bounds;
      const boundsKey = `${Math.round(b.minX)},${Math.round(b.minY)},${Math.round(b.maxX)},${Math.round(b.maxY)}`;
      const tpHint = cur.teleportHint;
      const tpHintFacilityKey = tpHint?.facilityPos
        ? `${Math.round(tpHint.facilityPos[0])},${Math.round(tpHint.facilityPos[1])}`
        : '';
      const tpHintKey = tpHint
        ? `${tpHint.teleportId ?? ''}:${tpHint.targetMapId ?? ''}:${tpHint.teleportName}:${tpHintFacilityKey}`
        : '';
      const staticKey = `${map.id}|${w}x${h}@${dpr}|${boundsKey}|t=${tilesLoadedVersion}|a=${cur.overviewAreas.length}|tp=${cur.overviewTeleports.length}|d=${cur.isDark ? 1 : 0}|th=${tpHintKey}`;

      if (!staticCanvasRef.current || staticCacheKeyRef.current !== staticKey) {
        const offscreen = staticCanvasRef.current ?? document.createElement('canvas');
        if (offscreen.width !== targetW || offscreen.height !== targetH) {
          offscreen.width = targetW;
          offscreen.height = targetH;
        }
        const sctx = offscreen.getContext('2d');
        if (sctx) {
          sctx.setTransform(1, 0, 0, 1, 0, 0);
          sctx.save();
          try {
            sctx.scale(dpr, dpr);
            drawWholeMapStaticBase(sctx, {
              viewW: w,
              viewH: h,
              mapWidth: map.width,
              mapHeight: map.height,
              layout,
              overviewImage: overviewImgRef.current,
              tileGrid: map.tileGrid,
              getTileImage: (tz, tx, ty) =>
                overviewTilesRef.current.get(`${map.id}/${tz}/${tx}/${ty}`),
              overviewAreas: cur.overviewAreas,
              overviewTeleports: cur.overviewTeleports,
              teleportHint: cur.teleportHint,
            });
          } finally {
            sctx.restore();
          }
          staticCanvasRef.current = offscreen;
          staticCacheKeyRef.current = staticKey;
        }
      }

      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.save();
      try {
        ctx.scale(dpr, dpr);
        drawWholeMapDynamicOverlay(ctx, {
          viewW: w,
          viewH: h,
          layout,
          staticCanvas: staticCanvasRef.current,
          activeRoute: cur.activeRoute,
          teleportHint: cur.teleportHint,
          playerPos: livePlayerPos,
          viewportBounds: cur.getViewportBounds(),
          nowMs: ts,
        });
      } finally {
        ctx.restore();
      }
    };

    const tick = (ts: number) => {
      rafId = 0;
      if (disposed || document.hidden) return;

      const now = performance.now();
      const pulsing = hasPulseAnimation();

      if (lastPaintMs > 0) {
        const elapsed = now - lastPaintMs;
        if (dirty || draggingThumbRef.current) {
          if (elapsed < BURST_MIN_INTERVAL_MS) {
            rafId = requestAnimationFrame(tick);
            return;
          }
        } else if (!pulsing) {
          return;
        } else if (elapsed < RED_PULSE_INTERVAL_MS - 2) {
          const waitMs = Math.max(4, Math.floor(RED_PULSE_INTERVAL_MS - elapsed - 4));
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

      try {
        paintFrame(ts);
      } catch {
        // Guard against transient WebView2 canvas/image errors so the thumbnail scheduler never stalls
      } finally {
        if (!disposed && !document.hidden) {
          if (dirty || draggingThumbRef.current) {
            if (rafId === 0) {
              rafId = requestAnimationFrame(tick);
            }
          } else if (hasPulseAnimation()) {
            // 20fps (50ms interval) smooth red radar pulse with low-wakeup timer
            if (sleepTimerId === null && rafId === 0) {
              const spent = performance.now() - lastPaintMs;
              const waitMs = Math.max(8, Math.floor(RED_PULSE_INTERVAL_MS - spent - 6));
              sleepTimerId = setTimeout(() => {
                sleepTimerId = null;
                if (!disposed && !document.hidden && rafId === 0) {
                  rafId = requestAnimationFrame(tick);
                }
              }, waitMs);
            }
          }
          // Otherwise: stationary neutral thumbnail -> 0fps sleep!
        }
      }
    };

    const handleVisibility = () => {
      if (document.hidden) {
        cancelScheduled();
      } else {
        markDirty();
      }
    };

    markDirty();
    document.addEventListener('visibilitychange', handleVisibility);
    return () => {
      disposed = true;
      markDirtyRef.current = null;
      registerWake?.(null);
      document.removeEventListener('visibilitychange', handleVisibility);
      cancelScheduled();
      if (staticCanvasRef.current) {
        staticCanvasRef.current.width = 0;
        staticCanvasRef.current.height = 0;
        staticCanvasRef.current = null;
      }
      staticCacheKeyRef.current = '';
    };
  }, [collapsed, overviewImgRef, overviewTilesRef, registerWake]);

  const panFromClientEvent = (clientX: number, clientY: number) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const sx = clientX - rect.left;
    const sy = clientY - rect.top;

    const cur = stateRef.current;
    const livePlayerPos = cur.playerPosRef ? cur.playerPosRef.current : cur.playerPos;
    const { transform } = computeWholeMapThumbnailLayout({
      viewW: rect.width,
      viewH: rect.height,
      mapWidth: cur.dataset.map.width,
      mapHeight: cur.dataset.map.height,
      overviewTeleports: cur.overviewTeleports,
      activeRoute: cur.activeRoute,
      teleportHint: cur.teleportHint,
      playerPos: livePlayerPos,
    });
    const [wx, wy] = transform.toWorld(sx, sy);
    if (!Number.isFinite(wx) || !Number.isFinite(wy)) return;
    onPanToWorld(
      Math.max(0, Math.min(cur.dataset.map.width, wx)),
      Math.max(0, Math.min(cur.dataset.map.height, wy)),
    );
    markDirtyRef.current?.();
  };

  const handleCanvasPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    e.stopPropagation();
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    draggingThumbRef.current = true;
    panFromClientEvent(e.clientX, e.clientY);
  };

  const handleCanvasPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    e.stopPropagation();
    if (!draggingThumbRef.current) return;
    panFromClientEvent(e.clientX, e.clientY);
  };

  const handleCanvasPointerEnd = (e: React.PointerEvent<HTMLCanvasElement>) => {
    e.stopPropagation();
    draggingThumbRef.current = false;
    markDirtyRef.current?.();
  };

  const handleLocateRedTeleport = () => {
    if (!matchedTeleportHint) return;
    const target =
      matchedTeleportHint.facilityPos ??
      matchedTeleportHint.landingPos ??
      matchedTeleportHint.entryLineTo;
    if (target && Number.isFinite(target[0]) && Number.isFinite(target[1])) {
      onPanToWorld(target[0], target[1]);
      markDirtyRef.current?.();
    }
  };

  const rightPositionClass = inspectorOpen ? 'right-[332px]' : 'right-3';
  const shortTpName = matchedTeleportHint
    ? shortTeleportLabel(matchedTeleportHint.teleportName) || matchedTeleportHint.teleportName
    : null;

  if (collapsed) {
    return (
      <div
        onPointerDown={(e) => e.stopPropagation()}
        onWheel={(e) => e.stopPropagation()}
        className={`absolute top-3 ${rightPositionClass} z-20 transition-[right] duration-200`}
      >
        <button
          type="button"
          onClick={() => {
            if (!matchedTeleportHint) {
              userOpenedNeutralRef.current = true;
            }
            setCollapsed(false);
          }}
          title={
            matchedTeleportHint
              ? `展开全图缩略定位：${matchedTeleportHint.teleportName}`
              : `展开 ${dataset.map.name} 全图缩略`
          }
          className={`h-7 px-2.5 rounded-full border inline-flex items-center gap-1.5 text-[11px] font-semibold transition cursor-pointer ${
            matchedTeleportHint
              ? 'bg-rose-950/95 border-rose-500/80 text-rose-100 shadow-[0_4px_16px_rgba(244,63,94,0.34)] hover:bg-rose-900/95'
              : 'bg-slate-900/92 border-slate-500/45 text-slate-100 shadow-[0_4px_14px_rgba(2,6,23,0.42)] hover:border-sky-400/65 hover:text-white'
          }`}
        >
          {matchedTeleportHint ? (
            <>
              <span className="w-2 h-2 rounded-full bg-rose-500 shadow-[0_0_8px_#f43f5e] shrink-0" />
              <span>传送缩略</span>
            </>
          ) : (
            <>
              <MapIcon className="w-3 h-3 text-sky-400 shrink-0" />
              <span>全图缩略</span>
            </>
          )}
        </button>
      </div>
    );
  }

  return (
    <div
      onPointerDown={(e) => e.stopPropagation()}
      onWheel={(e) => e.stopPropagation()}
      className={`absolute top-3 ${rightPositionClass} z-20 w-[196px] rounded-2xl overflow-hidden bg-slate-950/95 border transition-[right] duration-200 select-none ${
        matchedTeleportHint
          ? 'border-rose-500/80 shadow-[0_8px_24px_rgba(244,63,94,0.28)]'
          : 'border-sky-400/45 shadow-[0_8px_24px_rgba(2,6,23,0.45)]'
      }`}
    >
      {/* Top Header Bar */}
      <div
        className={`h-[28px] px-2.5 flex items-center justify-between gap-1.5 border-b ${
          matchedTeleportHint
            ? 'bg-rose-950/95 border-rose-500/45'
            : 'bg-slate-900/95 border-sky-400/30'
        }`}
      >
        <div className="flex items-center gap-1.5 min-w-0">
          <span
            className={`w-2 h-2 rounded-full shrink-0 ${
              matchedTeleportHint
                ? 'bg-rose-500 shadow-[0_0_8px_#f43f5e]'
                : 'bg-sky-400'
            }`}
          />
          <span
            title={
              matchedTeleportHint
                ? `建议传送 · ${matchedTeleportHint.teleportName}`
                : `${dataset.map.name} · 全图缩略`
            }
            className={`text-[11px] font-bold truncate ${
              matchedTeleportHint ? 'text-rose-100' : 'text-sky-100'
            }`}
          >
            {matchedTeleportHint ? `建议传送 · ${shortTpName}` : `${dataset.map.name} · 全图`}
          </span>
        </div>
        <button
          type="button"
          onClick={() => {
            userOpenedNeutralRef.current = false;
            setCollapsed(true);
          }}
          title="收起缩略图"
          aria-label="收起缩略图"
          className={`w-5 h-5 rounded-md flex items-center justify-center shrink-0 transition cursor-pointer ${
            matchedTeleportHint
              ? 'text-rose-200 hover:text-white hover:bg-rose-500/30'
              : 'text-slate-300 hover:text-white hover:bg-slate-700/60'
          }`}
        >
          <Minus className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* 196×164px Crisp HiDPI Click-to-Pan Thumbnail Canvas */}
      <div className="w-[196px] h-[164px] relative bg-slate-950">
        <canvas
          ref={canvasRef}
          onPointerDown={handleCanvasPointerDown}
          onPointerMove={handleCanvasPointerMove}
          onPointerUp={handleCanvasPointerEnd}
          onPointerCancel={handleCanvasPointerEnd}
          onLostPointerCapture={handleCanvasPointerEnd}
          title="点击或拖动缩略图直接跳转大地图视野"
          className="w-full h-full block cursor-crosshair"
        />
      </div>

      {/* Compact Footer Button / Hint */}
      {matchedTeleportHint ? (
        <button
          type="button"
          onClick={handleLocateRedTeleport}
          className="w-full h-[28px] px-2.5 bg-rose-500/20 hover:bg-rose-500/35 border-t border-rose-500/40 text-[11px] font-semibold text-rose-100 flex items-center justify-center gap-1.5 transition cursor-pointer"
        >
          <Crosshair className="w-3 h-3 text-rose-300 shrink-0" />
          <span>定位红标传送点</span>
        </button>
      ) : (
        <div className="w-full h-[24px] px-2.5 bg-slate-900/90 border-t border-slate-700/50 text-[10px] text-slate-400 flex items-center justify-center">
          点击缩略图快速跳转视野
        </div>
      )}
    </div>
  );
});
