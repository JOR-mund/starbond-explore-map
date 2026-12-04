import React from 'react';
import { History, RotateCcw, X } from 'lucide-react';
import { useAtlasStore } from '@/stores/atlasStore';

export const RecoveryModal: React.FC = () => {
  const open = useAtlasStore((s) => s.recoveryModalOpen);
  const setOpen = useAtlasStore((s) => s.setRecoveryModalOpen);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const dataset = useAtlasStore((s) => s.dataset);
  const restoreAutomaticPoint = useAtlasStore((s) => s.restoreAutomaticPoint);

  if (!open) return null;

  const autoRecords = Object.values(pointProgress).filter((r) => r.status === 'automatic');

  return (
    <div className="fixed inset-0 z-50 bg-slate-950/60 backdrop-blur-sm flex items-center justify-center p-4">
      <div className="astral-glass rounded-2xl w-full max-w-lg max-h-[75vh] flex flex-col overflow-hidden">
        <div className="px-4 py-3 border-b border-[var(--border-subtle)] flex items-center justify-between">
          <div className="flex items-center gap-2 text-sm font-bold text-[var(--text-primary)]">
            <History className="w-4 h-4 text-amber-500 dark:text-amber-400" />
            恢复误标的自动完成点位
          </div>
          <button
            onClick={() => setOpen(false)}
            className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 overflow-y-auto space-y-2 flex-1">
          <p className="text-xs text-[var(--text-muted)] mb-2">
            如果某处点位在游戏内实际尚未完成但被小地图误判为已完成，点击「恢复」后该点位会重新显示，并暂停后续自动完成（可手动标记）。
          </p>

          {autoRecords.length === 0 ? (
            <div className="py-12 text-center text-xs text-[var(--text-muted)]">
              当前地图没有自动完成的记录。
            </div>
          ) : (
            autoRecords.map((rec) => {
              const point = dataset?.points.find((p) => p.id === rec.pointKey);
              return (
                <div
                  key={rec.pointKey}
                  className="astral-card rounded-xl px-3 py-2.5 flex items-center justify-between gap-3"
                >
                  <div className="min-w-0">
                    <div className="text-xs font-semibold text-[var(--text-primary)] truncate">
                      {point?.name ?? rec.customLabel ?? rec.pointKey}
                    </div>
                    <div className="text-[11px] text-[var(--text-muted)] tabular-nums">
                      {point ? `(${Math.round(point.x)}, ${Math.round(point.y)}) · ` : ''}
                      {rec.pointKey}
                    </div>
                  </div>
                  <button
                    onClick={() => void restoreAutomaticPoint(rec.pointKey)}
                    className="px-3 py-1.5 rounded-lg bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/40 text-amber-800 dark:text-amber-200 text-xs font-medium flex items-center gap-1 shrink-0 cursor-pointer"
                  >
                    <RotateCcw className="w-3 h-3" />
                    恢复
                  </button>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
};

export const LightboxAndToasts: React.FC = () => {
  const lightbox = useAtlasStore((s) => s.lightboxImage);
  const setLightbox = useAtlasStore((s) => s.setLightboxImage);
  const toasts = useAtlasStore((s) => s.toasts);
  const dismissToast = useAtlasStore((s) => s.dismissToast);

  return (
    <>
      {/* Fullscreen Scene Photo Lightbox */}
      {lightbox && (
        <div
          onClick={() => setLightbox(null)}
          className="fixed inset-0 z-50 bg-slate-950/80 backdrop-blur-md flex items-center justify-center p-8 cursor-zoom-out"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="astral-glass rounded-2xl overflow-hidden max-w-4xl max-h-[88vh] flex flex-col cursor-default"
          >
            <div className="px-4 py-3 border-b border-[var(--border-subtle)] flex items-center justify-between gap-4">
              <div className="min-w-0">
                <div className="text-sm font-bold text-[var(--text-primary)] truncate">
                  {lightbox.title}
                </div>
                {lightbox.subtitle && (
                  <div className="text-xs text-sky-600 dark:text-sky-300/90 mt-0.5">
                    {lightbox.subtitle}
                  </div>
                )}
              </div>
              <button
                onClick={() => setLightbox(null)}
                className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="bg-black/65 flex items-center justify-center overflow-hidden p-2">
              <img
                src={lightbox.src}
                alt={lightbox.title}
                className="max-w-full max-h-[74vh] object-contain rounded-lg"
              />
            </div>
          </div>
        </div>
      )}

      {/* Floating Toast Notification Stack */}
      <div className="fixed bottom-5 left-1/2 -translate-x-1/2 z-50 flex flex-col items-center gap-2 pointer-events-none">
        {toasts.map((t) => {
          const ring =
            t.tone === 'success'
              ? 'border-emerald-500/45 text-emerald-800 dark:text-emerald-200'
              : t.tone === 'error'
                ? 'border-rose-500/50 text-rose-800 dark:text-rose-200'
                : t.tone === 'warning'
                  ? 'border-amber-500/45 text-amber-800 dark:text-amber-200'
                  : 'border-sky-500/40 text-sky-900 dark:text-sky-100';
          return (
            <div
              key={t.id}
              className={`pointer-events-auto astral-glass rounded-full px-4 py-2 flex items-center gap-3 text-xs border ${ring}`}
            >
              <div>
                <span className="font-semibold">{t.title}</span>
                {t.detail && (
                  <span className="text-[var(--text-secondary)] ml-2">{t.detail}</span>
                )}
              </div>
              {t.undoAction && (
                <button
                  onClick={() => {
                    void t.undoAction!();
                    dismissToast(t.id);
                  }}
                  className="px-2 py-0.5 rounded-full astral-subtle font-semibold cursor-pointer"
                >
                  撤销
                </button>
              )}
              <button
                onClick={() => dismissToast(t.id)}
                className="text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          );
        })}
      </div>
    </>
  );
};
