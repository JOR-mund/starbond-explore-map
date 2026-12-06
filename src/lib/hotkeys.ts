import type { HotkeyBindings } from '@/types/atlas';

export type HotkeySlot = keyof HotkeyBindings;

export const DEFAULT_HOTKEYS: HotkeyBindings = {
  guideHotkey: 'F7',
  toggleHotkey: 'Alt+M',
  stopHotkey: 'F8',
};

export const HOTKEY_SLOT_LABELS: Record<HotkeySlot, string> = {
  guideHotkey: '完成当前指引点 / 打卡',
  toggleHotkey: '呼出 / 收起大地图',
  stopHotkey: '急停自动扫图',
};

export type KeyboardCaptureResult =
  | { ok: true; value: string }
  | { ok: false; reason: string; cancelled?: boolean };

const PURE_MODIFIER_CODES = new Set([
  'ControlLeft',
  'ControlRight',
  'AltLeft',
  'AltRight',
  'ShiftLeft',
  'ShiftRight',
  'MetaLeft',
  'MetaRight',
]);

const SAFE_SINGLE_CODES: Record<string, string> = {
  Numpad0: 'Numpad0',
  Numpad1: 'Numpad1',
  Numpad2: 'Numpad2',
  Numpad3: 'Numpad3',
  Numpad4: 'Numpad4',
  Numpad5: 'Numpad5',
  Numpad6: 'Numpad6',
  Numpad7: 'Numpad7',
  Numpad8: 'Numpad8',
  Numpad9: 'Numpad9',
  NumpadAdd: 'NumpadAdd',
  NumpadSubtract: 'NumpadSubtract',
  NumpadMultiply: 'NumpadMultiply',
  NumpadDivide: 'NumpadDivide',
  NumpadDecimal: 'NumpadDecimal',
  Backquote: 'Backquote',
  Minus: 'Minus',
  Equal: 'Equal',
  BracketLeft: 'BracketLeft',
  BracketRight: 'BracketRight',
  Backslash: 'Backslash',
  Semicolon: 'Semicolon',
  Quote: 'Quote',
  Comma: 'Comma',
  Period: 'Period',
  Slash: 'Slash',
  Insert: 'Insert',
  Delete: 'Delete',
  Home: 'Home',
  End: 'End',
  PageUp: 'PageUp',
  PageDown: 'PageDown',
  ArrowUp: 'Up',
  ArrowDown: 'Down',
  ArrowLeft: 'Left',
  ArrowRight: 'Right',
};

const MODIFIER_REQUIRED_CODES: Record<string, string> = {
  Space: 'Space',
  Tab: 'Tab',
  Enter: 'Enter',
};

const DISPLAY_TOKEN_MAP: Record<string, string> = {
  ctrl: 'Ctrl',
  alt: 'Alt',
  shift: 'Shift',
  mouse4: '鼠标侧键4',
  mouse5: '鼠标侧键5',
  mousemiddle: '鼠标中键',
  backquote: '`',
  minus: '-',
  equal: '=',
  bracketleft: '[',
  bracketright: ']',
  backslash: '\\',
  semicolon: ';',
  quote: "'",
  comma: ',',
  period: '.',
  slash: '/',
  space: 'Space',
  tab: 'Tab',
  enter: 'Enter',
  insert: 'Ins',
  delete: 'Del',
  home: 'Home',
  end: 'End',
  pageup: 'PgUp',
  pagedown: 'PgDn',
  up: '↑',
  down: '↓',
  left: '←',
  right: '→',
  numpad0: '小键盘0',
  numpad1: '小键盘1',
  numpad2: '小键盘2',
  numpad3: '小键盘3',
  numpad4: '小键盘4',
  numpad5: '小键盘5',
  numpad6: '小键盘6',
  numpad7: '小键盘7',
  numpad8: '小键盘8',
  numpad9: '小键盘9',
  numpadadd: '小键盘+',
  numpadsubtract: '小键盘-',
  numpadmultiply: '小键盘*',
  numpaddivide: '小键盘/',
  numpaddecimal: '小键盘.',
};

function formatWithModifiers(
  token: string,
  mods: { ctrlKey: boolean; altKey: boolean; shiftKey: boolean },
): string {
  const parts: string[] = [];
  if (mods.ctrlKey) parts.push('Ctrl');
  if (mods.altKey) parts.push('Alt');
  if (mods.shiftKey) parts.push('Shift');
  parts.push(token);
  return parts.join('+');
}

function mapKeyboardCode(code: string): { token: string; requiresCtrlOrAlt: boolean } | null {
  if (/^Key[A-Z]$/.test(code)) {
    return { token: code.slice(3), requiresCtrlOrAlt: true };
  }
  if (/^Digit[0-9]$/.test(code)) {
    return { token: code.slice(5), requiresCtrlOrAlt: true };
  }
  const fMatch = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code);
  if (fMatch) {
    return { token: code, requiresCtrlOrAlt: false };
  }
  if (code in SAFE_SINGLE_CODES) {
    return { token: SAFE_SINGLE_CODES[code], requiresCtrlOrAlt: false };
  }
  if (code in MODIFIER_REQUIRED_CODES) {
    return { token: MODIFIER_REQUIRED_CODES[code], requiresCtrlOrAlt: true };
  }
  return null;
}

export function isHotkeyEnabled(spec: string | null | undefined): boolean {
  if (!spec) return false;
  const trimmed = spec.trim();
  return trimmed.length > 0 && trimmed.toLowerCase() !== 'disabled';
}

export function keyboardEventToHotkey(
  e: Pick<KeyboardEvent, 'code' | 'key' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
): KeyboardCaptureResult {
  const code = e.code || '';

  if (code === 'Escape') {
    if (!e.ctrlKey && !e.altKey && !e.shiftKey) {
      return { ok: false, reason: '已取消录制', cancelled: true };
    }
    return { ok: false, reason: '不支持绑定 Escape 键，请改用其他按键' };
  }

  if (PURE_MODIFIER_CODES.has(code)) {
    return { ok: false, reason: 'modifier_only' };
  }

  const mapped = mapKeyboardCode(code);
  if (!mapped) {
    return {
      ok: false,
      reason: '暂不支持该按键，请改用功能键、符号键、小键盘、组合键或鼠标侧键',
    };
  }

  if (mapped.requiresCtrlOrAlt && !e.ctrlKey && !e.altKey) {
    return {
      ok: false,
      reason: '字母/数字键请配合 Ctrl 或 Alt 组合使用（避免与游戏移动/交互键冲突）',
    };
  }

  return {
    ok: true,
    value: formatWithModifiers(mapped.token, e),
  };
}

export function mouseEventToHotkey(
  e: Pick<MouseEvent, 'button' | 'ctrlKey' | 'altKey' | 'shiftKey'>,
): { ok: true; value: string } | null {
  let token: string | null = null;
  if (e.button === 3) {
    token = 'Mouse4';
  } else if (e.button === 4) {
    token = 'Mouse5';
  } else if (e.button === 1) {
    token = 'MouseMiddle';
  }
  if (!token) return null;
  return {
    ok: true,
    value: formatWithModifiers(token, e),
  };
}

export function findHotkeyConflict(
  bindings: HotkeyBindings,
  slot: HotkeySlot,
  candidate: string,
): HotkeySlot | null {
  const normalized = candidate.trim().toLowerCase();
  if (!normalized || normalized === 'disabled') {
    return null;
  }
  const slots: HotkeySlot[] = ['guideHotkey', 'toggleHotkey', 'stopHotkey'];
  for (const other of slots) {
    if (other === slot) continue;
    const otherVal = (bindings[other] ?? '').trim().toLowerCase();
    if (otherVal && otherVal !== 'disabled' && otherVal === normalized) {
      return other;
    }
  }
  return null;
}

export function formatHotkeyDisplay(spec: string | null | undefined): string {
  if (!isHotkeyEnabled(spec)) {
    return '已关闭';
  }
  const tokens = spec!
    .trim()
    .split('+')
    .map((part) => part.trim())
    .filter((part) => part.length > 0);

  if (tokens.length === 0) {
    return '已关闭';
  }

  return tokens
    .map((raw) => {
      const lower = raw.toLowerCase();
      if (lower in DISPLAY_TOKEN_MAP) {
        return DISPLAY_TOKEN_MAP[lower];
      }
      if (/^f([1-9]|1[0-9]|2[0-4])$/.test(lower) || /^[a-z0-9]$/.test(lower)) {
        return raw.toUpperCase();
      }
      return raw;
    })
    .join('+');
}
