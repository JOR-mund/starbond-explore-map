import React, { useMemo } from 'react';
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Globe,
  History,
  ScanLine,
  Search,
  Sparkles,
  Star,
  X,
} from 'lucide-react';
import { atlasApi } from '@/lib/ipc';
import { resolveActiveArea, useAtlasStore } from '@/stores/atlasStore';
import { assetUrl, type ChipoSpecies, type EffectiveChipoProgress } from '@/types/atlas';

export const ChipoDrawer: React.FC<{ favoritesOnly?: boolean }> = ({ favoritesOnly = false }) => {
  const chipoCatalog = useAtlasStore((s) => s.chipoCatalog);
  const areaRoster = useAtlasStore((s) => s.areaRoster);
  const chipoProgress = useAtlasStore((s) => s.chipoProgress);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const dataset = useAtlasStore((s) => s.dataset);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const setSelectedAreaMode = useAtlasStore((s) => s.setSelectedAreaMode);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const chipoQuery = useAtlasStore((s) => s.chipoQuery);
  const setChipoQuery = useAtlasStore((s) => s.setChipoQuery);
  const chipoPendingOnly = useAtlasStore((s) => s.chipoPendingOnly);
  const setChipoPendingOnly = useAtlasStore((s) => s.setChipoPendingOnly);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const setChipoAllRegions = useAtlasStore((s) => s.setChipoAllRegions);
  const selectedChipoId = useAtlasStore((s) => s.selectedChipoId);
  const selectChipo = useAtlasStore((s) => s.selectChipo);
  const toggleFavoriteChipo = useAtlasStore((s) => s.toggleFavoriteChipo);
  const activeArchiveRunId = useAtlasStore((s) => s.activeArchiveRunId);
  const refreshChipoProgress = useAtlasStore((s) => s.refreshChipoProgress);
  const setNavSection = useAtlasStore((s) => s.setNavSection);

  const activeArea = useMemo(
    () =>
      favoritesOnly || chipoAllRegions
        ? null
        : resolveActiveArea(dataset, selectedAreaMode, telemetry),
    [favoritesOnly, chipoAllRegions, dataset, selectedAreaMode, telemetry],
  );

  const areaSpeciesSet = useMemo(() => {
    if (!activeArea) return null;
    const entry = areaRoster?.areas.find((a) => a.id === activeArea.id);
    if (entry) return new Set(entry.species);
    return null;
  }, [activeArea, areaRoster]);

  const filtered = useMemo(() => {
    if (!chipoCatalog) return [] as ChipoSpecies[];
    const q = chipoQuery.trim().toLowerCase().replace(/^no\.?/i, '');
    return chipoCatalog.items
      .filter((sp) => {
        const prog = chipoProgress[sp.id];
        if (favoritesOnly && !prog?.isFavorite) return false;
        if (!favoritesOnly && !chipoAllRegions) {
          if (areaSpeciesSet) {
            if (!areaSpeciesSet.has(sp.id)) return false;
          } else if (
            !sp.regions.includes(currentMapId) &&
            !sp.spawnRegions.includes(currentMapId)
          ) {
            return false;
          }
        }
        if (chipoPendingOnly && !prog?.needsStarbonds) return false;
        if (q.length > 0) {
          const hitName = sp.name.toLowerCase().includes(q);
          const hitNum = sp.number.toLowerCase().includes(q);
          if (!hitName && !hitNum) return false;
        }
        return true;
      })
      .sort((a, b) => {
        const aHere = a.spawnRegions.includes(currentMapId) || a.regions.includes(currentMapId) ? 1 : 0;
        const bHere = b.spawnRegions.includes(currentMapId) || b.regions.includes(currentMapId) ? 1 : 0;
        return bHere - aHere;
      });
  }, [
    chipoCatalog,
    chipoProgress,
    favoritesOnly,
    chipoAllRegions,
    areaSpeciesSet,
    currentMapId,
    chipoPendingOnly,
    chipoQuery,
  ]);

  const stepArea = (dir: number) => {
    if (!dataset || dataset.areas.length === 0) return;
    const idx = activeArea ? dataset.areas.findIndex((a) => a.id === activeArea.id) : -1;
    const nextIdx =
      idx < 0
        ? dir > 0
          ? 0
          : dataset.areas.length - 1
        : (idx + dir + dataset.areas.length) % dataset.areas.length;
    setSelectedAreaMode(dataset.areas[nextIdx].id);
  };

  return (
    <div className="h-full flex flex-col gap-3 p-3.5 overflow-hidden">
      {/* Header */}
      <div className="flex items-center justify-between shrink-0">
        <div>
          <h2 className="text-sm font-bold text-[var(--text-primary)] flex items-center gap-1.5">
            {favoritesOnly ? (
              <>
                <Star className="w-4 h-4 text-amber-500 dark:text-amber-400 fill-amber-500 dark:fill-amber-400" />
                收藏与刷词条路线
              </>
            ) : (
              <>
                <Sparkles className="w-4 h-4 text-sky-500 dark:text-sky-400" />
                星临奇波图鉴
              </>
            )}
          </h2>
          <div className="text-[11px] text-[var(--text-muted)] mt-0.5 tabular-nums">
            {activeArea
              ? activeArea.name
              : favoritesOnly
                ? '跨地区收藏'
                : chipoAllRegions
                  ? '全部 215 种'
                  : dataset?.map.name}{' '}
            · 共 {filtered.length} 种
          </div>
        </div>

        {!favoritesOnly && (
          <button
            onClick={() => {
              setNavSection('scanner');
              void atlasApi.startCatalogScan(null);
            }}
            className="h-8 px-2.5 rounded-lg bg-sky-500/15 hover:bg-sky-500/25 border border-sky-500/40 text-sky-700 dark:text-sky-200 text-xs font-medium flex items-center gap-1.5 transition cursor-pointer"
          >
            <ScanLine className="w-3.5 h-3.5" />
            扫图鉴
          </button>
        )}
      </div>

      {activeArchiveRunId && (
        <div className="rounded-xl bg-amber-500/15 border border-amber-500/35 px-3 py-2 flex items-center justify-between text-xs text-amber-800 dark:text-amber-200 shrink-0">
          <span className="flex items-center gap-1.5">
            <History className="w-3.5 h-3.5" />
            正在查看历史扫描档案
          </span>
          <button
            onClick={() => void refreshChipoProgress(null)}
            className="underline hover:opacity-80 cursor-pointer"
          >
            返回当前进度
          </button>
        </div>
      )}

      {/* Search & Quick Subregion Stepper */}
      <div className="space-y-2 shrink-0">
        <div className="relative">
          <Search className="w-3.5 h-3.5 text-[var(--text-muted)] absolute left-3 top-1/2 -translate-y-1/2" />
          <input
            type="text"
            value={chipoQuery}
            onChange={(e) => setChipoQuery(e.target.value)}
            placeholder="搜索奇波名称或编号（如 12、苗鸡）…"
            className="w-full h-9 pl-8 pr-8 rounded-xl astral-input text-xs placeholder:text-[var(--text-muted)]"
          />
          {chipoQuery && (
            <button
              onClick={() => setChipoQuery('')}
              className="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>

        <div className="flex items-center gap-1.5 flex-wrap">
          <button
            onClick={() => setChipoPendingOnly(!chipoPendingOnly)}
            className={`px-2.5 py-1 rounded-lg text-[11px] font-medium border transition cursor-pointer ${
              chipoPendingOnly
                ? 'bg-teal-500/15 border-teal-500/45 text-teal-700 dark:text-teal-200'
                : 'astral-subtle'
            }`}
          >
            待补齐
          </button>

          {!favoritesOnly && (
            <>
              <button
                onClick={() => setChipoAllRegions(!chipoAllRegions)}
                className={`px-2.5 py-1 rounded-lg text-[11px] font-medium border flex items-center gap-1 transition cursor-pointer ${
                  chipoAllRegions
                    ? 'bg-sky-500/15 border-sky-500/45 text-sky-700 dark:text-sky-200'
                    : 'astral-subtle'
                }`}
              >
                <Globe className="w-3 h-3" />
                全部图鉴
              </button>

              {!chipoAllRegions && dataset && dataset.areas.length > 0 && (
                <div className="ml-auto flex items-center gap-1">
                  <button
                    onClick={() => stepArea(-1)}
                    title="上一子区"
                    className="w-6 h-6 rounded-lg astral-subtle flex items-center justify-center cursor-pointer"
                  >
                    <ChevronLeft className="w-3.5 h-3.5" />
                  </button>
                  <button
                    onClick={() => stepArea(1)}
                    title="下一子区"
                    className="w-6 h-6 rounded-lg astral-subtle flex items-center justify-center cursor-pointer"
                  >
                    <ChevronRight className="w-3.5 h-3.5" />
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      </div>

      {/* 2-Column Modern Chipo Cards Grid */}
      <div className="flex-1 min-h-0 overflow-y-auto pr-1">
        <div className="grid grid-cols-2 gap-2 pb-2">
          {filtered.map((sp) => (
            <ChipoCardItem
              key={sp.id}
              species={sp}
              progress={chipoProgress[sp.id]}
              selected={selectedChipoId === sp.id}
              onSelect={() => void selectChipo(sp.id)}
              onToggleFavorite={(e) => {
                e.stopPropagation();
                void toggleFavoriteChipo(sp.id);
              }}
            />
          ))}
        </div>

        {filtered.length === 0 && (
          <div className="py-12 px-4 text-center space-y-2.5">
            <div className="text-xs text-[var(--text-muted)]">
              {favoritesOnly
                ? '还没有收藏奇波。在图鉴中点击卡片右上角星标即可收藏。'
                : '当前筛选条件下没有匹配的奇波。'}
            </div>
            <div className="flex justify-center gap-2">
              {chipoQuery && (
                <button
                  onClick={() => setChipoQuery('')}
                  className="px-3 py-1.5 rounded-lg astral-subtle text-xs cursor-pointer"
                >
                  清除搜索
                </button>
              )}
              {chipoPendingOnly && (
                <button
                  onClick={() => setChipoPendingOnly(false)}
                  className="px-3 py-1.5 rounded-lg astral-subtle text-xs cursor-pointer"
                >
                  显示全部进度
                </button>
              )}
              {favoritesOnly && (
                <button
                  onClick={() => setNavSection('chipo')}
                  className="px-3 py-1.5 rounded-lg bg-sky-500/15 border border-sky-500/40 text-xs text-sky-700 dark:text-sky-200 cursor-pointer"
                >
                  去图鉴挑选
                </button>
              )}
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

const ChipoCardItem: React.FC<{
  species: ChipoSpecies;
  progress?: EffectiveChipoProgress;
  selected: boolean;
  onSelect: () => void;
  onToggleFavorite: (e: React.MouseEvent) => void;
}> = ({ species, progress, selected, onSelect, onToggleFavorite }) => {
  const status = progress?.status ?? (species.rewardGoal === 0 ? 'no_reward' : 'unknown');
  const caught = progress?.caught ?? 0;
  const goal = species.rewardGoal;
  const isFav = progress?.isFavorite ?? false;

  const badge = (() => {
    switch (status) {
      case 'completed':
        return {
          text: '已领完',
          cls: 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/35',
        };
      case 'remaining':
        return {
          text: `剩 ${progress?.remaining ?? 0} 次`,
          cls: 'bg-sky-500/15 text-sky-700 dark:text-sky-300 border-sky-500/35',
        };
      case 'undiscovered':
        return {
          text: '未发现',
          cls: 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/35',
        };
      case 'no_reward':
        return {
          text: '无奖励',
          cls: 'bg-[var(--surface-subtle)] text-[var(--text-muted)] border-[var(--border-subtle)]',
        };
      default:
        return {
          text: '待扫描',
          cls: 'bg-[var(--surface-subtle)] text-[var(--text-muted)] border-[var(--border-subtle)]',
        };
    }
  })();

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') onSelect();
      }}
      className={`rounded-xl p-2.5 flex flex-col gap-2 cursor-pointer relative ${
        selected ? 'astral-card-active' : 'astral-card'
      }`}
    >
      {/* Header: number + name + star */}
      <div className="flex items-start justify-between gap-1">
        <div className="min-w-0">
          <div className="text-[10px] font-mono text-[var(--text-muted)] tabular-nums">
            NO.{species.number}
          </div>
          <div className="text-xs font-semibold text-[var(--text-primary)] truncate">
            {species.name}
          </div>
        </div>
        <button
          onClick={onToggleFavorite}
          title={isFav ? '取消收藏' : '收藏奇波'}
          className={`p-1 rounded-lg transition cursor-pointer ${
            isFav
              ? 'text-amber-500 dark:text-amber-400'
              : 'text-slate-400 dark:text-slate-600 hover:text-amber-500'
          }`}
        >
          <Star className={`w-3.5 h-3.5 ${isFav ? 'fill-amber-500 dark:fill-amber-400' : ''}`} />
        </button>
      </div>

      {/* Portrait sprite */}
      <div className="h-16 flex items-center justify-center rounded-lg bg-slate-900/5 dark:bg-slate-950/45 overflow-hidden">
        {species.portrait ? (
          <div
            className="w-16 h-16 shrink-0"
            style={{
              backgroundImage: `url(${assetUrl('chipo/portraits.png')})`,
              backgroundPosition: `-${species.portrait.x * 0.8}px -${species.portrait.y * 0.8}px`,
              backgroundSize: `${12 * 80 * 0.8}px auto`,
              backgroundRepeat: 'no-repeat',
            }}
          />
        ) : (
          <span className="text-[10px] text-[var(--text-muted)]">暂无头像</span>
        )}
      </div>

      {/* 5 Starbond energy dots + compact badge */}
      <div className="flex items-center justify-between gap-1">
        {goal > 0 ? (
          <div className="flex items-center gap-0.5" title={`星结进度 ${caught}/${goal}`}>
            {Array.from({ length: goal }).map((_, i) => (
              <span
                key={i}
                className={`w-1.5 h-1.5 rounded-full ${
                  status === 'completed' || i < caught
                    ? 'bg-emerald-500 dark:bg-emerald-400 shadow-[0_0_4px_#34d399]'
                    : 'bg-slate-300 dark:bg-slate-600'
                }`}
              />
            ))}
          </div>
        ) : (
          <span className="text-[10px] text-[var(--text-muted)]">—</span>
        )}

        <span
          className={`px-1.5 py-0.5 rounded-md border text-[10px] font-medium flex items-center gap-0.5 tabular-nums ${badge.cls}`}
        >
          {status === 'completed' && <Check className="w-2.5 h-2.5" />}
          {badge.text}
        </span>
      </div>
    </div>
  );
};
