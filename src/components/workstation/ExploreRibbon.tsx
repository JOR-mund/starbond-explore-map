import React, { useMemo } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import {
  BookOpen,
  CheckCircle2,
  Cloud,
  Expand,
  FolderUp,
  History,
  ImagePlus,
  Navigation,
  Package,
  RotateCcw,
  Sparkles,
} from 'lucide-react';
import { TeleportGuidanceBadge } from '@/components/workstation/TeleportGuidanceBadge';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { isTauriRuntime, resolveLocalFileSrc } from '@/lib/ipc';
import {
  findAreaById,
  isPointCompleted,
  useAtlasStore,
} from '@/stores/atlasStore';
import {
  assetUrl,
  ENCOUNTER_META,
  pointEncounterKind,
  pointInArea,
  type EncounterKind,
  type MapPoint,
  type OverlayTeleportHint,
} from '@/types/atlas';

const KIND_ORDER: EncounterKind[] = [
  'ChipoPuzzle',
  'ExplorationChallenge',
  'Umi',
  'Astraxiom',
  'FixedChest',
  'Reading',
];

const ExploreRibbonImpl: React.FC<{
  guidedTarget: MapPoint | null;
  inspectedPoint: MapPoint | null;
  teleportHint?: OverlayTeleportHint | null;
  onLocateTeleport?: () => void;
}> = ({ guidedTarget, inspectedPoint, teleportHint = null, onLocateTeleport }) => {
  const dataset = useAtlasStore((s) => s.dataset);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const customImages = useAtlasStore((s) => s.customImages);
  const activeAreaId = useAtlasStore((s) => s.activeAreaId);
  const teleBucketX = useAtlasStore((s) => {
    if (!s.dataset || s.telemetry.mapId !== s.dataset.map.id) return null;
    const x = s.telemetry.x;
    return x != null && Number.isFinite(x) ? Math.round(x / 16) : null;
  });
  const teleBucketY = useAtlasStore((s) => {
    if (!s.dataset || s.telemetry.mapId !== s.dataset.map.id) return null;
    const y = s.telemetry.y;
    return y != null && Number.isFinite(y) ? Math.round(y / 16) : null;
  });
  const enabledKinds = useAtlasStore((s) => s.enabledKinds);
  const toggleEncounterKind = useAtlasStore((s) => s.toggleEncounterKind);
  const guideNearest = useAtlasStore((s) => s.guideNearest);
  const setGuideNearest = useAtlasStore((s) => s.setGuideNearest);
  const onlyAerial = useAtlasStore((s) => s.onlyAerial);
  const setOnlyAerial = useAtlasStore((s) => s.setOnlyAerial);
  const aerialPickMode = useAtlasStore((s) => s.aerialPickMode);
  const setAerialPickMode = useAtlasStore((s) => s.setAerialPickMode);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const undoPoint = useAtlasStore((s) => s.undoPoint);
  const setRecoveryModalOpen = useAtlasStore((s) => s.setRecoveryModalOpen);
  const importWikiBackup = useAtlasStore((s) => s.importWikiBackup);
  const selectPoint = useAtlasStore((s) => s.selectPoint);
  const selectedPointId = useAtlasStore((s) => s.selectedPointId);
  const completePoint = useAtlasStore((s) => s.completePoint);
  const togglePointAerial = useAtlasStore((s) => s.togglePointAerial);
  const setCustomPointPhoto = useAtlasStore((s) => s.setCustomPointPhoto);
  const setLightboxImage = useAtlasStore((s) => s.setLightboxImage);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const activeArea = useMemo(
    () => findAreaById(dataset, activeAreaId),
    [dataset, activeAreaId],
  );

  // Full-table encounter count & filtering has ZERO telemetry dependencies
  const baseScopedStats = useMemo(() => {
    const counts: Record<EncounterKind, { done: number; total: number }> = {
      ChipoPuzzle: { done: 0, total: 0 },
      ExplorationChallenge: { done: 0, total: 0 },
      Umi: { done: 0, total: 0 },
      Astraxiom: { done: 0, total: 0 },
      FixedChest: { done: 0, total: 0 },
      Reading: { done: 0, total: 0 },
    };
    const unfinishedRaw: MapPoint[] = [];
    if (!dataset) return { counts, totalDone: 0, totalAll: 0, unfinishedRaw };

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
      if (isPointCompleted(p, pointProgress)) {
        counts[kind].done++;
      } else if (enabledKinds[kind] && (!onlyAerial || pointProgress[p.id]?.isAerial)) {
        unfinishedRaw.push(p);
      }
    }

    let totalDone = 0;
    let totalAll = 0;
    for (const k of KIND_ORDER) {
      totalDone += counts[k].done;
      totalAll += counts[k].total;
    }
    return { counts, totalDone, totalAll, unfinishedRaw };
  }, [dataset, activeArea, pointProgress, enabledKinds, onlyAerial]);

  // Distance sort only re-runs when crossing a 16-world-unit (~4-5m) bucket, eliminating 90ms sort churn
  const unfinishedList = useMemo(() => {
    if (teleBucketX == null || teleBucketY == null) {
      return baseScopedStats.unfinishedRaw;
    }
    const px = teleBucketX * 16;
    const py = teleBucketY * 16;
    return [...baseScopedStats.unfinishedRaw].sort((a, b) => {
      const da = (a.x - px) * (a.x - px) + (a.y - py) * (a.y - py);
      const db = (b.x - px) * (b.x - px) + (b.y - py) * (b.y - py);
      return da - db;
    });
  }, [baseScopedStats.unfinishedRaw, teleBucketX, teleBucketY]);

  const scopedStats = {
    counts: baseScopedStats.counts,
    totalDone: baseScopedStats.totalDone,
    totalAll: baseScopedStats.totalAll,
    unfinishedList,
  };

  const pct =
    scopedStats.totalAll > 0
      ? Math.round((scopedStats.totalDone / scopedStats.totalAll) * 100)
      : 0;

  const target = inspectedPoint ?? guidedTarget;
  const targetKind = target ? pointEncounterKind(target) : null;
  const targetMeta = targetKind ? ENCOUNTER_META[targetKind] : null;
  const targetCustomPath = target ? customImages[target.id] : undefined;
  const photoSrc = target
    ? targetCustomPath
      ? resolveLocalFileSrc(targetCustomPath)
      : target.sceneImage
        ? assetUrl(target.sceneImage)
        : null
    : null;
  const targetIsAerial = target ? (pointProgress[target.id]?.isAerial ?? false) : false;

  const autoCompletedCount = useMemo(
    () => Object.values(pointProgress).filter((r) => r.status === 'automatic').length,
    [pointProgress],
  );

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

  const handleChoosePhoto = async () => {
    if (!target) return;
    if (!isTauriRuntime()) {
      pushToast({ title: '请在桌面客户端中更换点位配图', tone: 'warning' });
      return;
    }
    const chosen = await open({
      title: `为「${target.name}」选择现场参考图`,
      filters: [{ name: '图片', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
    });
    if (typeof chosen === 'string') {
      await setCustomPointPhoto(target.id, chosen);
    }
  };

  return (
    <div className="flex-1 min-h-0 flex gap-3 p-3 overflow-hidden">
      {/* Left/Center: 6 Horizontal Encounter Filter Cards + Quick Actions + Nearby Pills */}
      <div className="flex-1 min-w-0 flex flex-col justify-between gap-2 overflow-hidden">
        {/* Top bar: Scope progress + Action pills */}
        <div className="flex items-center justify-between gap-2 flex-wrap shrink-0">
          <div className="flex items-center gap-2 text-xs tabular-nums">
            <span className="font-bold text-[var(--text-primary)]">
              {activeArea ? activeArea.name : `${dataset?.map.name ?? '加载中'} · 全图`}
            </span>
            <span className="px-2 py-0.5 rounded-full bg-sky-500/15 border border-sky-500/35 text-sky-700 dark:text-sky-300 font-semibold text-[11px]">
              {scopedStats.totalDone} / {scopedStats.totalAll} ({pct}%)
            </span>
          </div>

          <div className="flex items-center gap-1.5 flex-wrap">
            <button
              onClick={() => setGuideNearest(!guideNearest)}
              className={`h-7 px-2 rounded-lg text-[11px] font-medium border flex items-center gap-1 transition cursor-pointer ${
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
              className={`h-7 px-2 rounded-lg text-[11px] font-medium border flex items-center gap-1 transition cursor-pointer ${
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
              className={`h-7 px-2 rounded-lg text-[11px] font-medium border flex items-center gap-1 transition cursor-pointer ${
                aerialPickMode
                  ? 'bg-amber-500/20 border-amber-500 text-amber-800 dark:text-amber-200'
                  : 'astral-subtle'
              }`}
            >
              <Sparkles className="w-3 h-3" />
              {aerialPickMode ? '完成标注' : '标空中'}
            </button>
            <button
              onClick={() => void undoPoint()}
              className="h-7 px-2 rounded-lg text-[11px] font-medium astral-subtle flex items-center gap-1 cursor-pointer"
            >
              <RotateCcw className="w-3 h-3" />
              撤销
            </button>
            <button
              onClick={() => setRecoveryModalOpen(true)}
              className="h-7 px-2 rounded-lg text-[11px] font-medium astral-subtle flex items-center gap-1 cursor-pointer"
            >
              <History className="w-3 h-3" />
              误标恢复{autoCompletedCount > 0 ? ` (${autoCompletedCount})` : ''}
            </button>
            <button
              onClick={() => void handleImportWiki()}
              className="h-7 px-2 rounded-lg text-[11px] font-medium astral-subtle flex items-center gap-1 cursor-pointer"
            >
              <FolderUp className="w-3 h-3" />
              导入 Wiki
            </button>
          </div>
        </div>

        {/* Middle: 6 Horizontal Category Cards */}
        <div className="grid grid-cols-6 gap-2 shrink-0">
          {KIND_ORDER.map((kind) => {
            const meta = ENCOUNTER_META[kind];
            const stat = scopedStats.counts[kind];
            const active = enabledKinds[kind];
            const ratio = stat.total > 0 ? Math.round((stat.done / stat.total) * 100) : 0;

            return (
              <button
                key={kind}
                onClick={() => toggleEncounterKind(kind)}
                className={`rounded-xl px-2.5 py-2 text-left transition cursor-pointer ${
                  active ? 'astral-card-active' : 'astral-card opacity-55 hover:opacity-95'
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
                      <img
                        src={assetUrl(meta.iconFile)}
                        alt={meta.shortLabel}
                        className="w-4 h-4 object-contain"
                      />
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
                      {stat.done}/{stat.total}
                    </div>
                  </div>
                </div>
                <div className="mt-1.5 h-1 rounded-full bg-[var(--surface-track)] overflow-hidden">
                  <div
                    className="h-full rounded-full transition-all duration-300"
                    style={{ width: `${ratio}%`, backgroundColor: meta.color }}
                  />
                </div>
              </button>
            );
          })}
        </div>

        {/* Bottom: Horizontal Nearby Unfinished Quick Picker Strip */}
        <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5 shrink-0">
          <span className="text-[10px] text-[var(--text-muted)] shrink-0 pr-1">
            附近待探索 ({scopedStats.unfinishedList.length}):
          </span>
          {scopedStats.unfinishedList.slice(0, 18).map((p) => {
            const kind = pointEncounterKind(p)!;
            const meta = ENCOUNTER_META[kind];
            const active = selectedPointId === p.id || (!selectedPointId && guidedTarget?.id === p.id);
            return (
              <button
                key={p.id}
                onClick={() => {
                  selectPoint(p.id);
                  requestMapFocus(p.x, p.y);
                }}
                className={`h-7 px-2.5 rounded-lg text-[11px] flex items-center gap-1.5 shrink-0 transition cursor-pointer ${
                  active ? 'astral-card-active text-[var(--text-primary)] font-semibold' : 'astral-subtle'
                }`}
              >
                <span className="w-1.5 h-1.5 rounded-full shrink-0" style={{ backgroundColor: meta.color }} />
                <span className="max-w-[120px] truncate">{p.name}</span>
                {p.sceneImage && (
                  <span className="text-[9px] px-1 rounded bg-teal-500/15 text-teal-700 dark:text-teal-300">
                    图
                  </span>
                )}
              </button>
            );
          })}
          {scopedStats.unfinishedList.length === 0 && (
            <span className="text-[11px] text-emerald-600 dark:text-emerald-300">
              当前筛选范围已全部完成 ✨
            </span>
          )}
        </div>
      </div>

      {/* Right: ALWAYS-VISIBLE Scene Photo + Landmark + Complete Action Card */}
      <div className="w-[340px] shrink-0 astral-card rounded-xl overflow-hidden flex gap-2.5 p-2">
        {/* Scene Photo Thumbnail */}
        <div className="w-[156px] h-full rounded-lg bg-slate-900/15 dark:bg-slate-950/75 overflow-hidden relative shrink-0 group">
          {photoSrc && target ? (
            <>
              <img
                src={photoSrc}
                alt={target.name}
                onClick={() =>
                  setLightboxImage({
                    src: photoSrc,
                    title: target.name,
                    subtitle: target.landmark ?? undefined,
                  })
                }
                className="w-full h-full object-cover cursor-zoom-in transition duration-300 group-hover:scale-105"
              />
              <button
                onClick={() =>
                  setLightboxImage({
                    src: photoSrc,
                    title: target.name,
                    subtitle: target.landmark ?? undefined,
                  })
                }
                className="absolute right-1.5 bottom-1.5 px-1.5 py-0.5 rounded bg-slate-950/75 text-[10px] text-white flex items-center gap-1 opacity-0 group-hover:opacity-100 transition cursor-pointer"
              >
                <Expand className="w-2.5 h-2.5" />
                大图
              </button>
            </>
          ) : (
            <div className="w-full h-full flex flex-col items-center justify-center text-[var(--text-muted)] text-[10px] gap-1 p-2 text-center">
              <ImagePlus className="w-5 h-5 opacity-40" />
              <span>{target ? '暂无实景配图' : '点击左侧地图点位'}</span>
            </div>
          )}
        </div>

        {/* Details & Quick Actions */}
        <div className="flex-1 min-w-0 flex flex-col justify-between gap-1.5">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              {targetMeta && (
                <span
                  className="px-1.5 py-0.5 rounded text-[9px] font-semibold shrink-0"
                  style={{
                    backgroundColor: `${targetMeta.color}22`,
                    color: targetMeta.color,
                    border: `1px solid ${targetMeta.color}50`,
                  }}
                >
                  {targetMeta.shortLabel}
                </span>
              )}
              <span className="text-xs font-bold text-[var(--text-primary)] truncate">
                {target?.name ?? '待选择目标'}
              </span>
            </div>
            <p
              className={`mt-1 text-[11px] text-[var(--text-secondary)] leading-snug ${
                teleportHint ? 'line-clamp-2' : 'line-clamp-3'
              }`}
            >
              {target?.landmark ??
                (target
                  ? `坐标 (${Math.round(target.x)}, ${Math.round(target.y)})`
                  : '开启定位或点击地图点位可立即查看现场实景与地标指引')}
            </p>
            {teleportHint && (
              <div className="mt-1">
                <TeleportGuidanceBadge
                  compact
                  hint={teleportHint}
                  onLocate={onLocateTeleport}
                />
              </div>
            )}
          </div>

          {target && (
            <div className="space-y-1">
              {targetKind && (
                <button
                  onClick={() => void completePoint(target, true)}
                  className="w-full h-7 rounded-lg bg-gradient-to-r from-sky-500 to-teal-400 hover:from-sky-400 hover:to-teal-300 text-slate-950 font-bold text-[11px] flex items-center justify-center gap-1 shadow-sm cursor-pointer"
                >
                  <CheckCircle2 className="w-3.5 h-3.5" />
                  完成{isHotkeyEnabled(guideHotkey) ? ` (${formatHotkeyDisplay(guideHotkey)})` : ''}
                </button>
              )}
              <div className="grid grid-cols-3 gap-1">
                <button
                  onClick={() => requestMapFocus(target.x, target.y)}
                  className="h-6 rounded-md astral-subtle text-[10px] cursor-pointer"
                >
                  居中
                </button>
                {targetKind && (
                  <button
                    onClick={() => void togglePointAerial(target)}
                    className={`h-6 rounded-md text-[10px] border cursor-pointer ${
                      targetIsAerial
                        ? 'bg-amber-500/20 border-amber-500/45 text-amber-700 dark:text-amber-300'
                        : 'astral-subtle'
                    }`}
                  >
                    {targetIsAerial ? '取消空' : '标空'}
                  </button>
                )}
                <button
                  onClick={() => void handleChoosePhoto()}
                  className="h-6 rounded-md astral-subtle text-[10px] cursor-pointer"
                >
                  {photoSrc ? '换图' : '加图'}
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

export const ExploreRibbon = React.memo(ExploreRibbonImpl);
