import React from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Link2,
  LocateFixed,
  Maximize2,
  Minus,
  Monitor,
  Moon,
  PanelLeft,
  Pause,
  PictureInPicture2,
  Play,
  Radio,
  Sun,
  X,
} from 'lucide-react';
import { isTauriRuntime } from '@/lib/ipc';
import { resolveActiveArea, useAtlasStore } from '@/stores/atlasStore';
import type { DesktopMode } from '@/types/atlas';

export const TopStatusBar: React.FC = () => {
  const maps = useAtlasStore((s) => s.maps);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const loadMap = useAtlasStore((s) => s.loadMap);
  const dataset = useAtlasStore((s) => s.dataset);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const setSelectedAreaMode = useAtlasStore((s) => s.setSelectedAreaMode);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const theme = useAtlasStore((s) => s.theme);
  const toggleTheme = useAtlasStore((s) => s.toggleTheme);
  const desktopMode = useAtlasStore((s) => s.desktopMode);
  const setDesktopMode = useAtlasStore((s) => s.setDesktopMode);
  const connectGame = useAtlasStore((s) => s.connectGame);
  const locatePlayerNow = useAtlasStore((s) => s.locatePlayerNow);
  const toggleTracking = useAtlasStore((s) => s.toggleTracking);

  const activeArea = resolveActiveArea(dataset, selectedAreaMode, telemetry);

  const winAction = async (action: 'min' | 'max' | 'close') => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    if (action === 'min') await win.minimize();
    else if (action === 'max') await win.toggleMaximize();
    else await win.close();
  };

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
      tip: '无边框全屏游玩：透明悬浮指引卡 + Alt+M 随时呼出大地图',
    },
  ];

  return (
    <header
      data-tauri-drag-region
      className="h-10 shrink-0 px-3 flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-gradient-to-r from-sky-950/20 via-transparent to-teal-950/15 dark:from-sky-950/55 dark:to-slate-900/50 select-none"
    >
      {/* Left: Live connection status + Instant Relocate + Map & Area pickers */}
      <div className="flex items-center gap-1.5 min-w-0">
        <button
          onClick={() => (telemetry.connected ? void locatePlayerNow(true) : void connectGame())}
          title={
            telemetry.connected
              ? '点击立即重新校准小地图定位并回到角色位置（不会离开当前页）'
              : '点击连接《蓝色星原》并立即开启 90ms 实时定位'
          }
          className={`h-7 px-2.5 rounded-full border text-[11px] font-medium flex items-center gap-1.5 transition shrink-0 cursor-pointer ${
            telemetry.isFresh
              ? 'bg-emerald-500/15 border-emerald-500/45 text-emerald-700 dark:text-emerald-300'
              : telemetry.connected
                ? 'bg-sky-500/15 border-sky-500/45 text-sky-700 dark:text-sky-300'
                : 'astral-subtle hover:border-sky-500/45'
          }`}
        >
          <span
            className={`w-2 h-2 rounded-full ${
              telemetry.isFresh
                ? 'bg-emerald-400 shadow-[0_0_8px_#34d399]'
                : telemetry.connected && telemetry.trackingActive
                  ? 'bg-sky-400 animate-pulse'
                  : 'bg-slate-400 dark:bg-slate-500'
            }`}
          />
          {telemetry.connected ? (
            <>
              <Radio className="w-3 h-3" />
              <span className="truncate max-w-[165px]">{telemetry.statusText}</span>
            </>
          ) : (
            <>
              <Link2 className="w-3 h-3" />
              <span>连接并定位</span>
            </>
          )}
        </button>

        {telemetry.connected && (
          <>
            <button
              onClick={() => void locatePlayerNow(false)}
              title="回到角色当前位置（若未定位则自动重新识别，不离开当前图鉴/面板）"
              className="h-7 px-2 rounded-lg astral-subtle hover:border-sky-500/45 text-[11px] font-medium flex items-center gap-1 shrink-0 cursor-pointer"
            >
              <LocateFixed className="w-3 h-3 text-sky-500" />
              <span>定位角色</span>
            </button>
            <button
              onClick={() => void toggleTracking()}
              title={telemetry.trackingActive ? '暂停实时定位' : '恢复实时定位'}
              className="w-7 h-7 rounded-lg astral-subtle flex items-center justify-center shrink-0 cursor-pointer"
            >
              {telemetry.trackingActive ? (
                <Pause className="w-3 h-3 text-[var(--text-muted)]" />
              ) : (
                <Play className="w-3 h-3 text-emerald-500" />
              )}
            </button>
          </>
        )}

        <select
          aria-label="切换大地图"
          value={currentMapId}
          onChange={(e) => void loadMap(e.target.value, false)}
          className="h-7 rounded-lg astral-input px-2 text-xs font-medium cursor-pointer"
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
            className="h-7 rounded-lg astral-input px-2 text-xs cursor-pointer"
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

      {/* Right: Desktop Mode Switcher + Theme + Window Buttons */}
      <div className="flex items-center gap-1.5 shrink-0">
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
    </header>
  );
};
