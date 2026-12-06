import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  AlertTriangle,
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Edit3,
  Globe,
  History,
  LocateFixed,
  RefreshCw,
  RotateCcw,
  Route,
  ScanLine,
  Search,
  Star,
  X,
} from 'lucide-react';
import { TeleportGuidanceBadge } from '@/components/workstation/TeleportGuidanceBadge';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { atlasApi } from '@/lib/ipc';
import {
  findAreaById,
  getChipoSpawns,
  useAtlasStore,
} from '@/stores/atlasStore';
import {
  assetUrl,
  type ChipoSpecies,
  type EffectiveChipoProgress,
  type MapPoint,
  type OverlayTeleportHint,
} from '@/types/atlas';

const ChipoRibbonImpl: React.FC<{
  favoritesOnly?: boolean;
  guidedSpawn: MapPoint | null;
  teleportHint?: OverlayTeleportHint | null;
  onLocateTeleport?: () => void;
}> = ({ favoritesOnly = false, guidedSpawn, teleportHint = null, onLocateTeleport }) => {
  const chipoCatalog = useAtlasStore((s) => s.chipoCatalog);
  const areaRoster = useAtlasStore((s) => s.areaRoster);
  const chipoProgress = useAtlasStore((s) => s.chipoProgress);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const dataset = useAtlasStore((s) => s.dataset);
  const activeAreaId = useAtlasStore((s) => s.activeAreaId);
  const setSelectedAreaMode = useAtlasStore((s) => s.setSelectedAreaMode);
  const account = useAtlasStore((s) => s.account);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const chipoQuery = useAtlasStore((s) => s.chipoQuery);
  const setChipoQuery = useAtlasStore((s) => s.setChipoQuery);
  const chipoPendingOnly = useAtlasStore((s) => s.chipoPendingOnly);
  const setChipoPendingOnly = useAtlasStore((s) => s.setChipoPendingOnly);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const setChipoAllRegions = useAtlasStore((s) => s.setChipoAllRegions);
  const selectedChipoId = useAtlasStore((s) => s.selectedChipoId);
  const selectChipo = useAtlasStore((s) => s.selectChipo);
  const toggleFavoriteChipo = useAtlasStore((s) => s.toggleFavoriteChipo);
  const setManualChipoCaught = useAtlasStore((s) => s.setManualChipoCaught);
  const completeCurrentChipoSpawn = useAtlasStore((s) => s.completeCurrentChipoSpawn);
  const undoChipoSpawn = useAtlasStore((s) => s.undoChipoSpawn);
  const resetChipoRoute = useAtlasStore((s) => s.resetChipoRoute);
  const chipoCompletedRoutes = useAtlasStore((s) => s.chipoCompletedRoutes);
  const activeArchiveRunId = useAtlasStore((s) => s.activeArchiveRunId);
  const refreshChipoProgress = useAtlasStore((s) => s.refreshChipoProgress);
  const setNavSection = useAtlasStore((s) => s.setNavSection);
  const locatePlayerNow = useAtlasStore((s) => s.locatePlayerNow);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);

  const ribbonRef = useRef<HTMLDivElement>(null);
  const [pageSize, setPageSize] = useState(6);
  const [page, setPage] = useState(0);
  const [editingCaught, setEditingCaught] = useState(false);

  // Measure outer ribbon width (never flex children!) so right detail card is 100% immune to clipping
  useEffect(() => {
    const el = ribbonRef.current;
    if (!el) return;
    const ro = new ResizeObserver((entries) => {
      const totalW = entries[0]?.contentRect.width ?? 1000;
      const cardsAreaW = Math.max(320, totalW - 292);
      setPageSize(Math.max(3, Math.min(8, Math.floor((cardsAreaW + 8) / 122))));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const activeArea = useMemo(
    () => (favoritesOnly || chipoAllRegions ? null : findAreaById(dataset, activeAreaId)),
    [favoritesOnly, chipoAllRegions, dataset, activeAreaId],
  );

  const areaSpeciesSet = useMemo(() => {
    if (!activeArea) return null;
    const entry = areaRoster?.areas.find((a) => a.id === activeArea.id);
    return entry ? new Set(entry.species) : null;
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
          if (!sp.name.toLowerCase().includes(q) && !sp.number.toLowerCase().includes(q)) {
            return false;
          }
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

  const totalPages = Math.max(1, Math.ceil(filtered.length / pageSize));
  const safePage = Math.min(page, totalPages - 1);
  useEffect(() => {
    if (page !== safePage) setPage(safePage);
  }, [page, safePage]);

  const visibleCards = filtered.slice(safePage * pageSize, safePage * pageSize + pageSize);
  const selectedSpecies = useMemo(
    () => chipoCatalog?.items.find((i) => i.id === selectedChipoId) ?? null,
    [chipoCatalog, selectedChipoId],
  );
  const selectedProg = selectedSpecies ? chipoProgress[selectedSpecies.id] : undefined;
  const routeKey = dataset && selectedSpecies ? `${dataset.map.id}:${selectedSpecies.id}` : '';
  const completedIds = routeKey ? (chipoCompletedRoutes[routeKey] ?? []) : [];
  const spawns = useMemo(() => {
    const scoped = getChipoSpawns(dataset, selectedSpecies, activeArea, completedIds);
    if (scoped.all.length === 0 && activeArea) {
      return getChipoSpawns(dataset, selectedSpecies, null, completedIds);
    }
    return scoped;
  }, [dataset, selectedSpecies, activeArea, completedIds]);

  const storyGate = useMemo(() => {
    if (!selectedSpecies) return null;
    if (guidedSpawn?.storyCondition) {
      return account?.mainStoryTitle === guidedSpawn.storyCondition
        ? `当前主线《${guidedSpawn.storyCondition}》`
        : `关联主线《${guidedSpawn.storyCondition}》`;
    }
    if (selectedSpecies.id === '500537') return '丰饶谷地挑战需推进弗利斯主线';
    if (selectedSpecies.id === '500364') return '融冬湖挑战需推进主线';
    return null;
  }, [selectedSpecies, guidedSpawn, account?.mainStoryTitle]);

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
    <div ref={ribbonRef} className="flex-1 min-h-0 min-w-0 flex gap-3 p-3 overflow-hidden">
      {/* Left/Center: Filter bar + Horizontal Chipo Portrait Card Row */}
      <div className="flex-1 min-w-0 flex flex-col gap-2 overflow-hidden">
        {/* Toolbar row */}
        <div className="flex items-center gap-1.5 shrink-0 flex-wrap">
          {favoritesOnly && (
            <div className="flex items-center p-0.5 rounded-lg bg-[var(--surface-subtle)] border border-[var(--border-subtle)] shrink-0">
              <button
                type="button"
                onClick={() => setNavSection('routes')}
                className="h-6 px-2 rounded-md text-[10.5px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center gap-1 transition whitespace-nowrap cursor-pointer"
              >
                <Route className="w-3 h-3 shrink-0" />
                <span>刷星彩路线</span>
              </button>
              <span className="h-6 px-2 rounded-md text-[10.5px] font-semibold bg-sky-500/20 text-sky-700 dark:text-sky-200 border border-sky-500/40 flex items-center gap-1 whitespace-nowrap">
                <Star className="w-3 h-3 fill-current shrink-0" />
                <span>收藏奇波</span>
              </span>
            </div>
          )}

          <div className="relative w-44">
            <Search className="w-3.5 h-3.5 text-[var(--text-muted)] absolute left-2.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={chipoQuery}
              onChange={(e) => {
                setChipoQuery(e.target.value);
                setPage(0);
              }}
              placeholder="搜名称或编号…"
              className="w-full h-7 pl-7 pr-6 rounded-lg astral-input text-xs placeholder:text-[var(--text-muted)]"
            />
            {chipoQuery && (
              <button
                onClick={() => setChipoQuery('')}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-[var(--text-muted)] cursor-pointer"
              >
                <X className="w-3 h-3" />
              </button>
            )}
          </div>

          <button
            onClick={() => {
              setChipoPendingOnly(!chipoPendingOnly);
              setPage(0);
            }}
            className={`h-7 px-2 rounded-lg text-[11px] font-medium border transition cursor-pointer ${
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
                onClick={() => {
                  setChipoAllRegions(!chipoAllRegions);
                  setPage(0);
                }}
                className={`h-7 px-2 rounded-lg text-[11px] font-medium border flex items-center gap-1 transition cursor-pointer ${
                  chipoAllRegions
                    ? 'bg-sky-500/15 border-sky-500/45 text-sky-700 dark:text-sky-200'
                    : 'astral-subtle'
                }`}
              >
                <Globe className="w-3 h-3" />
                全部图鉴
              </button>

              {!chipoAllRegions && dataset && dataset.areas.length > 0 && (
                <div className="flex items-center gap-1">
                  <button
                    onClick={() => stepArea(-1)}
                    title="上一子区"
                    className="w-6 h-7 rounded-lg astral-subtle flex items-center justify-center cursor-pointer"
                  >
                    <ChevronLeft className="w-3.5 h-3.5" />
                  </button>
                  <button
                    onClick={() => stepArea(1)}
                    title="下一子区"
                    className="w-6 h-7 rounded-lg astral-subtle flex items-center justify-center cursor-pointer"
                  >
                    <ChevronRight className="w-3.5 h-3.5" />
                  </button>
                </div>
              )}
            </>
          )}

          {activeArchiveRunId && (
            <button
              onClick={() => void refreshChipoProgress(null)}
              className="h-7 px-2 rounded-lg bg-amber-500/15 border border-amber-500/40 text-amber-800 dark:text-amber-200 text-[11px] flex items-center gap-1 cursor-pointer"
            >
              <History className="w-3 h-3" />
              退出历史档案
            </button>
          )}

          <div className="ml-auto flex items-center gap-1.5 text-[11px] text-[var(--text-muted)] tabular-nums">
            <span>共 {filtered.length} 种</span>
            <button
              disabled={safePage <= 0}
              onClick={() => setPage((p) => Math.max(0, p - 1))}
              className="w-7 h-7 rounded-lg astral-subtle disabled:opacity-35 flex items-center justify-center cursor-pointer"
              title="上一页"
            >
              <ChevronLeft className="w-3.5 h-3.5" />
            </button>
            <span className="min-w-[40px] text-center font-medium text-[var(--text-primary)]">
              {safePage + 1}/{totalPages}
            </span>
            <button
              disabled={safePage >= totalPages - 1}
              onClick={() => setPage((p) => Math.min(totalPages - 1, p + 1))}
              className="w-7 h-7 rounded-lg astral-subtle disabled:opacity-35 flex items-center justify-center cursor-pointer"
              title="下一页"
            >
              <ChevronRight className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Horizontal Chipo Portrait Cards Row (strict CSS grid prevents right-card clipping) */}
        {filtered.length > 0 ? (
          <div
            className="flex-1 min-h-0 min-w-0 grid gap-2 overflow-hidden"
            style={{ gridTemplateColumns: `repeat(${pageSize}, minmax(0, 1fr))` }}
          >
            {visibleCards.map((sp) => (
              <HorizontalChipoCard
                key={sp.id}
                species={sp}
                progress={chipoProgress[sp.id]}
                selected={selectedChipoId === sp.id}
                onSelect={() => {
                  setEditingCaught(false);
                  void selectChipo(sp.id);
                }}
                onToggleFavorite={(e) => {
                  e.stopPropagation();
                  void toggleFavoriteChipo(sp.id);
                }}
              />
            ))}
          </div>
        ) : (
          <div className="flex-1 astral-card rounded-xl flex flex-col items-center justify-center gap-2 text-xs text-[var(--text-muted)]">
            <span>
              {favoritesOnly
                ? '暂无收藏奇波 · 点击图鉴卡片星标即可加入收藏路线'
                : '当前筛选下没有匹配的奇波'}
            </span>
            <div className="flex gap-2">
              {chipoQuery && (
                <button
                  onClick={() => setChipoQuery('')}
                  className="px-2.5 py-1 rounded-lg astral-subtle text-[11px] cursor-pointer"
                >
                  清除搜索
                </button>
              )}
              {chipoPendingOnly && (
                <button
                  onClick={() => setChipoPendingOnly(false)}
                  className="px-2.5 py-1 rounded-lg astral-subtle text-[11px] cursor-pointer"
                >
                  显示全部进度
                </button>
              )}
              {favoritesOnly && (
                <button
                  onClick={() => setNavSection('chipo')}
                  className="px-2.5 py-1 rounded-lg bg-sky-500/15 border border-sky-500/40 text-sky-700 dark:text-sky-200 text-[11px] cursor-pointer"
                >
                  去图鉴挑选
                </button>
              )}
            </div>
          </div>
        )}
      </div>

      {/* Right: Selected Chipo Route & Starbond Control Card */}
      <div className="w-[256px] shrink-0 astral-card rounded-xl p-2 flex flex-col justify-between gap-1.5 overflow-hidden">
        {selectedSpecies ? (
          <>
            <div className="flex items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5">
                  <span className="text-[10px] font-mono text-sky-600 dark:text-sky-400">
                    NO.{selectedSpecies.number}
                  </span>
                  <span className="text-xs font-bold text-[var(--text-primary)] truncate">
                    {selectedSpecies.name}
                  </span>
                </div>
                <div className="text-[10px] text-[var(--text-muted)] tabular-nums mt-0.5">
                  {spawns.all.length === 0
                    ? '当前范围无核验刷新点'
                    : spawns.habitatOnly
                      ? `${spawns.all.length} 处栖息地参考`
                      : `路线进度 ${spawns.all.length - spawns.remaining.length}/${spawns.all.length} 处`}
                </div>
              </div>
              <div className="flex items-center gap-1">
                <button
                  onClick={() => void toggleFavoriteChipo(selectedSpecies.id)}
                  className={`w-6 h-6 rounded-md flex items-center justify-center cursor-pointer ${
                    selectedProg?.isFavorite
                      ? 'text-amber-500'
                      : 'text-[var(--text-muted)] hover:text-amber-500'
                  }`}
                >
                  <Star
                    className={`w-3.5 h-3.5 ${selectedProg?.isFavorite ? 'fill-amber-500' : ''}`}
                  />
                </button>
                {selectedSpecies.rewardGoal > 0 && (
                  <button
                    onClick={() => setEditingCaught((v) => !v)}
                    title="手动修正已星结次数"
                    className="h-6 px-1.5 rounded-md astral-subtle text-[10px] flex items-center gap-0.5 cursor-pointer"
                  >
                    <Edit3 className="w-2.5 h-2.5" />
                    修正
                  </button>
                )}
              </div>
            </div>

            {editingCaught && selectedSpecies.rewardGoal > 0 ? (
              <div className="space-y-1.5">
                <div className="grid grid-cols-6 gap-1">
                  {[0, 1, 2, 3, 4, 5].map((n) => (
                    <button
                      key={n}
                      onClick={() => {
                        void setManualChipoCaught(selectedSpecies.id, n);
                        setEditingCaught(false);
                      }}
                      className="h-7 rounded-md astral-subtle text-xs font-bold tabular-nums cursor-pointer"
                    >
                      {n}
                    </button>
                  ))}
                </div>
                <button
                  onClick={() => {
                    void setManualChipoCaught(selectedSpecies.id, null);
                    setEditingCaught(false);
                  }}
                  className="w-full h-6 rounded-md astral-subtle text-[10px] cursor-pointer"
                >
                  恢复自动读数
                </button>
              </div>
            ) : (
              <div className="space-y-1.5">
                {selectedSpecies.rewardGoal > 0 ? (
                  <div className="flex items-center gap-1">
                    {Array.from({ length: selectedSpecies.rewardGoal }).map((_, i) => {
                      const filled =
                        selectedProg?.status === 'completed' ||
                        (selectedProg?.caught != null && i < selectedProg.caught);
                      return (
                        <div
                          key={i}
                          className={`h-1.5 flex-1 rounded-full ${
                            filled
                              ? 'bg-gradient-to-r from-emerald-500 to-teal-400'
                              : 'bg-[var(--surface-track)]'
                          }`}
                        />
                      );
                    })}
                    <span className="text-[11px] font-bold text-[var(--text-primary)] tabular-nums ml-1">
                      {selectedProg?.caught ?? 0}/{selectedSpecies.rewardGoal}
                    </span>
                  </div>
                ) : (
                  <div className="text-[11px] text-[var(--text-muted)]">该物种无星结奖励配置</div>
                )}

                {teleportHint && (
                  <TeleportGuidanceBadge
                    compact
                    hint={teleportHint}
                    onLocate={onLocateTeleport}
                  />
                )}

                {storyGate && (
                  <div className="rounded-lg bg-amber-500/12 border border-amber-500/35 px-2 py-1 flex items-center gap-1.5 text-[10px] text-amber-800 dark:text-amber-200 truncate">
                    <AlertTriangle className="w-3 h-3 shrink-0 text-amber-500" />
                    <span className="truncate">{storyGate}</span>
                  </div>
                )}
              </div>
            )}

            <div className="space-y-1">
              {!spawns.habitatOnly && guidedSpawn ? (
                <button
                  onClick={() => completeCurrentChipoSpawn(guidedSpawn.id)}
                  className="w-full h-7 rounded-lg bg-gradient-to-r from-amber-400 to-orange-400 hover:from-amber-300 hover:to-orange-300 text-slate-950 font-bold text-[11px] flex items-center justify-center gap-1 cursor-pointer"
                >
                  <CheckCircle2 className="w-3.5 h-3.5" />
                  完成当前点
                  {isHotkeyEnabled(guideHotkey) ? ` (${formatHotkeyDisplay(guideHotkey)})` : ''}
                </button>
              ) : (
                <button
                  onClick={() => {
                    setNavSection('scanner');
                    void atlasApi.startCatalogScan(null).catch((err) => {
                      useAtlasStore.getState().pushToast({
                        title: '启动图鉴扫描失败',
                        detail: String(err),
                        tone: 'warning',
                      });
                    });
                  }}
                  className="w-full h-7 rounded-lg bg-sky-500/15 hover:bg-sky-500/25 border border-sky-500/40 text-sky-700 dark:text-sky-200 font-semibold text-[11px] flex items-center justify-center gap-1 cursor-pointer"
                >
                  <ScanLine className="w-3 h-3" />
                  扫描星临图志更新进度
                </button>
              )}

              <div className="grid grid-cols-2 gap-1">
                <button
                  onClick={() => void locatePlayerNow(false)}
                  title="在不离开图鉴的情况下立即定位并回到角色位置"
                  className="h-6 rounded-md astral-subtle text-[10px] flex items-center justify-center gap-1 cursor-pointer"
                >
                  <LocateFixed className="w-2.5 h-2.5 text-sky-500" />
                  回到角色
                </button>
                {guidedSpawn ? (
                  <button
                    onClick={() => requestMapFocus(guidedSpawn.x, guidedSpawn.y)}
                    className="h-6 rounded-md astral-subtle text-[10px] flex items-center justify-center gap-1 cursor-pointer"
                  >
                    看最近刷新点
                  </button>
                ) : completedIds.length > 0 ? (
                  <button
                    onClick={resetChipoRoute}
                    className="h-6 rounded-md astral-subtle text-[10px] flex items-center justify-center gap-1 cursor-pointer"
                  >
                    <RefreshCw className="w-2.5 h-2.5" />
                    新一轮路线
                  </button>
                ) : (
                  <button
                    onClick={() => void locatePlayerNow(true)}
                    className="h-6 rounded-md astral-subtle text-[10px] flex items-center justify-center gap-1 cursor-pointer"
                  >
                    重新校准
                  </button>
                )}
              </div>

              {completedIds.length > 0 && (
                <div className="grid grid-cols-2 gap-1">
                  <button
                    onClick={undoChipoSpawn}
                    className="h-6 rounded-md astral-subtle text-[10px] flex items-center justify-center gap-1 cursor-pointer"
                  >
                    <RotateCcw className="w-2.5 h-2.5" />
                    撤回上一点
                  </button>
                  <button
                    onClick={resetChipoRoute}
                    className="h-6 rounded-md astral-subtle text-[10px] flex items-center justify-center gap-1 cursor-pointer"
                  >
                    <RefreshCw className="w-2.5 h-2.5" />
                    新一轮路线
                  </button>
                </div>
              )}
            </div>
          </>
        ) : (
          <div className="h-full flex flex-col items-center justify-center text-center gap-2 text-[var(--text-muted)]">
            <div className="text-xs font-medium text-[var(--text-secondary)]">
              点选左侧奇波卡片
            </div>
            <div className="text-[11px] leading-relaxed">
              地图将立即标出该奇波全部刷新点与指引线，并支持实时星结连抓自动计数
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export const ChipoRibbon = React.memo(ChipoRibbonImpl);

const HorizontalChipoCard = React.memo<{
  species: ChipoSpecies;
  progress?: EffectiveChipoProgress;
  selected: boolean;
  onSelect: () => void;
  onToggleFavorite: (e: React.MouseEvent) => void;
}>(({ species, progress, selected, onSelect, onToggleFavorite }) => {
  const status = progress?.status ?? (species.rewardGoal === 0 ? 'no_reward' : 'unknown');
  const caught = progress?.caught ?? 0;
  const goal = species.rewardGoal;
  const isFav = progress?.isFavorite ?? false;

  const badge = (() => {
    switch (status) {
      case 'completed':
        return { text: '已领完', cls: 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/35' };
      case 'remaining':
        return { text: `剩 ${progress?.remaining ?? 0} 次`, cls: 'bg-sky-500/15 text-sky-700 dark:text-sky-300 border-sky-500/35' };
      case 'undiscovered':
        return { text: '未发现', cls: 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/35' };
      case 'no_reward':
        return { text: '无奖励', cls: 'bg-[var(--surface-subtle)] text-[var(--text-muted)] border-[var(--border-subtle)]' };
      default:
        return { text: '待扫描', cls: 'bg-[var(--surface-subtle)] text-[var(--text-muted)] border-[var(--border-subtle)]' };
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
      className={`min-w-0 rounded-xl p-2 flex flex-col justify-between cursor-pointer overflow-hidden ${
        selected ? 'astral-card-active' : 'astral-card'
      }`}
    >
      <div className="flex items-start justify-between gap-1">
        <div className="min-w-0 leading-tight">
          <div className="text-[9px] font-mono text-[var(--text-muted)] tabular-nums">
            NO.{species.number}
          </div>
          <div className="text-[11px] font-semibold text-[var(--text-primary)] truncate">
            {species.name}
          </div>
        </div>
        <button
          onClick={onToggleFavorite}
          className={`p-0.5 cursor-pointer ${
            isFav ? 'text-amber-500' : 'text-slate-400 dark:text-slate-600 hover:text-amber-500'
          }`}
        >
          <Star className={`w-3 h-3 ${isFav ? 'fill-amber-500' : ''}`} />
        </button>
      </div>

      <div className="h-14 flex items-center justify-center rounded-lg bg-slate-900/5 dark:bg-slate-950/45 overflow-hidden my-1">
        {species.portrait ? (
          <div
            className="w-14 h-14 shrink-0"
            style={{
              backgroundImage: `url(${assetUrl('chipo/portraits.png')})`,
              backgroundPosition: `-${species.portrait.x * 0.7}px -${species.portrait.y * 0.7}px`,
              backgroundSize: `${12 * 80 * 0.7}px auto`,
              backgroundRepeat: 'no-repeat',
            }}
          />
        ) : (
          <span className="text-[10px] text-[var(--text-muted)]">无图</span>
        )}
      </div>

      <div className="flex items-center justify-between gap-1">
        {goal > 0 ? (
          <div className="flex items-center gap-0.5">
            {Array.from({ length: goal }).map((_, i) => (
              <span
                key={i}
                className={`w-1.5 h-1.5 rounded-full ${
                  status === 'completed' || i < caught
                    ? 'bg-emerald-500 dark:bg-emerald-400'
                    : 'bg-slate-300 dark:bg-slate-600'
                }`}
              />
            ))}
          </div>
        ) : (
          <span className="text-[9px] text-[var(--text-muted)]">—</span>
        )}
        <span
          className={`px-1 py-0.5 rounded border text-[9px] font-medium flex items-center gap-0.5 tabular-nums ${badge.cls}`}
        >
          {status === 'completed' && <Check className="w-2.5 h-2.5" />}
          {badge.text}
        </span>
      </div>
    </div>
  );
});
