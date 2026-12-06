import React, { useMemo } from 'react';
import {
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Radar,
  RotateCcw,
  Route,
  Star,
} from 'lucide-react';
import { TeleportGuidanceBadge } from '@/components/workstation/TeleportGuidanceBadge';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { createInitialRouteRuntimeState } from '@/lib/routeGuidance';
import { useAtlasStore } from '@/stores/atlasStore';
import { useRouteStore, type RouteCategoryFilter } from '@/stores/routeStore';
import {
  ROUTE_CATEGORY_META,
  type OverlayTeleportHint,
  type PresetRouteSummary,
  type RouteCategory,
} from '@/types/atlas';

const CATEGORY_FILTERS: Array<{ id: RouteCategoryFilter; label: string }> = [
  { id: 'all', label: '全部' },
  { id: 'quick_sweep', label: ROUTE_CATEGORY_META.quick_sweep.label },
  { id: 'full_coverage', label: ROUTE_CATEGORY_META.full_coverage.label },
  { id: 'hot_combo', label: ROUTE_CATEGORY_META.hot_combo.label },
  { id: 'egg_thief', label: ROUTE_CATEGORY_META.egg_thief.label },
];

function getShortMapTag(
  mapId: string,
  mapsList?: Array<{ id: string; name: string }> | null,
): string {
  if (mapId === 'tc-100000') return '新芽';
  if (mapId === 'tc-101000') return '弗利斯';
  const found = mapsList?.find((m) => m.id === mapId);
  if (found) return found.name.slice(0, 3);
  return mapId;
}

function formatDistanceKm(meters: number): string {
  if (!Number.isFinite(meters) || meters <= 0) return '0km';
  if (meters < 1000) return `${Math.round(meters)}m`;
  return `${(meters / 1000).toFixed(2)}km`;
}

export interface RouteGuideRibbonProps {
  teleportHint?: OverlayTeleportHint | null;
  onLocateTeleport?: () => void;
  onFlashOverlay?: (msg: string) => void;
}

const RouteGuideRibbonImpl: React.FC<RouteGuideRibbonProps> = ({
  teleportHint = null,
  onLocateTeleport,
  onFlashOverlay,
}) => {
  const catalog = useRouteStore((s) => s.catalog);
  const detailsById = useRouteStore((s) => s.detailsById);
  const selectedRouteId = useRouteStore((s) => s.selectedRouteId);
  const categoryFilter = useRouteStore((s) => s.categoryFilter);
  const setCategoryFilter = useRouteStore((s) => s.setCategoryFilter);
  const showRadar100m = useRouteStore((s) => s.showRadar100m);
  const setShowRadar100m = useRouteStore((s) => s.setShowRadar100m);
  const onlyUncompletedSegments = useRouteStore((s) => s.onlyUncompletedSegments);
  const setOnlyUncompletedSegments = useRouteStore((s) => s.setOnlyUncompletedSegments);
  const eggAutoCompleteOnPass = useRouteStore((s) => s.eggAutoCompleteOnPass);
  const setEggAutoCompleteOnPass = useRouteStore((s) => s.setEggAutoCompleteOnPass);
  const progressByRouteId = useRouteStore((s) => s.progressByRouteId);
  const runtime = useRouteStore((s) => s.runtime);
  const loading = useRouteStore((s) => s.loading);
  const error = useRouteStore((s) => s.error);
  const selectRoute = useRouteStore((s) => s.selectRoute);
  const selectSegment = useRouteStore((s) => s.selectSegment);
  const stepSegment = useRouteStore((s) => s.stepSegment);
  const markSegmentCompleted = useRouteStore((s) => s.markSegmentCompleted);
  const completeActiveEggPoint = useRouteStore((s) => s.completeActiveEggPoint);
  const resetRouteProgress = useRouteStore((s) => s.resetRouteProgress);

  const maps = useAtlasStore((s) => s.maps);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const dataset = useAtlasStore((s) => s.dataset);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const setNavSection = useAtlasStore((s) => s.setNavSection);
  const loadMap = useAtlasStore((s) => s.loadMap);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const filteredRoutes = useMemo(() => {
    const routes = catalog?.routes ?? [];
    if (categoryFilter === 'all') return routes;
    return routes.filter((r) => r.category === categoryFilter);
  }, [catalog, categoryFilter]);

  const activeDetail = selectedRouteId ? (detailsById[selectedRouteId] ?? null) : null;
  const activeProgress = selectedRouteId ? progressByRouteId[selectedRouteId] : undefined;
  const completedSegSet = useMemo(
    () => new Set(activeProgress?.completedSegmentIds ?? []),
    [activeProgress?.completedSegmentIds],
  );

  const effectiveRuntime = useMemo(() => {
    if (!activeDetail) return null;
    if (runtime) return runtime;
    return createInitialRouteRuntimeState(
      activeDetail,
      completedSegSet,
      activeProgress?.activeSegmentIndex ?? 0,
    );
  }, [activeDetail, runtime, completedSegSet, activeProgress?.activeSegmentIndex]);

  const activeSegIndex =
    activeDetail && activeDetail.segments.length > 0 && effectiveRuntime
      ? Math.max(0, Math.min(activeDetail.segments.length - 1, effectiveRuntime.activeSegmentIndex))
      : 0;
  const activeSeg = activeDetail?.segments[activeSegIndex] ?? null;

  const totalSegments = activeDetail?.segments.length ?? 0;
  const completedCount = useMemo(() => {
    if (!activeDetail) return 0;
    let count = 0;
    for (const seg of activeDetail.segments) {
      if (completedSegSet.has(seg.id)) count += 1;
    }
    return count;
  }, [activeDetail, completedSegSet]);

  const segmentProgressPct = effectiveRuntime
    ? effectiveRuntime.phase === 'finished'
      ? 100
      : Math.round(Math.max(0, Math.min(1, effectiveRuntime.segmentProgress)) * 100)
    : 0;

  const isEggRoute = activeDetail?.category === 'egg_thief';
  const isInteractWaypoints = activeDetail?.completionMode === 'interact_waypoints';

  const focusSegmentPos = async (mapId: string, pos: [number, number] | undefined) => {
    if (mapId !== useAtlasStore.getState().currentMapId) {
      await loadMap(mapId, false);
    }
    if (pos) {
      requestMapFocus(pos[0], pos[1]);
    }
  };

  const handleSelectRoute = async (route: PresetRouteSummary) => {
    const mapSwitchPromise =
      route.mapId !== currentMapId ? loadMap(route.mapId, false) : Promise.resolve();
    const detail = await selectRoute(route.id);
    await mapSwitchPromise;
    if (useRouteStore.getState().selectedRouteId !== route.id) return;
    if (detail && detail.segments.length > 0) {
      const latestRuntime = useRouteStore.getState().runtime;
      const idx = Math.max(
        0,
        Math.min(detail.segments.length - 1, latestRuntime?.activeSegmentIndex ?? 0),
      );
      const seg = detail.segments[idx];
      const pos = seg.startTeleportPos ?? seg.points[0];
      if (pos) {
        requestMapFocus(pos[0], pos[1]);
      }
    }
  };

  const handleSelectSegment = (idx: number) => {
    if (!activeDetail) return;
    const seg = activeDetail.segments[idx];
    if (!seg) return;
    selectSegment(idx);
    const pos = seg.startTeleportPos ?? seg.points[0];
    void focusSegmentPos(activeDetail.mapId, pos);
  };

  const handleStepSegment = (delta: number) => {
    if (!activeDetail) return;
    stepSegment(delta);
    const nextIdx = useRouteStore.getState().runtime?.activeSegmentIndex ?? activeSegIndex;
    const seg = activeDetail.segments[nextIdx];
    const pos = seg?.startTeleportPos ?? seg?.points[0];
    void focusSegmentPos(activeDetail.mapId, pos);
  };

  const handleCompleteAction = async () => {
    if (!activeDetail || !activeSeg) return;
    if (isInteractWaypoints) {
      const latestTelemetry = useAtlasStore.getState().telemetry;
      const sameRouteMap = latestTelemetry.mapId === activeDetail.mapId;
      const playerPos: [number, number] | null =
        sameRouteMap && latestTelemetry.x != null && latestTelemetry.y != null
          ? [latestTelemetry.x, latestTelemetry.y]
          : null;
      const res = await completeActiveEggPoint(dataset, playerPos);
      if (res.toast) {
        pushToast({ title: res.toast, tone: 'success' });
        onFlashOverlay?.(res.toast);
      }
    } else {
      await markSegmentCompleted(activeSeg.id, true);
      const msg =
        useRouteStore.getState().runtime?.lastEventMessage ?? `已完成第 ${activeSeg.index} 段`;
      pushToast({ title: msg, tone: 'success' });
      onFlashOverlay?.(msg);
    }
  };

  const handleResetToday = async () => {
    if (!selectedRouteId) return;
    try {
      await resetRouteProgress(selectedRouteId);
      const msg = '已重置当前路线今日进度';
      pushToast({ title: msg, tone: 'info' });
      onFlashOverlay?.(msg);
    } catch (err) {
      pushToast({ title: '重置路线进度失败', detail: String(err), tone: 'warning' });
    }
  };

  const phaseMeta = (() => {
    if (!effectiveRuntime) {
      return {
        label: '等待传送',
        cls: 'bg-cyan-500/15 border-cyan-400/45 text-cyan-700 dark:text-cyan-200',
      };
    }
    if (effectiveRuntime.phase === 'finished') {
      return {
        label: '今日已完成',
        cls: 'bg-emerald-500/15 border-emerald-500/45 text-emerald-700 dark:text-emerald-200',
      };
    }
    if (effectiveRuntime.phase === 'following') {
      return {
        label: `沿线跟跑 · ${segmentProgressPct}%`,
        cls: 'bg-amber-500/15 border-amber-500/45 text-amber-800 dark:text-amber-200',
      };
    }
    return {
      label: '等待传送',
      cls: 'bg-cyan-500/15 border-cyan-400/45 text-cyan-700 dark:text-cyan-200',
    };
  })();

  const guideHotkeyDisplay = isHotkeyEnabled(guideHotkey)
    ? formatHotkeyDisplay(guideHotkey)
    : null;
  const hotkeySuffix = guideHotkeyDisplay ? ` (${guideHotkeyDisplay})` : '';

  return (
    <div className="flex-1 min-h-0 flex flex-col p-2.5 gap-2 overflow-hidden">
      {/* Header Row: Dual Sub-Tabs | Category Filters | Quick Toggles | Daily Counter + Reset */}
      <div className="flex items-center gap-1.5 shrink-0 min-w-0 overflow-x-auto">
        {/* Sub-tab switcher: 刷星彩路线 | 收藏奇波 */}
        <div className="flex items-center p-0.5 rounded-lg bg-[var(--surface-subtle)] border border-[var(--border-subtle)] shrink-0">
          <span className="h-6 px-2 rounded-md text-[10.5px] font-semibold bg-sky-500/20 text-sky-700 dark:text-sky-200 border border-sky-500/40 flex items-center gap-1 whitespace-nowrap">
            <Route className="w-3 h-3 shrink-0" />
            <span>刷星彩路线</span>
          </span>
          <button
            type="button"
            onClick={() => setNavSection('favorites')}
            className="h-6 px-2 rounded-md text-[10.5px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)] flex items-center gap-1 transition whitespace-nowrap cursor-pointer"
          >
            <Star className="w-3 h-3 shrink-0" />
            <span>收藏奇波</span>
          </button>
        </div>

        {/* Category Filter Pills */}
        <div className="flex items-center gap-1 shrink-0">
          {CATEGORY_FILTERS.map((cat) => {
            const active = categoryFilter === cat.id;
            const catMeta = cat.id !== 'all' ? ROUTE_CATEGORY_META[cat.id as RouteCategory] : null;
            return (
              <button
                key={cat.id}
                type="button"
                onClick={() => setCategoryFilter(cat.id)}
                style={
                  active && catMeta
                    ? {
                        backgroundColor: catMeta.bgColor,
                        borderColor: catMeta.borderColor,
                        color: catMeta.color,
                      }
                    : undefined
                }
                className={`h-6 px-2 rounded-lg text-[10.5px] font-medium border transition whitespace-nowrap cursor-pointer ${
                  active
                    ? catMeta
                      ? 'font-semibold'
                      : 'bg-sky-500/18 border-sky-500/45 text-sky-700 dark:text-sky-200 font-semibold'
                    : 'astral-subtle'
                }`}
              >
                {cat.label}
              </button>
            );
          })}
        </div>

        <div className="w-px h-4 bg-[var(--border-subtle)] shrink-0" />

        {/* Quick Toggles */}
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => setShowRadar100m(!showRadar100m)}
            title="在地图角色周围显示 100m 骑乘星彩刷新雷达圈"
            className={`h-6 px-2 rounded-lg text-[10.5px] font-medium border flex items-center gap-1 transition whitespace-nowrap cursor-pointer ${
              showRadar100m
                ? 'bg-cyan-500/15 border-cyan-400/45 text-cyan-700 dark:text-cyan-200'
                : 'astral-subtle'
            }`}
          >
            <Radar className="w-3 h-3 shrink-0" />
            <span>100m圈</span>
          </button>

          <button
            type="button"
            onClick={() => setOnlyUncompletedSegments(!onlyUncompletedSegments)}
            title="隐藏今日已完成的路线分段，仅显示未完分段"
            className={`h-6 px-2 rounded-lg text-[10.5px] font-medium border transition whitespace-nowrap cursor-pointer ${
              onlyUncompletedSegments
                ? 'bg-teal-500/15 border-teal-500/45 text-teal-700 dark:text-teal-200'
                : 'astral-subtle'
            }`}
          >
            仅未完
          </button>

          {isEggRoute && (
            <button
              type="button"
              onClick={() => setEggAutoCompleteOnPass(!eggAutoCompleteOnPass)}
              title={`经过蛋点 18m 内自动打卡（默认关闭，推荐${guideHotkeyDisplay ? `按 ${guideHotkeyDisplay} ` : ''}手动确认摸蛋）`}
              className={`h-6 px-2 rounded-lg text-[10.5px] font-medium border transition whitespace-nowrap cursor-pointer ${
                eggAutoCompleteOnPass
                  ? 'bg-pink-500/15 border-pink-400/45 text-pink-700 dark:text-pink-200'
                  : 'astral-subtle'
              }`}
            >
              路过自动打卡
            </button>
          )}
        </div>

        {/* Right: Daily Progress + Reset */}
        <div className="ml-auto flex items-center gap-1.5 shrink-0 pl-1">
          {activeDetail && (
            <span className="px-2 py-0.5 rounded-full bg-emerald-500/12 border border-emerald-500/35 text-emerald-700 dark:text-emerald-300 text-[10.5px] font-semibold tabular-nums whitespace-nowrap">
              今日 {completedCount}/{totalSegments} 段
            </span>
          )}
          <button
            type="button"
            disabled={!selectedRouteId}
            onClick={() => void handleResetToday()}
            title="重置当前路线的今日完成进度（每日 04:00 也会自动刷新）"
            className="h-6 px-2 rounded-lg astral-subtle disabled:opacity-40 text-[10.5px] font-medium flex items-center gap-1 whitespace-nowrap cursor-pointer"
          >
            <RotateCcw className="w-3 h-3 shrink-0" />
            <span>重置今日</span>
          </button>
        </div>
      </div>

      {/* Body: Left Route Cards + Segment Pill Strip | Right Active Guidance Card */}
      <div className="flex-1 min-h-0 flex gap-2.5 overflow-hidden">
        {/* Left-Center Column */}
        <div className="flex-1 min-w-0 flex flex-col justify-between gap-1.5 overflow-hidden">
          {/* Horizontal Scrollable Route Cards */}
          {filteredRoutes.length > 0 ? (
            <div className="flex-1 min-h-0 flex items-stretch gap-1.5 overflow-x-auto pb-0.5">
              {filteredRoutes.map((r) => {
                const selected = r.id === selectedRouteId;
                const meta = ROUTE_CATEGORY_META[r.category];
                const rec = progressByRouteId[r.id];
                const doneSegs = Math.min(r.segmentCount, rec?.completedSegmentIds.length ?? 0);
                const allDone = r.segmentCount > 0 && doneSegs >= r.segmentCount;
                const mapTag = getShortMapTag(r.mapId, maps?.maps);
                const metricText =
                  r.coveragePct != null
                    ? `覆盖 ${r.coveragePct}%`
                    : r.targetCount != null
                      ? `${r.targetCount} 点`
                      : `${r.segmentCount} 段`;

                return (
                  <button
                    key={r.id}
                    type="button"
                    onClick={() => void handleSelectRoute(r)}
                    title={r.shortDesc}
                    className={`min-w-[168px] max-w-[196px] shrink-0 rounded-xl p-2 border flex flex-col justify-between text-left transition cursor-pointer overflow-hidden ${
                      selected ? 'astral-card-active' : 'astral-card'
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1 w-full">
                      <div className="flex items-center gap-1 min-w-0">
                        <span
                          className="px-1.5 py-0.5 rounded text-[9px] font-semibold leading-none shrink-0"
                          style={{
                            backgroundColor: meta.bgColor,
                            border: `1px solid ${meta.borderColor}`,
                            color: meta.color,
                          }}
                        >
                          {meta.label}
                        </span>
                        <span className="px-1 py-0.5 rounded bg-[var(--surface-subtle)] border border-[var(--border-subtle)] text-[9px] text-[var(--text-muted)] leading-none shrink-0">
                          {mapTag}
                        </span>
                      </div>
                      <span
                        className={`text-[9.5px] font-semibold tabular-nums shrink-0 ${
                          allDone
                            ? 'text-emerald-600 dark:text-emerald-300'
                            : 'text-[var(--text-muted)]'
                        }`}
                      >
                        {doneSegs}/{r.segmentCount} 段
                      </span>
                    </div>

                    <div className="text-[11.5px] font-bold text-[var(--text-primary)] truncate w-full leading-tight">
                      {r.name}
                    </div>

                    <div className="flex items-center justify-between gap-1 text-[10px] text-[var(--text-muted)] tabular-nums w-full leading-none">
                      <span className="truncate font-medium text-sky-700 dark:text-sky-300">
                        {metricText}
                      </span>
                      <span className="shrink-0">
                        {formatDistanceKm(r.distanceMeters)} · ~{r.estimatedMinutes.toFixed(1)}m
                      </span>
                    </div>
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="flex-1 astral-card rounded-xl flex items-center justify-center text-xs text-[var(--text-muted)] px-3">
              {loading
                ? '正在加载内置刷星彩与偷蛋路线…'
                : error
                  ? `加载路线失败：${error}`
                  : '当前分类暂无路线'}
            </div>
          )}

          {/* Clickable Segment Pill Strip */}
          {activeDetail && activeDetail.segments.length > 0 && (
            <div className="flex items-center gap-1 overflow-x-auto shrink-0 py-0.5">
              <span className="text-[10px] text-[var(--text-muted)] shrink-0 pr-0.5">分段:</span>
              {activeDetail.segments.map((seg, idx) => {
                const isCompleted = completedSegSet.has(seg.id);
                const isActive = idx === activeSegIndex;
                return (
                  <button
                    key={seg.id}
                    type="button"
                    onClick={() => handleSelectSegment(idx)}
                    title={`第 ${seg.index} 段 · ${seg.label}（起手传送：${seg.startTeleportName}）`}
                    className={`min-w-[24px] h-[22px] px-1.5 rounded-md border text-[10.5px] font-bold tabular-nums flex items-center justify-center shrink-0 transition cursor-pointer ${
                      isActive
                        ? 'bg-gradient-to-r from-cyan-500/25 to-amber-400/25 border-amber-400/80 text-cyan-900 dark:text-amber-100 shadow-[0_0_8px_rgba(56,189,248,0.3)]'
                        : isCompleted
                          ? 'bg-emerald-500/15 border-emerald-500/45 text-emerald-700 dark:text-emerald-300'
                          : 'astral-subtle text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                    }`}
                  >
                    {isCompleted && !isActive ? '✓' : seg.index}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Right Active Guidance Card */}
        <div className="w-[276px] shrink-0 astral-card rounded-xl p-2 flex flex-col justify-between gap-1.5 overflow-hidden">
          {activeDetail && activeSeg ? (
            <>
              {/* Top: Phase badge + Segment Label + Optional 1-line Tips */}
              <div className="min-w-0 flex flex-col gap-0.5">
                <div className="flex items-center gap-1.5 min-w-0">
                  <span
                    className={`px-1.5 py-0.5 rounded-md border text-[9.5px] font-semibold leading-none shrink-0 tabular-nums ${phaseMeta.cls}`}
                  >
                    {phaseMeta.label}
                  </span>
                  <span
                    title={`第 ${activeSeg.index}/${totalSegments} 段 · ${activeSeg.label}`}
                    className="text-[11px] font-bold text-[var(--text-primary)] truncate"
                  >
                    第 {activeSeg.index}/{totalSegments} 段 · {activeSeg.label}
                  </span>
                </div>
                {activeSeg.tips && (
                  <div
                    title={activeSeg.tips}
                    className="text-[10px] text-[var(--text-muted)] truncate leading-snug"
                  >
                    {activeSeg.tips}
                  </div>
                )}
              </div>

              {/* Middle: TeleportGuidanceBadge when teleportHint present; otherwise progress bar */}
              <div className="min-w-0">
                {teleportHint ? (
                  <TeleportGuidanceBadge
                    compact
                    hint={teleportHint}
                    onLocate={onLocateTeleport}
                  />
                ) : (
                  <div className="flex items-center gap-2">
                    <div className="flex-1 h-2 rounded-full bg-[var(--surface-track)] overflow-hidden">
                      <div
                        className={`h-full rounded-full transition-all duration-200 ${
                          effectiveRuntime?.phase === 'finished'
                            ? 'bg-gradient-to-r from-emerald-500 to-teal-400'
                            : 'bg-gradient-to-r from-cyan-500 via-teal-400 to-amber-400'
                        }`}
                        style={{ width: `${segmentProgressPct}%` }}
                      />
                    </div>
                    <span className="text-[10.5px] font-bold text-[var(--text-primary)] tabular-nums shrink-0">
                      {segmentProgressPct}%
                    </span>
                  </div>
                )}
              </div>

              {/* Bottom Action Row */}
              <div className="flex items-center gap-1 shrink-0">
                <button
                  type="button"
                  disabled={effectiveRuntime?.phase === 'finished'}
                  onClick={() => void handleCompleteAction()}
                  className="flex-1 h-7 px-2 rounded-lg bg-gradient-to-r from-sky-500 to-teal-400 hover:from-sky-400 hover:to-teal-300 disabled:opacity-45 text-slate-950 font-bold text-[11px] flex items-center justify-center gap-1 shadow-sm truncate cursor-pointer"
                >
                  <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                  <span className="truncate">
                    {effectiveRuntime?.phase === 'finished'
                      ? '今日已完成'
                      : isInteractWaypoints
                        ? `打卡${hotkeySuffix}`
                        : '完成本段'}
                  </span>
                </button>
                <button
                  type="button"
                  disabled={totalSegments <= 1}
                  onClick={() => handleStepSegment(-1)}
                  title="切换到上一段"
                  className="h-7 px-1.5 rounded-lg astral-subtle disabled:opacity-40 text-[10.5px] font-medium flex items-center gap-0.5 shrink-0 cursor-pointer"
                >
                  <ChevronLeft className="w-3 h-3 shrink-0" />
                  <span>上一段</span>
                </button>
                <button
                  type="button"
                  disabled={totalSegments <= 1}
                  onClick={() => handleStepSegment(1)}
                  title="切换到下一段"
                  className="h-7 px-1.5 rounded-lg astral-subtle disabled:opacity-40 text-[10.5px] font-medium flex items-center gap-0.5 shrink-0 cursor-pointer"
                >
                  <span>下一段</span>
                  <ChevronRight className="w-3 h-3 shrink-0" />
                </button>
              </div>
            </>
          ) : (
            <div className="h-full flex flex-col items-center justify-center text-center gap-1 text-[var(--text-muted)]">
              <div className="text-xs font-medium text-[var(--text-secondary)]">
                选择左侧路线开始引导
              </div>
              <div className="text-[10.5px] leading-snug">
                自动指引传送节点、100m 雷达圈与多段跟跑进度
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

export const RouteGuideRibbon = React.memo(RouteGuideRibbonImpl);
