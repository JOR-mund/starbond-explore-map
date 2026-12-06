import React from 'react';
import {
  Compass,
  Maximize2,
  PanelLeft,
  RefreshCw,
  Route,
  ScanLine,
  Sliders,
  Sparkles,
} from 'lucide-react';
import { APP_VERSION } from '@/lib/appVersion';
import { atlasApi } from '@/lib/ipc';
import { useAtlasStore } from '@/stores/atlasStore';
import type { NavSection } from '@/types/atlas';

const TopLeftCommandCardImpl: React.FC = () => {
  const account = useAtlasStore((s) => s.account);
  const navSection = useAtlasStore((s) => s.navSection);
  const setNavSection = useAtlasStore((s) => s.setNavSection);
  const activateExploreAutoLocate = useAtlasStore((s) => s.activateExploreAutoLocate);
  const desktopMode = useAtlasStore((s) => s.desktopMode);
  const setDesktopMode = useAtlasStore((s) => s.setDesktopMode);
  const dockLayout = useAtlasStore((s) => s.dockLayout);
  const automation = useAtlasStore((s) => s.automation);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const isRunning = automation?.running ?? false;
  const isDocked = dockLayout.docked || desktopMode === 'snap_dock';

  const navItems: { id: NavSection; label: string; sub: string; icon: React.ReactNode }[] = [
    { id: 'explore', label: '奇遇与收集', sub: '实景图 · 自动完成', icon: <Compass className="w-4 h-4" /> },
    { id: 'chipo', label: '奇波图鉴', sub: '星结进度 · 刷新点', icon: <Sparkles className="w-4 h-4" /> },
    { id: 'routes', label: '路线引导', sub: '刷星彩 · 偷蛋 · 收藏', icon: <Route className="w-4 h-4" /> },
    { id: 'scanner', label: '同步与定位', sub: '扫图鉴 · 手动校准', icon: <Sliders className="w-4 h-4" /> },
  ];

  return (
    <section
      data-tauri-drag-region
      className="h-full astral-chrome border-r border-b flex flex-col justify-between p-3 gap-2 select-none overflow-hidden"
    >
      {/* Row 1: Brand + Dock / Expand Map button */}
      <div data-tauri-drag-region className="flex items-center justify-between gap-2 shrink-0">
        <div data-tauri-drag-region className="flex items-center gap-2 min-w-0">
          <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-sky-400 to-teal-400 flex items-center justify-center shadow-md shadow-sky-500/25 shrink-0">
            <Compass className="w-4 h-4 text-slate-950" />
          </div>
          <div className="leading-tight min-w-0">
            <div className="text-sm font-bold tracking-tight text-[var(--text-primary)] truncate">
              星原探索地图
            </div>
            <div className="text-[10px] text-sky-600 dark:text-sky-400 font-medium">
              ATLAS {APP_VERSION} · 3217420
            </div>
          </div>
        </div>

        <button
          onClick={() => void setDesktopMode(isDocked ? 'standalone' : 'snap_dock')}
          title={isDocked ? '还原游戏并展开整窗宽度大地图' : '一键贴合 16:9 游戏窗口（左纯图 + 上功能区）'}
          className={`h-7 px-2.5 rounded-lg text-[11px] font-semibold border flex items-center gap-1.5 transition shrink-0 cursor-pointer ${
            isDocked
              ? 'bg-sky-500/15 border-sky-500/45 text-sky-700 dark:text-sky-200 hover:bg-sky-500/25'
              : 'bg-gradient-to-r from-sky-500 to-teal-400 border-transparent text-slate-950 shadow-sm hover:opacity-90'
          }`}
        >
          {isDocked ? (
            <>
              <Maximize2 className="w-3 h-3" />
              展开全图
            </>
          ) : (
            <>
              <PanelLeft className="w-3 h-3" />
              停靠游戏
            </>
          )}
        </button>
      </div>

      {/* Row 2: Compact Account Levels + Quick Read / Scan */}
      <div className="astral-card rounded-xl px-2.5 py-2 flex items-center justify-between gap-2 shrink-0">
        <div className="flex items-center gap-3 tabular-nums">
          <div>
            <div className="text-[10px] text-[var(--text-muted)]">星识</div>
            <div className="text-base font-bold text-sky-600 dark:text-sky-300 leading-tight">
              {account?.starLevel ?? '—'}
            </div>
          </div>
          <div className="w-px h-6 bg-[var(--border-subtle)]" />
          <div>
            <div className="text-[10px] text-[var(--text-muted)]">家园</div>
            <div className="text-base font-bold text-teal-600 dark:text-teal-300 leading-tight">
              {account?.homeLevel ?? '—'}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            disabled={isRunning}
            onClick={() => {
              setNavSection('scanner');
              void atlasApi.startReadAccountInfo().catch((err) => {
                pushToast({
                  title: '读取账号信息失败',
                  detail: String(err),
                  tone: 'warning',
                });
              });
            }}
            title="自动读取游戏内星识等级、家园等级与当前主线"
            className="h-7 px-2 rounded-lg astral-subtle disabled:opacity-45 text-[11px] font-medium flex items-center gap-1 cursor-pointer"
          >
            <RefreshCw className="w-3 h-3 text-sky-500 dark:text-sky-400" />
            自动读取
          </button>
          <button
            disabled={isRunning}
            onClick={() => {
              setNavSection('scanner');
              void atlasApi.startCatalogScan(null).catch((err) => {
                pushToast({
                  title: '启动图鉴扫描失败',
                  detail: String(err),
                  tone: 'warning',
                });
              });
            }}
            title="全自动扫描星临图志星结次数"
            className="h-7 px-2 rounded-lg bg-sky-500/15 hover:bg-sky-500/25 disabled:opacity-45 border border-sky-500/35 text-sky-700 dark:text-sky-200 text-[11px] font-medium flex items-center gap-1 transition cursor-pointer"
          >
            <ScanLine className="w-3 h-3" />
            扫图鉴
          </button>
        </div>
      </div>

      {/* Row 3: 2x2 Primary Mode Switcher (Matches Classic Ergonomics with Modern Polish) */}
      <div className="grid grid-cols-2 gap-1.5 flex-1 min-h-0">
        {navItems.map((item) => {
          const active =
            item.id === 'routes'
              ? navSection === 'routes' || navSection === 'favorites'
              : navSection === item.id;
          return (
            <button
              key={item.id}
              onClick={() => {
                if (item.id === 'explore') {
                  void activateExploreAutoLocate();
                } else {
                  setNavSection(item.id);
                }
              }}
              className={`rounded-xl px-2.5 py-1.5 text-left flex items-center gap-2 transition cursor-pointer ${
                active
                  ? 'bg-gradient-to-r from-sky-500/25 to-teal-500/20 border border-sky-500/55 text-sky-800 dark:text-sky-100 shadow-sm shadow-sky-500/15'
                  : 'astral-card text-[var(--text-secondary)] hover:text-[var(--text-primary)]'
              }`}
            >
              <div
                className={`w-7 h-7 rounded-lg flex items-center justify-center shrink-0 ${
                  active
                    ? 'bg-sky-500 text-slate-950'
                    : 'bg-[var(--surface-subtle)] text-[var(--text-muted)]'
                }`}
              >
                {item.icon}
              </div>
              <div className="min-w-0 leading-tight">
                <div className="text-xs font-bold truncate">{item.label}</div>
                <div className="text-[10px] opacity-70 truncate mt-0.5">{item.sub}</div>
              </div>
            </button>
          );
        })}
      </div>
    </section>
  );
};

export const TopLeftCommandCard = React.memo(TopLeftCommandCardImpl);
