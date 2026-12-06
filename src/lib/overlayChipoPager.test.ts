import { describe, expect, it } from 'vitest';
import {
  computeOverlayChipoPageSize,
  cycleOverlayChipoPageSize,
  filterOverlayChipoItems,
  findOverlayChipoPageIndex,
  formatOverlayChipoTileStarbond,
  getOverlayChipoPortraitSize,
  paginateOverlayChipoItems,
  resolveOverlayChipoPageSize,
} from '@/lib/overlayChipoPager';
import type { OverlayChipoQuickItem } from '@/types/atlas';

function makeQuickItem(
  id: string,
  overrides: Partial<OverlayChipoQuickItem> = {},
): OverlayChipoQuickItem {
  return {
    id,
    name: `奇波${id}`,
    number: id,
    portrait: { x: 0, y: 0, w: 80, h: 80 },
    remaining: 2,
    goal: 5,
    hasSpawnsInCurrentMap: true,
    isFavorite: false,
    ...overrides,
  };
}

describe('overlayChipoPager pure helpers', () => {
  it('computes adaptive page size within 4..6 across narrow, standard, and wide widths', () => {
    expect(computeOverlayChipoPageSize(220)).toBe(4);
    expect(computeOverlayChipoPageSize(287)).toBe(4);
    expect(computeOverlayChipoPageSize(288)).toBe(5);
    expect(computeOverlayChipoPageSize(310)).toBe(5);
    expect(computeOverlayChipoPageSize(369)).toBe(5);
    expect(computeOverlayChipoPageSize(370)).toBe(6);
    expect(computeOverlayChipoPageSize(480)).toBe(6);
    expect(computeOverlayChipoPageSize(Number.NaN)).toBe(4);
  });

  it('respects explicit density override and cycles cleanly 4 -> 5 -> 6 -> 4', () => {
    expect(resolveOverlayChipoPageSize(310, 'auto')).toBe(5);
    expect(resolveOverlayChipoPageSize(310, 4)).toBe(4);
    expect(resolveOverlayChipoPageSize(310, 6)).toBe(6);

    expect(cycleOverlayChipoPageSize(4)).toBe(5);
    expect(cycleOverlayChipoPageSize(5)).toBe(6);
    expect(cycleOverlayChipoPageSize(6)).toBe(4);

    expect(getOverlayChipoPortraitSize(4)).toBe(40);
    expect(getOverlayChipoPortraitSize(5)).toBe(36);
    expect(getOverlayChipoPortraitSize(6)).toBe(30);
  });

  it('filters by currentMapOnly and pendingOnly independently and together', () => {
    const items = [
      makeQuickItem('1', { hasSpawnsInCurrentMap: true, remaining: 2, goal: 5 }),
      makeQuickItem('2', { hasSpawnsInCurrentMap: true, remaining: 0, goal: 5 }),
      makeQuickItem('3', { hasSpawnsInCurrentMap: true, remaining: null, goal: 5 }),
      makeQuickItem('4', { hasSpawnsInCurrentMap: true, remaining: null, goal: 0 }),
      makeQuickItem('5', { hasSpawnsInCurrentMap: false, remaining: 3, goal: 5 }),
    ];

    expect(
      filterOverlayChipoItems(items, { currentMapOnly: true, pendingOnly: false }).map((i) => i.id),
    ).toEqual(['1', '2', '3', '4']);

    expect(
      filterOverlayChipoItems(items, { currentMapOnly: true, pendingOnly: true }).map((i) => i.id),
    ).toEqual(['1']);

    expect(
      filterOverlayChipoItems(items, { currentMapOnly: false, pendingOnly: true }).map((i) => i.id),
    ).toEqual(['1', '5']);

    expect(
      filterOverlayChipoItems(items, { currentMapOnly: false, pendingOnly: false }).map((i) => i.id),
    ).toEqual(['1', '2', '3', '4', '5']);
  });

  it('paginates with clamped bounds and locates selected species page index accurately', () => {
    const items = Array.from({ length: 12 }, (_, idx) => makeQuickItem(String(idx + 1)));

    const page0 = paginateOverlayChipoItems(items, 0, 5);
    expect(page0.safePage).toBe(0);
    expect(page0.totalPages).toBe(3);
    expect(page0.visibleItems.map((i) => i.id)).toEqual(['1', '2', '3', '4', '5']);

    const pageLast = paginateOverlayChipoItems(items, 99, 5);
    expect(pageLast.safePage).toBe(2);
    expect(pageLast.visibleItems.map((i) => i.id)).toEqual(['11', '12']);

    const pageNeg = paginateOverlayChipoItems(items, -3, 4);
    expect(pageNeg.safePage).toBe(0);
    expect(pageNeg.totalPages).toBe(3);
    expect(pageNeg.visibleItems.map((i) => i.id)).toEqual(['1', '2', '3', '4']);

    const empty = paginateOverlayChipoItems([], 2, 5);
    expect(empty).toEqual({ safePage: 0, totalPages: 1, visibleItems: [] });

    expect(findOverlayChipoPageIndex(items, '1', 5)).toBe(0);
    expect(findOverlayChipoPageIndex(items, '6', 5)).toBe(1);
    expect(findOverlayChipoPageIndex(items, '12', 6)).toBe(1);
    expect(findOverlayChipoPageIndex(items, '999', 5)).toBeNull();
    expect(findOverlayChipoPageIndex(items, null, 5)).toBeNull();
  });

  it('formats starbond tile badges accurately across completed, remaining, no_reward, and unknown', () => {
    expect(
      formatOverlayChipoTileStarbond(makeQuickItem('1', { goal: 0, remaining: null }), 5),
    ).toMatchObject({ tone: 'no_reward', text: '无奖', caught: null, goal: 0 });

    expect(
      formatOverlayChipoTileStarbond(makeQuickItem('2', { goal: 5, remaining: 0 }), 5),
    ).toMatchObject({ tone: 'completed', text: '已满', caught: 5, goal: 5 });

    expect(
      formatOverlayChipoTileStarbond(makeQuickItem('3', { goal: 5, remaining: 2 }), 4),
    ).toMatchObject({ tone: 'remaining', text: '剩 2 次', caught: 3, goal: 5 });

    expect(
      formatOverlayChipoTileStarbond(makeQuickItem('3', { goal: 5, remaining: 2 }), 5),
    ).toMatchObject({ tone: 'remaining', text: '剩2次', caught: 3, goal: 5 });

    expect(
      formatOverlayChipoTileStarbond(makeQuickItem('3', { goal: 5, remaining: 2 }), 6),
    ).toMatchObject({ tone: 'remaining', text: '剩2次', caught: 3, goal: 5 });

    expect(
      formatOverlayChipoTileStarbond(makeQuickItem('4', { goal: 5, remaining: null }), 5),
    ).toMatchObject({ tone: 'unknown', text: '待扫', caught: null, goal: 5 });
  });
});
