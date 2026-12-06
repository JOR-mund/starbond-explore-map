import { create } from 'zustand';
import { atlasApi } from '@/lib/ipc';
import {
  createInitialRouteRuntimeState,
  evaluateRouteGuidanceStep,
  findNextUncompletedSegmentIndex,
  getGameDayKeyBeijing04,
  resolveSegmentTargetPositions,
  type RouteRuntimeState,
} from '@/lib/routeGuidance';
import type {
  MapDataset,
  PresetRouteDetail,
  RouteCatalogFile,
  RouteCategory,
  RouteProgressRecord,
  TrackingTelemetry,
} from '@/types/atlas';

export type RouteCategoryFilter = 'all' | RouteCategory;
export type RoutePanelTab = 'routes' | 'favorites';

export const ROUTE_PREFS_STORAGE_KEY = 'starbond_atlas_route_prefs_v1';

interface RoutePersistedPrefs {
  showRadar100m: boolean;
  onlyUncompletedSegments: boolean;
  eggAutoCompleteOnPass: boolean;
  lastSelectedRouteId: string | null;
}

const DEFAULT_ROUTE_PREFS: RoutePersistedPrefs = {
  showRadar100m: true,
  onlyUncompletedSegments: false,
  eggAutoCompleteOnPass: false,
  lastSelectedRouteId: null,
};

function loadRoutePrefs(): RoutePersistedPrefs {
  try {
    if (typeof localStorage === 'undefined') return { ...DEFAULT_ROUTE_PREFS };
    const raw = localStorage.getItem(ROUTE_PREFS_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_ROUTE_PREFS };
    const parsed = JSON.parse(raw) as Partial<RoutePersistedPrefs>;
    return {
      showRadar100m:
        typeof parsed.showRadar100m === 'boolean'
          ? parsed.showRadar100m
          : DEFAULT_ROUTE_PREFS.showRadar100m,
      onlyUncompletedSegments:
        typeof parsed.onlyUncompletedSegments === 'boolean'
          ? parsed.onlyUncompletedSegments
          : DEFAULT_ROUTE_PREFS.onlyUncompletedSegments,
      eggAutoCompleteOnPass:
        typeof parsed.eggAutoCompleteOnPass === 'boolean'
          ? parsed.eggAutoCompleteOnPass
          : DEFAULT_ROUTE_PREFS.eggAutoCompleteOnPass,
      lastSelectedRouteId:
        typeof parsed.lastSelectedRouteId === 'string' && parsed.lastSelectedRouteId.length > 0
          ? parsed.lastSelectedRouteId
          : null,
    };
  } catch {
    return { ...DEFAULT_ROUTE_PREFS };
  }
}

function saveRoutePrefs(prefs: RoutePersistedPrefs): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(ROUTE_PREFS_STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // ignore storage quota / restricted environment errors
  }
}

function indexProgressRecords(records: RouteProgressRecord[]): Record<string, RouteProgressRecord> {
  const map: Record<string, RouteProgressRecord> = {};
  for (const rec of records) {
    map[rec.routeId] = rec;
  }
  return map;
}

function formatError(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

const ROUTE_PROGRESS_PUBLISH_EPS = 0.005;

function areStringArraysEqual(
  a: readonly string[] | undefined,
  b: readonly string[] | undefined,
): boolean {
  if (a === b) return true;
  if (!a || !b || a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function isRouteRuntimeEffectivelyUnchanged(
  prev: RouteRuntimeState,
  next: RouteRuntimeState,
): boolean {
  if (prev === next) return true;
  return (
    prev.phase === next.phase &&
    prev.activeSegmentIndex === next.activeSegmentIndex &&
    Math.abs(next.segmentProgress - prev.segmentProgress) < ROUTE_PROGRESS_PUBLISH_EPS &&
    Math.abs(next.highWaterProgress - prev.highWaterProgress) < ROUTE_PROGRESS_PUBLISH_EPS &&
    prev.lastEventMessage === next.lastEventMessage &&
    prev.awaitSnapDeparture === next.awaitSnapDeparture &&
    Object.is(prev.resumeHighWater, next.resumeHighWater) &&
    areStringArraysEqual(prev.suppressedSnapSegmentIds, next.suppressedSnapSegmentIds)
  );
}

// Module-level async guards & non-Zustand telemetry position tracker (avoids 90ms React churn)
let ensureLoadedPromise: Promise<void> | null = null;
let selectRouteSeq = 0;
let progressMutationSeq = 0;
let lastTelemetryPos: { mapId: string | null; x: number; y: number } | null = null;

export function resetRouteStoreInternalsForTest(): void {
  ensureLoadedPromise = null;
  selectRouteSeq = 0;
  progressMutationSeq = 0;
  lastTelemetryPos = null;
}

export interface CompleteEggPointResult {
  completedPointId: string | null;
  completedSegmentId: string | null;
  toast: string | null;
}

export interface ApplyRouteTelemetryResult {
  toast: string | null;
  completedSegmentId: string | null;
  completedPointId: string | null;
  snappedToSegmentIndex: number | null;
  rolledOverDay: boolean;
}

export interface RouteState {
  loaded: boolean;
  loading: boolean;
  error: string | null;
  catalog: RouteCatalogFile | null;
  detailsById: Record<string, PresetRouteDetail>;
  selectedRouteId: string | null;
  categoryFilter: RouteCategoryFilter;
  routePanelTab: RoutePanelTab;
  onlyUncompletedSegments: boolean;
  showRadar100m: boolean;
  eggAutoCompleteOnPass: boolean;
  dayKey: string;
  progressByRouteId: Record<string, RouteProgressRecord>;
  runtime: RouteRuntimeState | null;
  guidanceActive: boolean;
  lastToast: string | null;

  ensureLoaded: () => Promise<void>;
  setCategoryFilter: (filter: RouteCategoryFilter) => void;
  setRoutePanelTab: (tab: RoutePanelTab) => void;
  setOnlyUncompletedSegments: (v: boolean) => void;
  setShowRadar100m: (v: boolean) => void;
  setEggAutoCompleteOnPass: (v: boolean) => void;
  setGuidanceActive: (active: boolean) => Promise<void>;
  selectRoute: (routeId: string | null) => Promise<PresetRouteDetail | null>;
  selectSegment: (index: number) => void;
  stepSegment: (delta: number) => void;
  markSegmentCompleted: (segId: string, completed?: boolean) => Promise<void>;
  completeActiveEggPoint: (
    dataset?: MapDataset | null,
    playerPos?: [number, number] | null,
  ) => Promise<CompleteEggPointResult>;
  resetRouteProgress: (routeId?: string | null) => Promise<void>;
  refreshProgressForAccount: () => Promise<void>;
  applyTelemetry: (
    telemetry: TrackingTelemetry,
    dataset?: MapDataset | null,
    nowMs?: number,
  ) => ApplyRouteTelemetryResult;
}

const initialPrefs = loadRoutePrefs();

function persistCurrentPrefs(state: Pick<
  RouteState,
  'showRadar100m' | 'onlyUncompletedSegments' | 'eggAutoCompleteOnPass' | 'selectedRouteId'
>): void {
  saveRoutePrefs({
    showRadar100m: state.showRadar100m,
    onlyUncompletedSegments: state.onlyUncompletedSegments,
    eggAutoCompleteOnPass: state.eggAutoCompleteOnPass,
    lastSelectedRouteId: state.selectedRouteId,
  });
}

function buildRuntimeForRoute(
  detail: PresetRouteDetail,
  progress: RouteProgressRecord | undefined,
): RouteRuntimeState {
  const completedSegSet = new Set(progress?.completedSegmentIds ?? []);
  const preferredIdx = progress?.activeSegmentIndex ?? 0;
  return createInitialRouteRuntimeState(detail, completedSegSet, preferredIdx);
}

export const useRouteStore = create<RouteState>((set, get) => ({
  loaded: false,
  loading: false,
  error: null,
  catalog: null,
  detailsById: {},
  selectedRouteId: initialPrefs.lastSelectedRouteId,
  categoryFilter: 'all',
  routePanelTab: 'routes',
  onlyUncompletedSegments: initialPrefs.onlyUncompletedSegments,
  showRadar100m: initialPrefs.showRadar100m,
  eggAutoCompleteOnPass: initialPrefs.eggAutoCompleteOnPass,
  dayKey: getGameDayKeyBeijing04(),
  progressByRouteId: {},
  runtime: null,
  guidanceActive: false,
  lastToast: null,

  ensureLoaded: async () => {
    if (get().loaded && get().catalog) return;
    if (ensureLoadedPromise) return ensureLoadedPromise;

    ensureLoadedPromise = (async () => {
      set({ loading: true, error: null });
      try {
        const currentDayKey = getGameDayKeyBeijing04();
        const [catalog, records] = await Promise.all([
          atlasApi.getRouteCatalog(),
          atlasApi.getRouteProgress(currentDayKey).catch(() => [] as RouteProgressRecord[]),
        ]);

        const progressByRouteId = indexProgressRecords(records);
        const prefs = loadRoutePrefs();
        const curSelected = get().selectedRouteId;
        const routeIds = new Set(catalog.routes.map((r) => r.id));

        let nextSelectedId: string | null = null;
        if (curSelected && routeIds.has(curSelected)) {
          nextSelectedId = curSelected;
        } else if (prefs.lastSelectedRouteId && routeIds.has(prefs.lastSelectedRouteId)) {
          nextSelectedId = prefs.lastSelectedRouteId;
        } else {
          nextSelectedId = catalog.routes[0]?.id ?? null;
        }

        set({
          loaded: true,
          loading: false,
          catalog,
          dayKey: currentDayKey,
          progressByRouteId,
          selectedRouteId: nextSelectedId,
        });

        if (nextSelectedId) {
          await get().selectRoute(nextSelectedId);
        }
      } catch (err) {
        set({
          loading: false,
          error: formatError(err),
        });
      } finally {
        ensureLoadedPromise = null;
      }
    })();

    return ensureLoadedPromise;
  },

  setCategoryFilter: (filter) => set({ categoryFilter: filter }),

  setRoutePanelTab: (tab) => set({ routePanelTab: tab }),

  setOnlyUncompletedSegments: (v) => {
    set({ onlyUncompletedSegments: v });
    persistCurrentPrefs(get());
  },

  setShowRadar100m: (v) => {
    set({ showRadar100m: v });
    persistCurrentPrefs(get());
  },

  setEggAutoCompleteOnPass: (v) => {
    set({ eggAutoCompleteOnPass: v });
    persistCurrentPrefs(get());
  },

  setGuidanceActive: async (active) => {
    set({ guidanceActive: active });
    try {
      await atlasApi.setRouteGuidanceActive(active);
    } catch {
      // ignore backend IPC error in preview/headless environments
    }
  },

  selectRoute: async (routeId) => {
    const seq = ++selectRouteSeq;
    if (!routeId) {
      set({ selectedRouteId: null, runtime: null });
      persistCurrentPrefs(get());
      return null;
    }

    set({ selectedRouteId: routeId, error: null });
    persistCurrentPrefs(get());

    const cached = get().detailsById[routeId];
    if (cached) {
      const runtime = buildRuntimeForRoute(cached, get().progressByRouteId[routeId]);
      set({ runtime });
      return cached;
    }

    set({ loading: true });
    try {
      const detail = await atlasApi.getRouteDetail(routeId);
      if (seq !== selectRouteSeq) {
        set((s) => ({
          detailsById: { ...s.detailsById, [routeId]: detail },
        }));
        return detail;
      }
      const runtime = buildRuntimeForRoute(detail, get().progressByRouteId[routeId]);
      set((s) => ({
        loading: false,
        detailsById: { ...s.detailsById, [routeId]: detail },
        runtime,
      }));
      return detail;
    } catch (err) {
      if (seq === selectRouteSeq) {
        set({ loading: false, error: formatError(err) });
      }
      return null;
    }
  },

  selectSegment: (index) => {
    const st = get();
    const routeId = st.selectedRouteId;
    if (!routeId) return;
    const detail = st.detailsById[routeId];
    if (!detail || detail.segments.length === 0) return;

    const clamped = Math.max(0, Math.min(detail.segments.length - 1, Math.floor(index)));
    const prevRec = st.progressByRouteId[routeId];
    const completedSegmentIds = prevRec?.completedSegmentIds ?? [];
    const completedPointIds = prevRec?.completedPointIds ?? [];
    const optimisticRecord: RouteProgressRecord = {
      accountHash: prevRec?.accountHash ?? 'local',
      routeId,
      dayKey: st.dayKey,
      completedSegmentIds,
      completedPointIds,
      activeSegmentIndex: clamped,
      updatedAt: Date.now(),
    };

    const seq = ++progressMutationSeq;
    set((s) => ({
      runtime: {
        phase: 'need_teleport',
        activeSegmentIndex: clamped,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: null,
        awaitSnapDeparture: true,
      },
      progressByRouteId: {
        ...s.progressByRouteId,
        [routeId]: optimisticRecord,
      },
    }));

    void atlasApi
      .saveRouteProgress({
        routeId,
        dayKey: st.dayKey,
        completedSegmentIds,
        completedPointIds,
        activeSegmentIndex: clamped,
      })
      .then((saved) => {
        set((s) => {
          if (seq !== progressMutationSeq || s.dayKey !== saved.dayKey) return s;
          return {
            progressByRouteId: {
              ...s.progressByRouteId,
              [routeId]: saved,
            },
          };
        });
      })
      .catch(() => {
        // keep optimistic state if offline/transient error
      });
  },

  stepSegment: (delta) => {
    const st = get();
    const routeId = st.selectedRouteId;
    if (!routeId || delta === 0) return;
    const detail = st.detailsById[routeId];
    if (!detail || detail.segments.length === 0) return;

    const len = detail.segments.length;
    const curIdx = st.runtime?.activeSegmentIndex ?? 0;

    if (st.onlyUncompletedSegments) {
      const completedSet = new Set(st.progressByRouteId[routeId]?.completedSegmentIds ?? []);
      const stepDir = delta > 0 ? 1 : -1;
      for (let i = 1; i <= len; i++) {
        const candidate = ((curIdx + stepDir * i) % len + len) % len;
        if (!completedSet.has(detail.segments[candidate].id)) {
          st.selectSegment(candidate);
          return;
        }
      }
    }

    const nextIdx = ((curIdx + delta) % len + len) % len;
    st.selectSegment(nextIdx);
  },

  markSegmentCompleted: async (segId, completed = true) => {
    const st = get();
    const routeId = st.selectedRouteId;
    if (!routeId) return;
    const detail = st.detailsById[routeId];
    if (!detail || detail.segments.length === 0) return;

    const targetIdx = detail.segments.findIndex((seg) => seg.id === segId);
    if (targetIdx === -1) return;
    const targetSeg = detail.segments[targetIdx];

    const prevRec = st.progressByRouteId[routeId];
    const segSet = new Set(prevRec?.completedSegmentIds ?? []);
    const ptSet = new Set(prevRec?.completedPointIds ?? []);

    if (completed) {
      segSet.add(segId);
      for (const pid of targetSeg.targetPointIds ?? []) {
        ptSet.add(pid);
      }
    } else {
      segSet.delete(segId);
      for (const pid of targetSeg.targetPointIds ?? []) {
        ptSet.delete(pid);
      }
    }

    const curIdx = st.runtime?.activeSegmentIndex ?? 0;
    let nextRuntime: RouteRuntimeState;
    if (completed) {
      const nextUncompleted = findNextUncompletedSegmentIndex(detail, segSet, curIdx);
      if (nextUncompleted === null) {
        const msg = `路线【${detail.name}】今日已全部完成！`;
        nextRuntime = {
          phase: 'finished',
          activeSegmentIndex: curIdx,
          segmentProgress: 1,
          highWaterProgress: 1,
          lastEventMessage: msg,
        };
      } else if (curIdx === targetIdx || segSet.has(detail.segments[curIdx].id)) {
        const nextSeg = detail.segments[nextUncompleted];
        nextRuntime = {
          phase: 'need_teleport',
          activeSegmentIndex: nextUncompleted,
          segmentProgress: 0,
          highWaterProgress: 0,
          lastEventMessage: `第 ${targetSeg.index} 段已完成 → 下一段：${nextSeg.startTeleportName}`,
          awaitSnapDeparture: true,
        };
      } else {
        nextRuntime = st.runtime ?? createInitialRouteRuntimeState(detail, segSet, curIdx);
      }
    } else if (st.runtime?.phase === 'finished') {
      nextRuntime = {
        phase: 'need_teleport',
        activeSegmentIndex: targetIdx,
        segmentProgress: 0,
        highWaterProgress: 0,
        lastEventMessage: `已重置第 ${targetSeg.index} 段`,
        awaitSnapDeparture: true,
      };
    } else {
      nextRuntime = st.runtime ?? createInitialRouteRuntimeState(detail, segSet, targetIdx);
    }

    const completedSegmentIds = Array.from(segSet);
    const completedPointIds = Array.from(ptSet);
    const optimisticRecord: RouteProgressRecord = {
      accountHash: prevRec?.accountHash ?? 'local',
      routeId,
      dayKey: st.dayKey,
      completedSegmentIds,
      completedPointIds,
      activeSegmentIndex: nextRuntime.activeSegmentIndex,
      updatedAt: Date.now(),
    };

    const seq = ++progressMutationSeq;
    set((s) => ({
      runtime: nextRuntime,
      lastToast: nextRuntime.lastEventMessage ?? s.lastToast,
      progressByRouteId: {
        ...s.progressByRouteId,
        [routeId]: optimisticRecord,
      },
    }));

    try {
      const saved = await atlasApi.saveRouteProgress({
        routeId,
        dayKey: st.dayKey,
        completedSegmentIds,
        completedPointIds,
        activeSegmentIndex: nextRuntime.activeSegmentIndex,
      });
      set((s) => {
        if (seq !== progressMutationSeq || s.dayKey !== saved.dayKey) return s;
        return {
          progressByRouteId: {
            ...s.progressByRouteId,
            [routeId]: saved,
          },
        };
      });
    } catch {
      // keep optimistic update
    }
  },

  completeActiveEggPoint: async (dataset = null, playerPos = null) => {
    const st = get();
    const routeId = st.selectedRouteId;
    if (!routeId) {
      return { completedPointId: null, completedSegmentId: null, toast: null };
    }
    const detail = st.detailsById[routeId];
    if (!detail || detail.segments.length === 0) {
      return { completedPointId: null, completedSegmentId: null, toast: null };
    }

    const curRuntime =
      st.runtime ?? buildRuntimeForRoute(detail, st.progressByRouteId[routeId]);
    if (curRuntime.phase === 'finished') {
      return { completedPointId: null, completedSegmentId: null, toast: '当前路线今日已全部完成' };
    }

    const activeIdx = Math.max(
      0,
      Math.min(detail.segments.length - 1, curRuntime.activeSegmentIndex),
    );
    const activeSeg = detail.segments[activeIdx];
    const prevRec = st.progressByRouteId[routeId];
    const segSet = new Set(prevRec?.completedSegmentIds ?? []);
    const ptSet = new Set(prevRec?.completedPointIds ?? []);

    const targets = resolveSegmentTargetPositions(activeSeg, dataset);
    const remainingTargets = targets.filter((t) => !ptSet.has(t.id));

    // If this is a sweep_polyline segment or has no uncompleted target points, check off the active segment
    if (detail.completionMode !== 'interact_waypoints' || remainingTargets.length === 0) {
      await get().markSegmentCompleted(activeSeg.id, true);
      const toast = get().runtime?.lastEventMessage ?? `已完成第 ${activeSeg.index} 段`;
      return {
        completedPointId: null,
        completedSegmentId: activeSeg.id,
        toast,
      };
    }

    // Choose closest remaining egg target when player position is known; otherwise first in order
    let chosen = remainingTargets[0];
    if (playerPos && Number.isFinite(playerPos[0]) && Number.isFinite(playerPos[1])) {
      let bestDist = Math.hypot(chosen.pos[0] - playerPos[0], chosen.pos[1] - playerPos[1]);
      for (let i = 1; i < remainingTargets.length; i++) {
        const candidate = remainingTargets[i];
        const d = Math.hypot(candidate.pos[0] - playerPos[0], candidate.pos[1] - playerPos[1]);
        if (d < bestDist) {
          bestDist = d;
          chosen = candidate;
        }
      }
    }

    ptSet.add(chosen.id);
    const isLastPointInSegment = remainingTargets.length === 1;

    let completedSegmentId: string | null = null;
    let nextRuntime: RouteRuntimeState;
    let toast: string;

    if (isLastPointInSegment) {
      segSet.add(activeSeg.id);
      completedSegmentId = activeSeg.id;
      const nextIdx = findNextUncompletedSegmentIndex(detail, segSet, activeIdx);
      if (nextIdx === null) {
        toast = `摸蛋打卡完成 · 路线【${detail.name}】今日已全部完成！`;
        nextRuntime = {
          phase: 'finished',
          activeSegmentIndex: activeIdx,
          segmentProgress: 1,
          highWaterProgress: 1,
          lastEventMessage: toast,
        };
      } else {
        const nextSeg = detail.segments[nextIdx];
        toast = `第 ${activeSeg.index} 段打卡完成 → 下一段：${nextSeg.startTeleportName}`;
        nextRuntime = {
          phase: 'need_teleport',
          activeSegmentIndex: nextIdx,
          segmentProgress: 0,
          highWaterProgress: 0,
          lastEventMessage: toast,
          awaitSnapDeparture: true,
        };
      }
    } else {
      const doneInSeg = targets.length - (remainingTargets.length - 1);
      const ratio = targets.length > 0 ? doneInSeg / targets.length : 0.5;
      toast = `已打卡 1 处蛋点 · 本段还剩 ${remainingTargets.length - 1} 处`;
      nextRuntime = {
        phase: 'following',
        activeSegmentIndex: activeIdx,
        segmentProgress: Math.max(curRuntime.segmentProgress, ratio),
        highWaterProgress: Math.max(curRuntime.highWaterProgress, ratio),
        lastEventMessage: toast,
      };
    }

    const completedSegmentIds = Array.from(segSet);
    const completedPointIds = Array.from(ptSet);
    const optimisticRecord: RouteProgressRecord = {
      accountHash: prevRec?.accountHash ?? 'local',
      routeId,
      dayKey: st.dayKey,
      completedSegmentIds,
      completedPointIds,
      activeSegmentIndex: nextRuntime.activeSegmentIndex,
      updatedAt: Date.now(),
    };

    const seq = ++progressMutationSeq;
    set((s) => ({
      runtime: nextRuntime,
      lastToast: toast,
      progressByRouteId: {
        ...s.progressByRouteId,
        [routeId]: optimisticRecord,
      },
    }));

    try {
      const saved = await atlasApi.saveRouteProgress({
        routeId,
        dayKey: st.dayKey,
        completedSegmentIds,
        completedPointIds,
        activeSegmentIndex: nextRuntime.activeSegmentIndex,
      });
      set((s) => {
        if (seq !== progressMutationSeq || s.dayKey !== saved.dayKey) return s;
        return {
          progressByRouteId: {
            ...s.progressByRouteId,
            [routeId]: saved,
          },
        };
      });
    } catch {
      // keep optimistic state
    }

    return {
      completedPointId: chosen.id,
      completedSegmentId,
      toast,
    };
  },

  resetRouteProgress: async (routeId = null) => {
    const st = get();
    const targetDayKey = st.dayKey;
    progressMutationSeq += 1;

    await atlasApi.resetRouteProgress(routeId ?? null, targetDayKey);

    set((s) => {
      const nextProgress = { ...s.progressByRouteId };
      if (routeId) {
        delete nextProgress[routeId];
      } else {
        for (const k of Object.keys(nextProgress)) {
          delete nextProgress[k];
        }
      }

      const activeId = s.selectedRouteId;
      const shouldResetRuntime = Boolean(activeId && (!routeId || routeId === activeId));
      const activeDetail = activeId ? s.detailsById[activeId] : undefined;

      return {
        progressByRouteId: nextProgress,
        runtime:
          shouldResetRuntime && activeDetail
            ? createInitialRouteRuntimeState(activeDetail, new Set(), 0)
            : s.runtime,
        lastToast: routeId ? '已重置当前路线今日进度' : '已重置全部路线今日进度',
      };
    });
  },

  refreshProgressForAccount: async () => {
    const seqAtStart = progressMutationSeq;
    const currentDayKey = getGameDayKeyBeijing04();
    try {
      const records = await atlasApi.getRouteProgress(currentDayKey);
      if (seqAtStart !== progressMutationSeq) return;
      const progressByRouteId = indexProgressRecords(records);

      set((s) => {
        const activeId = s.selectedRouteId;
        const activeDetail = activeId ? s.detailsById[activeId] : undefined;
        return {
          dayKey: currentDayKey,
          progressByRouteId,
          runtime: activeDetail
            ? buildRuntimeForRoute(activeDetail, progressByRouteId[activeId!])
            : s.runtime,
        };
      });
    } catch {
      // ignore transient IPC error
    }
  },

  applyTelemetry: (telemetry, dataset = null, nowMs = Date.now()) => {
    const hasValidTelemetryPos =
      telemetry.isFresh &&
      typeof telemetry.x === 'number' &&
      Number.isFinite(telemetry.x) &&
      typeof telemetry.y === 'number' &&
      Number.isFinite(telemetry.y);
    const telemetryMapId = telemetry.mapId ?? null;
    const prevPlayerPos: readonly [number, number] | null =
      hasValidTelemetryPos &&
      lastTelemetryPos !== null &&
      lastTelemetryPos.mapId === telemetryMapId
        ? [lastTelemetryPos.x, lastTelemetryPos.y]
        : null;
    const commitTelemetryPos = () => {
      if (hasValidTelemetryPos) {
        lastTelemetryPos = {
          mapId: telemetryMapId,
          x: telemetry.x as number,
          y: telemetry.y as number,
        };
      }
    };

    let st = get();
    const currentDayKey = getGameDayKeyBeijing04(nowMs);
    let rolledOverDay = false;

    // Automatic Beijing 04:00 daily rollover check
    if (currentDayKey !== st.dayKey) {
      rolledOverDay = true;
      const activeDetail = st.selectedRouteId ? st.detailsById[st.selectedRouteId] : undefined;
      set({
        dayKey: currentDayKey,
        progressByRouteId: {},
        runtime: activeDetail
          ? createInitialRouteRuntimeState(activeDetail, new Set(), 0)
          : null,
        lastToast: '已跨过每日 04:00 刷新，路线进度已自动重置',
      });
      void get().refreshProgressForAccount();
      st = get();
    }

    const routeId = st.selectedRouteId;
    if (!routeId) {
      commitTelemetryPos();
      return {
        toast: rolledOverDay ? st.lastToast : null,
        completedSegmentId: null,
        completedPointId: null,
        snappedToSegmentIndex: null,
        rolledOverDay,
      };
    }

    const detail = st.detailsById[routeId];
    if (!detail) {
      commitTelemetryPos();
      return {
        toast: rolledOverDay ? st.lastToast : null,
        completedSegmentId: null,
        completedPointId: null,
        snappedToSegmentIndex: null,
        rolledOverDay,
      };
    }

    const prevRec = st.progressByRouteId[routeId];
    const completedSegSet = new Set(prevRec?.completedSegmentIds ?? []);
    const completedPtSet = new Set(prevRec?.completedPointIds ?? []);
    const prevRuntime = st.runtime ?? buildRuntimeForRoute(detail, prevRec);

    const step = evaluateRouteGuidanceStep({
      route: detail,
      completedSegmentIds: completedSegSet,
      completedPointIds: completedPtSet,
      prev: prevRuntime,
      telemetry,
      eggAutoCompleteOnPass: st.eggAutoCompleteOnPass,
      dataset,
      prevPlayerPos,
    });
    commitTelemetryPos();

    const progressChanged =
      step.newlyCompletedSegmentId !== null ||
      step.newlyCompletedPointId !== null ||
      step.snappedToSegmentIndex !== null;

    if (progressChanged) {
      if (step.newlyCompletedSegmentId) {
        completedSegSet.add(step.newlyCompletedSegmentId);
        const doneSeg = detail.segments.find((seg) => seg.id === step.newlyCompletedSegmentId);
        if (doneSeg?.targetPointIds) {
          for (const pid of doneSeg.targetPointIds) {
            completedPtSet.add(pid);
          }
        }
      }
      if (step.newlyCompletedPointId) completedPtSet.add(step.newlyCompletedPointId);

      const completedSegmentIds = Array.from(completedSegSet);
      const completedPointIds = Array.from(completedPtSet);
      const optimisticRecord: RouteProgressRecord = {
        accountHash: prevRec?.accountHash ?? 'local',
        routeId,
        dayKey: currentDayKey,
        completedSegmentIds,
        completedPointIds,
        activeSegmentIndex: step.next.activeSegmentIndex,
        updatedAt: nowMs,
      };

      const seq = ++progressMutationSeq;
      set((s) => ({
        runtime: step.next,
        lastToast: step.toast ?? s.lastToast,
        progressByRouteId: {
          ...s.progressByRouteId,
          [routeId]: optimisticRecord,
        },
      }));

      void atlasApi
        .saveRouteProgress({
          routeId,
          dayKey: currentDayKey,
          completedSegmentIds,
          completedPointIds,
          activeSegmentIndex: step.next.activeSegmentIndex,
        })
        .then((saved) => {
          set((s) => {
            if (seq !== progressMutationSeq || s.dayKey !== saved.dayKey) return s;
            return {
              progressByRouteId: {
                ...s.progressByRouteId,
                [routeId]: saved,
              },
            };
          });
        })
        .catch(() => {
          // keep optimistic state
        });
    } else if (
      st.runtime === null ||
      step.toast !== null ||
      !isRouteRuntimeEffectivelyUnchanged(prevRuntime, step.next)
    ) {
      set((s) => ({
        runtime: step.next,
        lastToast: step.toast ?? s.lastToast,
      }));
    }

    return {
      toast: step.toast ?? (rolledOverDay ? st.lastToast : null),
      completedSegmentId: step.newlyCompletedSegmentId,
      completedPointId: step.newlyCompletedPointId,
      snappedToSegmentIndex: step.snappedToSegmentIndex,
      rolledOverDay,
    };
  },
}));
