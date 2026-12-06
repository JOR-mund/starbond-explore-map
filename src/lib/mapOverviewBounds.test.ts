import { describe, expect, it } from 'vitest';
import {
  computeOverviewFitTransform,
  computePlayableOverviewBounds,
  shortTeleportLabel,
} from '@/lib/mapOverviewBounds';

describe('mapOverviewBounds', () => {
  it('computes tight padded playable bounds for 8192 maps and clamps strictly within [0, mapW] × [0, mapH]', () => {
    // Realistic tc-101000 (弗利斯城邦) playable teleport constellation + off-map outlier
    const bounds = computePlayableOverviewBounds({
      mapWidth: 8192,
      mapHeight: 8192,
      teleports: [
        { x: 1188, y: 1295 },
        { x: 5134, y: 6573 },
        { x: 3100, y: 3800 },
      ],
      // Simulated off-map outlier like tc-101000 polygon edge (-1186, 11300)
      routePoints: [
        [-1186, 11300],
        [3200, 4000],
      ],
    });

    expect(bounds.minX).toBeGreaterThanOrEqual(0);
    expect(bounds.minY).toBeGreaterThanOrEqual(0);
    expect(bounds.maxX).toBeLessThanOrEqual(8192);
    expect(bounds.maxY).toBeLessThanOrEqual(8192);
    expect(bounds.spanW).toBe(bounds.maxX - bounds.minX);
    expect(bounds.spanH).toBe(bounds.maxY - bounds.minY);
    expect(bounds.cx).toBeCloseTo((bounds.minX + bounds.maxX) / 2, 6);
    expect(bounds.cy).toBeCloseTo((bounds.minY + bounds.maxY) / 2, 6);
  });

  it('ignores off-map coordinates distortion when all real points are inside the island', () => {
    const bounds = computePlayableOverviewBounds({
      mapWidth: 8192,
      mapHeight: 8192,
      teleports: [
        { x: 2455, y: 1065 },
        { x: 5783, y: 7891 },
      ],
    });

    // X raw span = 3328 -> 12% is 399.36 < 450 -> padX = 450 -> spanW = 4228 >= 4200
    expect(bounds.minX).toBeCloseTo(2455 - 450, 4);
    expect(bounds.maxX).toBeCloseTo(5783 + 450, 4);
    expect(bounds.spanW).toBeCloseTo(4228, 4);

    // Y raw span = 6826 -> + 2 * 12% = 8464 -> capped to full 0..8192
    expect(bounds.minY).toBe(0);
    expect(bounds.maxY).toBe(8192);
    expect(bounds.spanH).toBe(8192);
  });

  it('enforces minimum visible span of 4200 on 8192 maps even with a single corner point', () => {
    const bounds = computePlayableOverviewBounds({
      mapWidth: 8192,
      mapHeight: 8192,
      teleportPos: [120, 8050],
    });

    expect(bounds.spanW).toBeCloseTo(4200, 4);
    expect(bounds.spanH).toBeCloseTo(4200, 4);
    expect(bounds.minX).toBe(0);
    expect(bounds.maxX).toBe(4200);
    expect(bounds.minY).toBe(8192 - 4200);
    expect(bounds.maxY).toBe(8192);
    // Corner point stays strictly inside the bounds
    expect(120).toBeGreaterThanOrEqual(bounds.minX);
    expect(120).toBeLessThanOrEqual(bounds.maxX);
    expect(8050).toBeGreaterThanOrEqual(bounds.minY);
    expect(8050).toBeLessThanOrEqual(bounds.maxY);
  });

  it('uses the full map on 2048×2048 small maps like tc-200000 (夏露露村)', () => {
    const bounds = computePlayableOverviewBounds({
      mapWidth: 2048,
      mapHeight: 2048,
      teleports: [{ x: 1311, y: 678 }],
      playerPos: [1100, 900],
    });

    expect(bounds).toEqual({
      minX: 0,
      minY: 0,
      maxX: 2048,
      maxY: 2048,
      cx: 1024,
      cy: 1024,
      spanW: 2048,
      spanH: 2048,
    });
  });

  it('falls back cleanly to full map when no finite coordinates are provided', () => {
    const bounds = computePlayableOverviewBounds({
      mapWidth: 8192,
      mapHeight: 8192,
      teleports: [{ x: Number.NaN, y: Number.POSITIVE_INFINITY }],
      routePoints: [],
      playerPos: null,
      teleportPos: null,
    });

    expect(bounds).toEqual({
      minX: 0,
      minY: 0,
      maxX: 8192,
      maxY: 8192,
      cx: 4096,
      cy: 4096,
      spanW: 8192,
      spanH: 8192,
    });
  });

  it('computes an isotropic fit transform whose toScreen/toWorld round-trip accurately', () => {
    const bounds = computePlayableOverviewBounds({
      mapWidth: 8192,
      mapHeight: 8192,
      teleports: [
        { x: 1500, y: 1500 },
        { x: 5500, y: 6500 },
      ],
    });

    const viewW = 196;
    const viewH = 144;
    const padPx = 10;
    const tx = computeOverviewFitTransform(bounds, viewW, viewH, padPx);

    const expectedZoom = Math.min((viewW - 2 * padPx) / bounds.spanW, (viewH - 2 * padPx) / bounds.spanH);
    expect(tx.zoom).toBeCloseTo(expectedZoom, 9);

    // Center maps to exact viewport center
    const [scx, scy] = tx.toScreen(bounds.cx, bounds.cy);
    expect(scx).toBeCloseTo(viewW / 2, 6);
    expect(scy).toBeCloseTo(viewH / 2, 6);

    // All 4 corners stay within [padPx, view - padPx]
    for (const [wx, wy] of [
      [bounds.minX, bounds.minY],
      [bounds.maxX, bounds.minY],
      [bounds.minX, bounds.maxY],
      [bounds.maxX, bounds.maxY],
    ] as [number, number][]) {
      const [sx, sy] = tx.toScreen(wx, wy);
      expect(sx).toBeGreaterThanOrEqual(padPx - 1e-6);
      expect(sx).toBeLessThanOrEqual(viewW - padPx + 1e-6);
      expect(sy).toBeGreaterThanOrEqual(padPx - 1e-6);
      expect(sy).toBeLessThanOrEqual(viewH - padPx + 1e-6);

      const [rwx, rwy] = tx.toWorld(sx, sy);
      expect(rwx).toBeCloseTo(wx, 5);
      expect(rwy).toBeCloseTo(wy, 5);
    }
  });

  it('trims verbose teleport node suffixes cleanly in shortTeleportLabel', () => {
    expect(shortTeleportLabel('帝那图姆·简易节点')).toBe('帝那图姆');
    expect(shortTeleportLabel('迹影崖谷·星脉节点')).toBe('迹影崖谷');
    expect(shortTeleportLabel('沐风小径·传送点')).toBe('沐风小径');
    expect(shortTeleportLabel('  融冬飞瀑 · 简易节点  ')).toBe('融冬飞瀑');
    expect(shortTeleportLabel('夏露露村')).toBe('夏露露村');
    expect(shortTeleportLabel('传送点')).toBe('传送点');
    expect(shortTeleportLabel('   ')).toBe('');
  });
});
