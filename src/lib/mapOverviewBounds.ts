export interface PlayableOverviewBoundsParams {
  mapWidth: number;
  mapHeight: number;
  teleports?: readonly { x: number; y: number }[];
  routePoints?: readonly [number, number][];
  playerPos?: readonly [number, number] | null;
  teleportPos?: readonly [number, number] | null;
}

export interface PlayableOverviewBounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  cx: number;
  cy: number;
  spanW: number;
  spanH: number;
}

export interface OverviewFitTransform {
  zoom: number;
  cx: number;
  cy: number;
  toScreen: (wx: number, wy: number) => [number, number];
  toWorld: (sx: number, sy: number) => [number, number];
}

const MIN_VISIBLE_SPAN_WORLD = 4200;
const OVERVIEW_PADDING_RATIO = 0.12;
const MIN_PAD_LARGE_MAP_WORLD = 450;

function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

function expandAxisBounds(
  rawMin: number,
  rawMax: number,
  axisMax: number,
): [number, number] {
  const rawSpan = Math.max(0, rawMax - rawMin);
  const minPad = axisMax >= 4096 ? MIN_PAD_LARGE_MAP_WORLD : axisMax * OVERVIEW_PADDING_RATIO;
  const pad = Math.max(rawSpan * OVERVIEW_PADDING_RATIO, minPad);
  const minVisibleSpan = Math.min(axisMax, MIN_VISIBLE_SPAN_WORLD);
  const targetSpan = Math.min(axisMax, Math.max(rawSpan + pad * 2, minVisibleSpan));
  const mid = (rawMin + rawMax) / 2;

  let lo = mid - targetSpan / 2;
  let hi = mid + targetSpan / 2;

  if (lo < 0) {
    hi = Math.min(axisMax, hi - lo);
    lo = 0;
  }
  if (hi > axisMax) {
    lo = Math.max(0, lo - (hi - axisMax));
    hi = axisMax;
  }

  return [clamp(lo, 0, axisMax), clamp(hi, 0, axisMax)];
}

/**
 * Computes tight, clamped whole-map thumbnail bounds in world coordinates from
 * playable teleports, active route points, player position, and recommended teleport.
 *
 * All input coordinates are clamped to `[0, mapWidth] × [0, mapHeight]` first so
 * out-of-bounds polygon/anchor outliers never distort the thumbnail silhouette.
 */
export function computePlayableOverviewBounds(
  params: PlayableOverviewBoundsParams,
): PlayableOverviewBounds {
  const mapW = Number.isFinite(params.mapWidth) && params.mapWidth > 0 ? params.mapWidth : 1;
  const mapH = Number.isFinite(params.mapHeight) && params.mapHeight > 0 ? params.mapHeight : 1;

  let rawMinX = Infinity;
  let rawMinY = Infinity;
  let rawMaxX = -Infinity;
  let rawMaxY = -Infinity;
  let count = 0;

  const pushPoint = (x: number, y: number) => {
    if (!Number.isFinite(x) || !Number.isFinite(y)) return;
    const cx = clamp(x, 0, mapW);
    const cy = clamp(y, 0, mapH);
    if (cx < rawMinX) rawMinX = cx;
    if (cx > rawMaxX) rawMaxX = cx;
    if (cy < rawMinY) rawMinY = cy;
    if (cy > rawMaxY) rawMaxY = cy;
    count += 1;
  };

  if (params.teleports) {
    for (const tp of params.teleports) {
      if (tp) pushPoint(tp.x, tp.y);
    }
  }
  if (params.routePoints) {
    for (const pt of params.routePoints) {
      if (pt) pushPoint(pt[0], pt[1]);
    }
  }
  if (params.playerPos) {
    pushPoint(params.playerPos[0], params.playerPos[1]);
  }
  if (params.teleportPos) {
    pushPoint(params.teleportPos[0], params.teleportPos[1]);
  }

  if (count === 0) {
    return {
      minX: 0,
      minY: 0,
      maxX: mapW,
      maxY: mapH,
      cx: mapW / 2,
      cy: mapH / 2,
      spanW: mapW,
      spanH: mapH,
    };
  }

  const [minX, maxX] = expandAxisBounds(rawMinX, rawMaxX, mapW);
  const [minY, maxY] = expandAxisBounds(rawMinY, rawMaxY, mapH);
  const spanW = Math.max(1, maxX - minX);
  const spanH = Math.max(1, maxY - minY);

  return {
    minX,
    minY,
    maxX,
    maxY,
    cx: (minX + maxX) / 2,
    cy: (minY + maxY) / 2,
    spanW,
    spanH,
  };
}

/**
 * Computes an isotropic (aspect-preserving) fit transform that places `bounds`
 * centered inside a `viewW × viewH` thumbnail viewport with `padPx` screen padding.
 */
export function computeOverviewFitTransform(
  bounds: PlayableOverviewBounds,
  viewW: number,
  viewH: number,
  padPx = 6,
): OverviewFitTransform {
  const safeViewW = Number.isFinite(viewW) && viewW > 0 ? viewW : 1;
  const safeViewH = Number.isFinite(viewH) && viewH > 0 ? viewH : 1;
  const safePad = Number.isFinite(padPx) && padPx >= 0 ? padPx : 0;

  const availW = Math.max(1, safeViewW - 2 * safePad);
  const availH = Math.max(1, safeViewH - 2 * safePad);
  const spanW = Number.isFinite(bounds.spanW) && bounds.spanW > 0 ? bounds.spanW : 1;
  const spanH = Number.isFinite(bounds.spanH) && bounds.spanH > 0 ? bounds.spanH : 1;
  const cx = Number.isFinite(bounds.cx) ? bounds.cx : spanW / 2;
  const cy = Number.isFinite(bounds.cy) ? bounds.cy : spanH / 2;

  const zoom = Math.min(availW / spanW, availH / spanH);

  return {
    zoom,
    cx,
    cy,
    toScreen: (wx: number, wy: number): [number, number] => [
      safeViewW / 2 + (wx - cx) * zoom,
      safeViewH / 2 + (wy - cy) * zoom,
    ],
    toWorld: (sx: number, sy: number): [number, number] => [
      cx + (sx - safeViewW / 2) / zoom,
      cy + (sy - safeViewH / 2) / zoom,
    ],
  };
}

/**
 * Trims verbose teleport suffixes (`·星脉节点` / `·简易节点` / `·传送点`) for compact
 * red thumbnail badges while preserving bare names such as `'传送点'` or `'夏露露村'`.
 */
export function shortTeleportLabel(name: string): string {
  const trimmed = (name ?? '').trim();
  if (!trimmed) return '';
  const stripped = trimmed
    .replace(/\s*[·•・]\s*(?:星脉节点|简易节点|传送点)\s*$/, '')
    .trim();
  return stripped || trimmed;
}
