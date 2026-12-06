import React, { useEffect, useState } from 'react';
import {
  AlertTriangle,
  Download,
  FileJson2,
  History,
  Loader2,
  RotateCcw,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import { extractFileBasename, pickBackupExportPath } from '@/lib/backup';
import { useAtlasStore } from '@/stores/atlasStore';
import type { DockLayoutState, ResetProgressScope } from '@/types/atlas';

function dockedOverlayStyle(dockLayout: DockLayoutState): React.CSSProperties | undefined {
  if (!dockLayout.docked) return undefined;
  return {
    left: 0,
    top: 0,
    bottom: 0,
    width: `${Math.max(360, dockLayout.leftWidth)}px`,
  };
}

export const RecoveryModal: React.FC = () => {
  const open = useAtlasStore((s) => s.recoveryModalOpen);
  const setOpen = useAtlasStore((s) => s.setRecoveryModalOpen);
  const pointProgress = useAtlasStore((s) => s.pointProgress);
  const dataset = useAtlasStore((s) => s.dataset);
  const restoreAutomaticPoint = useAtlasStore((s) => s.restoreAutomaticPoint);
  const dockLayout = useAtlasStore((s) => s.dockLayout);

  if (!open) return null;

  const autoRecords = Object.values(pointProgress).filter((r) => r.status === 'automatic');

  return (
    <div
      style={dockedOverlayStyle(dockLayout)}
      className={`fixed ${dockLayout.docked ? '' : 'inset-0'} z-50 bg-slate-950/60 backdrop-blur-sm flex items-center justify-center p-4`}
    >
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

const RESET_SCOPE_OPTIONS: {
  scope: ResetProgressScope;
  title: string;
  description: string;
  danger?: boolean;
}[] = [
  {
    scope: 'points_only',
    title: '仅重置探索点位',
    description: '清空三图奇遇/宝箱打勾与撤销记录，保留 215 奇波与扫描档案',
  },
  {
    scope: 'chipo_only',
    title: '仅重置奇波星结',
    description: '清空奇波捕获/扫描进度，保留探索地图打勾',
  },
  {
    scope: 'all',
    title: '重置全部进度',
    description: '清空全部点位、奇波与扫描档案，保留主题与快捷键',
    danger: true,
  },
];

export const ProgressDataModal: React.FC = () => {
  const mode = useAtlasStore((s) => s.dataModalMode);
  const pendingRestorePath = useAtlasStore((s) => s.pendingRestorePath);
  const closeDataModal = useAtlasStore((s) => s.closeDataModal);
  const exportProgressBackup = useAtlasStore((s) => s.exportProgressBackup);
  const importProgressBackup = useAtlasStore((s) => s.importProgressBackup);
  const resetProgress = useAtlasStore((s) => s.resetProgress);
  const pushToast = useAtlasStore((s) => s.pushToast);
  const dockLayout = useAtlasStore((s) => s.dockLayout);

  const [resetScope, setResetScope] = useState<ResetProgressScope>('points_only');
  const [busyAction, setBusyAction] = useState<'backup' | 'restore' | 'reset' | null>(null);

  useEffect(() => {
    if (mode === 'reset') {
      setResetScope('points_only');
    }
    setBusyAction(null);
  }, [mode]);

  useEffect(() => {
    if (!mode) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !busyAction) {
        closeDataModal();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [mode, busyAction, closeDataModal]);

  if (!mode) return null;
  if (mode === 'restore' && !pendingRestorePath) return null;

  const isBusy = busyAction !== null;

  const handleQuickBackup = async () => {
    if (isBusy) return;
    setBusyAction('backup');
    try {
      const path = await pickBackupExportPath();
      if (path) {
        await exportProgressBackup(path);
      }
    } catch (err) {
      pushToast({ title: '无法打开导出对话框', detail: String(err), tone: 'warning' });
    } finally {
      setBusyAction(null);
    }
  };

  const handleConfirmRestore = async () => {
    if (!pendingRestorePath || isBusy) return;
    setBusyAction('restore');
    try {
      await importProgressBackup(pendingRestorePath);
    } finally {
      setBusyAction(null);
    }
  };

  const handleConfirmReset = async () => {
    if (isBusy) return;
    setBusyAction('reset');
    try {
      await resetProgress(resetScope);
    } finally {
      setBusyAction(null);
    }
  };

  return (
    <div
      onClick={() => {
        if (!isBusy) closeDataModal();
      }}
      style={dockedOverlayStyle(dockLayout)}
      className={`fixed ${dockLayout.docked ? '' : 'inset-0'} z-50 bg-slate-950/60 backdrop-blur-sm flex items-center justify-center p-4`}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="astral-glass rounded-2xl w-full max-w-lg flex flex-col overflow-hidden"
      >
        {/* Header */}
        <div className="px-4 py-3 border-b border-[var(--border-subtle)] flex items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-sm font-bold text-[var(--text-primary)]">
            {mode === 'restore' ? (
              <>
                <Upload className="w-4 h-4 text-sky-500 dark:text-sky-400" />
                <span>确认覆盖恢复进度备份</span>
              </>
            ) : (
              <>
                <Trash2 className="w-4 h-4 text-rose-500 dark:text-rose-400" />
                <span>重置本地探索进度</span>
              </>
            )}
          </div>
          <button
            disabled={isBusy}
            onClick={() => closeDataModal()}
            className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] disabled:opacity-40 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        {mode === 'restore' && pendingRestorePath ? (
          <div className="p-4 space-y-3">
            <div className="astral-card rounded-xl px-3.5 py-2.5 flex items-center gap-3">
              <div className="w-9 h-9 rounded-lg bg-sky-500/15 border border-sky-500/35 flex items-center justify-center shrink-0">
                <FileJson2 className="w-4.5 h-4.5 text-sky-600 dark:text-sky-400" />
              </div>
              <div className="min-w-0 flex-1">
                <div className="text-xs font-bold text-[var(--text-primary)] truncate">
                  {extractFileBasename(pendingRestorePath)}
                </div>
                <div
                  title={pendingRestorePath}
                  className="text-[11px] text-[var(--text-muted)] truncate mt-0.5"
                >
                  {pendingRestorePath}
                </div>
              </div>
            </div>

            <div className="rounded-xl bg-amber-500/10 border border-amber-500/35 px-3.5 py-2.5 flex items-start gap-2.5 text-xs text-amber-900 dark:text-amber-200 leading-relaxed">
              <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
              <span>
                恢复将覆盖当前本地点位、奇波星结与扫描档案，建议先备份当前进度，确认无误后再执行覆盖恢复。
              </span>
            </div>
          </div>
        ) : (
          <div className="p-4 space-y-2.5" role="radiogroup" aria-label="选择重置进度范围">
            <p className="text-xs text-[var(--text-muted)]">
              请选择需要清空的数据范围。重置操作不可撤销，建议在清空前先导出一份完整备份。
            </p>
            <div className="space-y-2">
              {RESET_SCOPE_OPTIONS.map((opt) => {
                const selected = resetScope === opt.scope;
                return (
                  <button
                    key={opt.scope}
                    type="button"
                    role="radio"
                    aria-checked={selected}
                    disabled={isBusy}
                    onClick={() => setResetScope(opt.scope)}
                    className={`w-full text-left rounded-xl px-3.5 py-2.5 flex items-start gap-3 transition cursor-pointer disabled:opacity-60 ${
                      selected
                        ? opt.danger
                          ? 'bg-rose-500/12 border border-rose-500/55 shadow-[0_0_0_1px_rgba(244,63,94,0.18)]'
                          : 'astral-card-active'
                        : 'astral-card'
                    }`}
                  >
                    <span
                      className={`mt-0.5 w-4 h-4 rounded-full border-2 flex items-center justify-center shrink-0 transition ${
                        selected
                          ? opt.danger
                            ? 'border-rose-500'
                            : 'border-sky-500'
                          : 'border-[var(--border-strong)]'
                      }`}
                    >
                      {selected && (
                        <span
                          className={`w-2 h-2 rounded-full ${
                            opt.danger ? 'bg-rose-500' : 'bg-sky-500'
                          }`}
                        />
                      )}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-xs font-bold text-[var(--text-primary)]">
                          {opt.title}
                        </span>
                        {opt.danger && (
                          <span className="px-1.5 py-0.2 rounded bg-rose-500/15 border border-rose-500/40 text-rose-700 dark:text-rose-300 text-[10px] font-semibold">
                            清空全部
                          </span>
                        )}
                      </div>
                      <p className="text-[11px] text-[var(--text-muted)] mt-0.5 leading-snug">
                        {opt.description}
                      </p>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {/* Footer */}
        <div className="px-4 py-3 border-t border-[var(--border-subtle)] bg-[var(--surface-subtle)] flex items-center justify-between gap-2 flex-wrap">
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void handleQuickBackup()}
            className="h-8 px-3 rounded-lg astral-subtle hover:border-sky-500/45 text-xs font-medium flex items-center gap-1.5 disabled:opacity-45 cursor-pointer"
          >
            {busyAction === 'backup' ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin text-sky-500" />
            ) : (
              <Download className="w-3.5 h-3.5 text-sky-500" />
            )}
            <span>{mode === 'restore' ? '先备份当前进度' : '先导出一份备份'}</span>
          </button>

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={isBusy}
              onClick={() => closeDataModal()}
              className="h-8 px-3 rounded-lg astral-subtle text-xs font-medium disabled:opacity-45 cursor-pointer"
            >
              取消
            </button>
            {mode === 'restore' ? (
              <button
                type="button"
                disabled={isBusy}
                onClick={() => void handleConfirmRestore()}
                className="h-8 px-3.5 rounded-lg bg-gradient-to-r from-sky-500 to-teal-400 hover:from-sky-400 hover:to-teal-300 disabled:opacity-50 text-slate-950 font-bold text-xs flex items-center gap-1.5 shadow-sm cursor-pointer"
              >
                {busyAction === 'restore' ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Upload className="w-3.5 h-3.5" />
                )}
                <span>{busyAction === 'restore' ? '恢复中…' : '确认覆盖恢复'}</span>
              </button>
            ) : (
              <button
                type="button"
                disabled={isBusy}
                onClick={() => void handleConfirmReset()}
                className="h-8 px-3.5 rounded-lg bg-rose-500 hover:bg-rose-400 disabled:opacity-50 text-white font-bold text-xs flex items-center gap-1.5 shadow-sm cursor-pointer"
              >
                {busyAction === 'reset' ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Trash2 className="w-3.5 h-3.5" />
                )}
                <span>{busyAction === 'reset' ? '重置中…' : '确认重置'}</span>
              </button>
            )}
          </div>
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
  const dockLayout = useAtlasStore((s) => s.dockLayout);

  return (
    <>
      {/* Fullscreen Scene Photo Lightbox */}
      {lightbox && (
        <div
          onClick={() => setLightbox(null)}
          style={dockedOverlayStyle(dockLayout)}
          className={`fixed ${dockLayout.docked ? 'p-3' : 'inset-0 p-8'} z-50 bg-slate-950/80 backdrop-blur-md flex items-center justify-center cursor-zoom-out`}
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
      <div
        style={
          dockLayout.docked
            ? { maxWidth: `${Math.max(336, dockLayout.leftWidth - 24)}px` }
            : undefined
        }
        className={`fixed z-50 flex flex-col gap-2 pointer-events-none ${
          dockLayout.docked
            ? 'bottom-14 left-3 items-start'
            : 'bottom-5 left-1/2 -translate-x-1/2 items-center'
        }`}
      >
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
