import React, { useMemo, useState } from 'react';
import {
  AlertTriangle,
  CheckCircle2,
  Edit3,
  MapPin,
  RefreshCw,
  RotateCcw,
  Star,
  X,
} from 'lucide-react';
import {
  getChipoSpawns,
  resolveActiveArea,
  useAtlasStore,
} from '@/stores/atlasStore';
import { assetUrl, type ChipoSpecies, type MapPoint } from '@/types/atlas';

export const ChipoInspector: React.FC<{
  species: ChipoSpecies;
  guidedSpawn: MapPoint | null;
}> = ({ species, guidedSpawn }) => {
  const dataset = useAtlasStore((s) => s.dataset);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const chipoProgress = useAtlasStore((s) => s.chipoProgress);
  const chipoCompletedRoutes = useAtlasStore((s) => s.chipoCompletedRoutes);
  const account = useAtlasStore((s) => s.account);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const selectChipo = useAtlasStore((s) => s.selectChipo);
  const selectSpawnPoint = useAtlasStore((s) => s.selectSpawnPoint);
  const completeCurrentChipoSpawn = useAtlasStore((s) => s.completeCurrentChipoSpawn);
  const undoChipoSpawn = useAtlasStore((s) => s.undoChipoSpawn);
  const resetChipoRoute = useAtlasStore((s) => s.resetChipoRoute);
  const toggleFavoriteChipo = useAtlasStore((s) => s.toggleFavoriteChipo);
  const setManualChipoCaught = useAtlasStore((s) => s.setManualChipoCaught);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const chipoAllRegions = useAtlasStore((s) => s.chipoAllRegions);
  const navSection = useAtlasStore((s) => s.navSection);

  const [editingCaught, setEditingCaught] = useState(false);

  const prog = chipoProgress[species.id];
  const activeArea = useMemo(
    () =>
      navSection === 'favorites' || chipoAllRegions
        ? null
        : resolveActiveArea(dataset, selectedAreaMode, telemetry),
    [navSection, chipoAllRegions, dataset, selectedAreaMode, telemetry],
  );

  const routeKey = dataset ? `${dataset.map.id}:${species.id}` : '';
  const completedIds = chipoCompletedRoutes[routeKey] ?? [];
  const spawns = useMemo(
    () => getChipoSpawns(dataset, species, activeArea, completedIds),
    [dataset, species, activeArea, completedIds],
  );

  const storyGate = useMemo(() => {
    if (guidedSpawn?.storyCondition) {
      const same = account?.mainStoryTitle === guidedSpawn.storyCondition;
      return same
        ? `此刷新点关联当前主线《${guidedSpawn.storyCondition}》`
        : `此刷新点关联主线《${guidedSpawn.storyCondition}》`;
    }
    if (species.id === '500537') return '丰饶谷地挑战需推进弗利斯主线';
    if (species.id === '500364') return '融冬湖挑战需推进主线';
    return null;
  }, [guidedSpawn, account?.mainStoryTitle, species.id]);

  return (
    <aside className="absolute right-4 top-4 bottom-4 w-[310px] max-w-[calc(100%-32px)] z-20 pointer-events-none flex flex-col justify-start">
      <div className="pointer-events-auto astral-glass rounded-2xl overflow-hidden flex flex-col max-h-full">
        {/* Header */}
        <div className="p-3.5 border-b border-[var(--border-subtle)] flex items-center gap-3">
          <div className="w-14 h-14 rounded-xl bg-slate-900/5 dark:bg-slate-950/60 border border-[var(--border-subtle)] flex items-center justify-center shrink-0 overflow-hidden">
            {species.portrait ? (
              <div
                className="w-14 h-14"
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
          <div className="min-w-0 flex-1">
            <div className="text-[11px] font-mono text-sky-600 dark:text-sky-400 tabular-nums">
              NO.{species.number}
            </div>
            <h3 className="text-base font-bold text-[var(--text-primary)] truncate">{species.name}</h3>
            <div className="text-[11px] text-[var(--text-muted)] mt-0.5 tabular-nums">
              {spawns.all.length === 0
                ? '当前范围无核验刷新点'
                : spawns.habitatOnly
                  ? `${spawns.all.length} 处图鉴栖息地参考`
                  : `本轮路线 ${completedIds.length}/${spawns.all.length} 处`}
            </div>
          </div>
          <div className="flex flex-col gap-1">
            <button
              onClick={() => void selectChipo(null)}
              className="w-6 h-6 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => void toggleFavoriteChipo(species.id)}
              title="切换收藏"
              className={`w-6 h-6 rounded-lg flex items-center justify-center cursor-pointer ${
                prog?.isFavorite
                  ? 'text-amber-500 dark:text-amber-400'
                  : 'text-[var(--text-muted)] hover:text-amber-500'
              }`}
            >
              <Star className={`w-3.5 h-3.5 ${prog?.isFavorite ? 'fill-amber-500 dark:fill-amber-400' : ''}`} />
            </button>
          </div>
        </div>

        <div className="p-3.5 space-y-3 overflow-y-auto">
          {/* Starbond Progress & Manual Override */}
          <div className="rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)] p-3 space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-[var(--text-primary)]">星结奖励进度</span>
              {species.rewardGoal > 0 && (
                <button
                  onClick={() => setEditingCaught((v) => !v)}
                  className="text-[11px] text-sky-600 dark:text-sky-400 hover:underline flex items-center gap-1 cursor-pointer"
                >
                  <Edit3 className="w-3 h-3" />
                  {editingCaught ? '收起' : '修正次数'}
                </button>
              )}
            </div>

            {species.rewardGoal > 0 ? (
              <div className="flex items-center gap-1.5">
                {Array.from({ length: species.rewardGoal }).map((_, i) => {
                  const filled =
                    prog?.status === 'completed' || (prog?.caught != null && i < prog.caught);
                  return (
                    <div
                      key={i}
                      className={`h-2 flex-1 rounded-full transition ${
                        filled
                          ? 'bg-gradient-to-r from-emerald-500 to-teal-400 shadow-[0_0_8px_rgba(16,185,129,0.35)]'
                          : 'bg-[var(--surface-track)]'
                      }`}
                    />
                  );
                })}
                <span className="text-xs font-bold text-[var(--text-primary)] tabular-nums ml-1">
                  {prog?.caught ?? 0}/{species.rewardGoal}
                </span>
              </div>
            ) : (
              <div className="text-xs text-[var(--text-muted)]">该物种无星结奖励配置</div>
            )}

            {prog && prog.breakdown.length > 0 && (
              <div className="space-y-1 pt-1 border-t border-[var(--border-subtle)]">
                {prog.breakdown.map((b, i) => (
                  <div key={i} className="flex justify-between text-[11px] text-[var(--text-muted)]">
                    <span>{b.label}</span>
                    <span className="text-[var(--text-secondary)] tabular-nums">{b.description}</span>
                  </div>
                ))}
              </div>
            )}

            {editingCaught && species.rewardGoal > 0 && (
              <div className="pt-2 border-t border-[var(--border-subtle)] space-y-2">
                <div className="grid grid-cols-6 gap-1">
                  {[0, 1, 2, 3, 4, 5].map((n) => (
                    <button
                      key={n}
                      onClick={() => {
                        void setManualChipoCaught(species.id, n);
                        setEditingCaught(false);
                      }}
                      className="h-7 rounded-lg astral-subtle hover:border-sky-500/50 text-xs font-semibold tabular-nums cursor-pointer"
                    >
                      {n}
                    </button>
                  ))}
                </div>
                <button
                  onClick={() => {
                    void setManualChipoCaught(species.id, null);
                    setEditingCaught(false);
                  }}
                  className="w-full py-1.5 rounded-lg astral-subtle text-[11px] cursor-pointer"
                >
                  清除手动修正（恢复自动读数）
                </button>
              </div>
            )}
          </div>

          {storyGate && (
            <div className="rounded-xl bg-amber-500/12 border border-amber-500/35 p-2.5 flex items-start gap-2 text-xs text-amber-800 dark:text-amber-200">
              <AlertTriangle className="w-4 h-4 shrink-0 text-amber-500 dark:text-amber-400 mt-0.5" />
              <span>{storyGate}</span>
            </div>
          )}

          {/* Route Actions */}
          {!spawns.habitatOnly && guidedSpawn && (
            <button
              onClick={() => completeCurrentChipoSpawn(guidedSpawn.id)}
              className="w-full h-10 rounded-xl bg-gradient-to-r from-amber-400 to-orange-400 hover:from-amber-300 hover:to-orange-300 text-slate-950 font-bold text-xs flex items-center justify-center gap-2 shadow-lg shadow-amber-500/20 transition cursor-pointer"
            >
              <CheckCircle2 className="w-4 h-4" />
              <span>
                完成当前刷新点{guideHotkey && guideHotkey !== 'disabled' ? ` (${guideHotkey})` : ''}
              </span>
            </button>
          )}

          {completedIds.length > 0 && (
            <div className="grid grid-cols-2 gap-1.5">
              <button
                onClick={undoChipoSpawn}
                className="h-8 rounded-lg astral-subtle text-[11px] flex items-center justify-center gap-1 cursor-pointer"
              >
                <RotateCcw className="w-3 h-3" />
                撤销上一点
              </button>
              <button
                onClick={resetChipoRoute}
                className="h-8 rounded-lg astral-subtle text-[11px] flex items-center justify-center gap-1 cursor-pointer"
              >
                <RefreshCw className="w-3 h-3" />
                新一轮路线
              </button>
            </div>
          )}

          {/* Spawn List */}
          {spawns.remaining.length > 0 && (
            <div className="space-y-1">
              <div className="text-[11px] text-[var(--text-muted)]">
                {spawns.habitatOnly ? '栖息地锚点参考' : '本轮待前往刷新点'}
              </div>
              {spawns.remaining.slice(0, 12).map((sp, i) => {
                const active = guidedSpawn?.id === sp.id;
                const cond = spawns.habitatOnly || sp.conditionalChipos.includes(species.id);
                return (
                  <button
                    key={sp.id}
                    onClick={() => {
                      selectSpawnPoint(sp.id);
                      requestMapFocus(sp.x, sp.y);
                    }}
                    className={`w-full rounded-lg px-2.5 py-1.5 flex items-center justify-between text-xs cursor-pointer transition ${
                      active
                        ? 'bg-amber-500/15 border border-amber-500/45 text-amber-800 dark:text-amber-200'
                        : 'astral-subtle'
                    }`}
                  >
                    <span className="flex items-center gap-1.5 truncate">
                      <MapPin className="w-3 h-3 text-sky-500 dark:text-sky-400 shrink-0" />
                      <span className="truncate">
                        #{i + 1} {cond ? '条件/随机点' : '常规刷新点'}
                      </span>
                    </span>
                    <span className="text-[11px] text-[var(--text-muted)] tabular-nums">
                      ({Math.round(sp.x)}, {Math.round(sp.y)})
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </aside>
  );
};
