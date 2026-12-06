import type {
  OverlayRouteOtherSegment,
  OverlayRoutePayload,
  OverlayTeleportHint,
} from '@/types/atlas';

export interface DrawRouteAndTeleportParams {
  toScreen: (wx: number, wy: number) => [number, number];
  scalePxPerWorld: number;
  nowMs: number;
  compact?: boolean;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  playerPos?: [number, number] | null;
  onlyUncompleted?: boolean;
}

export interface RouteSegmentBadgeTarget {
  /** 0-based segment array index (aligned with `OverlayRouteOtherSegment.index`) */
  index: number;
  completed?: boolean;
  points: readonly [number, number][];
}

export const ROUTE_SEGMENT_BADGE_RADIUS_PX = 10.5;
export const ROUTE_SEGMENT_BADGE_HIT_RADIUS_PX = 15;

/**
 * Splits a screen-space polyline into traversed and remaining sub-polylines
 * at normalized arc-length fraction `fraction` in `[0, 1]`.
 */
export function splitPolylineByFraction(
  screenPts: readonly [number, number][],
  fraction: number,
): { traversed: [number, number][]; remaining: [number, number][] } {
  if (screenPts.length === 0) return { traversed: [], remaining: [] };
  if (screenPts.length === 1) {
    return {
      traversed: [screenPts[0]],
      remaining: [screenPts[0]],
    };
  }

  const clamped = Math.max(0, Math.min(1, fraction));
  if (clamped <= 0) {
    return {
      traversed: [],
      remaining: screenPts.map(([x, y]) => [x, y]),
    };
  }
  if (clamped >= 1) {
    return {
      traversed: screenPts.map(([x, y]) => [x, y]),
      remaining: [],
    };
  }

  let totalLen = 0;
  const segLens: number[] = new Array(screenPts.length - 1);
  for (let i = 0; i < screenPts.length - 1; i++) {
    const len = Math.hypot(
      screenPts[i + 1][0] - screenPts[i][0],
      screenPts[i + 1][1] - screenPts[i][1],
    );
    segLens[i] = len;
    totalLen += len;
  }

  if (totalLen <= 1e-6) {
    return {
      traversed: [],
      remaining: screenPts.map(([x, y]) => [x, y]),
    };
  }

  const targetDist = totalLen * clamped;
  const traversed: [number, number][] = [screenPts[0]];
  const remaining: [number, number][] = [];

  let acc = 0;
  let splitDone = false;
  for (let i = 0; i < screenPts.length - 1; i++) {
    const a = screenPts[i];
    const b = screenPts[i + 1];
    const segLen = segLens[i];

    if (!splitDone) {
      if (acc + segLen >= targetDist) {
        const localT = segLen > 1e-6 ? (targetDist - acc) / segLen : 0;
        const splitPt: [number, number] = [
          a[0] + (b[0] - a[0]) * localT,
          a[1] + (b[1] - a[1]) * localT,
        ];
        traversed.push(splitPt);
        remaining.push(splitPt, b);
        splitDone = true;
      } else {
        traversed.push(b);
      }
    } else {
      remaining.push(b);
    }
    acc += segLen;
  }

  return { traversed, remaining };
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

function drawDirectionalChevrons(
  ctx: CanvasRenderingContext2D,
  pts: readonly [number, number][],
  nowMs: number,
  compact: boolean,
): void {
  if (pts.length < 2) return;
  const spacing = compact ? 28 : 44;
  const size = compact ? 4.2 : 5.6;
  const phaseOffset = ((nowMs * 0.036) % spacing + spacing) % spacing;

  let carry = spacing - phaseOffset;
  ctx.save();
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';

  for (let i = 0; i < pts.length - 1; i++) {
    const [ax, ay] = pts[i];
    const [bx, by] = pts[i + 1];
    const dx = bx - ax;
    const dy = by - ay;
    const segLen = Math.hypot(dx, dy);
    if (segLen < 1) continue;

    const angle = Math.atan2(dy, dx);
    let d = carry;
    while (d < segLen) {
      const t = d / segLen;
      const cx = ax + dx * t;
      const cy = ay + dy * t;

      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(angle);

      // Subtle dark halo for legibility over bright terrain
      ctx.beginPath();
      ctx.moveTo(-size * 0.85, -size * 0.65);
      ctx.lineTo(size * 0.45, 0);
      ctx.lineTo(-size * 0.85, size * 0.65);
      ctx.strokeStyle = 'rgba(2, 6, 23, 0.72)';
      ctx.lineWidth = compact ? 3.2 : 3.8;
      ctx.stroke();

      // Bright gold-white chevron core
      ctx.strokeStyle = '#fef08a';
      ctx.lineWidth = compact ? 1.5 : 2;
      ctx.stroke();
      ctx.restore();

      d += spacing;
    }
    carry = d - segLen;
  }

  ctx.restore();
}

function drawSegmentBadge(
  ctx: CanvasRenderingContext2D,
  sx: number,
  sy: number,
  label: string,
  variant: 'active' | 'pending' | 'completed',
): void {
  const r = ROUTE_SEGMENT_BADGE_RADIUS_PX;
  ctx.save();

  if (variant === 'active') {
    // Crisp layered outer halo (avoids Gaussian shadowBlur)
    ctx.beginPath();
    ctx.arc(sx, sy, r + 3.2, 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(56, 189, 248, 0.28)';
    ctx.fill();
  }

  ctx.beginPath();
  ctx.arc(sx, sy, r, 0, Math.PI * 2);

  if (variant === 'active') {
    ctx.fillStyle = 'rgba(14, 116, 144, 0.96)';
    ctx.strokeStyle = '#fde047';
    ctx.lineWidth = 2.2;
  } else if (variant === 'completed') {
    ctx.fillStyle = 'rgba(15, 23, 42, 0.76)';
    ctx.strokeStyle = 'rgba(110, 231, 183, 0.55)';
    ctx.lineWidth = 1.4;
  } else {
    ctx.fillStyle = 'rgba(11, 28, 44, 0.9)';
    ctx.strokeStyle = 'rgba(56, 189, 248, 0.82)';
    ctx.lineWidth = 1.6;
  }

  ctx.fill();
  ctx.stroke();

  ctx.font = '700 10px ui-sans-serif, system-ui, -apple-system, sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillStyle =
    variant === 'active'
      ? '#fef9c3'
      : variant === 'completed'
        ? 'rgba(167, 243, 208, 0.85)'
        : '#e0f2fe';
  ctx.fillText(label, sx, sy + 0.5);
  ctx.restore();
}

/**
 * Pure Canvas2D drawing layer for preset route polylines, 100m radar circle,
 * and smart/route teleport pulse rings + entry lines. Shared between
 * `AtlasCanvas` (full workstation map) and `OverlayMiniMap` (floating HUD).
 */
export function drawRouteAndTeleportLayer(
  ctx: CanvasRenderingContext2D,
  params: DrawRouteAndTeleportParams,
): void {
  const {
    toScreen,
    scalePxPerWorld,
    nowMs,
    compact = false,
    activeRoute = null,
    teleportHint = null,
    playerPos = null,
    onlyUncompleted = false,
  } = params;

  // 1. Other segments (completed muted dashed + uncompleted sky dashed + numbered badges)
  if (activeRoute && activeRoute.otherSegments.length > 0) {
    const completedSegs: OverlayRouteOtherSegment[] = [];
    const pendingSegs: OverlayRouteOtherSegment[] = [];
    for (const seg of activeRoute.otherSegments) {
      if (seg.completed) {
        if (!onlyUncompleted) completedSegs.push(seg);
      } else {
        pendingSegs.push(seg);
      }
    }

    // Completed segments first (bottom layer)
    if (completedSegs.length > 0) {
      ctx.save();
      ctx.strokeStyle = 'rgba(110, 231, 183, 0.32)';
      ctx.lineWidth = compact ? 1.4 : 2;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.setLineDash([4, 5]);
      for (const seg of completedSegs) {
        if (seg.points.length < 2) continue;
        const pts = seg.points.map(([wx, wy]) => toScreen(wx, wy));
        strokePolyline(ctx, pts);
      }
      ctx.restore();

      if (!compact) {
        for (const seg of completedSegs) {
          if (seg.points.length === 0) continue;
          const [sx, sy] = toScreen(seg.points[0][0], seg.points[0][1]);
          drawSegmentBadge(ctx, sx, sy, '✓', 'completed');
        }
      }
    }

    // Other uncompleted segments
    if (pendingSegs.length > 0) {
      ctx.save();
      ctx.strokeStyle = 'rgba(56, 189, 248, 0.48)';
      ctx.lineWidth = compact ? 1.8 : 2.4;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.setLineDash([7, 6]);
      for (const seg of pendingSegs) {
        if (seg.points.length < 2) continue;
        const pts = seg.points.map(([wx, wy]) => toScreen(wx, wy));
        strokePolyline(ctx, pts);
      }
      ctx.restore();

      if (!compact) {
        for (const seg of pendingSegs) {
          if (seg.points.length === 0) continue;
          const [sx, sy] = toScreen(seg.points[0][0], seg.points[0][1]);
          drawSegmentBadge(ctx, sx, sy, String(seg.index + 1), 'pending');
        }
      }
    }
  }

  // 2. Active segment polyline (traversed emerald-cyan + remaining glowing cyan-gold + animated chevrons)
  if (activeRoute && activeRoute.currentPoints.length >= 2) {
    const screenPts = activeRoute.currentPoints.map(([wx, wy]) => toScreen(wx, wy));
    const progressFrac = Math.max(0, Math.min(1, activeRoute.segmentProgressPct / 100));
    const { traversed, remaining } = splitPolylineByFraction(screenPts, progressFrac);

    if (traversed.length >= 2) {
      ctx.save();
      ctx.strokeStyle = 'rgba(45, 212, 191, 0.56)';
      ctx.lineWidth = compact ? 2.4 : 3.4;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      strokePolyline(ctx, traversed);
      ctx.restore();
    }

    if (remaining.length >= 2) {
      const startPt = remaining[0];
      const endPt = remaining[remaining.length - 1];

      // 2-pass wide translucent luminous under-stroke (replaces expensive Gaussian shadowBlur)
      ctx.save();
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      ctx.strokeStyle = 'rgba(56, 189, 248, 0.16)';
      ctx.lineWidth = compact ? 9.0 : 14.0;
      strokePolyline(ctx, remaining);

      ctx.strokeStyle = 'rgba(56, 189, 248, 0.34)';
      ctx.lineWidth = compact ? 5.4 : 8.2;
      strokePolyline(ctx, remaining);
      ctx.restore();

      // Core cyan-gold gradient stroke
      ctx.save();
      const gradDist = Math.hypot(endPt[0] - startPt[0], endPt[1] - startPt[1]);
      if (gradDist > 2) {
        const grad = ctx.createLinearGradient(startPt[0], startPt[1], endPt[0], endPt[1]);
        grad.addColorStop(0, '#38bdf8');
        grad.addColorStop(0.55, '#2dd4bf');
        grad.addColorStop(1, '#fbbf24');
        ctx.strokeStyle = grad;
      } else {
        ctx.strokeStyle = '#38bdf8';
      }
      ctx.lineWidth = compact ? 2.8 : 3.8;
      ctx.lineCap = 'round';
      ctx.lineJoin = 'round';
      strokePolyline(ctx, remaining);
      ctx.restore();

      // Animated directional chevrons flowing forward
      drawDirectionalChevrons(ctx, remaining, nowMs, compact);
    }

    // Active segment endpoint glow & start badge
    const [endX, endY] = screenPts[screenPts.length - 1];
    const endR = compact ? 4.5 : 6.5;
    ctx.save();
    ctx.beginPath();
    ctx.arc(endX, endY, endR + (compact ? 2.8 : 4.2), 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(251, 191, 36, 0.30)';
    ctx.fill();
    ctx.beginPath();
    ctx.arc(endX, endY, endR, 0, Math.PI * 2);
    ctx.fillStyle = 'rgba(251, 191, 36, 0.94)';
    ctx.strokeStyle = '#0f172a';
    ctx.lineWidth = 1.6;
    ctx.fill();
    ctx.stroke();
    ctx.restore();

    if (!compact) {
      const [startX, startY] = screenPts[0];
      drawSegmentBadge(ctx, startX, startY, String(activeRoute.activeSegmentIndex + 1), 'active');
    }
  }

  // 3. Optional 100m radar circle around playerPos
  if (activeRoute?.showRadar100m && playerPos != null) {
    const radiusPx = 100 * activeRoute.unitsPerMeter * scalePxPerWorld;
    if (Number.isFinite(radiusPx) && radiusPx >= 6 && radiusPx <= 4000) {
      const [px, py] = toScreen(playerPos[0], playerPos[1]);
      ctx.save();
      ctx.beginPath();
      ctx.arc(px, py, radiusPx, 0, Math.PI * 2);
      ctx.fillStyle = 'rgba(56, 189, 248, 0.045)';
      ctx.fill();
      ctx.setLineDash([6, 6]);
      ctx.strokeStyle = 'rgba(56, 189, 248, 0.45)';
      ctx.lineWidth = compact ? 1.2 : 1.5;
      ctx.stroke();

      if (!compact && radiusPx >= 24) {
        ctx.setLineDash([]);
        const label = '100m';
        ctx.font = '600 10px ui-sans-serif, system-ui, -apple-system, sans-serif';
        const tw = ctx.measureText(label).width;
        const lx = px;
        const ly = py - radiusPx - 9;
        ctx.fillStyle = 'rgba(8, 22, 36, 0.78)';
        ctx.beginPath();
        if (typeof ctx.roundRect === 'function') {
          ctx.roundRect(lx - tw / 2 - 5, ly - 7, tw + 10, 14, 7);
        } else {
          ctx.rect(lx - tw / 2 - 5, ly - 7, tw + 10, 14);
        }
        ctx.fill();
        ctx.fillStyle = 'rgba(125, 211, 252, 0.92)';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(label, lx, ly + 0.5);
      }
      ctx.restore();
    }
  }

  // 4. Target teleport pulse ring & entry line
  if (teleportHint) {
    const entryFrom = teleportHint.landingPos ?? teleportHint.facilityPos;
    if (entryFrom && teleportHint.entryLineTo) {
      const [fx, fy] = toScreen(entryFrom[0], entryFrom[1]);
      const [tx, ty] = toScreen(teleportHint.entryLineTo[0], teleportHint.entryLineTo[1]);
      if (Math.hypot(tx - fx, ty - fy) > 4) {
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(fx, fy);
        ctx.lineTo(tx, ty);
        ctx.strokeStyle = 'rgba(34, 211, 238, 0.85)';
        ctx.lineWidth = compact ? 1.8 : 2.4;
        ctx.lineCap = 'round';
        ctx.setLineDash([6, 5]);
        ctx.lineDashOffset = -((nowMs * 0.028) % 22);
        ctx.stroke();
        ctx.restore();
      }
    }

    if (teleportHint.facilityPos) {
      const [fx, fy] = toScreen(teleportHint.facilityPos[0], teleportHint.facilityPos[1]);
      const baseR = compact ? 7 : 11;
      const maxR = compact ? 22 : 34;
      const periodMs = 1800;

      ctx.save();
      for (const offset of [0, periodMs / 2]) {
        const phase = ((nowMs + offset) % periodMs) / periodMs;
        const r = baseR + (maxR - baseR) * phase;
        const alpha = Math.max(0, 0.82 * (1 - phase));
        ctx.beginPath();
        ctx.arc(fx, fy, r, 0, Math.PI * 2);
        ctx.strokeStyle = `rgba(34, 211, 238, ${alpha.toFixed(3)})`;
        ctx.lineWidth = compact ? 1.6 : 2.2;
        ctx.stroke();
      }

      // Crisp 2-pass inner anchor ring around the target teleport facility (zero shadowBlur)
      ctx.beginPath();
      ctx.arc(fx, fy, baseR, 0, Math.PI * 2);
      ctx.strokeStyle = 'rgba(34, 211, 238, 0.34)';
      ctx.lineWidth = compact ? 4.6 : 6.2;
      ctx.stroke();

      ctx.strokeStyle = '#67e8f9';
      ctx.lineWidth = compact ? 1.8 : 2.4;
      ctx.stroke();
      ctx.restore();
    }
  }
}

/**
 * Pure hit-test helper for clicking a numbered route segment badge on `AtlasCanvas`.
 * Returns the 0-based `seg.index` of the closest hit segment within `hitRadiusPx`,
 * or `null` if no badge was clicked.
 */
export function hitTestRouteSegmentBadge(
  sx: number,
  sy: number,
  segments: readonly RouteSegmentBadgeTarget[],
  toScreen: (wx: number, wy: number) => [number, number],
  options?: { onlyUncompleted?: boolean; hitRadiusPx?: number },
): number | null {
  const onlyUncompleted = options?.onlyUncompleted ?? false;
  const hitRadiusPx = options?.hitRadiusPx ?? ROUTE_SEGMENT_BADGE_HIT_RADIUS_PX;

  let bestIndex: number | null = null;
  let bestDist = hitRadiusPx;

  for (const seg of segments) {
    if (onlyUncompleted && seg.completed) continue;
    if (!seg.points || seg.points.length === 0) continue;
    const [bx, by] = toScreen(seg.points[0][0], seg.points[0][1]);
    const dist = Math.hypot(sx - bx, sy - by);
    if (dist <= bestDist) {
      bestDist = dist;
      bestIndex = seg.index;
    }
  }

  return bestIndex;
}
