import React, { useMemo, useState } from 'react';
import {
  Compass,
  Lock,
  Maximize2,
  Minus,
  PanelLeft,
  Plus,
  RefreshCw,
  Route,
  Search,
  Sparkles,
  Star,
  Wind,
  X,
} from 'lucide-react';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import {
  ALL_ENCOUNTER_KINDS,
  OVERLAY_MAX_ZOOM,
  OVERLAY_MIN_ZOOM,
} from '@/lib/overlayPayload';
import {
  ENCOUNTER_META,
  ROUTE_CATEGORY_META,
  type OverlayAction,
  type OverlayChipoQuickItem,
  type OverlayHudPayload,
  type PortraitRect,
} from '@/types/atlas';

export type ChosenOverlayFunc = 'none' | 'explore' | 'chipo' | 'route';

const CHIPO_SPRITE_COLUMNS = 12;

export function getChipoPortraitStyle(
  portrait: PortraitRect,
  sheetUrl: string,
  displaySize: number,
): React.CSSProperties {
  const cellW = portrait.w > 0 ? portrait.w : 80;
  const scale = displaySize / cellW;
  return {
    width: `${displaySize}px`,
    height: `${displaySize}px`,
    backgroundImage: `url(${sheetUrl})`,
    backgroundPosition: `-${portrait.x * scale}px -${portrait.y * scale}px`,
    backgroundSize: `${CHIPO_SPRITE_COLUMNS * cellW * scale}px auto`,
    backgroundRepeat: 'no-repeat',
  };
}

export interface OverlayActionPanelsProps {
  open: boolean;
  chosenFunc: ChosenOverlayFunc;
  hud: OverlayHudPayload;
  zoom: number;
  onClose: () => void;
  onChooseFunc: (func: 'explore' | 'chipo' | 'route') => void;
  onAction: (action: OverlayAction) => void;
  onZoomChange: (nextZoom: number) => void;
  onLockPassThrough: () => void;
}

function getChipoStarbondBadge(item: OverlayChipoQuickItem): { text: string; cls: string } {
  if (item.goal === 0) {
    return {
      text: '无奖',
      cls: 'bg-slate-800/80 text-slate-400 border-slate-700/60',
    };
  }
  if (item.remaining === 0) {
    return {
      text: '已满',
      cls: 'bg-emerald-500/15 text-emerald-300 border-emerald-500/35',
    };
  }
  if (item.remaining != null && item.remaining > 0) {
    return {
      text: `剩 ${item.remaining} 次`,
      cls: 'bg-amber-500/15 text-amber-200 border-amber-400/35',
    };
  }
  return {
    text: '待核',
    cls: 'bg-slate-800/80 text-slate-400 border-slate-700/60',
  };
}

const OverlayActionPanelsImpl: React.FC<OverlayActionPanelsProps> = ({
  open,
  chosenFunc,
  hud,
  zoom,
  onClose,
  onChooseFunc,
  onAction,
  onZoomChange,
  onLockPassThrough,
}) => {
  const [query, setQuery] = useState('');
  const [currentMapOnly, setCurrentMapOnly] = useState(true);
  const [pendingOnly, setPendingOnly] = useState(false);

  const activeTab: 'explore' | 'chipo' | 'route' =
    chosenFunc !== 'none'
      ? chosenFunc
      : hud.mode === 'route'
        ? 'route'
        : hud.mode === 'chipo'
          ? 'chipo'
          : 'explore';

  const routeQuickList = hud.routeQuickList ?? [];
  const rawToggleHotkey = hud.toggleHotkeyLabel;
  const toggleHotkeyDisplay =
    rawToggleHotkey == null
      ? 'Alt+M'
      : isHotkeyEnabled(rawToggleHotkey)
        ? formatHotkeyDisplay(rawToggleHotkey)
        : null;

  const enabledSet = useMemo(() => new Set(hud.enabledKinds), [hud.enabledKinds]);

  const filteredChipos = useMemo(() => {
    const q = query.trim().toLowerCase().replace(/^no\.?/i, '').replace(/^#/, '');
    return hud.chipoQuickList.filter((item) => {
      if (currentMapOnly && !item.hasSpawnsInCurrentMap) return false;
      if (pendingOnly && !(item.goal > 0 && item.remaining != null && item.remaining > 0)) {
        return false;
      }
      if (q.length > 0) {
        const matchName = item.name.toLowerCase().includes(q);
        const matchNum = item.number.toLowerCase().includes(q);
        if (!matchName && !matchNum) return false;
      }
      return true;
    });
  }, [hud.chipoQuickList, query, currentMapOnly, pendingOnly]);

  if (!open) return null;

  const stepZoom = (delta: number) => {
    const next = Math.max(
      OVERLAY_MIN_ZOOM,
      Math.min(OVERLAY_MAX_ZOOM, Number((zoom + delta).toFixed(2))),
    );
    if (Math.abs(next - zoom) > 0.001) {
      onZoomChange(next);
    }
  };

  return (
    <div
      onMouseDown={(e) => e.stopPropagation()}
      onWheel={(e) => e.stopPropagation()}
      className="absolute inset-x-0 top-0 z-30 rounded-2xl bg-[#0b1220]/96 border border-sky-400/45 shadow-[0_14px_34px_rgba(2,6,23,0.82)] p-2 flex flex-col gap-1.5 max-h-[218px] overflow-hidden text-slate-100"
    >
      {/* Top Row: Primary Function Selector (selecting replaces the top-bar button label!) */}
      <div className="flex items-center gap-1 shrink-0">
        <button
          type="button"
          onClick={() => {
            onChooseFunc('explore');
            onAction({ type: 'switch_explore' });
          }}
          className={`flex-1 h-7 rounded-lg border px-1.5 text-[11px] font-semibold flex items-center justify-center gap-1 transition cursor-pointer ${
            activeTab === 'explore'
              ? 'bg-sky-500/25 border-sky-400/65 text-sky-100 shadow-[0_0_10px_rgba(56,189,248,0.18)]'
              : 'bg-slate-900/75 border-slate-700/70 text-slate-300 hover:text-white hover:border-sky-400/40'
          }`}
        >
          <Compass className="w-3.5 h-3.5 shrink-0 text-sky-300" />
          <span>奇遇</span>
        </button>

        <button
          type="button"
          onClick={() => {
            onChooseFunc('chipo');
            if (hud.mode !== 'chipo') {
              const fallbackId = hud.chipoSpeciesId ?? hud.chipoQuickList[0]?.id ?? null;
              if (fallbackId) {
                onAction({ type: 'select_chipo', speciesId: fallbackId });
                onClose();
              }
            }
          }}
          className={`flex-1 h-7 rounded-lg border px-1.5 text-[11px] font-semibold flex items-center justify-center gap-1 transition cursor-pointer ${
            activeTab === 'chipo'
              ? 'bg-amber-500/25 border-amber-400/65 text-amber-100 shadow-[0_0_10px_rgba(245,158,11,0.18)]'
              : 'bg-slate-900/75 border-slate-700/70 text-slate-300 hover:text-white hover:border-amber-400/40'
          }`}
        >
          <Sparkles className="w-3.5 h-3.5 shrink-0 text-amber-300" />
          <span>奇波</span>
        </button>

        <button
          type="button"
          onClick={() => {
            onChooseFunc('route');
            if (hud.mode !== 'route') {
              const currentMapRoute = routeQuickList.find((r) => r.mapId === hud.mapId);
              const fallbackRouteId =
                hud.activeRoute?.routeId ?? currentMapRoute?.id ?? routeQuickList[0]?.id ?? null;
              if (fallbackRouteId) {
                onAction({ type: 'select_route', routeId: fallbackRouteId });
              } else {
                onAction({ type: 'switch_route' });
              }
              onClose();
            }
          }}
          className={`flex-1 h-7 rounded-lg border px-1.5 text-[11px] font-semibold flex items-center justify-center gap-1 transition cursor-pointer ${
            activeTab === 'route'
              ? 'bg-cyan-500/25 border-cyan-400/65 text-cyan-100 shadow-[0_0_10px_rgba(34,211,238,0.2)]'
              : 'bg-slate-900/75 border-slate-700/70 text-slate-300 hover:text-white hover:border-cyan-400/40'
          }`}
        >
          <Route className="w-3.5 h-3.5 shrink-0 text-cyan-300" />
          <span>路线</span>
        </button>

        <button
          type="button"
          onClick={onClose}
          title="收起功能面板"
          className="w-7 h-7 rounded-lg bg-slate-900/75 hover:bg-slate-800 border border-slate-700/70 text-slate-400 hover:text-white flex items-center justify-center shrink-0 transition cursor-pointer"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Middle Sub-Section: Explore Filters OR Chipo Quick-Picker OR Route Quick-Picker */}
      {activeTab === 'explore' ? (
        <div className="flex flex-col gap-1.5 shrink-0">
          <div className="grid grid-cols-3 gap-1">
            {ALL_ENCOUNTER_KINDS.map((kind) => {
              const meta = ENCOUNTER_META[kind];
              const active = enabledSet.has(kind);
              return (
                <button
                  key={kind}
                  type="button"
                  onClick={() => onAction({ type: 'toggle_encounter_kind', kind })}
                  style={
                    active
                      ? {
                          borderColor: `${meta.color}99`,
                          backgroundColor: `${meta.color}24`,
                        }
                      : undefined
                  }
                  className={`h-[26px] rounded-lg border px-2 text-[11px] font-medium flex items-center justify-center gap-1.5 transition cursor-pointer ${
                    active
                      ? 'text-white shadow-sm'
                      : 'bg-slate-900/70 border-slate-800 text-slate-400 hover:text-slate-200 hover:border-slate-700'
                  }`}
                >
                  <span
                    className="w-2 h-2 rounded-full shrink-0"
                    style={{
                      backgroundColor: active ? meta.color : '#475569',
                      boxShadow: active ? `0 0 6px ${meta.color}` : 'none',
                    }}
                  />
                  <span>{meta.shortLabel}</span>
                </button>
              );
            })}
          </div>

          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              onClick={() => onAction({ type: 'toggle_only_aerial' })}
              className={`h-6 px-2.5 rounded-full border text-[10.5px] font-medium flex items-center gap-1 transition cursor-pointer ${
                hud.onlyAerial
                  ? 'bg-sky-500/25 border-sky-400/60 text-sky-100'
                  : 'bg-slate-900/75 border-slate-700/70 text-slate-300 hover:text-white'
              }`}
            >
              <Wind className="w-3 h-3 text-sky-400 shrink-0" />
              <span>仅空中</span>
            </button>

            <span className="text-[10px] text-slate-400 tabular-nums">
              已启用 {hud.enabledKinds.length}/{ALL_ENCOUNTER_KINDS.length} 类奇遇
            </span>
          </div>
        </div>
      ) : activeTab === 'route' ? (
        <div className="flex flex-col gap-1 min-h-0 flex-1">
          {routeQuickList.length > 0 ? (
            <div className="max-h-[104px] min-h-[60px] overflow-y-auto flex flex-col gap-1 pr-0.5">
              {routeQuickList.map((item) => {
                const isSelected = item.id === hud.activeRoute?.routeId;
                const catMeta = ROUTE_CATEGORY_META[item.category];
                const isDone = item.segmentCount > 0 && item.completedCount >= item.segmentCount;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => {
                      onChooseFunc('route');
                      onAction({ type: 'select_route', routeId: item.id });
                      onClose();
                    }}
                    className={`w-full px-2 py-1.5 rounded-lg border flex items-center gap-1.5 text-left transition shrink-0 cursor-pointer ${
                      isSelected
                        ? 'bg-cyan-500/20 border-cyan-400/65 text-cyan-100'
                        : 'bg-slate-900/70 hover:bg-slate-800/85 border-slate-800/90 text-slate-100'
                    }`}
                  >
                    <span
                      className="px-1.5 py-0.5 rounded text-[9px] font-semibold leading-none shrink-0"
                      style={{
                        backgroundColor: catMeta.bgColor,
                        border: `1px solid ${catMeta.borderColor}`,
                        color: catMeta.color,
                      }}
                    >
                      {catMeta.label}
                    </span>
                    <span className="text-[11px] font-semibold truncate flex-1">{item.name}</span>
                    <span
                      className={`px-1.5 py-0.5 rounded border text-[9.5px] leading-none font-medium tabular-nums shrink-0 ${
                        isDone
                          ? 'bg-emerald-500/15 border-emerald-500/35 text-emerald-300'
                          : isSelected
                            ? 'bg-cyan-500/15 border-cyan-400/40 text-cyan-200'
                            : 'bg-slate-800/80 border-slate-700/60 text-slate-300'
                      }`}
                    >
                      {item.completedCount}/{item.segmentCount} 段
                    </span>
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="h-[72px] rounded-lg bg-slate-900/60 border border-slate-800/80 flex items-center justify-center text-[10.5px] text-slate-400">
              暂无可用内置路线
            </div>
          )}
        </div>
      ) : (
        <div className="flex flex-col gap-1 min-h-0 flex-1">
          {/* Compact Search & Filter Row */}
          <div className="flex items-center gap-1 shrink-0">
            <div className="relative flex-1 min-w-0">
              <Search className="w-3 h-3 text-slate-400 absolute left-2 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="搜奇波名/编号…"
                className="w-full h-6 pl-6 pr-5 rounded-md bg-slate-900/85 border border-slate-700/75 focus:border-amber-400/60 focus:outline-none text-[10.5px] text-slate-100 placeholder:text-slate-500"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => setQuery('')}
                  className="absolute right-1.5 top-1/2 -translate-y-1/2 text-slate-400 hover:text-slate-200 cursor-pointer"
                >
                  <X className="w-2.5 h-2.5" />
                </button>
              )}
            </div>

            <button
              type="button"
              onClick={() => setCurrentMapOnly((v) => !v)}
              className={`h-6 px-1.5 rounded-md border text-[10px] font-medium shrink-0 transition cursor-pointer ${
                currentMapOnly
                  ? 'bg-sky-500/20 border-sky-400/55 text-sky-200'
                  : 'bg-slate-900/75 border-slate-700/70 text-slate-400 hover:text-slate-200'
              }`}
            >
              当前地图
            </button>

            <button
              type="button"
              onClick={() => setPendingOnly((v) => !v)}
              className={`h-6 px-1.5 rounded-md border text-[10px] font-medium shrink-0 transition cursor-pointer ${
                pendingOnly
                  ? 'bg-amber-500/20 border-amber-400/55 text-amber-200'
                  : 'bg-slate-900/75 border-slate-700/70 text-slate-400 hover:text-slate-200'
              }`}
            >
              待刷星结
            </button>
          </div>

          {/* Scrollable Chipo Quick List */}
          {filteredChipos.length > 0 ? (
            <div className="max-h-[76px] min-h-[60px] overflow-y-auto flex flex-col gap-1 pr-0.5">
              {filteredChipos.map((item) => {
                const isSelected = item.id === hud.chipoSpeciesId;
                const badge = getChipoStarbondBadge(item);
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => {
                      onChooseFunc('chipo');
                      onAction({ type: 'select_chipo', speciesId: item.id });
                      onClose();
                    }}
                    className={`w-full px-1.5 py-1 rounded-lg border flex items-center gap-2 text-left transition shrink-0 cursor-pointer ${
                      isSelected
                        ? 'bg-amber-500/20 border-amber-400/60 text-amber-100'
                        : 'bg-slate-900/70 hover:bg-slate-800/85 border-slate-800/90 text-slate-100'
                    }`}
                  >
                    <div className="w-7 h-7 rounded-md overflow-hidden shrink-0 bg-slate-950/90 border border-slate-700/65 flex items-center justify-center">
                      {item.portrait && hud.chipoPortraitSheet ? (
                        <div
                          style={getChipoPortraitStyle(item.portrait, hud.chipoPortraitSheet, 28)}
                        />
                      ) : (
                        <Sparkles className="w-3.5 h-3.5 text-amber-400/70" />
                      )}
                    </div>

                    <div className="min-w-0 flex-1 flex items-center gap-1">
                      <span className="text-[11px] font-semibold truncate">{item.name}</span>
                      {item.isFavorite && (
                        <Star className="w-2.5 h-2.5 text-amber-400 fill-amber-400 shrink-0" />
                      )}
                      <span className="text-[9.5px] font-mono text-slate-400 shrink-0">
                        #{item.number}
                      </span>
                    </div>

                    <span
                      className={`px-1.5 py-0.5 rounded border text-[9.5px] leading-none font-medium tabular-nums shrink-0 ${badge.cls}`}
                    >
                      {badge.text}
                    </span>
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="h-[72px] rounded-lg bg-slate-900/60 border border-slate-800/80 flex flex-col items-center justify-center gap-1 text-[10.5px] text-slate-400">
              <span>当前筛选暂无匹配奇波</span>
              <div className="flex items-center gap-1.5">
                {currentMapOnly && (
                  <button
                    type="button"
                    onClick={() => setCurrentMapOnly(false)}
                    className="px-2 py-0.5 rounded bg-sky-500/20 border border-sky-400/40 text-sky-200 text-[10px] cursor-pointer"
                  >
                    查看全部图鉴
                  </button>
                )}
                {(pendingOnly || query) && (
                  <button
                    type="button"
                    onClick={() => {
                      setPendingOnly(false);
                      setQuery('');
                    }}
                    className="px-2 py-0.5 rounded bg-slate-800 border border-slate-700 text-slate-200 text-[10px] cursor-pointer"
                  >
                    清除筛选
                  </button>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Bottom Compact Utility Strip */}
      <div className="shrink-0 pt-1.5 border-t border-slate-800/85 flex flex-col gap-1">
        <div className="grid grid-cols-4 gap-1">
          <button
            type="button"
            onClick={() => {
              onAction({ type: 'start_read_account' });
              onClose();
            }}
            title="读取账号信息与主线"
            className="h-6 rounded-md bg-slate-900/80 hover:bg-slate-800 border border-slate-700/70 text-[10px] font-medium text-slate-200 flex items-center justify-center gap-1 transition cursor-pointer"
          >
            <RefreshCw className="w-2.5 h-2.5 text-teal-400 shrink-0" />
            <span>读账号</span>
          </button>

          <button
            type="button"
            onClick={() => {
              onAction({ type: 'toggle_main_window' });
              onClose();
            }}
            title={
              toggleHotkeyDisplay
                ? `展开或收起大地图 (${toggleHotkeyDisplay})`
                : '展开或收起大地图'
            }
            className="h-6 rounded-md bg-slate-900/80 hover:bg-slate-800 border border-slate-700/70 text-[10px] font-medium text-slate-200 flex items-center justify-center gap-1 transition cursor-pointer"
          >
            <Maximize2 className="w-2.5 h-2.5 text-sky-300 shrink-0" />
            <span>大地图</span>
          </button>

          <button
            type="button"
            onClick={() => {
              onAction({ type: 'switch_desktop_mode', mode: 'snap_dock' });
              onClose();
            }}
            title="切回 L 型停靠工作台"
            className="h-6 rounded-md bg-slate-900/80 hover:bg-slate-800 border border-slate-700/70 text-[10px] font-medium text-slate-200 flex items-center justify-center gap-1 transition cursor-pointer"
          >
            <PanelLeft className="w-2.5 h-2.5 text-indigo-300 shrink-0" />
            <span>L停靠</span>
          </button>

          <button
            type="button"
            onClick={() => {
              onLockPassThrough();
              onClose();
            }}
            title={
              toggleHotkeyDisplay
                ? `锁定鼠标穿透（游戏操作不遮挡，${toggleHotkeyDisplay} 呼出主窗恢复）`
                : '锁定鼠标穿透（游戏操作不遮挡，点击主窗恢复）'
            }
            className="h-6 rounded-md bg-amber-500/15 hover:bg-amber-500/25 border border-amber-400/45 text-[10px] font-medium text-amber-200 flex items-center justify-center gap-1 transition cursor-pointer"
          >
            <Lock className="w-2.5 h-2.5 text-amber-400 shrink-0" />
            <span>穿透锁</span>
          </button>
        </div>

        <div className="flex items-center justify-between gap-2 text-[10px]">
          <div className="flex items-center gap-1">
            <span className="text-slate-400">缩放</span>
            <button
              type="button"
              disabled={zoom <= OVERLAY_MIN_ZOOM + 0.005}
              onClick={() => stepZoom(-0.1)}
              title="缩小悬浮地图"
              className="w-5 h-5 rounded bg-slate-900/80 hover:bg-slate-800 disabled:opacity-35 border border-slate-700/70 flex items-center justify-center text-slate-200 cursor-pointer"
            >
              <Minus className="w-2.5 h-2.5" />
            </button>
            <span className="min-w-[34px] text-center font-mono text-sky-200 tabular-nums">
              {Math.round(zoom * 100)}%
            </span>
            <button
              type="button"
              disabled={zoom >= OVERLAY_MAX_ZOOM - 0.005}
              onClick={() => stepZoom(0.1)}
              title="放大悬浮地图"
              className="w-5 h-5 rounded bg-slate-900/80 hover:bg-slate-800 disabled:opacity-35 border border-slate-700/70 flex items-center justify-center text-slate-200 cursor-pointer"
            >
              <Plus className="w-2.5 h-2.5" />
            </button>
          </div>

          <span className="font-mono text-[9.5px] text-slate-400">
            {toggleHotkeyDisplay ? `${toggleHotkeyDisplay} 切大地图` : '已禁用切换热键'}
          </span>
        </div>
      </div>
    </div>
  );
};

export const OverlayActionPanels = React.memo(OverlayActionPanelsImpl);
