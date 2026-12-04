import React from 'react';
import {
  Compass,
  Crosshair,
  PanelLeftClose,
  PanelLeftOpen,
  ScanLine,
  Sparkles,
  Star,
} from 'lucide-react';
import { useAtlasStore } from '@/stores/atlasStore';
import type { NavSection } from '@/types/atlas';

export const NavRail: React.FC = () => {
  const navSection = useAtlasStore((s) => s.navSection);
  const setNavSection = useAtlasStore((s) => s.setNavSection);
  const drawerOpen = useAtlasStore((s) => s.drawerOpen);
  const setDrawerOpen = useAtlasStore((s) => s.setDrawerOpen);
  const setCalibrationOpen = useAtlasStore((s) => s.setCalibrationOpen);
  const calibrationOpen = useAtlasStore((s) => s.calibrationOpen);

  const items: { id: NavSection; label: string; icon: React.ReactNode }[] = [
    { id: 'explore', label: '奇遇', icon: <Compass className="w-5 h-5" /> },
    { id: 'chipo', label: '图鉴', icon: <Sparkles className="w-5 h-5" /> },
    { id: 'favorites', label: '收藏', icon: <Star className="w-5 h-5" /> },
    { id: 'scanner', label: '同步', icon: <ScanLine className="w-5 h-5" /> },
  ];

  return (
    <aside className="w-15 shrink-0 h-full astral-chrome border-r flex flex-col items-center py-3 justify-between z-30">
      <div className="flex flex-col items-center gap-2 w-full px-1.5">
        {items.map((item) => {
          const active = navSection === item.id && drawerOpen;
          return (
            <button
              key={item.id}
              onClick={() => {
                if (navSection === item.id && drawerOpen) {
                  setDrawerOpen(false);
                } else {
                  setNavSection(item.id);
                }
              }}
              className={`w-full py-2.5 rounded-xl flex flex-col items-center gap-1 transition cursor-pointer ${
                active
                  ? 'bg-gradient-to-b from-sky-500/20 to-teal-500/15 text-sky-700 dark:text-sky-300 border border-sky-500/40 shadow-sm shadow-sky-500/10'
                  : 'text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-subtle)] border border-transparent'
              }`}
            >
              {item.icon}
              <span className="text-[10px] font-medium">{item.label}</span>
            </button>
          );
        })}
      </div>

      <div className="flex flex-col items-center gap-2 w-full px-1.5">
        <button
          onClick={() => setCalibrationOpen(!calibrationOpen)}
          title="手动地标校准与小地图登记"
          className={`w-full py-2.5 rounded-xl flex flex-col items-center gap-1 transition cursor-pointer ${
            calibrationOpen
              ? 'bg-amber-500/20 text-amber-700 dark:text-amber-300 border border-amber-500/45'
              : 'text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-subtle)] border border-transparent'
          }`}
        >
          <Crosshair className="w-4 h-4" />
          <span className="text-[10px] font-medium">校准</span>
        </button>

        <button
          onClick={() => setDrawerOpen(!drawerOpen)}
          title={drawerOpen ? '收起侧栏看全幅地图' : '展开侧栏'}
          className="w-10 h-10 rounded-xl flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-subtle)] transition cursor-pointer"
        >
          {drawerOpen ? <PanelLeftClose className="w-4 h-4" /> : <PanelLeftOpen className="w-4 h-4" />}
        </button>
      </div>
    </aside>
  );
};
