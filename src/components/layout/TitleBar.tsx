import React from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Compass,
  Link2,
  Maximize2,
  Minus,
  Monitor,
  Moon,
  PanelLeft,
  PictureInPicture2,
  Radio,
  Sparkles,
  Sun,
  X,
} from 'lucide-react';
import { isTauriRuntime } from '@/lib/ipc';
import { resolveActiveArea, useAtlasStore } from '@/stores/atlasStore';
import type { DesktopMode } from '@/types/atlas';

export const TitleBar: React.FC = () => {
  const maps = useAtlasStore((s) => s.maps);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const loadMap = useAtlasStore((s) => s.loadMap);
  const dataset = useAtlasStore((s) => s.dataset);
  const selectedAreaMode = useAtlasStore((s) => s.selectedAreaMode);
  const setSelectedAreaMode = useAtlasStore((s) => s.setSelectedAreaMode);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const account = useAtlasStore((s) => s.account);
  const theme = useAtlasStore((s) => s.theme);
  const toggleTheme = useAtlasStore((s) => s.toggleTheme);
  const desktopMode = useAtlasStore((s) => s.desktopMode);
  const setDesktopMode = useAtlasStore((s) => s.setDesktopMode);
  const connectGame = useAtlasStore((s) => s.connectGame);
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
      id: 'overlay',
      label: '悬浮 HUD',
      icon: <PictureInPicture2 className="w-3.5 h-3.5" />,
      tip: '透明悬浮窗 + Alt+M 呼出大地图（支持无边框全屏）',
    },
    {
      id: 'snap_dock',
      label: '并排停靠',
      icon: <PanelLeft className="w-3.5 h-3.5" />,
      tip: '左全高地图 + 右 16:9 游戏平等贴边停靠',
    },
    {
      id: 'standalone',
      label: '独立大屏',
      icon: <Monitor className="w-3.5 h-3.5" />,
      tip: '独立工作台 / 副屏指挥台',
    },
  ];

  return (
    <header
      data-tauri-drag-region
      className="h-12 shrink-0 px-3 flex items-center justify-between gap-3 border-b astral-chrome z-30"
    >
      {/* Left: Brand + Map & Area Selectors */}
      <div className="flex items-center gap-2.5 min-w-0">
        <div
          data-tauri-drag-region
          className="flex items-center gap-2 pr-2.5 border-r border-[var(--border-subtle)] shrink-0"
        >
          <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-sky-400 to-teal-400 flex items-center justify-center shadow-md shadow-sky-500/25">
            <Compass className="w-4 h-4 text-slate-950" />
          </div>
          <div className="leading-tight">
            <div className="text-sm font-bold tracking-tight text-[var(--text-primary)]">
              星原探索地图
            </div>
            <div className="text-[10px] text-sky-600 dark:text-sky-400/90 font-medium">
              ATLAS 2.0 · 3217420
            </div>
          </div>
        </div>

        {/* Region selector */}
        <select
          aria-label="切换大地图"
          value={currentMapId}
          onChange={(e) => void loadMap(e.target.value)}
          className="h-8 rounded-lg astral-input px-2.5 text-xs font-medium cursor-pointer"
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

        {/* Subregion selector */}
        {dataset && dataset.areas.length > 0 && (
          <select
            aria-label="切换子区"
            value={String(selectedAreaMode)}
            onChange={(e) => {
              const v = e.target.value;
              setSelectedAreaMode(v === 'follow' || v === 'all' ? v : Number(v));
            }}
            className="h-8 rounded-lg astral-input px-2.5 text-xs cursor-pointer"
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

      {/* Center: Live Telemetry Pill + Account Badges */}
      <div className="hidden lg:flex items-center gap-2 min-w-0">
        <button
          onClick={() => (telemetry.connected ? void toggleTracking() : void connectGame())}
          className={`h-8 px-3 rounded-full border text-xs font-medium flex items-center gap-2 transition cursor-pointer ${
            telemetry.isFresh
              ? 'bg-emerald-500/15 border-emerald-500/40 text-emerald-700 dark:text-emerald-300'
              : telemetry.connected
                ? 'bg-sky-500/15 border-sky-500/40 text-sky-700 dark:text-sky-300'
                : 'astral-subtle hover:border-sky-500/40'
          }`}
          title="点击连接游戏或启停实时定位"
        >
          <span
            className={`w-2 h-2 rounded-full ${
              telemetry.isFresh
                ? 'bg-emerald-400 shadow-[0_0_8px_#34d399]'
                : telemetry.connected
                  ? 'bg-sky-400 animate-pulse'
                  : 'bg-slate-400 dark:bg-slate-500'
            }`}
          />
          {telemetry.connected ? (
            <>
              <Radio className="w-3.5 h-3.5" />
              <span className="truncate max-w-[200px]">{telemetry.statusText}</span>
            </>
          ) : (
            <>
              <Link2 className="w-3.5 h-3.5" />
              <span>连接游戏</span>
            </>
          )}
        </button>

        {account && (
          <div className="h-8 px-3 rounded-full astral-subtle flex items-center gap-3 text-xs tabular-nums">
            <span className="flex items-center gap-1 text-[var(--text-secondary)]">
              <Sparkles className="w-3.5 h-3.5 text-amber-500 dark:text-amber-400" />
              星识 <strong className="text-[var(--text-primary)]">{account.starLevel ?? '—'}</strong>
            </span>
            <span className="w-px h-3 bg-[var(--border-strong)]" />
            <span className="text-[var(--text-secondary)]">
              家园 <strong className="text-[var(--text-primary)]">{account.homeLevel ?? '—'}</strong>
            </span>
          </div>
        )}
      </div>

      {/* Right: Desktop Mode Segmented Control + Theme + Window Buttons */}
      <div className="flex items-center gap-2 shrink-0">
        <div className="hidden md:flex items-center p-0.5 rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)]">
          {modes.map((m) => (
            <button
              key={m.id}
              onClick={() => void setDesktopMode(m.id)}
              title={m.tip}
              className={`h-7 px-2.5 rounded-lg text-[11px] font-medium flex items-center gap-1.5 transition cursor-pointer ${
                desktopMode === m.id
                  ? 'bg-sky-500/20 text-sky-700 dark:text-sky-200 border border-sky-500/40 shadow-sm'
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
          className="w-8 h-8 rounded-lg flex items-center justify-center text-[var(--text-secondary)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition cursor-pointer"
        >
          {theme === 'dark' ? <Sun className="w-4 h-4" /> : <Moon className="w-4 h-4" />}
        </button>

        {isTauriRuntime() && (
          <div className="flex items-center gap-0.5 pl-1 border-l border-[var(--border-subtle)]">
            <button
              onClick={() => void winAction('min')}
              className="w-8 h-8 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition"
              title="最小化"
            >
              <Minus className="w-4 h-4" />
            </button>
            <button
              onClick={() => void winAction('max')}
              className="w-8 h-8 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] transition"
              title="最大化 / 还原"
            >
              <Maximize2 className="w-3.5 h-3.5" />
            </button>
            <button
              onClick={() => void winAction('close')}
              className="w-8 h-8 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-rose-500 hover:text-white transition"
              title="关闭"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        )}
      </div>
    </header>
  );
};
