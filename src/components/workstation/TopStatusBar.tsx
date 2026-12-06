import React, { useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  History,
  Keyboard,
  Link2,
  LocateFixed,
  Lock,
  MapPin,
  Maximize2,
  Minus,
  Monitor,
  Moon,
  PanelLeft,
  Pause,
  PictureInPicture2,
  Play,
  Radio,
  ShieldAlert,
  Sparkles,
  Sun,
  Trash2,
  Unlock,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { isTauriRuntime } from '@/lib/ipc';
import { findAreaById, useAtlasStore } from '@/stores/atlasStore';
import { useShinyStore } from '@/stores/shinyStore';
import {
  formatShinyLocationSummary,
  SHINY_CHANNEL_LABELS,
  type DesktopMode,
  type ResolutionTier,
  type ShinyHistoryEntry,
} from '@/types/atlas';

function formatShinyTimestamp(ms: number): string {
  const d = new Date(ms);
  const hh = String(d.getHours()).padStart(2, '0');
  const mm = String(d.getMinutes()).padStart(2, '0');
  const ss = String(d.getSeconds()).padStart(2, '0');
  return `${hh}:${mm}:${ss}`;
}

const RESOLUTION_TIER_LABELS: Record<ResolutionTier, string> = {
  compact720: '720p 自适应',
  standard1080: '1080p 标准',
  high_res: '高分标准',
};

function formatConnectedStatusTooltip(
  clientWidth: number | null,
  clientHeight: number | null,
  resolutionTier: ResolutionTier | null,
): string {
  const base = '点击立即重新校准小地图定位并回到角色位置（不会离开当前页）';
  if (
    clientWidth == null ||
    clientHeight == null ||
    clientWidth <= 0 ||
    clientHeight <= 0
  ) {
    return base;
  }
  const tierLabel = resolutionTier
    ? RESOLUTION_TIER_LABELS[resolutionTier]
    : undefined;
  const resolutionInfo = tierLabel
    ? `当前画面 ${clientWidth}×${clientHeight} · ${tierLabel}`
    : `当前画面 ${clientWidth}×${clientHeight}`;
  return `${base}\n${resolutionInfo}`;
}

const TopStatusBarImpl: React.FC = () => {
  const maps = useAtlasStore((s) => s.maps);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const loadMap = useAtlasStore((s) => s.loadMap);
  const dataset = useAtlasStore((s) => s.dataset);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const setSelectedAreaMode = useAtlasStore((s) => s.setSelectedAreaMode);
  const activeAreaId = useAtlasStore((s) => s.activeAreaId);
  const connected = useAtlasStore((s) => s.telemetry.connected);
  const isFresh = useAtlasStore((s) => s.telemetry.isFresh);
  const trackingActive = useAtlasStore((s) => s.telemetry.trackingActive);
  const statusText = useAtlasStore((s) => s.telemetry.statusText);
  const clientWidth = useAtlasStore((s) => s.telemetry.clientWidth ?? null);
  const clientHeight = useAtlasStore((s) => s.telemetry.clientHeight ?? null);
  const resolutionTier = useAtlasStore((s) => s.telemetry.resolutionTier ?? null);
  const theme = useAtlasStore((s) => s.theme);
  const toggleTheme = useAtlasStore((s) => s.toggleTheme);
  const desktopMode = useAtlasStore((s) => s.desktopMode);
  const setDesktopMode = useAtlasStore((s) => s.setDesktopMode);
  const overlayInteractive = useAtlasStore((s) => s.overlayInteractive);
  const toggleOverlayInteractive = useAtlasStore((s) => s.toggleOverlayInteractive);
  const connectGame = useAtlasStore((s) => s.connectGame);
  const locatePlayerNow = useAtlasStore((s) => s.locatePlayerNow);
  const toggleTracking = useAtlasStore((s) => s.toggleTracking);
  const elevation = useAtlasStore((s) => s.elevation);
  const relaunchAsAdmin = useAtlasStore((s) => s.relaunchAsAdmin);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const toggleHotkey = useAtlasStore((s) => s.toggleHotkey);
  const openHotkeyModal = useAtlasStore((s) => s.openHotkeyModal);

  const shinyRadarEnabled = useShinyStore((s) => s.radarEnabled);
  const world3dPrecheckMode = useShinyStore((s) => s.world3dPrecheckMode);
  const shinySoundEnabled = useShinyStore((s) => s.soundEnabled);
  const hasActiveShiny = useShinyStore((s) => Boolean(s.activeSighting?.active));
  const shinyHistory = useShinyStore((s) => s.history);
  const toggleShinyRadar = useShinyStore((s) => s.toggleRadarEnabled);
  const toggleShinySound = useShinyStore((s) => s.toggleSoundEnabled);
  const clearShinyHistory = useShinyStore((s) => s.clearHistory);

  const [historyOpen, setHistoryOpen] = useState(false);
  const [popoverPos, setPopoverPos] = useState<{ top: number; right: number }>({
    top: 44,
    right: 12,
  });
  const historyBtnRef = useRef<HTMLButtonElement | null>(null);
  const historyPopoverRef = useRef<HTMLDivElement | null>(null);

  const openOrToggleHistory = () => {
    setHistoryOpen((prev) => {
      const next = !prev;
      if (next && historyBtnRef.current) {
        const rect = historyBtnRef.current.getBoundingClientRect();
        setPopoverPos({
          top: Math.round(rect.bottom + 6),
          right: Math.max(8, Math.round(window.innerWidth - rect.right)),
        });
      }
      return next;
    });
  };

  useEffect(() => {
    if (!historyOpen) return;
    const handleMouseDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (
        (historyBtnRef.current && target && historyBtnRef.current.contains(target)) ||
        (historyPopoverRef.current && target && historyPopoverRef.current.contains(target))
      ) {
        return;
      }
      setHistoryOpen(false);
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setHistoryOpen(false);
    };
    const handleResize = () => setHistoryOpen(false);
    document.addEventListener('mousedown', handleMouseDown);
    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('resize', handleResize);
    return () => {
      document.removeEventListener('mousedown', handleMouseDown);
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('resize', handleResize);
    };
  }, [historyOpen]);

  const handleJumpToShinyEntry = (entry: ShinyHistoryEntry) => {
    if (entry.worldX == null || entry.worldY == null) return;
    const wx = entry.worldX;
    const wy = entry.worldY;
    setHistoryOpen(false);
    if (entry.mapId && entry.mapId !== currentMapId) {
      void loadMap(entry.mapId, false).then(() => {
        useAtlasStore.getState().requestMapFocus(wx, wy);
      });
    } else {
      requestMapFocus(wx, wy);
    }
  };

  const activeArea = useMemo(
    () => findAreaById(dataset, activeAreaId),
    [dataset, activeAreaId],
  );

  const winAction = async (action: 'min' | 'max' | 'close') => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    if (action === 'min') await win.minimize();
    else if (action === 'max') await win.toggleMaximize();
    else await win.close();
  };

  const toggleHotkeyTip = isHotkeyEnabled(toggleHotkey)
    ? `${formatHotkeyDisplay(toggleHotkey)} 呼出大地图`
    : '已关闭大地图呼出快捷键';

  const modes: { id: DesktopMode; label: string; icon: React.ReactNode; tip: string }[] = [
    {
      id: 'snap_dock',
      label: 'L型停靠',
      icon: <PanelLeft className="w-3 h-3" />,
      tip: '经典 L 型工作台：左纯图 + 上功能区 + 右下物理镂空 16:9 游戏',
    },
    {
      id: 'standalone',
      label: '展开全图',
      icon: <Monitor className="w-3 h-3" />,
      tip: '顶部功能区 + 底部 100% 全宽大地图（适合逛全图或副屏）',
    },
    {
      id: 'overlay',
      label: '悬浮 HUD',
      icon: <PictureInPicture2 className="w-3 h-3" />,
      tip: `悬浮辅助小地图 + 指引卡，自动收起主窗（${toggleHotkeyTip}）`,
    },
  ];

  return (
    <header
      data-tauri-drag-region
      className="h-10 shrink-0 px-3 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-gradient-to-r from-sky-950/20 via-transparent to-teal-950/15 dark:from-sky-950/55 dark:to-slate-900/50 select-none"
    >
      {/* Left: Live connection status + Instant Relocate + Elevation + Map & Area pickers */}
      <div className="flex items-center gap-1.5 min-w-0 flex-1 overflow-hidden">
        <button
          onClick={() => (connected ? void locatePlayerNow(true) : void connectGame())}
          title={
            connected
              ? formatConnectedStatusTooltip(clientWidth, clientHeight, resolutionTier)
              : '点击连接《蓝色星原》并立即开启 90ms 实时定位'
          }
          className={`h-7 px-2.5 rounded-full border text-[11px] font-medium flex items-center gap-1.5 transition shrink-0 cursor-pointer ${
            isFresh
              ? 'bg-emerald-500/15 border-emerald-500/45 text-emerald-700 dark:text-emerald-300'
              : connected
                ? 'bg-sky-500/15 border-sky-500/45 text-sky-700 dark:text-sky-300'
                : 'astral-subtle hover:border-sky-500/45'
          }`}
        >
          <span
            className={`w-2 h-2 rounded-full shrink-0 ${
              isFresh
                ? 'bg-emerald-400 shadow-[0_0_8px_#34d399]'
                : connected && trackingActive
                  ? 'bg-sky-400 shadow-[0_0_8px_#38bdf8]'
                  : 'bg-slate-400 dark:bg-slate-500'
            }`}
          />
          {connected ? (
            <>
              <Radio className="w-3 h-3 shrink-0" />
              <span
                className={`truncate ${
                  elevation?.needsElevation ? 'max-w-[116px]' : 'max-w-[156px]'
                }`}
              >
                {statusText}
              </span>
            </>
          ) : (
            <>
              <Link2 className="w-3 h-3 shrink-0" />
              <span className="whitespace-nowrap">连接并定位</span>
            </>
          )}
        </button>

        {connected && (
          <>
            <button
              onClick={() => void locatePlayerNow(false)}
              title="回到角色当前位置（若未定位则自动重新识别，不离开当前图鉴/面板）"
              className="h-7 px-2 rounded-lg astral-subtle hover:border-sky-500/45 text-[11px] font-medium flex items-center gap-1 shrink-0 whitespace-nowrap cursor-pointer"
            >
              <LocateFixed className="w-3 h-3 text-sky-500 shrink-0" />
              <span>定位角色</span>
            </button>
            <button
              onClick={() => void toggleTracking()}
              title={trackingActive ? '暂停实时定位' : '恢复实时定位'}
              className="w-7 h-7 rounded-lg astral-subtle flex items-center justify-center shrink-0 cursor-pointer"
            >
              {trackingActive ? (
                <Pause className="w-3 h-3 text-[var(--text-muted)]" />
              ) : (
                <Play className="w-3 h-3 text-emerald-500" />
              )}
            </button>
          </>
        )}

        {elevation?.needsElevation && (
          <button
            onClick={() => void relaunchAsAdmin()}
            title={
              elevation.gameElevated
                ? '检测到《蓝色星原》以管理员权限运行，当前普通权限会被系统拦截（无法嵌套/抓图/扫图鉴），点击立即 UAC 提权重启'
                : '建议以管理员身份运行以正常嵌套和读取《蓝色星原》，点击立即提权重启'
            }
            className="h-7 px-2 rounded-full border border-amber-500/55 bg-amber-500/15 hover:bg-amber-500/25 text-amber-800 dark:text-amber-200 text-[11px] font-semibold flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer shadow-[0_0_10px_rgba(245,158,11,0.16)]"
          >
            <ShieldAlert className="w-3.5 h-3.5 text-amber-600 dark:text-amber-400 shrink-0" />
            <span className="hidden xl:inline">需管理员 · </span>
            <span>一键提权</span>
          </button>
        )}

        <select
          aria-label="切换大地图"
          value={currentMapId}
          onChange={(e) => void loadMap(e.target.value, false)}
          className="h-7 rounded-lg astral-input px-2 text-xs font-medium shrink-0 min-w-[82px] cursor-pointer"
        >
          {maps?.maps.map((m) => (
            <option
              key={m.id}
              value={m.id}
              className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100"
            >
              {m.name}
            </option>
          ))}
        </select>

        {dataset && dataset.areas.length > 0 && (
          <select
            aria-label="切换子区"
            value={String(selectedAreaMode)}
            onChange={(e) => {
              const v = e.target.value;
              setSelectedAreaMode(v === 'follow' || v === 'all' ? v : Number(v));
            }}
            className="h-7 rounded-lg astral-input px-2 text-xs min-w-0 max-w-[148px] cursor-pointer"
          >
            <option
              value="follow"
              className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100"
            >
              {activeArea && selectedAreaMode === 'follow'
                ? `跟随子区：${activeArea.name}`
                : '跟随所在子区'}
            </option>
            <option
              value="all"
              className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100"
            >
              本图全部子区
            </option>
            {dataset.areas.map((a) => (
              <option
                key={a.id}
                value={String(a.id)}
                className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100"
              >
                {a.name}
              </option>
            ))}
          </select>
        )}
      </div>

      {/* Right: Shiny Radar Controls + Desktop Mode Switcher + Theme + Window Buttons */}
      <div className="flex items-center gap-1.5 shrink-0">
        {/* Compact Shiny Chipo Radar Group */}
        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={() => void toggleShinyRadar()}
            title={
              (world3dPrecheckMode === 'always_3d'
                ? '星彩雷达（全时 3D 预扫版 · 支持 3D 先看到）：常态 3D 约 ~2.3% 单核 CPU（~23.4ms/s，0 MB/s 堆抖动，较 v3.2.1 省 65% 耗时）；点击开关'
                : '星彩雷达（省电按需 3D 版 · 小地图先触发 3D）：常态 3D 0% CPU / 0 MB，较全时 3D 预扫版再省 ~2.3% 单核 CPU（~23.4ms/s），较 v3.2.1 省 ~6.6% 单核 CPU + 42.4 MB/s 堆抖动；点击开关') +
              (shinyRadarEnabled ? '（当前已开启）' : '（当前已关闭）')
            }
            className={`h-7 px-2 rounded-full border text-[11px] font-medium flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer ${
              shinyRadarEnabled
                ? hasActiveShiny
                  ? 'bg-gradient-to-r from-violet-500/25 via-fuchsia-500/25 to-amber-500/25 border-fuchsia-400/70 text-violet-900 dark:text-amber-100 shadow-[0_0_12px_rgba(232,121,249,0.35)]'
                  : 'bg-gradient-to-r from-violet-500/15 via-fuchsia-500/12 to-amber-500/15 border-violet-500/45 dark:border-fuchsia-400/45 text-violet-800 dark:text-amber-200 hover:border-fuchsia-400/70'
                : 'astral-subtle text-[var(--text-muted)]'
            }`}
          >
            <Sparkles
              className={`w-3 h-3 shrink-0 ${
                shinyRadarEnabled
                  ? hasActiveShiny
                    ? 'text-amber-400'
                    : 'text-violet-500 dark:text-amber-300'
                  : 'text-slate-400 dark:text-slate-500'
              }`}
            />
            <span>星彩雷达</span>
            {shinyRadarEnabled && hasActiveShiny && (
              <span className="w-1.5 h-1.5 rounded-full bg-amber-400 shadow-[0_0_6px_#fbbf24] shrink-0" />
            )}
          </button>

          <button
            type="button"
            onClick={() => toggleShinySound()}
            title={
              shinySoundEnabled
                ? '星彩音效：指引时发声（点击静音）'
                : '星彩音效：静音（点击开启指引时发声）'
            }
            aria-label={
              shinySoundEnabled
                ? '星彩音效：指引时发声（点击静音）'
                : '星彩音效：静音（点击开启指引时发声）'
            }
            className={`w-7 h-7 rounded-lg border flex items-center justify-center transition shrink-0 cursor-pointer ${
              shinySoundEnabled
                ? 'bg-amber-500/15 border-amber-500/45 text-amber-700 dark:text-amber-300 hover:bg-amber-500/25'
                : 'astral-subtle text-[var(--text-muted)]'
            }`}
          >
            {shinySoundEnabled ? (
              <Volume2 className="w-3.5 h-3.5" />
            ) : (
              <VolumeX className="w-3.5 h-3.5" />
            )}
          </button>

          <button
            ref={historyBtnRef}
            type="button"
            onClick={openOrToggleHistory}
            title={`星彩发现记录（本会话 ${shinyHistory.length} 条；非指引模式也会静默记录）`}
            className={`h-7 px-2 rounded-lg border text-[11px] font-medium flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer ${
              historyOpen
                ? 'bg-violet-500/20 border-violet-500/55 text-violet-800 dark:text-violet-200'
                : shinyHistory.length > 0
                  ? 'astral-subtle border-violet-500/35 text-[var(--text-primary)] hover:border-violet-400/60'
                  : 'astral-subtle'
            }`}
          >
            <History className="w-3 h-3 text-violet-500 dark:text-violet-300 shrink-0" />
            <span className="hidden xl:inline">发现记录</span>
            {shinyHistory.length > 0 && (
              <span className="min-w-[16px] h-4 px-1 rounded-full bg-gradient-to-r from-violet-500 to-amber-500 text-white text-[10px] font-bold leading-4 text-center tabular-nums">
                {shinyHistory.length}
              </span>
            )}
          </button>
        </div>

        <button
          type="button"
          onClick={() => openHotkeyModal()}
          title="自定义快捷键（支持组合键、功能键、小键盘与鼠标侧键）"
          aria-label="自定义快捷键"
          className="h-7 px-2 rounded-lg astral-subtle hover:border-sky-500/45 text-[11px] font-medium flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer"
        >
          <Keyboard className="w-3.5 h-3.5 text-sky-500 dark:text-sky-400 shrink-0" />
          <span className="hidden xl:inline">快捷键</span>
        </button>

        <div className="flex items-center p-0.5 rounded-lg bg-[var(--surface-subtle)] border border-[var(--border-subtle)]">
          {modes.map((m) => (
            <button
              key={m.id}
              onClick={() => void setDesktopMode(m.id)}
              title={m.tip}
              className={`h-6 px-2 rounded-md text-[11px] font-medium flex items-center gap-1 transition cursor-pointer ${
                desktopMode === m.id
                  ? 'bg-sky-500/20 text-sky-700 dark:text-sky-200 border border-sky-500/40'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)] border border-transparent'
              }`}
            >
              {m.icon}
              <span>{m.label}</span>
            </button>
          ))}
        </div>

        {desktopMode === 'overlay' && (
          <button
            onClick={() => void toggleOverlayInteractive()}
            title={
              overlayInteractive
                ? '点击锁定鼠标穿透（游戏操作不受遮挡）'
                : '点击恢复悬浮地图交互（可操作顶部快捷栏、拖动位置与滚轮缩放）'
            }
            className={`h-7 px-2.5 rounded-full text-[11px] font-medium border flex items-center gap-1 transition shrink-0 whitespace-nowrap cursor-pointer ${
              overlayInteractive
                ? 'bg-amber-500/20 border-amber-500/50 text-amber-700 dark:text-amber-200 hover:bg-amber-500/30'
                : 'astral-subtle hover:border-sky-500/45'
            }`}
          >
            {overlayInteractive ? (
              <>
                <Lock className="w-3 h-3 shrink-0" />
                <span>锁定穿透</span>
              </>
            ) : (
              <>
                <Unlock className="w-3 h-3 text-sky-500 shrink-0" />
                <span>恢复交互</span>
              </>
            )}
          </button>
        )}

        <button
          onClick={() => void toggleTheme()}
          title={theme === 'dark' ? '切换晴空浅色主题' : '切换星穹暗色主题'}
          className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition cursor-pointer"
        >
          {theme === 'dark' ? <Sun className="w-3.5 h-3.5" /> : <Moon className="w-3.5 h-3.5" />}
        </button>

        {isTauriRuntime() && (
          <div className="flex items-center gap-0.5 pl-1 border-l border-[var(--border-subtle)]">
            <button
              onClick={() => void winAction('min')}
              className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition"
              title="最小化"
            >
              <Minus className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => void winAction('max')}
              className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition"
              title="最大化 / 还原"
            >
              <Maximize2 className="w-3 h-3" />
            </button>
            <button
              onClick={() => void winAction('close')}
              className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-rose-500 hover:text-white transition"
              title="关闭并还原游戏窗口"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        )}
      </div>

      {/* Portaled Shiny Discovery Log Popover (never clipped by top section overflow-hidden) */}
      {historyOpen &&
        typeof document !== 'undefined' &&
        createPortal(
          <div
            ref={historyPopoverRef}
            style={{ top: `${popoverPos.top}px`, right: `${popoverPos.right}px` }}
            className="fixed z-50 w-[316px] max-w-[calc(100vw-16px)] astral-glass rounded-2xl border border-violet-500/40 dark:border-fuchsia-400/40 shadow-2xl overflow-hidden text-[var(--text-primary)] select-none"
          >
            <div className="px-3 py-2 border-b border-[var(--border-subtle)] bg-gradient-to-r from-violet-500/12 via-fuchsia-500/10 to-amber-500/12 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 min-w-0">
                <Sparkles className="w-3.5 h-3.5 text-amber-500 dark:text-amber-300 shrink-0" />
                <span className="text-xs font-bold truncate">星彩发现记录</span>
                <span className="text-[10.5px] text-[var(--text-muted)] tabular-nums shrink-0">
                  ({shinyHistory.length})
                </span>
              </div>
              <div className="flex items-center gap-1 shrink-0">
                {shinyHistory.length > 0 && (
                  <button
                    type="button"
                    onClick={() => clearShinyHistory()}
                    title="清空本会话记录"
                    className="h-6 px-2 rounded-md astral-subtle hover:border-rose-400/55 hover:text-rose-600 dark:hover:text-rose-300 text-[10.5px] font-medium flex items-center gap-1 transition cursor-pointer"
                  >
                    <Trash2 className="w-3 h-3" />
                    <span>清空</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setHistoryOpen(false)}
                  aria-label="关闭发现记录"
                  className="w-6 h-6 rounded-md flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            <div className="px-3 py-1.5 border-b border-[var(--border-subtle)] bg-[var(--surface-subtle)] flex items-center justify-between gap-2 text-[10.5px] text-[var(--text-muted)]">
              <span className="truncate">
                {shinySoundEnabled
                  ? '音效：指引模式发声 · 其余静默记录'
                  : '音效：静音 · 所有模式静默记录'}
              </span>
              <button
                type="button"
                onClick={() => toggleShinySound()}
                className="text-violet-600 dark:text-amber-300 hover:underline font-medium shrink-0 cursor-pointer"
              >
                {shinySoundEnabled ? '切换静音' : '开启指引发声'}
              </button>
            </div>

            {shinyHistory.length === 0 ? (
              <div className="px-4 py-6 text-center space-y-1">
                <div className="text-xs font-medium text-[var(--text-secondary)]">
                  本会话暂未发现星彩奇波
                </div>
                <div className="text-[11px] text-[var(--text-muted)]">
                  雷达开启时，探索 / 奇波 / 路线模式下的发现都会自动记录于此
                </div>
              </div>
            ) : (
              <div className="max-h-[272px] overflow-y-auto p-1.5 space-y-1">
                {shinyHistory.map((entry) => {
                  const hasCoords = entry.worldX != null && entry.worldY != null;
                  const summary = formatShinyLocationSummary(entry);
                  const locationText = entry.areaName
                    ? `${entry.mapName} · ${entry.areaName}`
                    : entry.mapName;
                  return (
                    <button
                      key={entry.id}
                      type="button"
                      disabled={!hasCoords}
                      onClick={() => handleJumpToShinyEntry(entry)}
                      title={
                        hasCoords
                          ? `点击跳转大地图至 (${Math.round(entry.worldX!)}, ${Math.round(entry.worldY!)})`
                          : '该条记录仅由 3D 视野触发，暂无地图坐标'
                      }
                      className={`w-full text-left px-2.5 py-2 rounded-xl border transition flex items-start justify-between gap-2 ${
                        hasCoords
                          ? 'astral-card hover:border-violet-400/60 cursor-pointer'
                          : 'bg-[var(--surface-subtle)] border-[var(--border-subtle)] opacity-80 cursor-default'
                      }`}
                    >
                      <div className="min-w-0 flex-1 space-y-0.5">
                        <div className="flex items-center gap-1.5 min-w-0">
                          <span className="text-[10.5px] font-mono text-[var(--text-muted)] tabular-nums shrink-0">
                            {formatShinyTimestamp(entry.detectedAtMs)}
                          </span>
                          <span className="px-1.5 py-0.5 rounded bg-violet-500/15 border border-violet-500/35 text-violet-700 dark:text-violet-200 text-[9.5px] leading-none font-semibold shrink-0">
                            {SHINY_CHANNEL_LABELS[entry.channel]}
                          </span>
                          <span className="text-[11px] font-semibold text-amber-700 dark:text-amber-300 truncate tabular-nums">
                            {summary}
                          </span>
                        </div>
                        <div className="text-[11px] text-[var(--text-secondary)] truncate">
                          {locationText}
                        </div>
                      </div>

                      {hasCoords ? (
                        <span className="mt-0.5 px-1.5 py-0.5 rounded-md bg-violet-500/15 border border-violet-500/35 text-violet-700 dark:text-violet-200 text-[10px] font-medium flex items-center gap-0.5 shrink-0">
                          <MapPin className="w-2.5 h-2.5" />
                          <span>定位</span>
                        </span>
                      ) : (
                        <span className="mt-0.5 text-[10px] text-[var(--text-muted)] shrink-0">
                          无坐标
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            )}
          </div>,
          document.body,
        )}
    </header>
  );
};

export const TopStatusBar = React.memo(TopStatusBarImpl);
