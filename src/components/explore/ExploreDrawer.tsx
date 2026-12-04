import React, { useMemo } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import {
  Cloud,
  Compass,
  FolderUp,
  History,
  Navigation,
  RotateCcw,
  Sparkles,
  BookOpen,
  Package,
} from 'lucide-react';
import { isTauriRuntime } from '@/lib/ipc';
import {
  isPointCompleted,
  resolveActiveArea,
  useAtlasStore,
} from '@/stores/atlasStore';
import {
  assetUrl,
  ENCOUNTER_META,
  pointEncounterKind,
  pointInArea,
  type EncounterKind,
  type MapPoint,
} from '@/types/atlas';

const KIND_ORDER: EncounterKind[] = [
  'ChipoPuzzle',
  'ExplorationChallenge',
  'Umi',
  'Astraxiom',
  'FixedChest',
  'Reading',
];

export const ExploreDrawer: React.FC<{
  guidedTarget: MapPoint | null;
}> = ({ guidedTarget }) => {
  const dataset = useAtlasStore((s) => s.dataset);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const enabledKinds = useAtlasStore((s) => s.enabledKinds);
  const toggleEncounterKind = useAtlasStore((s) => s.toggleEncounterKind);
  const guideNearest = useAtlasStore((s) => s.guideNearest);
  const setGuideNearest = useAtlasStore((s) => s.setGuideNearest);
  const onlyAerial = useAtlasStore((s) => s.onlyAerial);
  const setOnlyAerial = useAtlasStore((s) => s.setOnlyAerial);
  const aerialPickMode = useAtlasStore((s) => s.aerialPickMode);
  const setAerialPickMode = useAtlasStore((s) => s.setAerialPickMode);
  const undoPoint = useAtlasStore((s) => s.undoPoint);
  const setRecoveryModalOpen = useAtlasStore((s) => s.setRecoveryModalOpen);
  const importWikiBackup = useAtlasStore((s) => s.importWikiBackup);
  const selectPoint = useAtlasStore((s) => s.selectPoint);
  const selectedPointId = useAtlasStore((s) => s.selectedPointId);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const activeArea = useMemo(
    () => resolveActiveArea(dataset, selectedAreaMode, telemetry),
    [dataset, selectedAreaMode, telemetry],
  );

  const scopedStats = useMemo(() => {
    const counts: Record<EncounterKind, { done: number; total: number }> = {
      ChipoPuzzle: { done: 0, total: 0 },
      ExplorationChallenge: { done: 0, total: 0 },
      Umi: { done: 0, total: 0 },
      Astraxiom: { done: 0, total: 0 },
      FixedChest: { done: 0, total: 0 },
      Reading: { done: 0, total: 0 },
    };
    const unfinishedList: MapPoint[] = [];
    if (!dataset) return { counts, totalDone: 0, totalAll: 0, unfinishedList };

    for (const p of dataset.points) {
      const kind = pointEncounterKind(p);
      if (!kind) continue;
      if (activeArea) {
        if (kind === 'FixedChest' || kind === 'Reading') {
          if (!pointInArea(activeArea, p.x, p.y)) continue;
        } else if (p.areaId !== activeArea.id) {
          continue;
        }
      }
      counts[kind].total++;
      const done = isPointCompleted(p, pointProgress);
      if (done) {
        counts[kind].done++;
      } else if (enabledKinds[kind] && (!onlyAerial || pointProgress[p.id]?.isAerial)) {
        unfinishedList.push(p);
      }
    }

    if (telemetry.x != null && telemetry.y != null) {
      const px = telemetry.x;
      const py = telemetry.y;
      unfinishedList.sort(
        (a, b) => Math.hypot(a.x - px, a.y - py) - Math.hypot(b.x - px, b.y - py),
      );
    }

    let totalDone = 0;
    let totalAll = 0;
    for (const k of KIND_ORDER) {
      totalDone += counts[k].done;
      totalAll += counts[k].total;
    }
    return { counts, totalDone, totalAll, unfinishedList };
  }, [dataset, activeArea, pointProgress, enabledKinds, onlyAerial, telemetry.x, telemetry.y]);

  const pct =
    scopedStats.totalAll > 0
      ? Math.round((scopedStats.totalDone / scopedStats.totalAll) * 100)
      : 0;

  const handleImportWiki = async () => {
    if (!isTauriRuntime()) {
      pushToast({ title: '请在桌面客户端中使用文件导入', tone: 'warning' });
      return;
    }
    const chosen = await open({
      title: '选择公测 Wiki 进度备份 JSON',
      filters: [{ name: 'Wiki JSON 备份', extensions: ['json'] }],
    });
    if (typeof chosen === 'string') {
      await importWikiBackup(chosen);
    }
  };

  return (
    <div className="h-full flex flex-col gap-3 p-3.5 overflow-hidden">
      {/* Header Progress Hero Card */}
      <div className="astral-card rounded-2xl p-3.5 flex items-center justify-between gap-3 shrink-0">
        <div className="min-w-0">
          <div className="text-[11px] font-semibold text-sky-600 dark:text-sky-400 uppercase tracking-wider flex items-center gap-1.5">
            <Compass className="w-3.5 h-3.5" />
            <span>{activeArea ? activeArea.name : `${dataset?.map.name ?? '加载中'} · 全图`}</span>
          </div>
          <div className="mt-1 flex items-baseline gap-2 tabular-nums">
            <span className="text-2xl font-bold text-[var(--text-primary)]">{scopedStats.totalDone}</span>
            <span className="text-xs text-[var(--text-muted)]">/ {scopedStats.totalAll} 已确认收集</span>
          </div>
          {guidedTarget && guideNearest && (
            <button
              onClick={() => {
                selectPoint(guidedTarget.id);
                requestMapFocus(guidedTarget.x, guidedTarget.y);
              }}
              className="mt-2 inline-flex items-center gap-1.5 text-[11px] font-medium text-amber-600 dark:text-amber-300 hover:underline transition cursor-pointer"
            >
              <Navigation className="w-3 h-3" />
              <span className="truncate max-w-[200px]">
                最近指引：{guidedTarget.name}
              </span>
            </button>
          )}
        </div>

        {/* Circular SVG progress ring */}
        <div className="relative w-14 h-14 shrink-0 flex items-center justify-center">
          <svg className="w-14 h-14 -rotate-90" viewBox="0 0 56 56">
            <circle
              cx="28"
              cy="28"
              r="23"
              fill="none"
              stroke="var(--surface-track)"
              strokeWidth="4.5"
            />
            <circle
              cx="28"
              cy="28"
              r="23"
              fill="none"
              stroke="url(#astralRingGrad)"
              strokeWidth="4.5"
              strokeLinecap="round"
              strokeDasharray={`${(pct / 100) * 144.5} 144.5`}
            />
            <defs>
              <linearGradient id="astralRingGrad" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor="#0EA5E9" />
                <stop offset="100%" stopColor="#14B8A6" />
              </linearGradient>
            </defs>
          </svg>
          <span className="absolute text-xs font-bold text-[var(--text-primary)] tabular-nums">{pct}%</span>
        </div>
      </div>

      {/* 2x3 Encounter & Collectible Filter Capsules */}
      <div className="grid grid-cols-2 gap-2 shrink-0">
        {KIND_ORDER.map((kind) => {
          const meta = ENCOUNTER_META[kind];
          const stat = scopedStats.counts[kind];
          const active = enabledKinds[kind];
          const ratio = stat.total > 0 ? Math.round((stat.done / stat.total) * 100) : 0;

          return (
            <button
              key={kind}
              onClick={() => toggleEncounterKind(kind)}
              className={`rounded-xl p-2.5 text-left transition cursor-pointer relative overflow-hidden ${
                active ? 'astral-card-active' : 'astral-card opacity-60 hover:opacity-95'
              }`}
            >
              <div className="flex items-center gap-2">
                <div
                  className={`w-7 h-7 rounded-lg flex items-center justify-center shrink-0 ${
                    meta.iconFile ? 'bg-slate-800/90 dark:bg-transparent' : ''
                  }`}
                  style={{
                    backgroundColor: meta.iconFile ? undefined : `${meta.color}20`,
                    border: `1px solid ${meta.color}66`,
                  }}
                >
                  {meta.iconFile ? (
                    <img src={assetUrl(meta.iconFile)} alt={meta.shortLabel} className="w-4 h-4 object-contain" />
                  ) : kind === 'FixedChest' ? (
                    <Package className="w-3.5 h-3.5 text-amber-600 dark:text-amber-300" />
                  ) : (
                    <BookOpen className="w-3.5 h-3.5 text-violet-600 dark:text-violet-300" />
                  )}
                </div>
                <div className="min-w-0 flex-1">
                  <div className="text-xs font-semibold text-[var(--text-primary)] truncate">
                    {meta.shortLabel}
                  </div>
                  <div className="text-[11px] text-[var(--text-muted)] tabular-nums">
                    {stat.done} / {stat.total}
                  </div>
                </div>
              </div>
              <div className="mt-2 h-1 rounded-full bg-[var(--surface-track)] overflow-hidden">
                <div
                  className="h-full rounded-full transition-all duration-300"
                  style={{ width: `${ratio}%`, backgroundColor: meta.color }}
                />
              </div>
            </button>
          );
        })}
      </div>

      {/* Mode toggles & Quick Tools */}
      <div className="flex flex-wrap items-center gap-1.5 shrink-0">
        <button
          onClick={() => setGuideNearest(!guideNearest)}
          className={`px-2.5 py-1.5 rounded-lg text-[11px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
            guideNearest
              ? 'bg-amber-500/15 border-amber-500/45 text-amber-700 dark:text-amber-300'
              : 'astral-subtle'
          }`}
        >
          <Navigation className="w-3 h-3" />
          最近指引
        </button>

        <button
          onClick={() => setOnlyAerial(!onlyAerial)}
          className={`px-2.5 py-1.5 rounded-lg text-[11px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
            onlyAerial
              ? 'bg-sky-500/15 border-sky-500/45 text-sky-700 dark:text-sky-300'
              : 'astral-subtle'
          }`}
        >
          <Cloud className="w-3 h-3" />
          仅空中
        </button>

        <button
          onClick={() => setAerialPickMode(!aerialPickMode)}
          className={`px-2.5 py-1.5 rounded-lg text-[11px] font-medium border flex items-center gap-1.5 transition cursor-pointer ${
            aerialPickMode
              ? 'bg-amber-500/20 border-amber-500 text-amber-800 dark:text-amber-200'
              : 'astral-subtle'
          }`}
        >
          <Sparkles className="w-3 h-3" />
          {aerialPickMode ? '完成标注' : '标空中'}
        </button>

        <button
          onClick={() => void undoPoint(false)}
          title="撤销上次手动完成"
          className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium astral-subtle flex items-center gap-1 cursor-pointer"
        >
          <RotateCcw className="w-3 h-3" />
          撤销
        </button>

        <button
          onClick={() => setRecoveryModalOpen(true)}
          title="查看并恢复可能被误标的自动完成点位"
          className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium astral-subtle flex items-center gap-1 cursor-pointer"
        >
          <History className="w-3 h-3" />
          误标恢复
        </button>

        <button
          onClick={() => void handleImportWiki()}
          title="导入公测 Wiki JSON 完成进度备份"
          className="px-2.5 py-1.5 rounded-lg text-[11px] font-medium astral-subtle flex items-center gap-1 cursor-pointer"
        >
          <FolderUp className="w-3 h-3" />
          导入 Wiki
        </button>
      </div>

      {/* Nearby Unfinished List (with scene photo & landmark badges!) */}
      <div className="flex-1 min-h-0 flex flex-col">
        <div className="flex items-center justify-between text-[11px] text-[var(--text-muted)] mb-1.5 px-0.5">
          <span>待探索点位（点击居中并查看实景图）</span>
          <span className="tabular-nums">{scopedStats.unfinishedList.length} 处</span>
        </div>
        <div className="flex-1 overflow-y-auto space-y-1.5 pr-1">
          {scopedStats.unfinishedList.slice(0, 80).map((p) => {
            const kind = pointEncounterKind(p)!;
            const meta = ENCOUNTER_META[kind];
            const dist =
              telemetry.x != null && telemetry.y != null
                ? Math.round(Math.hypot(p.x - telemetry.x, p.y - telemetry.y))
                : null;
            const active = selectedPointId === p.id;
            return (
              <button
                key={p.id}
                onClick={() => {
                  selectPoint(p.id);
                  requestMapFocus(p.x, p.y);
                }}
                className={`w-full rounded-xl px-2.5 py-2 flex items-center gap-2.5 text-left cursor-pointer ${
                  active ? 'astral-card-active' : 'astral-card'
                }`}
              >
                <span
                  className="w-2 h-2 rounded-full shrink-0"
                  style={{ backgroundColor: meta.color }}
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-1.5">
                    <span className="text-xs font-medium text-[var(--text-primary)] truncate">
                      {p.name}
                    </span>
                    {p.sceneImage && (
                      <span className="text-[10px] px-1.5 py-0.2 rounded bg-teal-500/15 text-teal-700 dark:text-teal-300 border border-teal-500/30 shrink-0">
                        实景图
                      </span>
                    )}
                    {pointProgress[p.id]?.isAerial && (
                      <span className="text-[10px] px-1 rounded bg-amber-500/20 text-amber-700 dark:text-amber-300 shrink-0">
                        空
                      </span>
                    )}
                  </div>
                  <div className="text-[11px] text-[var(--text-muted)] truncate mt-0.5">
                    {p.landmark ?? `${meta.label} · (${Math.round(p.x)}, ${Math.round(p.y)})`}
                  </div>
                </div>
                {dist != null && (
                  <span className="text-[11px] text-[var(--text-muted)] tabular-nums shrink-0">
                    {dist}m
                  </span>
                )}
              </button>
            );
          })}
          {scopedStats.unfinishedList.length === 0 && (
            <div className="py-10 text-center text-xs text-[var(--text-muted)]">
              当前筛选范围内所有点位均已完成 ✨
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
