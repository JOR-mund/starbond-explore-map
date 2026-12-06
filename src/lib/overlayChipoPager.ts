import type { OverlayChipoQuickItem } from '@/types/atlas';

export type OverlayChipoPageSize = 4 | 5 | 6;
export type OverlayChipoDensityPref = 'auto' | OverlayChipoPageSize;

export interface OverlayChipoFilterOptions {
  currentMapOnly: boolean;
  pendingOnly: boolean;
}

export interface OverlayChipoPageSlice {
  safePage: number;
  totalPages: number;
  visibleItems: OverlayChipoQuickItem[];
}

export interface OverlayChipoTileStarbond {
  caught: number | null;
  goal: number;
  text: string;
  title: string;
  tone: 'completed' | 'remaining' | 'no_reward' | 'unknown';
}

/**
 * Computes the adaptive number of Chipo cards per page (4..6) from available inner width.
 * - `< 288px`: 4 cards (spacious ~68px tiles on narrow strips)
 * - `288px..369px`: 5 cards (default ~58px tiles inside the 340px floating overlay)
 * - `>= 370px`: 6 cards (wide strip layout)
 */
export function computeOverlayChipoPageSize(containerWidthPx: number): OverlayChipoPageSize {
  if (!Number.isFinite(containerWidthPx) || containerWidthPx < 288) {
    return 4;
  }
  if (containerWidthPx < 370) {
    return 5;
  }
  return 6;
}

export function resolveOverlayChipoPageSize(
  containerWidthPx: number,
  pref: OverlayChipoDensityPref,
): OverlayChipoPageSize {
  if (pref === 4 || pref === 5 || pref === 6) {
    return pref;
  }
  return computeOverlayChipoPageSize(containerWidthPx);
}

export function cycleOverlayChipoPageSize(current: OverlayChipoPageSize): OverlayChipoPageSize {
  if (current === 4) return 5;
  if (current === 5) return 6;
  return 4;
}

export function getOverlayChipoPortraitSize(pageSize: OverlayChipoPageSize): number {
  if (pageSize === 4) return 40;
  if (pageSize === 5) return 36;
  return 30;
}

export function filterOverlayChipoItems(
  items: readonly OverlayChipoQuickItem[],
  opts: OverlayChipoFilterOptions,
): OverlayChipoQuickItem[] {
  return items.filter((item) => {
    if (opts.currentMapOnly && !item.hasSpawnsInCurrentMap) return false;
    if (opts.pendingOnly && !(item.goal > 0 && item.remaining != null && item.remaining > 0)) {
      return false;
    }
    return true;
  });
}

export function paginateOverlayChipoItems(
  items: readonly OverlayChipoQuickItem[],
  page: number,
  pageSize: OverlayChipoPageSize,
): OverlayChipoPageSlice {
  const totalPages = Math.max(1, Math.ceil(items.length / pageSize));
  const clamped = Number.isFinite(page) ? Math.floor(page) : 0;
  const safePage = Math.max(0, Math.min(totalPages - 1, clamped));
  const start = safePage * pageSize;
  return {
    safePage,
    totalPages,
    visibleItems: items.slice(start, start + pageSize),
  };
}

export function findOverlayChipoPageIndex(
  items: readonly OverlayChipoQuickItem[],
  speciesId: string | null | undefined,
  pageSize: OverlayChipoPageSize,
): number | null {
  if (!speciesId) return null;
  const idx = items.findIndex((item) => item.id === speciesId);
  if (idx < 0) return null;
  return Math.floor(idx / pageSize);
}

export function formatOverlayChipoTileStarbond(
  item: OverlayChipoQuickItem,
  pageSize: OverlayChipoPageSize,
): OverlayChipoTileStarbond {
  if (item.goal === 0) {
    return {
      caught: null,
      goal: 0,
      text: '无奖',
      title: '无星结奖励',
      tone: 'no_reward',
    };
  }
  if (item.remaining === 0) {
    return {
      caught: item.goal,
      goal: item.goal,
      text: '已满',
      title: `星结已满 ${item.goal}/${item.goal}`,
      tone: 'completed',
    };
  }
  if (item.remaining != null && item.remaining > 0) {
    const caught = Math.max(0, item.goal - item.remaining);
    return {
      caught,
      goal: item.goal,
      text: pageSize === 4 ? `剩 ${item.remaining} 次` : `剩${item.remaining}次`,
      title: `星结 ${caught}/${item.goal} · 剩 ${item.remaining} 次`,
      tone: 'remaining',
    };
  }
  return {
    caught: null,
    goal: item.goal,
    text: '待扫',
    title: `星结待核对 · 上限 ${item.goal} 次`,
    tone: 'unknown',
  };
}
