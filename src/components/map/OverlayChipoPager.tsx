import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Navigation,
  Sparkles,
  Star,
} from 'lucide-react';
import { getChipoPortraitStyle } from '@/components/map/OverlayActionPanels';
import {
  cycleOverlayChipoPageSize,
  filterOverlayChipoItems,
  findOverlayChipoPageIndex,
  formatOverlayChipoTileStarbond,
  getOverlayChipoPortraitSize,
  paginateOverlayChipoItems,
  resolveOverlayChipoPageSize,
  type OverlayChipoDensityPref,
  type OverlayChipoPageSize,
} from '@/lib/overlayChipoPager';
import type { OverlayAction, OverlayChipoQuickItem, OverlayHudPayload } from '@/types/atlas';

const DENSITY_STORAGE_KEY = 'starbond.overlay.chipoPageSize';

function readStoredDensityPref(): OverlayChipoDensityPref {
  try {
    const raw = window.localStorage.getItem(DENSITY_STORAGE_KEY);
    if (raw === '4') return 4;
    if (raw === '5') return 5;
    if (raw === '6') return 6;
  } catch {
    // Ignore storage read failures in restricted environments
  }
  return 'auto';
}

function getTileBadgeClass(tone: 'completed' | 'remaining' | 'no_reward' | 'unknown'): string {
  switch (tone) {
    case 'completed':
      return 'bg-emerald-500/18 border-emerald-400/45 text-emerald-200';
    case 'remaining':
      return 'bg-sky-500/18 border-sky-400/45 text-sky-200';
    case 'no_reward':
    case 'unknown':
    default:
      return 'bg-slate-800/80 border-slate-700/65 text-slate-400';
  }
}

export interface OverlayChipoPagerProps {
  hud: OverlayHudPayload;
  liveDistance: number | null;
  hotkeyText: string;
  onAction: (action: OverlayAction) => void;
}

const OverlayChipoPagerImpl: React.FC<OverlayChipoPagerProps> = ({
  hud,
  liveDistance,
  hotkeyText,
  onAction,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [containerWidth, setContainerWidth] = useState<number>(310);
  const [densityPref, setDensityPref] = useState<OverlayChipoDensityPref>(readStoredDensityPref);
  const [currentMapOnly, setCurrentMapOnly] = useState<boolean>(true);
  const [pendingOnly, setPendingOnly] = useState<boolean>(false);
  const [page, setPage] = useState<number>(0);

  const prevSelectedKeyRef = useRef<string | null>(null);

  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver((entries) => {
      const w = entries[0]?.contentRect.width;
      if (typeof w === 'number' && Number.isFinite(w) && w > 0) {
        setContainerWidth(w);
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const pageSize: OverlayChipoPageSize = resolveOverlayChipoPageSize(containerWidth, densityPref);
  const portraitSize = getOverlayChipoPortraitSize(pageSize);

  const filteredItems = useMemo(
    () =>
      filterOverlayChipoItems(hud.chipoQuickList, {
        currentMapOnly,
        pendingOnly,
      }),
    [hud.chipoQuickList, currentMapOnly, pendingOnly],
  );

  // Follow external Chipo selection changes (including cross-map switches) without breaking manual paging
  useEffect(() => {
    const nextId = hud.chipoSpeciesId ?? null;
    const nextKey = nextId ? `${hud.mapId}:${nextId}` : null;
    if (nextKey === prevSelectedKeyRef.current) return;
    if (!nextId) {
      prevSelectedKeyRef.current = null;
      return;
    }
    const targetPage = findOverlayChipoPageIndex(filteredItems, nextId, pageSize);
    if (targetPage !== null) {
      prevSelectedKeyRef.current = nextKey;
      setPage(targetPage);
    } else if (!currentMapOnly) {
      prevSelectedKeyRef.current = nextKey;
    }
  }, [hud.mapId, hud.chipoSpeciesId, filteredItems, pageSize, currentMapOnly]);

  const { safePage, totalPages, visibleItems } = useMemo(
    () => paginateOverlayChipoItems(filteredItems, page, pageSize),
    [filteredItems, page, pageSize],
  );

  // Keep raw page state clamped whenever filteredItems or pageSize shrinks so Prev / Wheel-Up never stall
  useEffect(() => {
    if (page !== safePage) {
      setPage(safePage);
    }
  }, [page, safePage]);

  const handleCycleDensity = () => {
    const next = cycleOverlayChipoPageSize(pageSize);
    setDensityPref(next);
    try {
      window.localStorage.setItem(DENSITY_STORAGE_KEY, String(next));
    } catch {
      // Ignore storage write failures
    }
    if (hud.chipoSpeciesId) {
      const targetPage = findOverlayChipoPageIndex(filteredItems, hud.chipoSpeciesId, next);
      if (targetPage !== null) {
        setPage(targetPage);
        return;
      }
    }
    setPage(0);
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (!hud.interactive || totalPages <= 1) return;
    if (e.deltaY > 0 || e.deltaX > 0) {
      setPage(Math.min(totalPages - 1, safePage + 1));
    } else if (e.deltaY < 0 || e.deltaX < 0) {
      setPage(Math.max(0, safePage - 1));
    }
  };

  const handleSelectTile = (item: OverlayChipoQuickItem) => {
    if (!hud.interactive) return;
    prevSelectedKeyRef.current = `${hud.mapId}:${item.id}`;
    onAction({ type: 'select_chipo', speciesId: item.id });
  };

  return (
    <div
      ref={containerRef}
      onMouseDown={(e) => e.stopPropagation()}
      onWheel={handleWheel}
      className="bg-[#0b1220]/92 border shadow-[0_10px_26px_rgba(2,6,23,0.6)] rounded-2xl px-1.5 py-1.5 border-amber-400/40 flex flex-col gap-1 shrink-0 select-none"
    >
      {/* Compact Header: Active Chipo + Distance | Filter & 4~6/Page Density | Page Flip */}
      <div className="h-[19px] flex items-center justify-between gap-1 px-0.5 shrink-0">
        <div
          title={
            hud.chipoName
              ? `${hud.chipoName}${hud.chipoStarbondLabel ? ` · ${hud.chipoStarbondLabel}` : ''} · ${hotkeyText}`
              : hotkeyText
          }
          className="min-w-0 flex-1 flex items-center gap-1"
        >
          <Sparkles className="w-3 h-3 text-amber-400 shrink-0" />
          <span className="text-[10.5px] font-bold text-slate-100 truncate">
            {hud.chipoName ?? '选择奇波'}
          </span>
          {liveDistance != null ? (
            <span className="inline-flex items-center gap-0.5 px-1 py-0.5 rounded bg-amber-500/18 border border-amber-400/35 text-[9px] font-bold text-amber-200 leading-none tabular-nums shrink-0">
              <Navigation className="w-2 h-2 shrink-0" />
              {liveDistance}m
            </span>
          ) : hud.chipoName && !hud.targetName ? (
            <span className="text-[9px] text-slate-400 shrink-0">无点</span>
          ) : null}
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {hud.interactive && (
            <>
              <button
                type="button"
                onClick={() => {
                  setCurrentMapOnly((v) => !v);
                  setPage(0);
                }}
                title={currentMapOnly ? '当前仅显示本图可抓奇波（点击查看全部图鉴）' : '当前显示全部图鉴奇波（点击仅看本图）'}
                className={`h-[18px] px-1.5 rounded border text-[9px] font-medium leading-none transition cursor-pointer ${
                  currentMapOnly
                    ? 'bg-sky-500/20 border-sky-400/50 text-sky-200'
                    : 'bg-slate-900/75 border-slate-700/70 text-slate-400 hover:text-slate-200'
                }`}
              >
                本图
              </button>

              <button
                type="button"
                onClick={() => {
                  setPendingOnly((v) => !v);
                  setPage(0);
                }}
                title="仅显示仍有剩余星结次数的奇波"
                className={`h-[18px] px-1.5 rounded border text-[9px] font-medium leading-none transition cursor-pointer ${
                  pendingOnly
                    ? 'bg-amber-500/20 border-amber-400/50 text-amber-200'
                    : 'bg-slate-900/75 border-slate-700/70 text-slate-400 hover:text-slate-200'
                }`}
              >
                待刷
              </button>

              <button
                type="button"
                onClick={handleCycleDensity}
                title="切换每页显示数量（4 / 5 / 6 个）"
                className="h-[18px] px-1.5 rounded border border-slate-700/75 bg-slate-900/80 hover:border-amber-400/50 text-[9px] font-mono text-slate-200 leading-none tabular-nums transition cursor-pointer"
              >
                {pageSize}/页
              </button>
            </>
          )}

          {/* Pagination Controls */}
          <div className="flex items-center gap-0.5 pl-0.5">
            <button
              type="button"
              disabled={!hud.interactive || safePage <= 0}
              onClick={() => setPage(Math.max(0, safePage - 1))}
              title="上一页（也可滚轮翻页）"
              aria-label="上一页"
              className="w-[18px] h-[18px] rounded border border-slate-700/75 bg-slate-900/80 hover:bg-slate-800 hover:border-sky-400/50 disabled:opacity-30 text-slate-200 flex items-center justify-center transition cursor-pointer"
            >
              <ChevronLeft className="w-3 h-3" />
            </button>
            <span className="min-w-[26px] text-center text-[9.5px] font-mono text-slate-200 tabular-nums">
              {safePage + 1}/{totalPages}
            </span>
            <button
              type="button"
              disabled={!hud.interactive || safePage >= totalPages - 1}
              onClick={() => setPage(Math.min(totalPages - 1, safePage + 1))}
              title="下一页（也可滚轮翻页）"
              aria-label="下一页"
              className="w-[18px] h-[18px] rounded border border-slate-700/75 bg-slate-900/80 hover:bg-slate-800 hover:border-sky-400/50 disabled:opacity-30 text-slate-200 flex items-center justify-center transition cursor-pointer"
            >
              <ChevronRight className="w-3 h-3" />
            </button>
          </div>
        </div>
      </div>

      {/* Horizontal Paginated Chipo Card Strip (4~6 cards per page) */}
      {visibleItems.length > 0 ? (
        <div
          className="grid gap-1 min-w-0"
          style={{ gridTemplateColumns: `repeat(${pageSize}, minmax(0, 1fr))` }}
        >
          {visibleItems.map((item) => {
            const selected = item.id === hud.chipoSpeciesId;
            const starbond = formatOverlayChipoTileStarbond(item, pageSize);
            const dotCount = Math.min(5, Math.max(0, starbond.goal));
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => handleSelectTile(item)}
                title={`NO.${item.number} ${item.name} · ${starbond.title}`}
                className={`relative min-w-0 rounded-xl px-1 py-1 border flex flex-col items-center justify-between gap-0.5 overflow-hidden transition ${
                  hud.interactive ? 'cursor-pointer' : 'cursor-default'
                } ${
                  selected
                    ? 'bg-amber-500/20 border-amber-400/80 shadow-[0_0_10px_rgba(245,158,11,0.24)]'
                    : 'bg-slate-900/75 hover:bg-slate-800/85 border-slate-700/70 hover:border-amber-400/45'
                }`}
              >
                {item.isFavorite && (
                  <Star className="w-2.5 h-2.5 text-amber-400 fill-amber-400 absolute top-1 right-1 pointer-events-none" />
                )}

                {/* Chipo Portrait */}
                <div
                  style={{ width: `${portraitSize}px`, height: `${portraitSize}px` }}
                  className="rounded-lg bg-slate-950/75 border border-slate-700/50 flex items-center justify-center overflow-hidden shrink-0"
                >
                  {item.portrait && hud.chipoPortraitSheet ? (
                    <div
                      style={getChipoPortraitStyle(
                        item.portrait,
                        hud.chipoPortraitSheet,
                        portraitSize,
                      )}
                    />
                  ) : (
                    <Sparkles className="w-3.5 h-3.5 text-amber-400/70" />
                  )}
                </div>

                {/* Chipo Name */}
                <div
                  className={`w-full text-center font-semibold leading-tight truncate ${
                    pageSize === 6 ? 'text-[9.5px]' : 'text-[10px]'
                  } ${selected ? 'text-amber-100' : 'text-slate-100'}`}
                >
                  {item.name}
                </div>

                {/* Starbond Dots + Count Badge Underneath */}
                <div className="w-full flex flex-col items-center gap-0.5 shrink-0">
                  {dotCount > 0 ? (
                    <div className="flex items-center justify-center gap-0.5 h-[5px]">
                      {Array.from({ length: dotCount }).map((_, idx) => (
                        <span
                          key={idx}
                          className={`w-1 h-1 rounded-full ${
                            starbond.tone === 'completed' ||
                            (starbond.caught != null && idx < starbond.caught)
                              ? 'bg-emerald-400'
                              : 'bg-slate-600'
                          }`}
                        />
                      ))}
                    </div>
                  ) : (
                    <div className="h-[5px]" />
                  )}

                  <span
                    className={`max-w-full px-1 py-0.5 rounded border leading-none font-semibold tabular-nums flex items-center justify-center gap-0.5 truncate ${
                      pageSize === 6 ? 'text-[8.5px]' : 'text-[9px]'
                    } ${getTileBadgeClass(starbond.tone)}`}
                  >
                    {starbond.tone === 'completed' && <Check className="w-2 h-2 shrink-0" />}
                    <span className="truncate">{starbond.text}</span>
                  </span>
                </div>
              </button>
            );
          })}
        </div>
      ) : (
        <div className="h-[78px] rounded-xl bg-slate-900/65 border border-slate-800/80 flex flex-col items-center justify-center gap-1.5 text-[10.5px] text-slate-400">
          <span>当前筛选暂无匹配奇波</span>
          {hud.interactive && (
            <div className="flex items-center gap-1.5">
              {currentMapOnly && (
                <button
                  type="button"
                  onClick={() => {
                    setCurrentMapOnly(false);
                    setPage(0);
                  }}
                  className="px-2 py-0.5 rounded bg-sky-500/20 border border-sky-400/45 text-sky-200 text-[10px] cursor-pointer"
                >
                  查看全部图鉴
                </button>
              )}
              {pendingOnly && (
                <button
                  type="button"
                  onClick={() => {
                    setPendingOnly(false);
                    setPage(0);
                  }}
                  className="px-2 py-0.5 rounded bg-slate-800 border border-slate-700 text-slate-200 text-[10px] cursor-pointer"
                >
                  显示全部状态
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

export const OverlayChipoPager = React.memo(OverlayChipoPagerImpl);
