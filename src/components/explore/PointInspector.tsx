import React from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import {
  CheckCircle2,
  Cloud,
  Expand,
  ImagePlus,
  MapPin,
  Navigation,
  X,
} from 'lucide-react';
import { isTauriRuntime, resolveLocalFileSrc } from '@/lib/ipc';
import { useAtlasStore } from '@/stores/atlasStore';
import { assetUrl, ENCOUNTER_META, pointEncounterKind, type MapPoint } from '@/types/atlas';

export const PointInspector: React.FC<{
  point: MapPoint;
  isGuided: boolean;
}> = ({ point, isGuided }) => {
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const customImages = useAtlasStore((s) => s.customImages);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const selectPoint = useAtlasStore((s) => s.selectPoint);
  const completePoint = useAtlasStore((s) => s.completePoint);
  const togglePointAerial = useAtlasStore((s) => s.togglePointAerial);
  const setCustomPointPhoto = useAtlasStore((s) => s.setCustomPointPhoto);
  const setLightboxImage = useAtlasStore((s) => s.setLightboxImage);
  const requestMapFocus = useAtlasStore((s) => s.requestMapFocus);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const kind = pointEncounterKind(point);
  const meta = kind ? ENCOUNTER_META[kind] : null;
  const isAerial = pointProgress[point.id]?.isAerial ?? false;

  const customPath = customImages[point.id];
  const photoSrc = customPath
    ? resolveLocalFileSrc(customPath)
    : point.sceneImage
      ? assetUrl(point.sceneImage)
      : null;

  const handleChoosePhoto = async () => {
    if (!isTauriRuntime()) {
      pushToast({ title: '请在桌面客户端中更换点位配图', tone: 'warning' });
      return;
    }
    const chosen = await open({
      title: `为「${point.name}」选择现场参考图`,
      filters: [{ name: '图片', extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
    });
    if (typeof chosen === 'string') {
      await setCustomPointPhoto(point.id, chosen);
    }
  };

  return (
    <aside className="absolute right-4 top-4 bottom-4 w-[310px] max-w-[calc(100%-32px)] z-20 pointer-events-none flex flex-col justify-start">
      <div className="pointer-events-auto astral-glass rounded-2xl overflow-hidden flex flex-col max-h-full">
        {/* Top bar */}
        <div className="px-3.5 py-2.5 flex items-center justify-between border-b border-[var(--border-subtle)]">
          <div className="flex items-center gap-2 min-w-0">
            {meta && (
              <span
                className="px-2 py-0.5 rounded-full text-[10px] font-semibold shrink-0"
                style={{
                  backgroundColor: `${meta.color}22`,
                  color: meta.color,
                  border: `1px solid ${meta.color}55`,
                }}
              >
                {meta.label}
              </span>
            )}
            {isGuided && (
              <span className="px-2 py-0.5 rounded-full text-[10px] font-semibold bg-amber-500/15 text-amber-700 dark:text-amber-300 border border-amber-500/35 shrink-0">
                当前指引
              </span>
            )}
          </div>
          <button
            onClick={() => selectPoint(null)}
            className="w-6 h-6 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--surface-subtle-hover)] transition cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* High-res Scene Photo Preview */}
        <div className="relative bg-slate-900/10 dark:bg-slate-950/70 aspect-[16/11] w-full overflow-hidden group">
          {photoSrc ? (
            <>
              <img
                src={photoSrc}
                alt={point.name}
                onClick={() =>
                  setLightboxImage({
                    src: photoSrc,
                    title: point.name,
                    subtitle: point.landmark ?? undefined,
                  })
                }
                className="w-full h-full object-cover cursor-zoom-in transition duration-300 group-hover:scale-105"
              />
              <button
                onClick={() =>
                  setLightboxImage({
                    src: photoSrc,
                    title: point.name,
                    subtitle: point.landmark ?? undefined,
                  })
                }
                className="absolute right-2.5 bottom-2.5 px-2.5 py-1 rounded-lg bg-slate-950/75 backdrop-blur-md text-[11px] text-slate-100 border border-white/15 opacity-0 group-hover:opacity-100 transition flex items-center gap-1 cursor-pointer"
              >
                <Expand className="w-3 h-3" />
                查看大图
              </button>
            </>
          ) : (
            <div className="w-full h-full flex flex-col items-center justify-center text-[var(--text-muted)] gap-2 p-4 text-center">
              <ImagePlus className="w-7 h-7 opacity-40" />
              <div className="text-xs">暂无内置现场配图</div>
              <button
                onClick={() => void handleChoosePhoto()}
                className="px-3 py-1 rounded-lg astral-subtle text-[11px] cursor-pointer"
              >
                添加本地配图
              </button>
            </div>
          )}
        </div>

        {/* Point details + Landmark description */}
        <div className="p-3.5 space-y-3 overflow-y-auto">
          <div>
            <h3 className="text-sm font-bold text-[var(--text-primary)] leading-snug">{point.name}</h3>
            <div className="mt-1 flex items-center gap-2 text-[11px] text-[var(--text-muted)] tabular-nums">
              <MapPin className="w-3 h-3 text-sky-500 dark:text-sky-400" />
              <span>
                ({Math.round(point.x)}, {Math.round(point.y)})
              </span>
              <span className="opacity-40">·</span>
              <span className="truncate opacity-80">{point.id}</span>
            </div>
          </div>

          {point.landmark && (
            <div className="rounded-xl bg-sky-500/10 border border-sky-500/25 p-2.5 text-xs text-sky-900 dark:text-sky-100/90 leading-relaxed">
              <div className="text-[10px] font-semibold text-sky-600 dark:text-sky-400 mb-0.5">
                现场地标指引
              </div>
              {point.landmark}
            </div>
          )}

          {/* Primary Actions */}
          {kind && (
            <button
              onClick={() => void completePoint(point, true)}
              className="w-full h-10 rounded-xl bg-gradient-to-r from-sky-500 to-teal-400 hover:from-sky-400 hover:to-teal-300 text-slate-950 font-bold text-xs flex items-center justify-center gap-2 shadow-lg shadow-sky-500/20 transition cursor-pointer"
            >
              <CheckCircle2 className="w-4 h-4" />
              <span>
                标记已完成{guideHotkey && guideHotkey !== 'disabled' ? ` (${guideHotkey})` : ''}
              </span>
            </button>
          )}

          <div className="grid grid-cols-3 gap-1.5">
            <button
              onClick={() => requestMapFocus(point.x, point.y)}
              className="h-8 rounded-lg astral-subtle text-[11px] flex items-center justify-center gap-1 cursor-pointer"
            >
              <Navigation className="w-3 h-3 text-sky-500 dark:text-sky-400" />
              居中
            </button>

            {kind && (
              <button
                onClick={() => void togglePointAerial(point)}
                className={`h-8 rounded-lg border text-[11px] flex items-center justify-center gap-1 transition cursor-pointer ${
                  isAerial
                    ? 'bg-amber-500/20 border-amber-500/50 text-amber-700 dark:text-amber-300'
                    : 'astral-subtle'
                }`}
              >
                <Cloud className="w-3 h-3" />
                {isAerial ? '取消空中' : '标空中'}
              </button>
            )}

            <button
              onClick={() => void handleChoosePhoto()}
              className="h-8 rounded-lg astral-subtle text-[11px] flex items-center justify-center gap-1 cursor-pointer"
            >
              <ImagePlus className="w-3 h-3 text-teal-600 dark:text-teal-400" />
              {photoSrc ? '换图' : '加图'}
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
};
