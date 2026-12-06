import React, { useEffect, useRef, useState } from 'react';
import { Map as MapIcon, Maximize2, Minimize2, X } from 'lucide-react';
import { ShinyAlertBanner } from '@/components/common/ShinyAlertBanner';
import { drawWholeMapThumbnail } from '@/components/map/overviewMiniLayer';
import { OverlayTeleportPill } from '@/components/map/OverlayTeleportPill';
import { drawRouteAndTeleportLayer } from '@/components/map/routeCanvasLayer';
import { drawShinyBeacon } from '@/components/map/shinyCanvasLayer';
import { shortTeleportLabel } from '@/lib/mapOverviewBounds';
import {
  OVERLAY_MAX_ZOOM,
  OVERLAY_MIN_ZOOM,
  resolveOverlayTelemetry,
  type OverlayLiveTelemetrySlice,
} from '@/lib/overlayPayload';
import type {
  OverlayHudPayload,
  OverlayMapMarker,
  OverlayOverviewTeleport,
  ShinySightingEvent,
} from '@/types/atlas';

const ENCOUNTER_ICON_FILES: Record<string, string> = {
  ChipoPuzzle: 'icons/kibo-puzzle.png',
  ExplorationChallenge: 'icons/challenge.png',
  Umi: 'icons/wumi.png',
  Astraxiom: 'icons/astraxiom.png',
};

function unitsPerTile(zoom: number): number {
  return 256 * Math.pow(2, 7 - zoom);
}

function isDrawableImage(img: HTMLImageElement | null | undefined): img is HTMLImageElement {
  return Boolean(img && img.complete && img.naturalWidth > 0);
}

function clampZoom(z: number): number {
  if (!Number.isFinite(z)) return 0.5;
  return Math.max(OVERLAY_MIN_ZOOM, Math.min(OVERLAY_MAX_ZOOM, z));
}

function deriveAssetBaseUrl(
  overviewImage: string | null,
  tileBaseUrl: string | null,
): string | null {
  if (tileBaseUrl) {
    const idx = tileBaseUrl.indexOf('/maps/tiles/');
    if (idx > 0) return tileBaseUrl.slice(0, idx);
    const mapIdx = tileBaseUrl.indexOf('/maps/');
    if (mapIdx > 0) return tileBaseUrl.slice(0, mapIdx);
  }
  if (overviewImage) {
    const idx = overviewImage.indexOf('/maps/');
    if (idx > 0) return overviewImage.slice(0, idx);
  }
  return null;
}

function clipSegmentToViewport(
  sx: number,
  sy: number,
  tx: number,
  ty: number,
  w: number,
  h: number,
  pad: number,
): { ex: number; ey: number; clipped: boolean } {
  if (tx >= pad && tx <= w - pad && ty >= pad && ty <= h - pad) {
    return { ex: tx, ey: ty, clipped: false };
  }
  const dx = tx - sx;
  const dy = ty - sy;
  let ratio = 1;
  if (tx < pad && dx < 0) ratio = Math.min(ratio, (pad - sx) / dx);
  if (tx > w - pad && dx > 0) ratio = Math.min(ratio, (w - pad - sx) / dx);
  if (ty < pad && dy < 0) ratio = Math.min(ratio, (pad - sy) / dy);
  if (ty > h - pad && dy > 0) ratio = Math.min(ratio, (h - pad - sy) / dy);
  ratio = Math.max(0, Math.min(1, ratio));
  return {
    ex: sx + dx * ratio,
    ey: sy + dy * ratio,
    clipped: true,
  };
}

function resolveOverviewTeleports(hud: OverlayHudPayload): readonly OverlayOverviewTeleport[] {
  if (hud.overviewTeleports && hud.overviewTeleports.length > 0) {
    return hud.overviewTeleports;
  }
  return hud.markers
    .filter((m) => m.kind === 'Teleport')
    .map((m) => ({ id: m.id, name: '', x: m.x, y: m.y }));
}

function computeHasActiveAnim(
  hud: OverlayHudPayload,
  shiny: ShinySightingEvent | null,
): boolean {
  if (hud.targetX != null && hud.targetY != null) return true;
  if (hud.activeRoute) return true;
  if (
    hud.teleportHint &&
    (!hud.teleportHint.targetMapId || hud.teleportHint.targetMapId === hud.mapId)
  ) {
    return true;
  }
  if (
    shiny?.active &&
    hud.shinyRadarEnabled !== false &&
    shiny.mapId === hud.mapId &&
    shiny.worldX != null &&
    shiny.worldY != null &&
    Number.isFinite(shiny.worldX) &&
    Number.isFinite(shiny.worldY)
  ) {
    return true;
  }
  return false;
}

export interface OverlayMiniMapProps {
  hud: OverlayHudPayload;
  liveX?: number | null;
  liveY?: number | null;
  liveHeading?: number | null;
  liveFresh: boolean;
  zoom: number;
  onWheelZoom?: (nextZoom: number) => void;
  activeShiny?: ShinySightingEvent | null;
  onToggleShinySound?: () => void;
  paused?: boolean;
  liveTeleRef?: React.RefObject<OverlayLiveTelemetrySlice | null>;
  onLiveTeleWakeRef?: React.MutableRefObject<(() => void) | null>;
}

const OverlayMiniMapImpl: React.FC<OverlayMiniMapProps> = ({
  hud,
  liveX,
  liveY,
  liveHeading,
  liveFresh,
  zoom,
  onWheelZoom,
  activeShiny,
  onToggleShinySound,
  paused = false,
  liveTeleRef,
  onLiveTeleWakeRef,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const thumbCanvasRef = useRef<HTMLCanvasElement | null>(null);

  const [manualOverviewOpen, setManualOverviewOpen] = useState(false);
  const [overviewExpanded, setOverviewExpanded] = useState(false);
  const [dismissedShinyId, setDismissedShinyId] = useState<string | null>(null);

  const effectiveShiny = activeShiny !== undefined ? activeShiny : (hud.activeShiny ?? null);

  useEffect(() => {
    if (!effectiveShiny?.active) {
      setDismissedShinyId(null);
    } else if (dismissedShinyId && effectiveShiny.id !== dismissedShinyId) {
      setDismissedShinyId(null);
    }
  }, [effectiveShiny?.active, effectiveShiny?.id, dismissedShinyId]);

  const prevRoutePhaseRef = useRef<string | null>(hud.activeRoute?.phase ?? null);
  const prevMapIdRef = useRef<string>(hud.mapId);
  const sameMapTeleportHint =
    hud.teleportHint &&
    (!hud.teleportHint.targetMapId || hud.teleportHint.targetMapId === hud.mapId)
      ? hud.teleportHint
      : null;
  const hasSameMapTeleportHint = Boolean(sameMapTeleportHint);
  const prevHasTeleportHintRef = useRef<boolean>(hasSameMapTeleportHint);

  // Auto-collapse expanded whole-map preview when player arrives on route segment (need_teleport -> following)
  useEffect(() => {
    const curPhase = hud.activeRoute?.phase ?? null;
    if (prevRoutePhaseRef.current === 'need_teleport' && curPhase === 'following') {
      setOverviewExpanded(false);
      setManualOverviewOpen(false);
    }
    prevRoutePhaseRef.current = curPhase;
  }, [hud.activeRoute?.phase]);

  // Auto-collapse expanded preview when a smart/route teleport hint clears (unless user manually opened overview)
  useEffect(() => {
    if (prevHasTeleportHintRef.current && !hasSameMapTeleportHint && !manualOverviewOpen) {
      setOverviewExpanded(false);
    }
    prevHasTeleportHintRef.current = hasSameMapTeleportHint;
  }, [hasSameMapTeleportHint, manualOverviewOpen]);

  useEffect(() => {
    if (prevMapIdRef.current !== hud.mapId) {
      prevMapIdRef.current = hud.mapId;
      setOverviewExpanded(false);
    }
  }, [hud.mapId]);

  const showThumbnailBox = Boolean(sameMapTeleportHint || manualOverviewOpen || overviewExpanded);

  // Cached map imagery keyed by mapId so marker/telemetry updates never flicker
  const unmountedRef = useRef(false);
  const loadedMapKeyRef = useRef<string>('');
  const overviewImgRef = useRef<HTMLImageElement | null>(null);
  const tilesRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const iconsBaseRef = useRef<string>('');
  const iconsRef = useRef<Map<string, HTMLImageElement>>(new Map());
  const wakeOrRecoverRef = useRef<(() => void) | null>(null);
  const cancelLoopRef = useRef<(() => void) | null>(null);
  const dirtyRef = useRef<boolean>(true);
  const motionBurstUntilRef = useRef<number>(0);
  const lastWakeSignalRef = useRef({
    hud,
    liveX,
    liveY,
    liveHeading,
    liveFresh,
    zoom,
    showThumbnailBox,
    overviewExpanded,
    effectiveShiny,
    paused,
  });

  useEffect(() => {
    unmountedRef.current = false;
    return () => {
      unmountedRef.current = true;
    };
  }, []);

  // Wake rAF loop (or cancel immediately when paused in non-overlay desktop modes)
  useEffect(() => {
    const prev = lastWakeSignalRef.current;
    const motionChanged =
      !Object.is(prev.liveX, liveX) ||
      !Object.is(prev.liveY, liveY) ||
      !Object.is(prev.liveHeading, liveHeading) ||
      !Object.is(prev.zoom, zoom);
    const resumed = prev.paused && !paused;
    const changed =
      prev.hud !== hud ||
      motionChanged ||
      prev.liveFresh !== liveFresh ||
      prev.showThumbnailBox !== showThumbnailBox ||
      prev.overviewExpanded !== overviewExpanded ||
      prev.effectiveShiny !== effectiveShiny ||
      prev.paused !== paused;
    if (!changed) return;
    lastWakeSignalRef.current = {
      hud,
      liveX,
      liveY,
      liveHeading,
      liveFresh,
      zoom,
      showThumbnailBox,
      overviewExpanded,
      effectiveShiny,
      paused,
    };
    if (paused) {
      cancelLoopRef.current?.();
      return;
    }
    dirtyRef.current = true;
    if (motionChanged || resumed) {
      motionBurstUntilRef.current = performance.now() + 280;
    }
    wakeOrRecoverRef.current?.();
  }, [
    hud,
    liveX,
    liveY,
    liveHeading,
    liveFresh,
    zoom,
    showThumbnailBox,
    overviewExpanded,
    effectiveShiny,
    paused,
  ]);

  // Mutable smooth camera state
  const cameraRef = useRef({
    mapId: '',
    cx: 0,
    cy: 0,
    initialized: false,
  });

  // Latest props ref consumed by a single stable rAF render loop
  const stateRef = useRef({
    hud,
    liveX,
    liveY,
    liveHeading,
    liveFresh,
    zoom: clampZoom(zoom),
    onWheelZoom,
    showThumbnailBox,
    overviewExpanded,
    activeShiny: effectiveShiny,
    paused,
    liveTeleRef,
  });
  stateRef.current = {
    hud,
    liveX,
    liveY,
    liveHeading,
    liveFresh,
    zoom: clampZoom(zoom),
    onWheelZoom,
    showThumbnailBox,
    overviewExpanded,
    activeShiny: effectiveShiny,
    paused,
    liveTeleRef,
  };

  // Expose zero-React-render imperative wake trigger for 90ms liveTeleRef mutations
  useEffect(() => {
    if (!onLiveTeleWakeRef) return;
    const triggerLiveWake = () => {
      if (stateRef.current.paused) return;
      dirtyRef.current = true;
      motionBurstUntilRef.current = performance.now() + 280;
      wakeOrRecoverRef.current?.();
    };
    onLiveTeleWakeRef.current = triggerLiveWake;
    return () => {
      if (onLiveTeleWakeRef.current === triggerLiveWake) {
        onLiveTeleWakeRef.current = null;
      }
    };
  }, [onLiveTeleWakeRef]);

  const tileZoom = hud.tileGrid?.zoom ?? null;
  const tileLeft = hud.tileGrid?.left ?? null;
  const tileRight = hud.tileGrid?.right ?? null;
  const tileTop = hud.tileGrid?.top ?? null;
  const tileBottom = hud.tileGrid?.bottom ?? null;
  const mapKey = `${hud.mapId}|${hud.overviewImage ?? ''}|${hud.tileBaseUrl ?? ''}|${tileZoom ?? ''}:${tileLeft ?? ''}:${tileRight ?? ''}:${tileTop ?? ''}:${tileBottom ?? ''}`;

  // Load overview image or offline tileGrid once per map (primitive deps avoid canceling in-flight loads)
  useEffect(() => {
    if (loadedMapKeyRef.current === mapKey) return;
    loadedMapKeyRef.current = mapKey;

    overviewImgRef.current = null;
    tilesRef.current.clear();

    if (hud.overviewImage) {
      const img = new Image();
      img.onload = () => {
        if (!unmountedRef.current && loadedMapKeyRef.current === mapKey) {
          overviewImgRef.current = img;
          dirtyRef.current = true;
          wakeOrRecoverRef.current?.();
        }
      };
      img.src = hud.overviewImage;
    } else if (
      tileZoom != null &&
      tileLeft != null &&
      tileRight != null &&
      tileTop != null &&
      tileBottom != null &&
      hud.tileBaseUrl
    ) {
      const baseUrl = hud.tileBaseUrl.replace(/\/+$/, '');
      for (let ty = tileTop; ty <= tileBottom; ty++) {
        for (let tx = tileLeft; tx <= tileRight; tx++) {
          const tileKey = `${tileZoom}/${tx}/${ty}`;
          const img = new Image();
          img.onload = () => {
            if (!unmountedRef.current && loadedMapKeyRef.current === mapKey) {
              tilesRef.current.set(tileKey, img);
              dirtyRef.current = true;
              wakeOrRecoverRef.current?.();
            }
          };
          img.src = `${baseUrl}/${tileZoom}/${tx}_${ty}.png`;
        }
      }
    }
  }, [mapKey, hud.overviewImage, hud.tileBaseUrl, tileZoom, tileLeft, tileRight, tileTop, tileBottom]);

  const iconAssetBase = deriveAssetBaseUrl(hud.overviewImage, hud.tileBaseUrl);

  // Load crisp native encounter icons once per derived asset base URL
  useEffect(() => {
    if (!iconAssetBase || iconsBaseRef.current === iconAssetBase) return;
    iconsBaseRef.current = iconAssetBase;
    iconsRef.current.clear();

    for (const [kind, relPath] of Object.entries(ENCOUNTER_ICON_FILES)) {
      const img = new Image();
      img.onload = () => {
        if (!unmountedRef.current && iconsBaseRef.current === iconAssetBase) {
          iconsRef.current.set(kind, img);
          dirtyRef.current = true;
          wakeOrRecoverRef.current?.();
        }
      };
      img.src = `${iconAssetBase}/${relPath}`;
    }
  }, [iconAssetBase]);

  // Native non-passive wheel handler for smooth zoom when interactive === true
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const handleWheel = (e: WheelEvent) => {
      const cur = stateRef.current;
      if (!cur.hud.interactive || !cur.onWheelZoom || cur.overviewExpanded) return;
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.14 : 1 / 1.14;
      const next = clampZoom(Number((cur.zoom * factor).toFixed(3)));
      if (Math.abs(next - cur.zoom) > 0.001) {
        cur.onWheelZoom(next);
      }
    };
    el.addEventListener('wheel', handleWheel, { passive: false });
    return () => {
      el.removeEventListener('wheel', handleWheel);
    };
  }, []);

  // Single high-DPI dual-speed / on-demand Canvas render loop (60fps burst / 20fps pulse / 0fps sleep)
  useEffect(() => {
    let rafId = 0;
    let idleTimerId: number | null = null;
    let oneShotRafId = 0;
    let fallbackTimerId: number | null = null;
    let lastPaintNow = 0;
    let lastPaintedAnimated = false;
    let cameraSettling = false;
    let disposed = false;
    let vignetteCache: { w: number; h: number; grad: CanvasGradient } | null = null;

    const drawMarker = (
      ctx: CanvasRenderingContext2D,
      m: OverlayMapMarker,
      sx: number,
      sy: number,
      ts: number,
    ) => {
      if (m.kind === 'Teleport') {
        const s = m.isTarget ? 6 : 4.5;
        ctx.save();
        ctx.translate(sx, sy);
        ctx.rotate(Math.PI / 4);
        ctx.fillStyle = 'rgba(7, 14, 28, 0.85)';
        ctx.fillRect(-s - 1.5, -s - 1.5, (s + 1.5) * 2, (s + 1.5) * 2);
        ctx.fillStyle = '#38bdf8';
        ctx.fillRect(-s, -s, s * 2, s * 2);
        ctx.fillStyle = '#e0f2fe';
        ctx.fillRect(-s * 0.4, -s * 0.4, s * 0.8, s * 0.8);
        ctx.restore();
        return;
      }

      const rawIconImg = iconsRef.current.get(m.kind);
      const iconImg = isDrawableImage(rawIconImg) ? rawIconImg : null;
      const radius = m.isTarget ? 10.5 : iconImg ? 9 : 6.2;

      // Crisp double cyan halo for aerial points (zero shadowBlur overhead)
      if (m.isAerial) {
        ctx.save();
        ctx.beginPath();
        ctx.arc(sx, sy, radius + 4.8, 0, Math.PI * 2);
        ctx.strokeStyle = 'rgba(56, 189, 248, 0.28)';
        ctx.lineWidth = 3.2;
        ctx.stroke();

        ctx.beginPath();
        ctx.arc(sx, sy, radius + 3.6, 0, Math.PI * 2);
        ctx.strokeStyle = 'rgba(56, 189, 248, 0.85)';
        ctx.lineWidth = 1.5;
        ctx.stroke();
        ctx.restore();
      }

      // Animated pulsing golden beacon around active target (2-pass halo, zero shadowBlur)
      if (m.isTarget) {
        const pulse = 1 + 0.2 * Math.sin(ts / 240);
        const ringR = (radius + 5.5) * pulse;
        ctx.save();
        ctx.beginPath();
        ctx.arc(sx, sy, ringR, 0, Math.PI * 2);
        ctx.strokeStyle = 'rgba(245, 185, 66, 0.28)';
        ctx.lineWidth = 6.2;
        ctx.stroke();
        ctx.strokeStyle = 'rgba(245, 185, 66, 0.92)';
        ctx.lineWidth = 2.2;
        ctx.stroke();
        ctx.restore();
      }

      // Outer dark halo + crisp medallion/dot
      ctx.save();
      ctx.beginPath();
      ctx.arc(sx, sy, radius + 1.6, 0, Math.PI * 2);
      ctx.fillStyle = 'rgba(6, 11, 22, 0.9)';
      ctx.fill();

      ctx.beginPath();
      ctx.arc(sx, sy, radius, 0, Math.PI * 2);
      ctx.fillStyle = iconImg
        ? 'rgba(13, 35, 52, 0.94)'
        : m.kind === 'ChipoSpawn'
          ? m.isConditional
            ? 'rgba(88, 28, 135, 0.92)'
            : 'rgba(146, 64, 14, 0.92)'
          : m.color;
      ctx.fill();

      if (iconImg) {
        const drawSize = radius * 1.48;
        ctx.drawImage(iconImg, sx - drawSize / 2, sy - drawSize / 2, drawSize, drawSize);
      } else {
        ctx.beginPath();
        ctx.arc(sx, sy, radius * 0.44, 0, Math.PI * 2);
        ctx.fillStyle = m.kind === 'ChipoSpawn' ? m.color : '#ffffff';
        ctx.fill();
      }

      ctx.beginPath();
      ctx.arc(sx, sy, radius, 0, Math.PI * 2);
      if (m.isConditional) ctx.setLineDash([3, 2.5]);
      ctx.lineWidth = m.isTarget ? 2.2 : 1.5;
      ctx.strokeStyle = m.isTarget ? '#F5B942' : iconImg ? m.color : '#F8FAFC';
      ctx.stroke();
      ctx.restore();
    };

    const drawOffscreenChevron = (
      ctx: CanvasRenderingContext2D,
      ex: number,
      ey: number,
      angle: number,
      ts: number,
    ) => {
      const pulse = 1 + 0.1 * Math.sin(ts / 220);
      ctx.save();
      ctx.translate(ex, ey);
      ctx.rotate(angle);
      ctx.scale(pulse, pulse);

      // Glow disc behind chevron
      ctx.beginPath();
      ctx.arc(0, 0, 10, 0, Math.PI * 2);
      ctx.fillStyle = 'rgba(11, 16, 27, 0.82)';
      ctx.fill();
      ctx.strokeStyle = 'rgba(245, 185, 66, 0.72)';
      ctx.lineWidth = 1.4;
      ctx.stroke();

      // Glowing golden directional chevron arrow (2-pass halo, zero shadowBlur)
      ctx.beginPath();
      ctx.moveTo(6.5, 0);
      ctx.lineTo(-4.5, -5.8);
      ctx.lineTo(-1.8, 0);
      ctx.lineTo(-4.5, 5.8);
      ctx.closePath();
      ctx.lineJoin = 'round';
      ctx.strokeStyle = 'rgba(245, 185, 66, 0.34)';
      ctx.lineWidth = 4.6;
      ctx.stroke();
      ctx.fillStyle = '#F5B942';
      ctx.fill();
      ctx.strokeStyle = '#FFFBEB';
      ctx.lineWidth = 1.2;
      ctx.stroke();
      ctx.restore();
    };

    const clearRecoveryTimers = () => {
      if (oneShotRafId !== 0) {
        cancelAnimationFrame(oneShotRafId);
        oneShotRafId = 0;
      }
      if (fallbackTimerId !== null) {
        window.clearTimeout(fallbackTimerId);
        fallbackTimerId = null;
      }
    };

    const clearIdleTimer = () => {
      if (idleTimerId !== null) {
        window.clearTimeout(idleTimerId);
        idleTimerId = null;
      }
    };

    const cancelLoop = () => {
      if (rafId !== 0) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      clearIdleTimer();
      clearRecoveryTimers();
    };

    const paintFrame = (
      ts: number,
      animateIdleEffects: boolean,
    ): { hasActiveAnim: boolean; cameraSettling: boolean } => {
      const canvas = canvasRef.current;
      const container = containerRef.current;
      if (!canvas || !container) return { hasActiveAnim: false, cameraSettling: false };

      const dpr = window.devicePixelRatio || 1;
      const w = container.clientWidth;
      const h = container.clientHeight;
      if (w <= 0 || h <= 0) return { hasActiveAnim: false, cameraSettling: false };

      const targetW = Math.floor(w * dpr);
      const targetH = Math.floor(h * dpr);
      if (canvas.width !== targetW || canvas.height !== targetH) {
        canvas.width = targetW;
        canvas.height = targetH;
      }

      const ctx = canvas.getContext('2d');
      if (!ctx) return { hasActiveAnim: false, cameraSettling: false };

      const cur = stateRef.current;
      const {
        hud: curHud,
        liveX: lx,
        liveY: ly,
        liveHeading: lh,
        liveFresh: propFresh,
        zoom: z,
        showThumbnailBox: curShowThumb,
      } = cur;

      const liveSlice = cur.liveTeleRef?.current ?? null;
      const resolvedLive = liveSlice ? resolveOverlayTelemetry(curHud, liveSlice) : null;
      const playerX = resolvedLive ? resolvedLive.playerX : lx !== undefined ? lx : curHud.playerX;
      const playerY = resolvedLive ? resolvedLive.playerY : ly !== undefined ? ly : curHud.playerY;
      const playerHeading = resolvedLive
        ? resolvedLive.playerHeading
        : lh !== undefined
          ? lh
          : curHud.playerHeading;
      const lf = resolvedLive ? resolvedLive.trackingFresh : propFresh;

      const mapW = Math.max(1, curHud.mapWidth);
      const mapH = Math.max(1, curHud.mapHeight);
      const hasPlayer = playerX != null && playerY != null;

      const curSameMapTeleportHint =
        curHud.teleportHint &&
        (!curHud.teleportHint.targetMapId || curHud.teleportHint.targetMapId === curHud.mapId)
          ? curHud.teleportHint
          : null;

      const routeFallback =
        curHud.activeRoute?.currentPoints?.[0] ?? curSameMapTeleportHint?.facilityPos ?? null;
      const desiredCx =
        hasPlayer
          ? playerX!
          : curHud.targetX != null && curHud.targetY != null
            ? curHud.targetX
            : routeFallback
              ? routeFallback[0]
              : mapW / 2;
      const desiredCy =
        hasPlayer
          ? playerY!
          : curHud.targetX != null && curHud.targetY != null
            ? curHud.targetY
            : routeFallback
              ? routeFallback[1]
              : mapH / 2;

      const cam = cameraRef.current;
      const jumpDist = Math.hypot(desiredCx - cam.cx, desiredCy - cam.cy);
      let isSettling = false;
      if (!cam.initialized || cam.mapId !== curHud.mapId || jumpDist > 240) {
        cam.mapId = curHud.mapId;
        cam.cx = desiredCx;
        cam.cy = desiredCy;
        cam.initialized = true;
      } else if (jumpDist <= 0.35) {
        cam.cx = desiredCx;
        cam.cy = desiredCy;
      } else {
        const lerp = document.hidden ? 0.55 : 0.24;
        cam.cx += (desiredCx - cam.cx) * lerp;
        cam.cy += (desiredCy - cam.cy) * lerp;
        isSettling = Math.hypot(desiredCx - cam.cx, desiredCy - cam.cy) > 0.35;
      }

      // Softly clamp camera within map extents (centering small maps cleanly)
      const halfViewW = w / (2 * z);
      const halfViewH = h / (2 * z);
      const clampedCx =
        halfViewW * 2 >= mapW
          ? mapW / 2
          : Math.max(halfViewW * 0.35, Math.min(mapW - halfViewW * 0.35, cam.cx));
      const clampedCy =
        halfViewH * 2 >= mapH
          ? mapH / 2
          : Math.max(halfViewH * 0.35, Math.min(mapH - halfViewH * 0.35, cam.cy));

      const toScreenX = (wx: number) => w / 2 + (wx - clampedCx) * z;
      const toScreenY = (wy: number) => h / 2 + (wy - clampedCy) * z;

      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.save();
      try {
        ctx.scale(dpr, dpr);

        // 1. Base terrain layer
        ctx.fillStyle = '#09101D';
        ctx.fillRect(0, 0, w, h);
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = 'medium';

        if (curHud.overviewImage && isDrawableImage(overviewImgRef.current)) {
          ctx.drawImage(
            overviewImgRef.current,
            toScreenX(0),
            toScreenY(0),
            mapW * z,
            mapH * z,
          );
        } else if (curHud.tileGrid) {
          const { zoom: baseZ, left, right, top, bottom } = curHud.tileGrid;
          const baseStride = unitsPerTile(baseZ);
          for (let ty = top; ty <= bottom; ty++) {
            for (let tx = left; tx <= right; tx++) {
              const tileImg = tilesRef.current.get(`${baseZ}/${tx}/${ty}`);
              if (!isDrawableImage(tileImg)) continue;
              const wx = mapW / 2 + tx * baseStride;
              const wy = mapH / 2 + ty * baseStride;
              const sx = toScreenX(wx);
              const sy = toScreenY(wy);
              const size = baseStride * z + 0.8;
              if (sx + size < -2 || sx > w + 2 || sy + size < -2 || sy > h + 2) continue;
              ctx.drawImage(tileImg, sx, sy, size, size);
            }
          }
        }

      // Subtle radial edge vignette so markers & golden guidance line pop sharply (cached per viewport size)
      if (!vignetteCache || vignetteCache.w !== w || vignetteCache.h !== h) {
        const grad = ctx.createRadialGradient(
          w / 2,
          h / 2,
          Math.min(w, h) * 0.3,
          w / 2,
          h / 2,
          Math.hypot(w, h) * 0.56,
        );
        grad.addColorStop(0, 'rgba(7, 12, 24, 0)');
        grad.addColorStop(1, 'rgba(7, 12, 24, 0.5)');
        vignetteCache = { w, h, grad };
      }
      ctx.fillStyle = vignetteCache.grad;
      ctx.fillRect(0, 0, w, h);

      // 2. Teleport markers first
      const pad = 22;
      let targetMarker: OverlayMapMarker | null = null;
      const regularMarkers: OverlayMapMarker[] = [];

      for (const m of curHud.markers) {
        if (m.isTarget) {
          targetMarker = m;
          continue;
        }
        if (m.kind === 'Teleport') {
          const sx = toScreenX(m.x);
          const sy = toScreenY(m.y);
          if (sx < -pad || sx > w + pad || sy < -pad || sy > h + pad) continue;
          drawMarker(ctx, m, sx, sy, ts);
        } else {
          regularMarkers.push(m);
        }
      }

      // 3. Encounter & Chipo spawn markers
      for (const m of regularMarkers) {
        const sx = toScreenX(m.x);
        const sy = toScreenY(m.y);
        if (sx < -pad || sx > w + pad || sy < -pad || sy > h + pad) continue;
        drawMarker(ctx, m, sx, sy, ts);
      }

      // 4. Animated golden dashed route line + off-screen directional chevron arrow
      const hasTarget = curHud.targetX != null && curHud.targetY != null;
      if (hasTarget) {
        const tx = toScreenX(curHud.targetX!);
        const ty = toScreenY(curHud.targetY!);
        const targetInBounds = tx >= 14 && tx <= w - 14 && ty >= 14 && ty <= h - 14;

        if (hasPlayer) {
          const px = toScreenX(playerX!);
          const py = toScreenY(playerY!);
          const { ex, ey, clipped } = clipSegmentToViewport(px, py, tx, ty, w, h, 16);
          const segDist = Math.hypot(ex - px, ey - py);

          if (segDist >= 10) {
            ctx.save();
            ctx.beginPath();
            ctx.moveTo(px, py);
            ctx.lineTo(ex, ey);
            ctx.strokeStyle = 'rgba(11, 16, 27, 0.78)';
            ctx.lineWidth = 4.2;
            ctx.lineCap = 'round';
            ctx.stroke();

            ctx.beginPath();
            ctx.setLineDash([7, 5]);
            ctx.lineDashOffset = -(ts / 34) % 12;
            ctx.moveTo(px, py);
            ctx.lineTo(ex, ey);
            ctx.strokeStyle = '#F5B942';
            ctx.lineWidth = 2.2;
            ctx.stroke();
            ctx.setLineDash([]);

            if (!clipped && segDist >= 18) {
              const ux = (ex - px) / segDist;
              const uy = (ey - py) / segDist;
              const tipX = ex - ux * 11;
              const tipY = ey - uy * 11;
              ctx.beginPath();
              ctx.moveTo(tipX, tipY);
              ctx.lineTo(tipX - 8 * ux + 4 * uy, tipY - 8 * uy - 4 * ux);
              ctx.lineTo(tipX - 8 * ux - 4 * uy, tipY - 8 * uy + 4 * ux);
              ctx.closePath();
              ctx.fillStyle = '#F5B942';
              ctx.fill();
            }
            ctx.restore();
          }

          if (clipped) {
            drawOffscreenChevron(ctx, ex, ey, Math.atan2(ty - py, tx - px), ts);
          }
        } else if (!targetInBounds) {
          const { ex, ey } = clipSegmentToViewport(w / 2, h / 2, tx, ty, w, h, 16);
          drawOffscreenChevron(ctx, ex, ey, Math.atan2(ty - h / 2, tx - w / 2), ts);
        }
      }

      // Draw active target marker on top of route line
      if (targetMarker) {
        const sx = toScreenX(targetMarker.x);
        const sy = toScreenY(targetMarker.y);
        if (sx >= -pad && sx <= w + pad && sy >= -pad && sy <= h + pad) {
          drawMarker(ctx, targetMarker, sx, sy, ts);
        }
      }

      // 4.5 Preset route polyline, 100m radar & teleport pulse ring layer
      if (curHud.activeRoute || curSameMapTeleportHint) {
        drawRouteAndTeleportLayer(ctx, {
          toScreen: (wx, wy) => [toScreenX(wx), toScreenY(wy)],
          scalePxPerWorld: z,
          nowMs: ts,
          compact: true,
          activeRoute: curHud.activeRoute ?? null,
          teleportHint: curSameMapTeleportHint,
          playerPos: hasPlayer ? [playerX!, playerY!] : null,
          onlyUncompleted: false,
        });
      }

      // 5. Player marker (soft glowing cyan halo + golden triangular heading arrow)
      if (hasPlayer) {
        const px = toScreenX(playerX!);
        const py = toScreenY(playerY!);
        ctx.save();

        // Soft glowing cyan ambient halo
        const halo = ctx.createRadialGradient(px, py, 2, px, py, 22);
        halo.addColorStop(0, lf ? 'rgba(56, 189, 248, 0.45)' : 'rgba(148, 163, 184, 0.3)');
        halo.addColorStop(1, 'rgba(56, 189, 248, 0)');
        ctx.fillStyle = halo;
        ctx.beginPath();
        ctx.arc(px, py, 22, 0, Math.PI * 2);
        ctx.fill();

        if (lf) {
          if (animateIdleEffects) {
            const wave = (ts % 1900) / 1900;
            ctx.beginPath();
            ctx.arc(px, py, 8 + wave * 16, 0, Math.PI * 2);
            ctx.strokeStyle = `rgba(56, 189, 248, ${(1 - wave) * 0.55})`;
            ctx.lineWidth = 1.6;
            ctx.stroke();
          } else {
            // Clean resting cyan aura when entering 0fps stationary sleep (consistent with AtlasCanvas)
            ctx.beginPath();
            ctx.arc(px, py, 11.5, 0, Math.PI * 2);
            ctx.strokeStyle = 'rgba(56, 189, 248, 0.32)';
            ctx.lineWidth = 1.6;
            ctx.stroke();
          }
        }

        if (playerHeading != null && Number.isFinite(playerHeading)) {
          const cos = Math.cos(playerHeading);
          const sin = Math.sin(playerHeading);
          ctx.beginPath();
          ctx.moveTo(px + cos * 12.5, py + sin * 12.5);
          ctx.lineTo(px - cos * 7.5 - sin * 7.2, py - sin * 7.5 + cos * 7.2);
          ctx.lineTo(px - cos * 3.2, py - sin * 3.2);
          ctx.lineTo(px - cos * 7.5 + sin * 7.2, py - sin * 7.5 - cos * 7.2);
          ctx.closePath();
          ctx.lineJoin = 'round';
          ctx.strokeStyle = 'rgba(245, 185, 66, 0.34)';
          ctx.lineWidth = 4.8;
          ctx.stroke();
          ctx.fillStyle = '#F5B942';
          ctx.fill();
          ctx.strokeStyle = '#FFFBEB';
          ctx.lineWidth = 1.5;
          ctx.stroke();
        } else {
          ctx.beginPath();
          ctx.arc(px, py, 5.5, 0, Math.PI * 2);
          ctx.fillStyle = lf ? '#38BDF8' : '#94A3B8';
          ctx.fill();
          ctx.strokeStyle = '#0B101B';
          ctx.lineWidth = 2;
          ctx.stroke();
        }

        ctx.restore();
      }

      // 5.5 Live Shiny Chipo iridescent radar beacon
      const curShiny = stateRef.current.activeShiny;
      if (
        curShiny?.active &&
        curHud.shinyRadarEnabled !== false &&
        curShiny.mapId === curHud.mapId &&
        curShiny.worldX != null &&
        curShiny.worldY != null &&
        Number.isFinite(curShiny.worldX) &&
        Number.isFinite(curShiny.worldY)
      ) {
        const bsx = toScreenX(curShiny.worldX);
        const bsy = toScreenY(curShiny.worldY);
        if (bsx >= -48 && bsx <= w + 48 && bsy >= -48 && bsy <= h + 48) {
          drawShinyBeacon(ctx, {
            sx: bsx,
            sy: bsy,
            distanceMeters: curShiny.distanceMeters,
            compassDir: curShiny.compassDir,
            nowMs: ts,
            compact: true,
          });
        }
      }
      } finally {
        ctx.restore();
      }

      // 6. Whole-map takeoff thumbnail canvas (reuses exact loaded tiles/overviewImg inside this single rAF loop!)
      const thumbCanvas = thumbCanvasRef.current;
      if (thumbCanvas && curShowThumb) {
        const tw = thumbCanvas.clientWidth;
        const th = thumbCanvas.clientHeight;
        if (tw > 0 && th > 0) {
          const targetTW = Math.floor(tw * dpr);
          const targetTH = Math.floor(th * dpr);
          if (thumbCanvas.width !== targetTW || thumbCanvas.height !== targetTH) {
            thumbCanvas.width = targetTW;
            thumbCanvas.height = targetTH;
          }
          const tctx = thumbCanvas.getContext('2d');
          if (tctx) {
            tctx.setTransform(1, 0, 0, 1, 0, 0);
            tctx.save();
            try {
              tctx.scale(dpr, dpr);
              drawWholeMapThumbnail(tctx, {
                viewW: tw,
                viewH: th,
                mapWidth: mapW,
                mapHeight: mapH,
                overviewImage: overviewImgRef.current,
                tileGrid: curHud.tileGrid,
                getTileImage: (tz, tx, ty) => tilesRef.current.get(`${tz}/${tx}/${ty}`),
                overviewAreas: curHud.overviewAreas,
                overviewTeleports: resolveOverviewTeleports(curHud),
                activeRoute: curHud.activeRoute ?? null,
                teleportHint: curSameMapTeleportHint,
                playerPos: hasPlayer ? [playerX!, playerY!] : null,
                nowMs: ts,
              });
            } finally {
              tctx.restore();
            }
          }
        }
      }
      return {
        hasActiveAnim: computeHasActiveAnim(curHud, cur.activeShiny),
        cameraSettling: isSettling,
      };
    };

    const scheduleNext = (now: number, hasActiveAnim: boolean) => {
      if (disposed || stateRef.current.paused || document.hidden) {
        return;
      }
      const needFast = dirtyRef.current || now < motionBurstUntilRef.current || cameraSettling;
      if (needFast) {
        clearIdleTimer();
        if (rafId === 0) {
          rafId = requestAnimationFrame(render);
        }
        return;
      }
      if (hasActiveAnim) {
        if (rafId === 0 && idleTimerId === null) {
          const elapsed = lastPaintNow > 0 ? now - lastPaintNow : 50;
          const delay = Math.max(16, Math.round(50 - elapsed));
          idleTimerId = window.setTimeout(() => {
            idleTimerId = null;
            if (disposed || stateRef.current.paused || document.hidden) return;
            if (rafId === 0) {
              rafId = requestAnimationFrame(render);
            }
          }, delay);
        }
        return;
      }
      if (lastPaintedAnimated) {
        // Burst ended on this frame while player wave was mid-phase -> schedule 1 final clean resting paint
        if (rafId === 0) {
          rafId = requestAnimationFrame(render);
        }
      }
      // Stationary with no animations -> true 0fps sleep!
    };

    const render = () => {
      rafId = 0;
      if (disposed || stateRef.current.paused || document.hidden) return;
      const now = performance.now();
      const inBurst = now < motionBurstUntilRef.current || cameraSettling;
      const preHasActiveAnim = computeHasActiveAnim(
        stateRef.current.hud,
        stateRef.current.activeShiny,
      );
      const elapsed = lastPaintNow > 0 ? now - lastPaintNow : Infinity;

      if (dirtyRef.current || inBurst) {
        // Enforce 60fps (>= 16ms) floor during movement burst / dirty repaints (prevents 144Hz/240Hz overdrive)
        if (elapsed < 15.5) {
          if (rafId === 0) {
            rafId = requestAnimationFrame(render);
          }
          return;
        }
      } else if (!preHasActiveAnim) {
        if (lastPaintedAnimated) {
          // Paint one final clean stationary frame before entering 0fps sleep
          lastPaintedAnimated = false;
          try {
            const result = paintFrame(now, false);
            lastPaintNow = now;
            cameraSettling = result.cameraSettling;
            if (result.cameraSettling || dirtyRef.current || result.hasActiveAnim) {
              scheduleNext(performance.now(), result.hasActiveAnim);
            }
          } catch {
            // Swallow transient canvas/image errors on final resting paint
          }
        }
        return;
      } else if (elapsed < 49.5) {
        scheduleNext(now, true);
        return;
      }

      dirtyRef.current = false;
      const animateIdleEffects = inBurst || preHasActiveAnim;
      let hasActiveAnim = false;
      try {
        const result = paintFrame(now, animateIdleEffects);
        lastPaintNow = now;
        cameraSettling = result.cameraSettling;
        hasActiveAnim = result.hasActiveAnim;
        lastPaintedAnimated = animateIdleEffects;
      } catch {
        // Swallow transient canvas/image errors so the rAF loop never dies permanently
      } finally {
        scheduleNext(performance.now(), hasActiveAnim);
      }
    };

    const startLoop = () => {
      if (disposed || stateRef.current.paused || document.hidden) return;
      clearIdleTimer();
      clearRecoveryTimers();
      if (rafId === 0) {
        rafId = requestAnimationFrame(render);
      }
    };

    // Transparent WebView2 occlusion defense:
    // - When paused (standalone / snap_dock), NEVER paint offscreen -> 0 CPU/GPU.
    // - If WebView2 NativeWindowOcclusionTracker spuriously flags document.hidden=true on WS_EX_TRANSPARENT
    //   while overlay is active, genuine telemetry/HUD updates trigger a raced 1-shot rAF + 100ms timeout paint.
    const wakeOrRecover = () => {
      if (disposed || stateRef.current.paused) return;
      if (!document.hidden) {
        startLoop();
        return;
      }
      if (rafId !== 0 || oneShotRafId !== 0 || fallbackTimerId !== null) return;
      const container = containerRef.current;
      const canvas = canvasRef.current;
      if (!container || !canvas || container.clientWidth <= 0 || container.clientHeight <= 0) {
        return;
      }

      const runOneShot = () => {
        clearRecoveryTimers();
        if (disposed || stateRef.current.paused) return;
        if (!document.hidden) {
          startLoop();
          return;
        }
        try {
          dirtyRef.current = false;
          const now = performance.now();
          const animateIdle = computeHasActiveAnim(
            stateRef.current.hud,
            stateRef.current.activeShiny,
          );
          paintFrame(now, animateIdle);
          lastPaintNow = now;
          lastPaintedAnimated = animateIdle;
        } catch {
          // Swallow transient canvas/image errors during hidden-state recovery paint
        }
      };

      oneShotRafId = requestAnimationFrame(() => runOneShot());
      fallbackTimerId = window.setTimeout(() => runOneShot(), 100);
    };

    wakeOrRecoverRef.current = wakeOrRecover;
    cancelLoopRef.current = cancelLoop;

    const handleVisibility = () => {
      if (document.hidden || stateRef.current.paused) {
        cancelLoop();
      } else {
        dirtyRef.current = true;
        startLoop();
      }
    };

    const handleWakeEvent = () => {
      if (stateRef.current.paused) return;
      dirtyRef.current = true;
      if (!document.hidden) {
        startLoop();
      } else {
        wakeOrRecover();
      }
    };

    const containerEl = containerRef.current;
    if (!stateRef.current.paused) {
      dirtyRef.current = true;
      wakeOrRecoverRef.current?.();
    }
    document.addEventListener('visibilitychange', handleVisibility);
    window.addEventListener('focus', handleWakeEvent);
    window.addEventListener('resize', handleWakeEvent);
    containerEl?.addEventListener('pointerenter', handleWakeEvent);
    return () => {
      disposed = true;
      wakeOrRecoverRef.current = null;
      cancelLoopRef.current = null;
      document.removeEventListener('visibilitychange', handleVisibility);
      window.removeEventListener('focus', handleWakeEvent);
      window.removeEventListener('resize', handleWakeEvent);
      containerEl?.removeEventListener('pointerenter', handleWakeEvent);
      cancelLoop();
    };
  }, []);

  const effZoom = clampZoom(zoom);
  const shortTpName = sameMapTeleportHint
    ? shortTeleportLabel(sameMapTeleportHint.teleportName) || sameMapTeleportHint.teleportName
    : null;

  const remainingText =
    hud.mode === 'route' &&
    (!hud.activeRoute?.targetPointIds || hud.activeRoute.targetPointIds.length === 0)
      ? hud.remainingCount > 0
        ? `剩 ${hud.remainingCount} 段`
        : '今日已完'
      : hud.remainingCount > 0
        ? `剩 ${hud.remainingCount} 点`
        : '已清空';

  const handleToggleExpanded = () => {
    if (!hud.interactive) return;
    setOverviewExpanded((prev) => !prev);
  };

  return (
    <div
      ref={containerRef}
      className={`h-[218px] w-full rounded-2xl overflow-hidden relative bg-[#0b1220]/92 border shadow-[0_12px_30px_rgba(2,6,23,0.65)] select-none transition-colors ${
        hud.interactive ? 'border-sky-400/60 ring-1 ring-sky-400/35' : 'border-sky-400/25'
      }`}
    >
      <canvas ref={canvasRef} className="w-full h-full block" />

      {/* Top-Left: Crisp North Indicator */}
      <div className="pointer-events-none absolute top-2 left-2 px-1.5 py-0.5 rounded-md bg-[#0b1220]/92 border border-sky-300/30 flex items-center gap-1 text-[10px] font-bold text-sky-200 tracking-wide">
        <span className="inline-block w-0 h-0 border-l-[3px] border-l-transparent border-r-[3px] border-r-transparent border-b-[5px] border-b-amber-400" />
        <span>N</span>
      </div>

      {/* Subtle Whole-Map Toggle Button beside North Indicator when thumbnail box is hidden & interactive */}
      {!showThumbnailBox && hud.interactive && (
        <button
          type="button"
          onClick={() => setManualOverviewOpen(true)}
          onMouseDown={(e) => e.stopPropagation()}
          title="查看全图缩略与传送点分布"
          className="absolute top-2 left-[46px] z-10 h-[20px] px-1.5 rounded-md bg-[#0b1220]/92 hover:bg-sky-950/92 border border-sky-300/35 hover:border-sky-300/75 flex items-center gap-1 text-[10px] font-semibold text-sky-200 transition cursor-pointer"
        >
          <MapIcon className="w-2.5 h-2.5 text-sky-300 shrink-0" />
          <span>全图</span>
        </button>
      )}

      {/* Remaining Count Pill: shifts to top-left beside ▲ N whenever top-right thumbnail box is visible */}
      <div
        className={`pointer-events-none absolute top-2 px-2 py-0.5 rounded-full bg-[#0b1220]/92 border text-[10px] font-semibold tabular-nums transition-all ${
          showThumbnailBox ? 'left-[46px]' : 'right-2'
        } ${
          hud.remainingCount > 0
            ? 'border-amber-400/45 text-amber-200'
            : 'border-emerald-400/45 text-emerald-300'
        }`}
      >
        {remainingText}
      </div>

      {/* Compact Shiny Chipo Alert Banner (below ▲ N / count row, clear of top-right takeoff thumbnail) */}
      {effectiveShiny?.active &&
        hud.shinyRadarEnabled !== false &&
        dismissedShinyId !== effectiveShiny.id &&
        !overviewExpanded && (
          <div
            className={`absolute top-[30px] left-2 z-10 ${
              showThumbnailBox ? 'right-[116px]' : 'right-2'
            }`}
          >
            <ShinyAlertBanner
              variant="overlay"
              sighting={effectiveShiny}
              soundEnabled={Boolean(hud.shinySoundEnabled)}
              interactive={hud.interactive}
              onToggleSound={onToggleShinySound}
              onDismiss={() => setDismissedShinyId(effectiveShiny.id)}
            />
          </div>
        )}

      {/* Whole-Map Takeoff Thumbnail Box: Compact (108×98px top-right) OR Expanded (inset-1.5, 312×206px) */}
      {showThumbnailBox && !overviewExpanded && (
        <div
          role={hud.interactive ? 'button' : undefined}
          tabIndex={hud.interactive ? 0 : undefined}
          onClick={handleToggleExpanded}
          onKeyDown={(e) => {
            if (hud.interactive && (e.key === 'Enter' || e.key === ' ')) {
              e.preventDefault();
              handleToggleExpanded();
            }
          }}
          onMouseDown={(e) => e.stopPropagation()}
          title={
            sameMapTeleportHint
              ? `红标推荐传送：${sameMapTeleportHint.teleportName}${hud.interactive ? '（点击放大全图定位）' : ''}`
              : `${hud.mapName} 全图总览${hud.interactive ? '（点击放大）' : ''}`
          }
          className={`absolute top-2 right-2 z-10 w-[108px] h-[98px] rounded-xl overflow-hidden bg-[#0b1220]/95 flex flex-col transition ${
            sameMapTeleportHint
              ? 'border border-rose-500/85 shadow-[0_0_14px_rgba(244,63,94,0.42)]'
              : 'border border-sky-400/55 shadow-[0_4px_14px_rgba(2,6,23,0.55)]'
          } ${hud.interactive ? 'cursor-pointer hover:brightness-110' : 'pointer-events-none'}`}
        >
          <div className="h-[78px] w-full relative shrink-0">
            <canvas ref={thumbCanvasRef} className="w-full h-full block" />
          </div>
          {sameMapTeleportHint ? (
            <div className="h-[20px] shrink-0 bg-rose-950/92 border-t border-rose-500/45 px-1.5 flex items-center justify-between gap-1">
              <div className="flex items-center gap-1 min-w-0">
                <span className="w-1.5 h-1.5 rounded-full bg-rose-500 shadow-[0_0_6px_#f43f5e] shrink-0" />
                <span className="text-[9px] font-bold text-rose-100 truncate">{shortTpName}</span>
              </div>
              <Maximize2 className="w-2.5 h-2.5 text-rose-300/90 shrink-0" />
            </div>
          ) : (
            <div className="h-[20px] shrink-0 bg-slate-900/92 border-t border-sky-400/35 px-1.5 flex items-center justify-between gap-1">
              <div className="flex items-center gap-1 min-w-0">
                <span className="w-1.5 h-1.5 rounded-full bg-sky-400 shrink-0" />
                <span className="text-[9px] font-semibold text-sky-100 truncate">全图总览</span>
              </div>
              <div className="flex items-center gap-0.5 shrink-0">
                <Maximize2 className="w-2.5 h-2.5 text-sky-300/85 shrink-0" />
                {hud.interactive && (
                  <button
                    type="button"
                    aria-label="关闭全图预览"
                    title="关闭全图预览"
                    onClick={(e) => {
                      e.stopPropagation();
                      setManualOverviewOpen(false);
                    }}
                    className="w-3.5 h-3.5 rounded flex items-center justify-center text-slate-300 hover:text-white hover:bg-slate-700/70 transition cursor-pointer"
                  >
                    <X className="w-2.5 h-2.5" />
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {showThumbnailBox && overviewExpanded && (
        <div
          onMouseDown={(e) => e.stopPropagation()}
          className={`absolute inset-1.5 z-20 rounded-xl overflow-hidden bg-[#0b1220]/96 flex flex-col ${
            sameMapTeleportHint
              ? 'border border-rose-500/85 shadow-[0_0_18px_rgba(244,63,94,0.45)]'
              : 'border border-sky-400/60 shadow-[0_8px_20px_rgba(2,6,23,0.65)]'
          }`}
        >
          <div
            className={`h-[24px] shrink-0 px-2 flex items-center justify-between gap-1.5 border-b ${
              sameMapTeleportHint
                ? 'bg-rose-950/92 border-rose-500/45'
                : 'bg-slate-900/92 border-sky-400/35'
            }`}
          >
            <div className="flex items-center gap-1.5 min-w-0">
              <span
                className={`w-1.5 h-1.5 rounded-full shrink-0 ${
                  sameMapTeleportHint
                    ? 'bg-rose-500 shadow-[0_0_8px_#f43f5e]'
                    : 'bg-sky-400'
                }`}
              />
              <span
                className={`text-[10px] font-bold truncate ${
                  sameMapTeleportHint ? 'text-rose-100' : 'text-sky-100'
                }`}
              >
                {sameMapTeleportHint
                  ? `红标传送 · ${shortTpName}`
                  : `${hud.mapName} · 全图总览`}
              </span>
            </div>
            {hud.interactive && (
              <div className="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  onClick={() => setOverviewExpanded(false)}
                  className={`h-[17px] px-1.5 rounded border text-[9.5px] font-semibold flex items-center gap-0.5 transition cursor-pointer ${
                    sameMapTeleportHint
                      ? 'bg-slate-950/80 border-rose-400/50 text-rose-100 hover:bg-rose-900/75'
                      : 'bg-slate-950/80 border-sky-400/45 text-sky-100 hover:bg-sky-900/65'
                  }`}
                >
                  <Minimize2 className="w-2.5 h-2.5 shrink-0" />
                  <span>收起缩略</span>
                </button>
                {!sameMapTeleportHint && (
                  <button
                    type="button"
                    aria-label="关闭全图总览"
                    title="关闭全图总览"
                    onClick={() => {
                      setOverviewExpanded(false);
                      setManualOverviewOpen(false);
                    }}
                    className="w-[17px] h-[17px] rounded border border-slate-600/70 bg-slate-950/80 hover:bg-slate-800 text-slate-200 flex items-center justify-center transition cursor-pointer"
                  >
                    <X className="w-2.5 h-2.5" />
                  </button>
                )}
              </div>
            )}
          </div>
          <div
            onClick={handleToggleExpanded}
            title={hud.interactive ? '点击收起全图定位' : undefined}
            className={`flex-1 min-h-0 w-full relative ${hud.interactive ? 'cursor-pointer' : ''}`}
          >
            <canvas ref={thumbCanvasRef} className="w-full h-full block" />
          </div>
        </div>
      )}

      {/* Bottom-Left Overlaid Teleport Pill (0px extra vertical height outside 218px mini-map!) */}
      {hud.teleportHint && (
        <div className="pointer-events-none absolute bottom-2 left-2 right-[54px] z-10 flex items-center">
          <OverlayTeleportPill
            hint={hud.teleportHint}
            interactive={hud.interactive}
            expanded={overviewExpanded}
            onClick={sameMapTeleportHint ? handleToggleExpanded : undefined}
          />
        </div>
      )}

      {/* Bottom-Right: Zoom Badge */}
      <div className="pointer-events-none absolute bottom-2 right-2 px-1.5 py-0.5 rounded-md bg-[#0b1220]/92 border border-slate-400/30 text-[10px] font-mono text-slate-200 tabular-nums">
        {Math.round(effZoom * 100)}%
      </div>
    </div>
  );
};

export const OverlayMiniMap = React.memo(OverlayMiniMapImpl);
