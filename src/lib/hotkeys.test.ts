import { describe, expect, it } from 'vitest';
import {
  DEFAULT_HOTKEYS,
  findHotkeyConflict,
  formatHotkeyDisplay,
  isHotkeyEnabled,
  keyboardEventToHotkey,
  mouseEventToHotkey,
} from '@/lib/hotkeys';

function kb(
  code: string,
  opts: Partial<{ key: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean }> = {},
) {
  return {
    code,
    key: opts.key ?? '',
    ctrlKey: opts.ctrlKey ?? false,
    altKey: opts.altKey ?? false,
    shiftKey: opts.shiftKey ?? false,
  };
}

describe('hotkeys pure helpers', () => {
  it('defines canonical defaults and enabled check', () => {
    expect(DEFAULT_HOTKEYS).toEqual({
      guideHotkey: 'F7',
      toggleHotkey: 'Alt+M',
      stopHotkey: 'F8',
    });
    expect(isHotkeyEnabled('F7')).toBe(true);
    expect(isHotkeyEnabled('disabled')).toBe(false);
    expect(isHotkeyEnabled('DISABLED')).toBe(false);
    expect(isHotkeyEnabled('')).toBe(false);
    expect(isHotkeyEnabled(null)).toBe(false);
    expect(isHotkeyEnabled(undefined)).toBe(false);
  });

  it('handles Escape cancellation and ignores pure modifier keys', () => {
    expect(keyboardEventToHotkey(kb('Escape', { key: 'Escape' }))).toEqual({
      ok: false,
      reason: '已取消录制',
      cancelled: true,
    });

    // Escape with modifier is rejected without cancelling
    const modEsc = keyboardEventToHotkey(kb('Escape', { ctrlKey: true }));
    expect(modEsc.ok).toBe(false);
    if (!modEsc.ok) {
      expect(modEsc.cancelled).toBeUndefined();
    }

    for (const modCode of [
      'ControlLeft',
      'ControlRight',
      'AltLeft',
      'AltRight',
      'ShiftLeft',
      'ShiftRight',
      'MetaLeft',
      'MetaRight',
    ]) {
      expect(keyboardEventToHotkey(kb(modCode, { ctrlKey: true }))).toEqual({
        ok: false,
        reason: 'modifier_only',
      });
    }
  });

  it('maps e.code reliably even under IME or Shift symbol distortion', () => {
    // IME active: e.key becomes 'Process', e.code stays 'KeyM'
    expect(keyboardEventToHotkey(kb('KeyM', { key: 'Process', altKey: true }))).toEqual({
      ok: true,
      value: 'Alt+M',
    });
    // Shift+Digit1 produces e.key='!', e.code stays 'Digit1' -> exact modifier order Ctrl+Alt+Shift+1
    expect(
      keyboardEventToHotkey(kb('Digit1', { key: '!', ctrlKey: true, altKey: true, shiftKey: true })),
    ).toEqual({
      ok: true,
      value: 'Ctrl+Alt+Shift+1',
    });
    expect(keyboardEventToHotkey(kb('KeyG', { key: 'g', altKey: true }))).toEqual({
      ok: true,
      value: 'Alt+G',
    });
    expect(keyboardEventToHotkey(kb('Space', { key: ' ', ctrlKey: true }))).toEqual({
      ok: true,
      value: 'Ctrl+Space',
    });
    expect(keyboardEventToHotkey(kb('Tab', { key: 'Tab', altKey: true }))).toEqual({
      ok: true,
      value: 'Alt+Tab',
    });
    expect(keyboardEventToHotkey(kb('Enter', { key: 'Enter', ctrlKey: true, shiftKey: true }))).toEqual({
      ok: true,
      value: 'Ctrl+Shift+Enter',
    });
  });

  it('rejects bare gameplay keys (letters, top-row digits, Space, Tab, Enter) with Chinese hint', () => {
    const bareKeys = ['KeyW', 'KeyF', 'Digit1', 'Digit0', 'Space', 'Tab', 'Enter'];
    for (const code of bareKeys) {
      const bare = keyboardEventToHotkey(kb(code));
      expect(bare.ok).toBe(false);
      if (!bare.ok) {
        expect(bare.reason).toContain('Ctrl 或 Alt');
      }

      // Shift-only is also rejected for gameplay keys (e.g. Shift+W sprint)
      const shiftOnly = keyboardEventToHotkey(kb(code, { shiftKey: true }));
      expect(shiftOnly.ok).toBe(false);
      if (!shiftOnly.ok) {
        expect(shiftOnly.reason).toContain('Ctrl 或 Alt');
      }
    }
  });

  it('accepts safe single keys (F1-F24, Backquote, Numpad, punctuation, arrows, nav keys)', () => {
    expect(keyboardEventToHotkey(kb('F1'))).toEqual({ ok: true, value: 'F1' });
    expect(keyboardEventToHotkey(kb('F7'))).toEqual({ ok: true, value: 'F7' });
    expect(keyboardEventToHotkey(kb('F24'))).toEqual({ ok: true, value: 'F24' });
    expect(keyboardEventToHotkey(kb('Backquote'))).toEqual({ ok: true, value: 'Backquote' });
    expect(keyboardEventToHotkey(kb('Numpad1'))).toEqual({ ok: true, value: 'Numpad1' });
    expect(keyboardEventToHotkey(kb('NumpadAdd'))).toEqual({ ok: true, value: 'NumpadAdd' });
    expect(keyboardEventToHotkey(kb('NumpadDecimal', { shiftKey: true }))).toEqual({
      ok: true,
      value: 'Shift+NumpadDecimal',
    });
    expect(keyboardEventToHotkey(kb('Minus'))).toEqual({ ok: true, value: 'Minus' });
    expect(keyboardEventToHotkey(kb('Equal'))).toEqual({ ok: true, value: 'Equal' });
    expect(keyboardEventToHotkey(kb('BracketLeft'))).toEqual({ ok: true, value: 'BracketLeft' });
    expect(keyboardEventToHotkey(kb('BracketRight'))).toEqual({ ok: true, value: 'BracketRight' });
    expect(keyboardEventToHotkey(kb('Backslash'))).toEqual({ ok: true, value: 'Backslash' });
    expect(keyboardEventToHotkey(kb('Semicolon'))).toEqual({ ok: true, value: 'Semicolon' });
    expect(keyboardEventToHotkey(kb('Quote'))).toEqual({ ok: true, value: 'Quote' });
    expect(keyboardEventToHotkey(kb('Comma'))).toEqual({ ok: true, value: 'Comma' });
    expect(keyboardEventToHotkey(kb('Period'))).toEqual({ ok: true, value: 'Period' });
    expect(keyboardEventToHotkey(kb('Slash'))).toEqual({ ok: true, value: 'Slash' });
    expect(keyboardEventToHotkey(kb('Insert'))).toEqual({ ok: true, value: 'Insert' });
    expect(keyboardEventToHotkey(kb('Delete'))).toEqual({ ok: true, value: 'Delete' });
    expect(keyboardEventToHotkey(kb('Home'))).toEqual({ ok: true, value: 'Home' });
    expect(keyboardEventToHotkey(kb('End'))).toEqual({ ok: true, value: 'End' });
    expect(keyboardEventToHotkey(kb('PageUp'))).toEqual({ ok: true, value: 'PageUp' });
    expect(keyboardEventToHotkey(kb('PageDown'))).toEqual({ ok: true, value: 'PageDown' });
    expect(keyboardEventToHotkey(kb('ArrowUp'))).toEqual({ ok: true, value: 'Up' });
    expect(keyboardEventToHotkey(kb('ArrowDown'))).toEqual({ ok: true, value: 'Down' });
    expect(keyboardEventToHotkey(kb('ArrowLeft'))).toEqual({ ok: true, value: 'Left' });
    expect(keyboardEventToHotkey(kb('ArrowRight'))).toEqual({ ok: true, value: 'Right' });
  });

  it('rejects unmapped keyboard codes cleanly', () => {
    const res = keyboardEventToHotkey(kb('CapsLock'));
    expect(res.ok).toBe(false);
    if (!res.ok) {
      expect(res.reason).toContain('暂不支持');
    }
  });

  it('captures Mouse4, Mouse5, MouseMiddle (with optional modifiers) and ignores left/right clicks', () => {
    expect(
      mouseEventToHotkey({ button: 3, ctrlKey: false, altKey: false, shiftKey: false }),
    ).toEqual({ ok: true, value: 'Mouse4' });
    expect(
      mouseEventToHotkey({ button: 4, ctrlKey: false, altKey: false, shiftKey: false }),
    ).toEqual({ ok: true, value: 'Mouse5' });
    expect(
      mouseEventToHotkey({ button: 1, ctrlKey: false, altKey: false, shiftKey: false }),
    ).toEqual({ ok: true, value: 'MouseMiddle' });
    expect(
      mouseEventToHotkey({ button: 3, ctrlKey: true, altKey: true, shiftKey: true }),
    ).toEqual({ ok: true, value: 'Ctrl+Alt+Shift+Mouse4' });

    // Left (0) and Right (2) click must be ignored
    expect(
      mouseEventToHotkey({ button: 0, ctrlKey: false, altKey: false, shiftKey: false }),
    ).toBeNull();
    expect(
      mouseEventToHotkey({ button: 2, ctrlKey: true, altKey: false, shiftKey: false }),
    ).toBeNull();
  });

  it('detects conflicts case-insensitively while ignoring self and disabled', () => {
    const bindings = {
      guideHotkey: 'F7',
      toggleHotkey: 'Alt+M',
      stopHotkey: 'disabled',
    };

    expect(findHotkeyConflict(bindings, 'guideHotkey', 'alt+m')).toBe('toggleHotkey');
    expect(findHotkeyConflict(bindings, 'guideHotkey', 'F7')).toBeNull();
    expect(findHotkeyConflict(bindings, 'guideHotkey', 'disabled')).toBeNull();
    expect(findHotkeyConflict(bindings, 'toggleHotkey', 'DISABLED')).toBeNull();
    expect(findHotkeyConflict(bindings, 'stopHotkey', 'f7')).toBe('guideHotkey');
    expect(findHotkeyConflict(bindings, 'stopHotkey', 'Mouse4')).toBeNull();
  });

  it('formats hotkey display labels cleanly for Chinese UI pills', () => {
    expect(formatHotkeyDisplay('disabled')).toBe('已关闭');
    expect(formatHotkeyDisplay('')).toBe('已关闭');
    expect(formatHotkeyDisplay(null)).toBe('已关闭');
    expect(formatHotkeyDisplay(undefined)).toBe('已关闭');
    expect(formatHotkeyDisplay('F7')).toBe('F7');
    expect(formatHotkeyDisplay('Alt+M')).toBe('Alt+M');
    expect(formatHotkeyDisplay('Mouse4')).toBe('鼠标侧键4');
    expect(formatHotkeyDisplay('Mouse5')).toBe('鼠标侧键5');
    expect(formatHotkeyDisplay('MouseMiddle')).toBe('鼠标中键');
    expect(formatHotkeyDisplay('Ctrl+Mouse4')).toBe('Ctrl+鼠标侧键4');
    expect(formatHotkeyDisplay('Backquote')).toBe('`');
    expect(formatHotkeyDisplay('Numpad0')).toBe('小键盘0');
    expect(formatHotkeyDisplay('Numpad9')).toBe('小键盘9');
    expect(formatHotkeyDisplay('NumpadAdd')).toBe('小键盘+');
    expect(formatHotkeyDisplay('Ctrl+Alt+Up')).toBe('Ctrl+Alt+↑');
    expect(formatHotkeyDisplay('Delete')).toBe('Del');
  });
});
