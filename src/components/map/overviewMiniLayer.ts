import {
  computeOverviewFitTransform,
  computePlayableOverviewBounds,
  shortTeleportLabel,
  type OverviewFitTransform,
  type PlayableOverviewBounds,
} from '@/lib/mapOverviewBounds';
import type {
  OverlayOverviewArea,
  OverlayOverviewTeleport,
  OverlayRoutePayload,
  OverlayTeleportHint,
  TileGridDef,
} from '@/types/atlas';

export interface OverviewViewportRect {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export interface WholeMapThumbnailLayoutParams {
  viewW: number;
  viewH: number;
  mapWidth: number;
  mapHeight: number;
  overviewTeleports?: readonly OverlayOverviewTeleport[];
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  playerPos?: readonly [number, number] | null;
  padPx?: number;
}

export interface DrawWholeMapThumbnailParams extends WholeMapThumbnailLayoutParams {
  overviewImage: HTMLImageElement | null;
  tileGrid: TileGridDef | null;
  /** Lookup callback for already-cached zoom-4 overview tiles */
  getTileImage?: (zoom: number, tx: number, ty: number) => HTMLImageElement | undefined;
  overviewAreas?: readonly OverlayOverviewArea[];
  viewportBounds?: OverviewViewportRect | null;
  nowMs: number;
}

export interface WholeMapThumbnailLayout {
  bounds: PlayableOverviewBounds;
  transform: OverviewFitTransform;
}

export interface DrawWholeMapStaticBaseParams {
  viewW: number;
  viewH: number;
  mapWidth: number;
  mapHeight: number;
  layout: WholeMapThumbnailLayout;
  overviewImage: HTMLImageElement | null;
  tileGrid: TileGridDef | null;
  /** Lookup callback for already-cached zoom-4 overview tiles */
  getTileImage?: (zoom: number, tx: number, ty: number) => HTMLImageElement | undefined;
  overviewAreas?: readonly OverlayOverviewArea[];
  overviewTeleports?: readonly OverlayOverviewTeleport[];
  /** Optional teleport hint used by single-pass callers to avoid label overlap under the red beacon */
  teleportHint?: OverlayTeleportHint | null;
  /** Optional player pos used by single-pass callers to avoid label overlap under the player dot */
  playerPos?: readonly [number, number] | null;
}

export interface DrawWholeMapDynamicOverlayParams {
  viewW: number;
  viewH: number;
  layout: WholeMapThumbnailLayout;
  /** Pre-rendered static base offscreen canvas to blit in a single drawImage call */
  staticCanvas?: HTMLCanvasElement | null;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  playerPos?: readonly [number, number] | null;
  viewportBounds?: OverviewViewportRect | null;
  nowMs: number;
}

function unitsPerTile(zoom: number): number {
  return 256 * Math.pow(2, 7 - zoom);
}

function isFinitePos(pos: readonly [number, number] | null | undefined): pos is readonly [number, number] {
  return Boolean(pos && Number.isFinite(pos[0]) && Number.isFinite(pos[1]));
}

function strokePolyline(
  ctx: CanvasRenderingContext2D,
  pts: readonly [number, number][],
): void {
  if (pts.length < 2) return;
  ctx.beginPath();
  ctx.moveTo(pts[0][0], pts[0][1]);
  for (let i = 1; i < pts.length; i++) {
    ctx.lineTo(pts[i][0], pts[i][1]);
  }
  ctx.stroke();
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
): void {
  ctx.beginPath();
  if (typeof ctx.roundRect === 'function') {
    ctx.roundRect(x, y, w, h, r);
  } else {
    ctx.rect(x, y, w, h);
  }
}

/**
 * Computes the shared playable overview bounds and isotropic screen/world fit transform.
 * Used by both `drawWholeMapThumbnail` and interactive click-to-pan handlers so screen
 * coordinates always match rendered imagery pixel-for-pixel.
 */
export function computeWholeMapThumbnailLayout(
  params: WholeMapThumbnailLayoutParams,
): WholeMapThumbnailLayout {
  const routePoints: [number, number][] = [];
  if (params.activeRoute?.currentPoints) {
    for (const pt of params.activeRoute.currentPoints) {
      if (isFinitePos(pt)) routePoints.push([pt[0], pt[1]]);
    }
  }
  if (isFinitePos(params.teleportHint?.entryLineTo)) {
    routePoints.push([params.teleportHint.entryLineTo[0], params.teleportHint.entryLineTo[1]]);
  }

  const teleportPos = isFinitePos(params.teleportHint?.facilityPos)
    ? params.teleportHint.facilityPos
    : isFinitePos(params.teleportHint?.landingPos)
      ? params.teleportHint.landingPos
      : null;

  const bounds = computePlayableOverviewBounds({
    mapWidth: params.mapWidth,
    mapHeight: params.mapHeight,
    teleports: params.overviewTeleports,
    routePoints,
    playerPos: isFinitePos(params.playerPos) ? params.playerPos : null,
    teleportPos,
  });

  const padPx = params.padPx ?? (params.viewW >= 150 ? 10 : 6);
  const transform = computeOverviewFitTransform(bounds, params.viewW, params.viewH, padPx);
  return { bounds, transform };
}

interface RedCalloutLayout {
  label: string;
  px: number;
  py: number;
  pillW: number;
  pillH: number;
  pillCx: number;
  pillCy: number;
}

function computeRedCalloutLayout(
  ctx: CanvasRenderingContext2D,
  viewW: number,
  viewH: number,
  redBeaconScreen: [number, number],
  teleportHint: OverlayTeleportHint,
): RedCalloutLayout {
  const [tx, ty] = redBeaconScreen;
  const shortName = shortTeleportLabel(teleportHint.teleportName) || teleportHint.teleportName;
  const label = `起飞 · ${shortName}`;
  ctx.save();
  ctx.font = '700 10px "Microsoft YaHei UI", ui-sans-serif, system-ui, sans-serif';
  const tw = ctx.measureText(label).width;
  ctx.restore();
  const pillH = 18;
  const pillW = Math.min(viewW - 10, tw + 14);
  const preferAboveY = ty - 22 - pillH / 2;
  const preferBelowY = ty + 21 + pillH / 2;
  const rawCy = preferAboveY - pillH / 2 >= 5 ? preferAboveY : preferBelowY;
  const pillCx = Math.max(pillW / 2 + 5, Math.min(viewW - pillW / 2 - 5, tx));
  const pillCy = Math.max(pillH / 2 + 5, Math.min(viewH - pillH / 2 - 5, rawCy));
  return {
    label,
    px: pillCx - pillW / 2,
    py: pillCy - pillH / 2,
    pillW,
    pillH,
    pillCx,
    pillCy,
  };
}

/**
 * Renders the cacheable static base layer of the whole-map thumbnail:
 * map imagery (`imageSmoothingQuality = 'medium'`), dark vignette,
 * collision-checked CJK subregion labels, and sky-blue teleport diamonds.
 */
export function drawWholeMapStaticBase(
  ctx: CanvasRenderingContext2D,
  params: DrawWholeMapStaticBaseParams,
): void {
  const {
    viewW,
    viewH,
    mapWidth,
    mapHeight,
    layout,
    overviewImage,
    tileGrid,
    getTileImage,
    overviewAreas = [],
    overviewTeleports = [],
    teleportHint = null,
    playerPos = null,
  } = params;

  const { zoom, toScreen } = layout.transform;
  const isDetailed = viewW >= 150;

  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, viewW, viewH);
  ctx.clip();

  // 1. Base backdrop + cached map imagery (overviewImage or zoom-4 tileGrid)
  ctx.fillStyle = '#070D19';
  ctx.fillRect(0, 0, viewW, viewH);
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'medium';

  if (overviewImage && overviewImage.complete && overviewImage.naturalWidth > 0) {
    const [ox, oy] = toScreen(0, 0);
    ctx.drawImage(overviewImage, ox, oy, mapWidth * zoom, mapHeight * zoom);
  } else if (tileGrid && getTileImage) {
    const { zoom: baseZ, left, right, top, bottom } = tileGrid;
    const baseStride = unitsPerTile(baseZ);
    for (let ty = top; ty <= bottom; ty++) {
      for (let tx = left; tx <= right; tx++) {
        const tileImg = getTileImage(baseZ, tx, ty);
        if (!tileImg || !tileImg.complete || tileImg.naturalWidth <= 0) continue;
        const wx = mapWidth / 2 + tx * baseStride;
        const wy = mapHeight / 2 + ty * baseStride;
        const [sx, sy] = toScreen(wx, wy);
        const size = baseStride * zoom + 0.6;
        if (sx + size < -2 || sx > viewW + 2 || sy + size < -2 || sy > viewH + 2) continue;
        ctx.drawImage(tileImg, sx, sy, size, size);
      }
    }
  }

  // 2. Subtle dark radial vignette for sharp beacon/icon contrast
  const vignette = ctx.createRadialGradient(
    viewW / 2,
    viewH / 2,
    Math.min(viewW, viewH) * 0.16,
    viewW / 2,
    viewH / 2,
    Math.hypot(viewW, viewH) * 0.56,
  );
  vignette.addColorStop(0, 'rgba(2, 6, 23, 0.18)');
  vignette.addColorStop(1, 'rgba(2, 6, 23, 0.38)');
  ctx.fillStyle = vignette;
  ctx.fillRect(0, 0, viewW, viewH);

  const redBeaconPos = isFinitePos(teleportHint?.facilityPos) ? teleportHint.facilityPos : null;
  const redBeaconScreen = redBeaconPos ? toScreen(redBeaconPos[0], redBeaconPos[1]) : null;
  const redCalloutLayout =
    isDetailed && redBeaconScreen && teleportHint
      ? computeRedCalloutLayout(ctx, viewW, viewH, redBeaconScreen, teleportHint)
      : null;

  // 3. Optional subregion names (cleanly drawn with 2D collision avoidance when viewW >= 150)
  if (isDetailed && overviewAreas.length > 0) {
    ctx.save();
    const fontSize = viewW >= 240 ? 10 : 9;
    ctx.font = `600 ${fontSize}px "Microsoft YaHei UI", ui-sans-serif, system-ui, sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineJoin = 'round';
    ctx.lineWidth = 2.6;
    ctx.strokeStyle = 'rgba(2, 6, 23, 0.86)';
    ctx.fillStyle = 'rgba(226, 232, 240, 0.72)';

    const occupied: Array<{ x1: number; y1: number; x2: number; y2: number }> = [];
    if (redBeaconScreen) {
      const [tx, ty] = redBeaconScreen;
      occupied.push({ x1: tx - 17, y1: ty - 17, x2: tx + 17, y2: ty + 17 });
    }
    if (redCalloutLayout) {
      occupied.push({
        x1: redCalloutLayout.px - 3,
        y1: redCalloutLayout.py - 3,
        x2: redCalloutLayout.px + redCalloutLayout.pillW + 3,
        y2: redCalloutLayout.py + redCalloutLayout.pillH + 3,
      });
    }
    if (isFinitePos(playerPos)) {
      const [px, py] = toScreen(playerPos[0], playerPos[1]);
      occupied.push({ x1: px - 10, y1: py - 10, x2: px + 10, y2: py + 10 });
    }

    const overlapsAny = (x1: number, y1: number, x2: number, y2: number) =>
      occupied.some((r) => !(x2 < r.x1 || x1 > r.x2 || y2 < r.y1 || y1 > r.y2));

    for (const area of overviewAreas) {
      if (!area.name || !Number.isFinite(area.cx) || !Number.isFinite(area.cy)) continue;
      const [sx, sy] = toScreen(area.cx, area.cy);
      const tw = ctx.measureText(area.name).width;
      const halfW = tw / 2;
      const halfH = fontSize * 0.6;
      if (sx - halfW < 4 || sx + halfW > viewW - 4 || sy - halfH < 4 || sy + halfH > viewH - 4) {
        continue;
      }
      const x1 = sx - halfW - 3;
      const y1 = sy - halfH - 2;
      const x2 = sx + halfW + 3;
      const y2 = sy + halfH + 2;
      if (overlapsAny(x1, y1, x2, y2)) continue;
      occupied.push({ x1, y1, x2, y2 });
      ctx.strokeText(area.name, sx, sy);
      ctx.fillText(area.name, sx, sy);
    }
    ctx.restore();
  }

  // 4. All playable teleports as crisp sky-blue diamond dots (#38BDF8, dark #0B101B stroke)
  const redTeleportId = teleportHint?.teleportId ?? null;
  const tpHalf = isDetailed ? 3.1 : 2.3;

  for (const tp of overviewTeleports) {
    if (!Number.isFinite(tp.x) || !Number.isFinite(tp.y)) continue;
    // Skip recommended node when provided so the bright red beacon stands out crisply on top
    if (redTeleportId && tp.id === redTeleportId) continue;
    if (
      redBeaconPos &&
      Math.hypot(tp.x - redBeaconPos[0], tp.y - redBeaconPos[1]) < 4
    ) {
      continue;
    }
    const [sx, sy] = toScreen(tp.x, tp.y);
    if (sx < -6 || sx > viewW + 6 || sy < -6 || sy > viewH + 6) continue;

    ctx.save();
    ctx.translate(sx, sy);
    ctx.rotate(Math.PI / 4);
    ctx.fillStyle = '#38BDF8';
    ctx.strokeStyle = '#0B101B';
    ctx.lineWidth = isDetailed ? 1.5 : 1.25;
    ctx.fillRect(-tpHalf, -tpHalf, tpHalf * 2, tpHalf * 2);
    ctx.strokeRect(-tpHalf, -tpHalf, tpHalf * 2, tpHalf * 2);
    ctx.fillStyle = '#E0F2FE';
    ctx.fillRect(-tpHalf * 0.35, -tpHalf * 0.35, tpHalf * 0.7, tpHalf * 0.7);
    ctx.restore();
  }

  ctx.restore();
}

/**
 * Blits an optional cached static base canvas in a single `drawImage`, then renders
 * only the lightweight dynamic elements (viewport frame, active route / entry line,
 * player dot, and red pulsing teleport beacon + callout pill) with zero `shadowBlur`.
 */
export function drawWholeMapDynamicOverlay(
  ctx: CanvasRenderingContext2D,
  params: DrawWholeMapDynamicOverlayParams,
): void {
  const {
    viewW,
    viewH,
    layout,
    staticCanvas = null,
    activeRoute = null,
    teleportHint = null,
    playerPos = null,
    viewportBounds = null,
    nowMs,
  } = params;

  const { toScreen } = layout.transform;
  const isDetailed = viewW >= 150;

  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, viewW, viewH);
  ctx.clip();

  if (staticCanvas && staticCanvas.width > 0 && staticCanvas.height > 0) {
    ctx.drawImage(staticCanvas, 0, 0, viewW, viewH);
  }

  const redBeaconPos = isFinitePos(teleportHint?.facilityPos) ? teleportHint.facilityPos : null;
  const redBeaconScreen = redBeaconPos ? toScreen(redBeaconPos[0], redBeaconPos[1]) : null;
  const redCalloutLayout =
    isDetailed && redBeaconScreen && teleportHint
      ? computeRedCalloutLayout(ctx, viewW, viewH, redBeaconScreen, teleportHint)
      : null;

  // 1. Optional big-map camera viewport frame (rendered inside AtlasCanvas)
  if (viewportBounds) {
    const [vx1, vy1] = toScreen(viewportBounds.minX, viewportBounds.minY);
    const [vx2, vy2] = toScreen(viewportBounds.maxX, viewportBounds.maxY);
    const rx = Math.min(vx1, vx2);
    const ry = Math.min(vy1, vy2);
    const rw = Math.abs(vx2 - vx1);
    const rh = Math.abs(vy2 - vy1);
    if (rw >= 3 && rh >= 3) {
      ctx.save();
      ctx.fillStyle = 'rgba(248, 250, 252, 0.05)';
      ctx.fillRect(rx, ry, rw, rh);
      ctx.strokeStyle = 'rgba(248, 250, 252, 0.48)';
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      ctx.strokeRect(rx, ry, rw, rh);
      ctx.restore();
    }
  }

  // 2. Active route segments (faded dashed other segments + bright cyan-gold takeoff segment)
  if (activeRoute) {
    if (activeRoute.otherSegments.length > 0) {
      ctx.save();
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      for (const seg of activeRoute.otherSegments) {
        if (seg.points.length < 2) continue;
        const pts = seg.points.map(([wx, wy]) => toScreen(wx, wy));
        ctx.strokeStyle = seg.completed
          ? 'rgba(110, 231, 183, 0.28)'
          : 'rgba(56, 189, 248, 0.42)';
        ctx.lineWidth = seg.completed ? 1.0 : 1.25;
        ctx.setLineDash(seg.completed ? [2.5, 3] : [3.5, 3.5]);
        strokePolyline(ctx, pts);
      }
      ctx.restore();
    }

    if (activeRoute.currentPoints.length >= 2) {
      const pts = activeRoute.currentPoints.map(([wx, wy]) => toScreen(wx, wy));
      const startPt = pts[0];
      const endPt = pts[pts.length - 1];

      ctx.save();
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';

      // Dark casing + soft outer cyan glow (zero shadowBlur)
      ctx.strokeStyle = 'rgba(2, 6, 23, 0.78)';
      ctx.lineWidth = isDetailed ? 4.4 : 3.4;
      strokePolyline(ctx, pts);

      ctx.strokeStyle = 'rgba(56, 189, 248, 0.28)';
      ctx.lineWidth = isDetailed ? 5.6 : 4.2;
      strokePolyline(ctx, pts);

      // Luminous cyan-gold takeoff polyline
      if (Math.hypot(endPt[0] - startPt[0], endPt[1] - startPt[1]) > 2) {
        const grad = ctx.createLinearGradient(startPt[0], startPt[1], endPt[0], endPt[1]);
        grad.addColorStop(0, '#38bdf8');
        grad.addColorStop(0.55, '#2dd4bf');
        grad.addColorStop(1, '#fbbf24');
        ctx.strokeStyle = grad;
      } else {
        ctx.strokeStyle = '#38bdf8';
      }
      ctx.lineWidth = isDetailed ? 2.4 : 1.9;
      strokePolyline(ctx, pts);

      // Bright gold endpoint dot to indicate takeoff direction
      ctx.beginPath();
      ctx.arc(endPt[0], endPt[1], isDetailed ? 3.2 : 2.3, 0, Math.PI * 2);
      ctx.fillStyle = '#FBBF24';
      ctx.strokeStyle = '#0B101B';
      ctx.lineWidth = 1.2;
      ctx.fill();
      ctx.stroke();
      ctx.restore();
    }
  } else if (
    teleportHint &&
    isFinitePos(teleportHint.entryLineTo) &&
    (isFinitePos(teleportHint.landingPos) || isFinitePos(teleportHint.facilityPos))
  ) {
    // Explore / Chipo smart-teleport takeoff vector (from teleport node to target encounter/spawn)
    const fromPos = isFinitePos(teleportHint.landingPos)
      ? teleportHint.landingPos
      : teleportHint.facilityPos!;
    const [fx, fy] = toScreen(fromPos[0], fromPos[1]);
    const [ex, ey] = toScreen(teleportHint.entryLineTo[0], teleportHint.entryLineTo[1]);
    if (Math.hypot(ex - fx, ey - fy) > 3) {
      ctx.save();
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(fx, fy);
      ctx.lineTo(ex, ey);
      ctx.strokeStyle = 'rgba(2, 6, 23, 0.72)';
      ctx.lineWidth = isDetailed ? 3.4 : 2.6;
      ctx.stroke();

      const grad = ctx.createLinearGradient(fx, fy, ex, ey);
      grad.addColorStop(0, '#38bdf8');
      grad.addColorStop(1, '#fbbf24');
      ctx.beginPath();
      ctx.setLineDash([4, 3]);
      ctx.lineDashOffset = -((nowMs * 0.02) % 7);
      ctx.moveTo(fx, fy);
      ctx.lineTo(ex, ey);
      ctx.strokeStyle = grad;
      ctx.lineWidth = isDetailed ? 2.0 : 1.5;
      ctx.stroke();

      ctx.setLineDash([]);
      ctx.beginPath();
      ctx.arc(ex, ey, isDetailed ? 3.0 : 2.2, 0, Math.PI * 2);
      ctx.fillStyle = '#FBBF24';
      ctx.strokeStyle = '#0B101B';
      ctx.lineWidth = 1.1;
      ctx.fill();
      ctx.stroke();
      ctx.restore();
    }
  }

  // 3. Player current position (warm amber dot) + subtle dotted rose-amber connector line to red teleport
  const hasPlayer = isFinitePos(playerPos);
  if (hasPlayer) {
    const [px, py] = toScreen(playerPos[0], playerPos[1]);

    if (redBeaconScreen) {
      const [rx, ry] = redBeaconScreen;
      if (Math.hypot(rx - px, ry - py) > 5) {
        ctx.save();
        const connGrad = ctx.createLinearGradient(px, py, rx, ry);
        connGrad.addColorStop(0, 'rgba(251, 191, 36, 0.72)');
        connGrad.addColorStop(1, 'rgba(244, 63, 94, 0.82)');
        ctx.beginPath();
        ctx.setLineDash([2.5, 3.5]);
        ctx.lineDashOffset = -((nowMs * 0.016) % 6);
        ctx.moveTo(px, py);
        ctx.lineTo(rx, ry);
        ctx.strokeStyle = connGrad;
        ctx.lineWidth = isDetailed ? 1.5 : 1.2;
        ctx.lineCap = 'round';
        ctx.stroke();
        ctx.restore();
      }
    }

    ctx.save();
    const haloR = isDetailed ? 8.5 : 6.2;
    const halo = ctx.createRadialGradient(px, py, 1, px, py, haloR);
    halo.addColorStop(0, 'rgba(251, 191, 36, 0.55)');
    halo.addColorStop(1, 'rgba(251, 191, 36, 0)');
    ctx.fillStyle = halo;
    ctx.beginPath();
    ctx.arc(px, py, haloR, 0, Math.PI * 2);
    ctx.fill();

    const dotR = isDetailed ? 4.1 : 3.2;
    ctx.beginPath();
    ctx.arc(px, py, dotR, 0, Math.PI * 2);
    ctx.fillStyle = '#FBBF24';
    ctx.strokeStyle = '#0B101B';
    ctx.lineWidth = 1.6;
    ctx.fill();
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(px, py, dotR * 0.36, 0, Math.PI * 2);
    ctx.fillStyle = '#FFFBEB';
    ctx.fill();

    if (isDetailed) {
      // Tiny "我" tag offset away from red beacon if nearby
      let dx = 10;
      let dy = -9;
      if (redBeaconScreen) {
        const [rx, ry] = redBeaconScreen;
        if (Math.hypot(rx - px, ry - py) < 42) {
          dx = px <= rx ? -11 : 11;
          dy = py <= ry ? -10 : 11;
        }
      }
      const lx = Math.max(9, Math.min(viewW - 9, px + dx));
      const ly = Math.max(9, Math.min(viewH - 9, py + dy));
      ctx.font = '700 9px "Microsoft YaHei UI", ui-sans-serif, system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.lineJoin = 'round';
      ctx.lineWidth = 2.6;
      ctx.strokeStyle = 'rgba(2, 6, 23, 0.9)';
      ctx.strokeText('我', lx, ly);
      ctx.fillStyle = '#FDE68A';
      ctx.fillText('我', lx, ly);
    }
    ctx.restore();
  }

  // 4. RECOMMENDED TELEPORT BEACON IN BRIGHT PULSING RED (#EF4444 / #FF3B30 / #FF4D4F)
  if (redBeaconScreen && teleportHint) {
    const [tx, ty] = redBeaconScreen;
    const periodMs = 1500;
    const baseR = isDetailed ? 6.0 : 4.4;
    const maxR = isDetailed ? 23.0 : 16.5;

    ctx.save();

    // 4a. Two animated expanding red pulse rings
    for (const offset of [0, periodMs / 2]) {
      const phase = (((nowMs + offset) % periodMs) + periodMs) % periodMs / periodMs;
      const r = baseR + (maxR - baseR) * phase;
      const alpha = Math.max(0, 0.92 * (1 - phase));
      ctx.beginPath();
      ctx.arc(tx, ty, r, 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(244, 63, 94, ${alpha.toFixed(3)})`;
      ctx.lineWidth = isDetailed ? 2.0 : 1.6;
      ctx.stroke();
    }

    // 4b. Crisp 4-tick red crosshair reticle (#FF4D4F)
    const tickIn = isDetailed ? 7.8 : 5.4;
    const tickOut = isDetailed ? 14.5 : 10.2;
    const drawCrosshair = () => {
      ctx.beginPath();
      ctx.moveTo(tx, ty - tickOut);
      ctx.lineTo(tx, ty - tickIn);
      ctx.moveTo(tx, ty + tickIn);
      ctx.lineTo(tx, ty + tickOut);
      ctx.moveTo(tx - tickOut, ty);
      ctx.lineTo(tx - tickIn, ty);
      ctx.moveTo(tx + tickIn, ty);
      ctx.lineTo(tx + tickOut, ty);
      ctx.stroke();
    };
    ctx.lineCap = 'round';
    ctx.strokeStyle = 'rgba(2, 6, 23, 0.8)';
    ctx.lineWidth = isDetailed ? 3.2 : 2.6;
    drawCrosshair();
    ctx.strokeStyle = '#FF4D4F';
    ctx.lineWidth = isDetailed ? 1.8 : 1.5;
    drawCrosshair();

    // 4c. Solid glowing red center beacon (layered radial glow + crisp rings, zero shadowBlur)
    const coreR = isDetailed ? 5.2 : 4.1;
    const glowR = isDetailed ? 13.5 : 9.8;
    const redGlow = ctx.createRadialGradient(tx, ty, coreR * 0.5, tx, ty, glowR);
    redGlow.addColorStop(0, 'rgba(255, 59, 48, 0.58)');
    redGlow.addColorStop(0.6, 'rgba(244, 63, 94, 0.24)');
    redGlow.addColorStop(1, 'rgba(244, 63, 94, 0)');
    ctx.fillStyle = redGlow;
    ctx.beginPath();
    ctx.arc(tx, ty, glowR, 0, Math.PI * 2);
    ctx.fill();

    ctx.beginPath();
    ctx.arc(tx, ty, coreR + 1.8, 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(11, 16, 27, 0.94)';
    ctx.fill();

    ctx.beginPath();
    ctx.arc(tx, ty, coreR, 0, Math.PI * 2);
    ctx.fillStyle = '#EF4444';
    ctx.fill();

    ctx.beginPath();
    ctx.arc(tx, ty, coreR * 0.56, 0, Math.PI * 2);
    ctx.strokeStyle = '#FFF1F2';
    ctx.lineWidth = 1.3;
    ctx.stroke();

    // 4d. Compact dark-rose floating pill when viewW >= 150 (layered halo border, zero shadowBlur)
    if (redCalloutLayout) {
      const { label, px, py, pillW, pillH, pillCx, pillCy } = redCalloutLayout;
      ctx.font = '700 10px "Microsoft YaHei UI", ui-sans-serif, system-ui, sans-serif';
      drawRoundedRectPath(ctx, px - 1.5, py - 1.5, pillW + 3, pillH + 3, 10.5);
      ctx.fillStyle = 'rgba(244, 63, 94, 0.26)';
      ctx.fill();

      drawRoundedRectPath(ctx, px, py, pillW, pillH, 9);
      ctx.fillStyle = 'rgba(76, 5, 25, 0.94)';
      ctx.fill();
      ctx.strokeStyle = 'rgba(244, 63, 94, 0.88)';
      ctx.lineWidth = 1.2;
      ctx.stroke();

      ctx.fillStyle = '#FFE4E6';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(label, pillCx, pillCy + 0.5, pillW - 10);
    }

    ctx.restore();
  }

  ctx.restore();
}

/**
 * Pure Canvas2D whole-map takeoff thumbnail renderer shared between `OverlayMiniMap`
 * (compact top-right box & expanded locator) and `MapTakeoffOverviewCard` (main workstation canvas).
 */
export function drawWholeMapThumbnail(
  ctx: CanvasRenderingContext2D,
  params: DrawWholeMapThumbnailParams,
): WholeMapThumbnailLayout {
  const layout = computeWholeMapThumbnailLayout(params);
  drawWholeMapStaticBase(ctx, {
    viewW: params.viewW,
    viewH: params.viewH,
    mapWidth: params.mapWidth,
    mapHeight: params.mapHeight,
    layout,
    overviewImage: params.overviewImage,
    tileGrid: params.tileGrid,
    getTileImage: params.getTileImage,
    overviewAreas: params.overviewAreas,
    overviewTeleports: params.overviewTeleports,
    teleportHint: params.teleportHint,
    playerPos: params.playerPos,
  });
  drawWholeMapDynamicOverlay(ctx, {
    viewW: params.viewW,
    viewH: params.viewH,
    layout,
    staticCanvas: null,
    activeRoute: params.activeRoute,
    teleportHint: params.teleportHint,
    playerPos: params.playerPos,
    viewportBounds: params.viewportBounds,
    nowMs: params.nowMs,
  });
  return layout;
}
