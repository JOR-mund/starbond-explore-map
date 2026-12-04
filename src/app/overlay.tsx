import React, { useEffect, useState } from 'react';
import ReactDOM from 'react-dom/client';
import { Compass, MapPin, Navigation } from 'lucide-react';
import { atlasApi } from '@/lib/ipc';
import type { OverlayHudPayload } from '@/types/atlas';
import '@/styles/globals.css';

const OverlayHud: React.FC = () => {
  const [hud, setHud] = useState<OverlayHudPayload | null>(null);

  useEffect(() => {
    void atlasApi.getOverlayHud().then((initial) => {
      if (initial) setHud(initial);
    });
    let unlisten: (() => void) | null = null;
    void atlasApi.onOverlayHudUpdate((payload) => setHud(payload)).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  if (!hud) {
    return (
      <div className="p-2">
        <div className="astral-glass rounded-full px-3.5 py-1.5 inline-flex items-center gap-2 text-xs text-slate-200">
          <Compass className="w-3.5 h-3.5 text-sky-400" />
          <span>星原 HUD 就绪 · Alt+M 呼出大地图</span>
        </div>
      </div>
    );
  }

  return (
    <div className="p-2.5 flex flex-col gap-2 max-w-[340px]">
      {/* Compact Top Status Capsule */}
      <div className="astral-glass rounded-full px-3.5 py-1.5 flex items-center justify-between gap-2 text-[11px]">
        <div className="flex items-center gap-2 min-w-0">
          <span
            className={`w-2 h-2 rounded-full shrink-0 ${
              hud.trackingFresh ? 'bg-emerald-400 shadow-[0_0_8px_#34d399]' : 'bg-amber-400'
            }`}
          />
          <span className="font-semibold text-slate-100 truncate">
            {hud.mapName}
            {hud.areaName ? ` · ${hud.areaName}` : ''}
          </span>
        </div>
        <span className="text-[10px] text-sky-300 font-mono shrink-0">Alt+M</span>
      </div>

      {/* Active Target Guidance Card with Scene Thumbnail */}
      {hud.targetName && (
        <div className="astral-glass rounded-2xl overflow-hidden border-amber-400/35">
          {hud.targetSceneImage && (
            <div className="h-32 w-full bg-slate-950/70 overflow-hidden relative">
              <img
                src={hud.targetSceneImage}
                alt={hud.targetName}
                className="w-full h-full object-cover"
              />
              <div className="absolute inset-x-0 bottom-0 h-12 bg-gradient-to-t from-slate-950/90 to-transparent" />
              {hud.targetDistance != null && (
                <div className="absolute right-2 bottom-2 px-2 py-0.5 rounded-full bg-amber-400/90 text-slate-950 font-bold text-[10px] tabular-nums flex items-center gap-1">
                  <Navigation className="w-2.5 h-2.5" />
                  {hud.targetDistance}m
                </div>
              )}
            </div>
          )}
          <div className="p-2.5 space-y-1">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-bold text-slate-100 truncate flex items-center gap-1">
                <MapPin className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                {hud.targetName}
              </span>
              {hud.targetCategory && (
                <span className="text-[10px] text-sky-300 shrink-0">{hud.targetCategory}</span>
              )}
            </div>
            {hud.targetLandmark && (
              <p className="text-[11px] text-slate-300 leading-snug line-clamp-2">
                {hud.targetLandmark}
              </p>
            )}
            <div className="pt-1 flex items-center justify-between text-[10px] text-slate-400">
              <span>按 {hud.hotkeyLabel} 标记完成</span>
              <span>{hud.trackingFresh ? '定位同步中' : hud.statusText}</span>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <OverlayHud />
  </React.StrictMode>,
);
