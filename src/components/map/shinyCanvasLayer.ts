import { formatShinyCompassLabel } from '@/types/shiny';

export interface DrawShinyBeaconParams {
  sx: number;
  sy: number;
  distanceMeters?: number | null;
  compassDir?: string | null;
  nowMs: number;
  compact?: boolean;
}

function drawFourPointStarPath(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  outerR: number,
  innerR: number,
): void {
  ctx.beginPath();
  for (let i = 0; i < 8; i++) {
    const angle = (i * Math.PI) / 4 - Math.PI / 2;
    const r = i % 2 === 0 ? outerR : innerR;
    const x = cx + Math.cos(angle) * r;
    const y = cy + Math.sin(angle) * r;
    if (i === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.closePath();
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
): void {
  ctx.beginPath();
  if (typeof ctx.roundRect === 'function') {
    ctx.roundRect(x, y, w, h, radius);
  } else {
    ctx.rect(x, y, w, h);
  }
}

/**
 * Pure Canvas2D drawing layer for the live iridescent Shiny Chipo radar beacon.
 * Shared between `AtlasCanvas` (full workstation map) and `OverlayMiniMap` (floating HUD).
 */
export function drawShinyBeacon(
  ctx: CanvasRenderingContext2D,
  params: DrawShinyBeaconParams,
): void {
  const { sx, sy, distanceMeters = null, compassDir = null, nowMs, compact = false } = params;
  if (!Number.isFinite(sx) || !Number.isFinite(sy)) return;

  const periodMs = 1550;
  const basePulseR = compact ? 7 : 10;
  const maxPulseR = compact ? 26 : 40;
  const breath = 1 + 0.08 * Math.sin(nowMs / 210);

  ctx.save();

  // 1. Ambient iridescent violet-orchid glow halo
  const haloR = compact ? 22 : 32;
  const halo = ctx.createRadialGradient(sx, sy, 2, sx, sy, haloR);
  halo.addColorStop(0, 'rgba(232, 121, 249, 0.42)');
  halo.addColorStop(0.55, 'rgba(167, 139, 250, 0.22)');
  halo.addColorStop(1, 'rgba(167, 139, 250, 0)');
  ctx.fillStyle = halo;
  ctx.beginPath();
  ctx.arc(sx, sy, haloR, 0, Math.PI * 2);
  ctx.fill();

  // 2. Double expanding violet-gold radar pulse rings (offset by half a cycle)
  const ringConfigs: readonly { offset: number; rgb: string }[] = [
    { offset: 0, rgb: '167, 139, 250' }, // #A78BFA periwinkle-violet
    { offset: periodMs / 2, rgb: '251, 191, 36' }, // #FBBF24 golden shimmer
  ];
  for (const ring of ringConfigs) {
    const phase = (((nowMs + ring.offset) % periodMs) + periodMs) % periodMs / periodMs;
    const r = basePulseR + (maxPulseR - basePulseR) * phase;
    const alpha = Math.max(0, 0.88 * (1 - phase));
    ctx.beginPath();
    ctx.arc(sx, sy, r, 0, Math.PI * 2);
    ctx.strokeStyle = `rgba(${ring.rgb}, ${alpha.toFixed(3)})`;
    ctx.lineWidth = compact ? 1.8 : 2.3;
    ctx.stroke();
  }

  // 3. Golden outer shimmer ring framing the emblem (2-pass layered glow, zero shadowBlur)
  const outerRingR = (compact ? 9.2 : 12.5) * breath;
  ctx.save();
  ctx.beginPath();
  ctx.arc(sx, sy, outerRingR, 0, Math.PI * 2);
  ctx.fillStyle = 'rgba(22, 11, 44, 0.88)';
  ctx.fill();
  ctx.strokeStyle = 'rgba(232, 121, 249, 0.32)';
  ctx.lineWidth = compact ? 4.6 : 6.2;
  ctx.stroke();
  ctx.strokeStyle = '#FBBF24';
  ctx.lineWidth = compact ? 1.7 : 2.2;
  ctx.stroke();
  ctx.restore();

  // 4. Glowing 4-point iridescent crystal emblem (#A78BFA + #E879F9 + #FBBF24 + white core)
  const starOuterR = (compact ? 8.8 : 12.2) * breath;
  const starInnerR = starOuterR * 0.36;
  ctx.save();
  const starGrad = ctx.createLinearGradient(
    sx - starOuterR,
    sy - starOuterR,
    sx + starOuterR,
    sy + starOuterR,
  );
  starGrad.addColorStop(0, '#A78BFA');
  starGrad.addColorStop(0.5, '#E879F9');
  starGrad.addColorStop(1, '#FBBF24');

  // Layered translucent outer star aura (replaces Gaussian shadowBlur)
  drawFourPointStarPath(ctx, sx, sy, starOuterR * 1.2, starInnerR * 1.28);
  ctx.fillStyle = 'rgba(251, 191, 36, 0.34)';
  ctx.fill();

  drawFourPointStarPath(ctx, sx, sy, starOuterR, starInnerR);
  ctx.fillStyle = starGrad;
  ctx.fill();
  ctx.lineWidth = compact ? 1.1 : 1.4;
  ctx.strokeStyle = '#FEF3C7';
  ctx.stroke();

  // Crisp bright white star core
  drawFourPointStarPath(ctx, sx, sy, starOuterR * 0.42, starInnerR * 0.42);
  ctx.fillStyle = '#FFFFFF';
  ctx.fill();
  ctx.restore();

  // 5. Crisp dark-violet rounded pill above the beacon
  const distText =
    typeof distanceMeters === 'number' && Number.isFinite(distanceMeters)
      ? `${Math.max(0, Math.round(distanceMeters))}m`
      : null;
  const dirLabel = formatShinyCompassLabel(compassDir);
  const label = compact
    ? distText
      ? `✨ 星彩 ${distText}`
      : '✨ 星彩'
    : distText
      ? `✨ 星彩奇波 · ${distText}`
      : dirLabel
        ? `✨ 星彩奇波 · ${dirLabel}`
        : '✨ 星彩奇波';

  ctx.save();
  ctx.font = compact
    ? '700 10px Inter, "Microsoft YaHei UI", system-ui, sans-serif'
    : '700 11px Inter, "Microsoft YaHei UI", system-ui, sans-serif';
  const textWidth = ctx.measureText(label).width;
  const padX = compact ? 6 : 8;
  const pillH = compact ? 16 : 19;
  const pillW = textWidth + padX * 2;
  const pillX = sx - pillW / 2;
  const pillY = sy - (compact ? 29 : 36);

  // Soft outer violet halo underlay (zero shadowBlur)
  const haloPad = compact ? 1.4 : 2;
  drawRoundedRectPath(
    ctx,
    pillX - haloPad,
    pillY - haloPad,
    pillW + haloPad * 2,
    pillH + haloPad * 2,
    (pillH + haloPad * 2) / 2,
  );
  ctx.fillStyle = 'rgba(167, 139, 250, 0.24)';
  ctx.fill();

  drawRoundedRectPath(ctx, pillX, pillY, pillW, pillH, pillH / 2);
  ctx.fillStyle = 'rgba(24, 12, 48, 0.94)';
  ctx.fill();

  const borderGrad = ctx.createLinearGradient(pillX, pillY, pillX + pillW, pillY);
  borderGrad.addColorStop(0, '#A78BFA');
  borderGrad.addColorStop(0.5, '#E879F9');
  borderGrad.addColorStop(1, '#FBBF24');
  ctx.lineWidth = compact ? 1.1 : 1.3;
  ctx.strokeStyle = borderGrad;
  ctx.stroke();

  ctx.fillStyle = '#FEF3C7';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(label, sx, pillY + pillH / 2 + 0.5);
  ctx.restore();

  ctx.restore();
}
