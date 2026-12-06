import React, { useEffect, useRef, useState } from 'react';
import {
  AlertTriangle,
  Ban,
  Check,
  CheckCircle2,
  Keyboard,
  Loader2,
  Map,
  MousePointerClick,
  OctagonX,
  RotateCcw,
  X,
} from 'lucide-react';
import {
  DEFAULT_HOTKEYS,
  findHotkeyConflict,
  formatHotkeyDisplay,
  HOTKEY_SLOT_LABELS,
  isHotkeyEnabled,
  keyboardEventToHotkey,
  mouseEventToHotkey,
  type HotkeySlot,
} from '@/lib/hotkeys';
import { atlasApi } from '@/lib/ipc';
import { useAtlasStore } from '@/stores/atlasStore';
import type { DockLayoutState, HotkeyBindings } from '@/types/atlas';

function dockedOverlayStyle(dockLayout: DockLayoutState): React.CSSProperties | undefined {
  if (!dockLayout.docked) return undefined;
  return {
    left: 0,
    top: 0,
    bottom: 0,
    width: `${Math.max(360, dockLayout.leftWidth)}px`,
  };
}

interface SlotConfig {
  slot: HotkeySlot;
  title: string;
  description: string;
  defaultKey: string;
  presets: string[];
  accentClass: string;
  icon: React.ReactNode;
}

const HOTKEY_SLOTS: SlotConfig[] = [
  {
    slot: 'guideHotkey',
    title: '完成当前指引点 / 打卡',
    description: '奇遇/奇波完成、偷蛋路线打卡',
    defaultKey: DEFAULT_HOTKEYS.guideHotkey,
    presets: ['F7', 'F6', 'F9', 'Alt+G', 'Mouse4'],
    accentClass: 'text-sky-500 dark:text-sky-400',
    icon: <CheckCircle2 className="w-4 h-4 text-sky-500 dark:text-sky-400 shrink-0" />,
  },
  {
    slot: 'toggleHotkey',
    title: '呼出 / 收起大地图',
    description: '悬浮窗模式随时呼出主工作台',
    defaultKey: DEFAULT_HOTKEYS.toggleHotkey,
    presets: ['Alt+M', 'Alt+Q', 'Backquote', 'Mouse5'],
    accentClass: 'text-teal-500 dark:text-teal-400',
    icon: <Map className="w-4 h-4 text-teal-500 dark:text-teal-400 shrink-0" />,
  },
  {
    slot: 'stopHotkey',
    title: '急停自动扫图 / 自动化',
    description: '扫描图鉴或自动读取时一键紧急停止',
    defaultKey: DEFAULT_HOTKEYS.stopHotkey,
    presets: ['F8', 'F10', 'F12', 'Delete'],
    accentClass: 'text-rose-500 dark:text-rose-400',
    icon: <OctagonX className="w-4 h-4 text-rose-500 dark:text-rose-400 shrink-0" />,
  },
];

interface InlineErrorState {
  slot: HotkeySlot | 'global';
  message: string;
}

const HotkeySettingsModalImpl: React.FC = () => {
  const open = useAtlasStore((s) => s.hotkeyModalOpen);
  const closeModal = useAtlasStore((s) => s.closeHotkeyModal);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const toggleHotkey = useAtlasStore((s) => s.toggleHotkey);
  const stopHotkey = useAtlasStore((s) => s.stopHotkey);
  const dockLayout = useAtlasStore((s) => s.dockLayout);

  const [draft, setDraft] = useState<HotkeyBindings>({ ...DEFAULT_HOTKEYS });
  const [recordingSlot, setRecordingSlot] = useState<HotkeySlot | null>(null);
  const [inlineError, setInlineError] = useState<InlineErrorState | null>(null);
  const [saving, setSaving] = useState(false);

  const draftRef = useRef<HotkeyBindings>(draft);
  draftRef.current = draft;
  const recordingActiveRef = useRef(false);
  const lastMouseCaptureAtRef = useRef<number>(0);

  // Sync draft with live store values every time the modal opens
  useEffect(() => {
    if (open) {
      setDraft({ guideHotkey, toggleHotkey, stopHotkey });
      setRecordingSlot(null);
      setInlineError(null);
      setSaving(false);
    } else {
      setRecordingSlot(null);
      setInlineError(null);
      setSaving(false);
    }
  }, [open, guideHotkey, toggleHotkey, stopHotkey]);

  // Pause native global hotkeys while recording; guaranteed cleanup on cancel, capture, close, or unmount
  const isRecording = open && recordingSlot !== null;
  useEffect(() => {
    if (!isRecording) {
      if (recordingActiveRef.current) {
        recordingActiveRef.current = false;
        void atlasApi.setHotkeyRecording(false).catch(() => {});
      }
      return;
    }

    recordingActiveRef.current = true;
    void atlasApi.setHotkeyRecording(true).catch(() => {});

    return () => {
      if (recordingActiveRef.current) {
        recordingActiveRef.current = false;
        void atlasApi.setHotkeyRecording(false).catch(() => {});
      }
    };
  }, [isRecording]);

  // Suppress WebView2 back/forward navigation on Mouse4/Mouse5 and middle-click scroll while modal is open
  useEffect(() => {
    if (!open) return;

    const suppressAuxNav = (e: MouseEvent) => {
      if (e.button === 3 || e.button === 4) {
        e.preventDefault();
        e.stopPropagation();
        return;
      }
      if (
        e.button === 1 &&
        (recordingActiveRef.current || Date.now() - lastMouseCaptureAtRef.current < 450)
      ) {
        e.preventDefault();
        e.stopPropagation();
      }
    };

    window.addEventListener('mouseup', suppressAuxNav, { capture: true });
    window.addEventListener('auxclick', suppressAuxNav, { capture: true });
    return () => {
      window.removeEventListener('mouseup', suppressAuxNav, { capture: true });
      window.removeEventListener('auxclick', suppressAuxNav, { capture: true });
    };
  }, [open]);

  // Close modal on Escape when NOT actively recording
  useEffect(() => {
    if (!open || recordingSlot !== null) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !saving) {
        e.preventDefault();
        closeModal();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [open, recordingSlot, saving, closeModal]);

  // Capture-phase keyboard & mouse side/middle button recorder
  useEffect(() => {
    if (!open || !recordingSlot) return;

    const applyCandidate = (candidate: string) => {
      const conflict = findHotkeyConflict(draftRef.current, recordingSlot, candidate);
      if (conflict) {
        setInlineError({
          slot: recordingSlot,
          message: `「${formatHotkeyDisplay(candidate)}」已被「${HOTKEY_SLOT_LABELS[conflict]}」占用，请换一个按键或先修改冲突项`,
        });
        return;
      }
      setDraft((prev) => ({ ...prev, [recordingSlot]: candidate }));
      setInlineError(null);
      setRecordingSlot(null);
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;

      const res = keyboardEventToHotkey(e);
      if (!res.ok) {
        if (res.cancelled) {
          setRecordingSlot(null);
          setInlineError(null);
          return;
        }
        if (res.reason === 'modifier_only') {
          return;
        }
        setInlineError({ slot: recordingSlot, message: res.reason });
        return;
      }

      applyCandidate(res.value);
    };

    const handleMouseDown = (e: MouseEvent) => {
      const res = mouseEventToHotkey(e);
      if (!res) return;
      e.preventDefault();
      e.stopPropagation();
      lastMouseCaptureAtRef.current = Date.now();
      applyCandidate(res.value);
    };

    const handleAuxClick = (e: MouseEvent) => {
      if (e.button === 1 || e.button === 3 || e.button === 4) {
        e.preventDefault();
        e.stopPropagation();
      }
    };

    const handleWindowBlur = () => {
      setRecordingSlot(null);
      setInlineError(null);
    };

    window.addEventListener('keydown', handleKeyDown, { capture: true });
    window.addEventListener('mousedown', handleMouseDown, { capture: true });
    window.addEventListener('auxclick', handleAuxClick, { capture: true });
    window.addEventListener('blur', handleWindowBlur);

    return () => {
      window.removeEventListener('keydown', handleKeyDown, { capture: true });
      window.removeEventListener('mousedown', handleMouseDown, { capture: true });
      window.removeEventListener('auxclick', handleAuxClick, { capture: true });
      window.removeEventListener('blur', handleWindowBlur);
    };
  }, [open, recordingSlot]);

  if (!open) return null;

  const handleClose = () => {
    if (saving) return;
    setRecordingSlot(null);
    closeModal();
  };

  const handleSelectPreset = (slot: HotkeySlot, preset: string) => {
    if (saving) return;
    const conflict = findHotkeyConflict(draft, slot, preset);
    if (conflict) {
      setInlineError({
        slot,
        message: `「${formatHotkeyDisplay(preset)}」已被「${HOTKEY_SLOT_LABELS[conflict]}」占用，请先调整冲突项`,
      });
      return;
    }
    setDraft((prev) => ({ ...prev, [slot]: preset }));
    setInlineError(null);
    if (recordingSlot === slot) {
      setRecordingSlot(null);
    }
  };

  const handleDisableSlot = (slot: HotkeySlot) => {
    if (saving) return;
    setDraft((prev) => ({ ...prev, [slot]: 'disabled' }));
    if (inlineError?.slot === slot) {
      setInlineError(null);
    }
    if (recordingSlot === slot) {
      setRecordingSlot(null);
    }
  };

  const handleResetDefaults = () => {
    if (saving) return;
    setDraft({ ...DEFAULT_HOTKEYS });
    setRecordingSlot(null);
    setInlineError(null);
  };

  const handleSave = async () => {
    if (saving) return;
    setRecordingSlot(null);

    const slots: HotkeySlot[] = ['guideHotkey', 'toggleHotkey', 'stopHotkey'];
    for (const slot of slots) {
      const conflict = findHotkeyConflict(draft, slot, draft[slot]);
      if (conflict) {
        setInlineError({
          slot,
          message: `「${formatHotkeyDisplay(draft[slot])}」与「${HOTKEY_SLOT_LABELS[conflict]}」冲突，请修改后再保存`,
        });
        return;
      }
    }

    setSaving(true);
    setInlineError(null);
    try {
      const ok = await useAtlasStore.getState().setHotkeys(draft);
      if (ok) {
        closeModal();
      } else {
        const latestDetail = useAtlasStore.getState().toasts.at(-1)?.detail;
        setInlineError({
          slot: 'global',
          message: latestDetail || '保存快捷键失败，请检查按键是否被系统占用或存在冲突',
        });
      }
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      onClick={handleClose}
      style={dockedOverlayStyle(dockLayout)}
      className={`fixed ${dockLayout.docked ? 'p-3' : 'inset-0 p-4'} z-50 bg-slate-950/60 backdrop-blur-sm flex items-center justify-center`}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="hotkey-settings-title"
        onClick={(e) => e.stopPropagation()}
        className="astral-glass rounded-2xl w-full max-w-lg max-h-[88vh] flex flex-col overflow-hidden"
      >
        {/* Header */}
        <div className="px-4 py-3 border-b border-[var(--border-subtle)] flex items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2 min-w-0">
            <div className="w-7 h-7 rounded-lg bg-sky-500/15 border border-sky-500/35 flex items-center justify-center shrink-0">
              <Keyboard className="w-4 h-4 text-sky-600 dark:text-sky-400" />
            </div>
            <div className="min-w-0">
              <h2
                id="hotkey-settings-title"
                className="text-sm font-bold text-[var(--text-primary)] truncate"
              >
                自定义全局快捷键
              </h2>
              <p className="text-[11px] text-[var(--text-muted)] truncate">
                点击键帽录制 · 支持组合键、功能键、符号、小键盘及鼠标侧键
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={saving}
            onClick={handleClose}
            aria-label="关闭自定义快捷键设置"
            className="w-7 h-7 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] disabled:opacity-40 shrink-0 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-3.5 overflow-y-auto space-y-2.5 flex-1">
          {inlineError?.slot === 'global' && (
            <div className="rounded-xl bg-amber-500/12 border border-amber-500/45 px-3 py-2 flex items-start gap-2 text-xs text-amber-800 dark:text-amber-200 leading-snug">
              <AlertTriangle className="w-4 h-4 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
              <span>{inlineError.message}</span>
            </div>
          )}

          {HOTKEY_SLOTS.map((cfg) => {
            const currentVal = draft[cfg.slot];
            const isSlotRecording = recordingSlot === cfg.slot;
            const isDisabled = !isHotkeyEnabled(currentVal);
            const slotError = inlineError?.slot === cfg.slot ? inlineError.message : null;

            return (
              <div
                key={cfg.slot}
                className={`rounded-xl p-3 border transition ${
                  isSlotRecording
                    ? 'bg-sky-500/10 border-sky-400/75 shadow-[0_0_0_2px_rgba(56,189,248,0.22),0_0_20px_rgba(56,189,248,0.16)]'
                    : 'astral-card'
                }`}
              >
                {/* Slot Header */}
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-start gap-2 min-w-0">
                    <div className="mt-0.5">{cfg.icon}</div>
                    <div className="min-w-0">
                      <div className="text-xs font-bold text-[var(--text-primary)] leading-tight">
                        {cfg.title}
                      </div>
                      <div className="text-[11px] text-[var(--text-muted)] mt-0.5 leading-snug">
                        {cfg.description}
                      </div>
                    </div>
                  </div>
                  <span className="px-1.5 py-0.5 rounded bg-[var(--surface-subtle)] border border-[var(--border-subtle)] text-[10px] font-mono text-[var(--text-muted)] shrink-0">
                    默认 {formatHotkeyDisplay(cfg.defaultKey)}
                  </span>
                </div>

                {/* Interactive Keycap Recorder + Disable Button */}
                <div className="mt-2.5 flex items-center gap-2">
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => {
                      setInlineError(null);
                      setRecordingSlot((prev) => (prev === cfg.slot ? null : cfg.slot));
                    }}
                    className={`flex-1 min-w-0 h-9 px-3 rounded-xl border text-xs font-semibold flex items-center justify-between gap-2 transition cursor-pointer disabled:opacity-50 ${
                      isSlotRecording
                        ? 'bg-sky-500/20 border-sky-400 text-sky-900 dark:text-sky-100 animate-pulse'
                        : isDisabled
                          ? 'bg-[var(--surface-subtle)] border-dashed border-[var(--border-strong)] text-[var(--text-muted)] hover:border-sky-500/50 hover:text-[var(--text-primary)]'
                          : 'bg-[var(--surface-input)] border-[var(--border-strong)] hover:border-sky-500/65 text-[var(--text-primary)] shadow-inner'
                    }`}
                  >
                    {isSlotRecording ? (
                      <span className="flex items-center gap-1.5 truncate text-sky-700 dark:text-sky-200">
                        <span className="w-2 h-2 rounded-full bg-sky-400 shadow-[0_0_8px_#38bdf8] shrink-0" />
                        <span className="truncate">请按下新快捷键或鼠标侧键… (Esc 取消)</span>
                      </span>
                    ) : (
                      <>
                        <span className="font-mono text-xs font-bold truncate">
                          {formatHotkeyDisplay(currentVal)}
                        </span>
                        <span className="text-[10.5px] font-normal text-[var(--text-muted)] flex items-center gap-1 shrink-0">
                          <MousePointerClick className="w-3 h-3" />
                          <span>点击录制</span>
                        </span>
                      </>
                    )}
                  </button>

                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => handleDisableSlot(cfg.slot)}
                    title="关闭此全局快捷键"
                    className={`h-9 px-2.5 rounded-xl border text-xs font-medium flex items-center gap-1 shrink-0 transition cursor-pointer disabled:opacity-50 ${
                      isDisabled
                        ? 'bg-rose-500/15 border-rose-500/45 text-rose-700 dark:text-rose-300'
                        : 'astral-subtle hover:border-rose-400/50 hover:text-rose-600 dark:hover:text-rose-300'
                    }`}
                  >
                    <Ban className="w-3.5 h-3.5 shrink-0" />
                    <span>禁用</span>
                  </button>
                </div>

                {/* Inline Error Banner for this slot */}
                {slotError && (
                  <div className="mt-2 rounded-lg bg-amber-500/12 border border-amber-500/40 px-2.5 py-1.5 flex items-start gap-1.5 text-[11px] text-amber-800 dark:text-amber-200 leading-snug">
                    <AlertTriangle className="w-3.5 h-3.5 text-amber-600 dark:text-amber-400 shrink-0 mt-0.5" />
                    <span>{slotError}</span>
                  </div>
                )}

                {/* Quick Preset Chips */}
                <div className="mt-2 flex items-center gap-1 flex-wrap">
                  <span className="text-[10px] text-[var(--text-muted)] mr-0.5">常用预设:</span>
                  {cfg.presets.map((preset) => {
                    const selected =
                      currentVal.trim().toLowerCase() === preset.trim().toLowerCase();
                    return (
                      <button
                        key={preset}
                        type="button"
                        disabled={saving}
                        onClick={() => handleSelectPreset(cfg.slot, preset)}
                        className={`h-6 px-2 rounded-md border text-[10.5px] font-medium transition cursor-pointer disabled:opacity-45 ${
                          selected
                            ? 'bg-sky-500/20 border-sky-500/55 text-sky-800 dark:text-sky-200 font-semibold'
                            : 'astral-subtle'
                        }`}
                      >
                        {formatHotkeyDisplay(preset)}
                      </button>
                    );
                  })}
                </div>
              </div>
            );
          })}

          <div className="rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)] px-3 py-2 text-[11px] text-[var(--text-muted)] leading-relaxed">
            提示：为避免误触《蓝色星原》移动与交互键，字母/数字/空格键需搭配{' '}
            <span className="font-mono text-[var(--text-secondary)]">Ctrl</span> 或{' '}
            <span className="font-mono text-[var(--text-secondary)]">Alt</span>；功能键（
            <span className="font-mono text-[var(--text-secondary)]">F1-F12</span>）、波浪号{' '}
            <span className="font-mono text-[var(--text-secondary)]">`</span>、小键盘及鼠标侧键（
            <span className="font-mono text-[var(--text-secondary)]">侧键4/5/中键</span>）支持单键直接绑定。
          </div>
        </div>

        {/* Footer */}
        <div className="px-4 py-3 border-t border-[var(--border-subtle)] bg-[var(--surface-subtle)] flex items-center justify-between gap-2 flex-wrap shrink-0">
          <button
            type="button"
            disabled={saving}
            onClick={handleResetDefaults}
            className="h-8 px-2.5 rounded-lg astral-subtle hover:border-sky-500/45 text-[11px] font-medium flex items-center gap-1.5 disabled:opacity-45 cursor-pointer"
          >
            <RotateCcw className="w-3.5 h-3.5 text-sky-500 shrink-0" />
            <span>恢复全部默认 (F7 / Alt+M / F8)</span>
          </button>

          <div className="flex items-center gap-2 ml-auto">
            <button
              type="button"
              disabled={saving}
              onClick={handleClose}
              className="h-8 px-3 rounded-lg astral-subtle text-xs font-medium disabled:opacity-45 cursor-pointer"
            >
              取消
            </button>
            <button
              type="button"
              disabled={saving}
              onClick={() => void handleSave()}
              className="h-8 px-3.5 rounded-lg bg-gradient-to-r from-sky-500 to-teal-400 hover:from-sky-400 hover:to-teal-300 disabled:opacity-50 text-slate-950 font-bold text-xs flex items-center gap-1.5 shadow-sm cursor-pointer"
            >
              {saving ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Check className="w-3.5 h-3.5" />
              )}
              <span>{saving ? '保存中…' : '保存并生效'}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

export const HotkeySettingsModal = React.memo(HotkeySettingsModalImpl);
