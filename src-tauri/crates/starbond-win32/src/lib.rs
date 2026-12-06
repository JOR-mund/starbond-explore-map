use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;

mod bounds_policy;
pub use bounds_policy::*;

pub const EXPECTED_WIDTH: i32 = 1920;
pub const EXPECTED_HEIGHT: i32 = 1080;
pub const MIN_SIXTEEN_UNITS: i32 = 50; // 800x450
pub const MAX_SIXTEEN_UNITS: i32 = 320; // 5120x2880 (up to 5K UHD)

#[derive(Debug, Error)]
pub enum Win32Error {
    #[error("{0}")]
    WindowUnavailable(String),
    #[error("游戏按钮被其他窗口遮挡，请重新开始。")]
    PointOccluded,
    #[error("{0}")]
    InputRejected(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn right(self) -> i32 {
        self.x + self.width
    }
    pub fn bottom(self) -> i32 {
        self.y + self.height
    }
    pub fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn contains_rect(self, inner: Rect) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.right() <= self.right()
            && inner.bottom() <= self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowIdentity {
    pub hwnd: isize,
    pub pid: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapLayout {
    pub companion_outer: Rect,
    pub game_outer: Rect,
    pub game_client: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LFrameLayout {
    pub companion_outer: Rect,
    pub game_outer: Rect,
    pub game_client: Rect,
    pub left_width: i32,
    pub top_height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRgnDiagnostic {
    pub region_type: String,
    pub bounding_box: Option<Rect>,
    pub rect_count: usize,
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElevationStatus {
    pub app_elevated: bool,
    pub game_running: bool,
    pub game_elevated: Option<bool>,
    pub needs_elevation: bool,
}

impl ElevationStatus {
    pub fn new(app_elevated: bool, game_running: bool, game_elevated: Option<bool>) -> Self {
        Self {
            app_elevated,
            game_running,
            game_elevated,
            needs_elevation: !app_elevated,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Win32DesktopDiagnostics {
    pub companion_hwnd: isize,
    pub companion_outer: Option<Rect>,
    pub companion_client: Option<Rect>,
    pub companion_minimized: bool,
    pub companion_topmost: bool,
    pub companion_rgn: WindowRgnDiagnostic,
    pub game_probe_ok: bool,
    pub game_probe_error: Option<String>,
    pub game_hwnd: Option<isize>,
    pub game_pid: Option<u32>,
    pub game_outer: Option<Rect>,
    pub game_client: Option<Rect>,
    pub game_ratio_diff_16x9: Option<i32>,
    pub game_minimized: bool,
    pub game_maximized: bool,
    pub game_has_parent: bool,
    pub foreground_hwnd: isize,
    pub foreground_role: String,
    pub companion_directly_behind_game: bool,
    pub game_directly_behind_companion: bool,
}

pub fn classify_region_type(code: i32) -> &'static str {
    match code {
        1 => "empty",
        2 => "simple",
        3 => "complex",
        _ => "none",
    }
}

pub fn classify_foreground_role(
    foreground_hwnd: isize,
    companion_hwnd: isize,
    game_hwnd: Option<isize>,
) -> &'static str {
    if foreground_hwnd != 0 && Some(foreground_hwnd) == game_hwnd {
        "game"
    } else if foreground_hwnd != 0 && foreground_hwnd == companion_hwnd {
        "companion"
    } else {
        "other"
    }
}

/// Compute L-shaped workstation layout:
/// Full-width top command ribbon (`top_height`) + Left unobstructed map column (`left_width`)
/// wrapping a physically cut-out bottom-right 16:9 game cavity (no forced HWND_TOPMOST hack!).
pub fn compute_l_frame_layout(
    companion_outer: Rect,
    game_frame_w: i32,
    game_frame_h: i32,
    min_left_w: i32,
    min_top_h: i32,
) -> Result<LFrameLayout, String> {
    let max_game_w = companion_outer.width - min_left_w - game_frame_w;
    let max_game_h = companion_outer.height - min_top_h - game_frame_h;
    let units = MAX_SIXTEEN_UNITS
        .min(max_game_w / 16)
        .min(max_game_h / 9);
    if units < MIN_SIXTEEN_UNITS {
        return Err(format!(
            "当前窗口可用空间 {}×{} 不足以并排停靠 16:9 游戏窗口，请扩大窗口或最大化。",
            companion_outer.width, companion_outer.height
        ));
    }
    let client_w = units * 16;
    let client_h = units * 9;
    let game_w = client_w + game_frame_w;
    let game_h = client_h + game_frame_h;
    let left_width = companion_outer.width - game_w;
    let top_height = companion_outer.height - game_h;
    let game_x = companion_outer.x + left_width;
    let game_y = companion_outer.y + top_height;

    Ok(LFrameLayout {
        companion_outer,
        game_outer: Rect {
            x: game_x,
            y: game_y,
            width: game_w,
            height: game_h,
        },
        game_client: Rect {
            x: game_x,
            y: game_y,
            width: client_w,
            height: client_h,
        },
        left_width,
        top_height,
    })
}

/// Compute modern side-by-side snap-dock layout:
/// Left full-height companion window + Right 16:9 game window (no L-shaped cavity or TOPMOST hack).
pub fn compute_snap_dock_layout(
    work_area: Rect,
    game_frame_w: i32,
    game_frame_h: i32,
    min_companion_w: i32,
) -> Result<SnapLayout, String> {
    let max_game_w = work_area.width - min_companion_w - game_frame_w;
    let max_game_h = work_area.height - game_frame_h;
    let units = MAX_SIXTEEN_UNITS
        .min(max_game_w / 16)
        .min(max_game_h / 9);
    if units < MIN_SIXTEEN_UNITS {
        return Err(format!(
            "当前工作区 {}×{} 空间不足以并排停靠 16:9 游戏窗口。",
            work_area.width, work_area.height
        ));
    }
    let client_w = units * 16;
    let client_h = units * 9;
    let game_w = client_w + game_frame_w;
    let game_h = client_h + game_frame_h;
    let companion_w = (work_area.width - game_w).max(min_companion_w);
    let game_x = work_area.x + companion_w;
    let game_y = work_area.y + (work_area.height - game_h) / 2;

    Ok(SnapLayout {
        companion_outer: Rect {
            x: work_area.x,
            y: work_area.y,
            width: companion_w,
            height: work_area.height,
        },
        game_outer: Rect {
            x: game_x,
            y: game_y,
            width: game_w,
            height: game_h,
        },
        game_client: Rect {
            x: game_x,
            y: game_y,
            width: client_w,
            height: client_h,
        },
    })
}

pub fn account_screen_point(client: Rect, ref_x: i32, ref_y: i32) -> (i32, i32) {
    (
        client.x + ref_x * client.width / EXPECTED_WIDTH,
        client.y + ref_y * client.height / EXPECTED_HEIGHT,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairedWindow {
    None,
    Companion,
    Game,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinimizeChange {
    pub target: PairedWindow,
    pub minimized: bool,
}

/// Bidirectional minimize / restore state machine between Companion and Game windows.
/// Prevents async Win32 ShowWindow ping-pong loops while keeping both windows linked as one unit.
#[derive(Debug, Clone, Default)]
pub struct WindowMinimizeLink {
    agreed_minimized: bool,
    pending: Option<MinimizeChange>,
    posted: bool,
    started_ms: i64,
    retry_at_ms: i64,
}

impl WindowMinimizeLink {
    pub fn reset(&mut self, minimized: bool) {
        self.agreed_minimized = minimized;
        self.pending = None;
        self.posted = false;
        self.started_ms = 0;
        self.retry_at_ms = 0;
    }

    pub fn observe(
        &mut self,
        companion_minimized: bool,
        game_minimized: bool,
        now_ms: i64,
    ) -> Option<MinimizeChange> {
        if let Some(pending) = self.pending {
            let follower_is_companion = pending.target == PairedWindow::Companion;
            let follower = if follower_is_companion {
                companion_minimized
            } else {
                game_minimized
            };
            let leader = if follower_is_companion {
                game_minimized
            } else {
                companion_minimized
            };
            let timed_out = self.posted && now_ms - self.started_ms >= 1600;
            if follower != pending.minimized
                && !timed_out
                && (self.posted || now_ms < self.retry_at_ms)
            {
                return None;
            }
            self.pending = None;
            if leader != follower {
                return Some(self.begin(pending.target, leader, now_ms));
            }
        }
        if companion_minimized == game_minimized {
            self.agreed_minimized = companion_minimized;
            return None;
        }
        if now_ms < self.retry_at_ms {
            return None;
        }
        let target = if companion_minimized == self.agreed_minimized {
            PairedWindow::Companion
        } else {
            PairedWindow::Game
        };
        Some(self.begin(target, !self.agreed_minimized, now_ms))
    }

    pub fn mark_failed(&mut self, now_ms: i64) {
        self.posted = false;
        self.retry_at_ms = now_ms + 500;
    }

    fn begin(&mut self, target: PairedWindow, minimized: bool, now_ms: i64) -> MinimizeChange {
        let change = MinimizeChange { target, minimized };
        self.pending = Some(change);
        self.started_ms = now_ms;
        self.posted = true;
        change
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeySpec {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub vk: i32,
}

/// Returns `true` when `spec` targets a mouse button (`MouseMiddle`, `Mouse4`, `Mouse5`)
/// that must be observed via `GetAsyncKeyState` polling rather than `RegisterHotKey`.
pub fn is_mouse_hotkey(spec: HotkeySpec) -> bool {
    matches!(spec.vk, 0x04 | 0x05 | 0x06)
}

fn canonical_vk_name(vk: i32) -> Option<String> {
    match vk {
        0x70..=0x87 => Some(format!("F{}", vk - 0x70 + 1)),
        0x41..=0x5A | 0x30..=0x39 => Some((vk as u8 as char).to_string()),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60)),
        0x6A => Some("NumpadMultiply".into()),
        0x6B => Some("NumpadAdd".into()),
        0x6D => Some("NumpadSubtract".into()),
        0x6E => Some("NumpadDecimal".into()),
        0x6F => Some("NumpadDivide".into()),
        0xC0 => Some("Backquote".into()),
        0xBD => Some("Minus".into()),
        0xBB => Some("Equal".into()),
        0xDB => Some("BracketLeft".into()),
        0xDD => Some("BracketRight".into()),
        0xDC => Some("Backslash".into()),
        0xBA => Some("Semicolon".into()),
        0xDE => Some("Quote".into()),
        0xBC => Some("Comma".into()),
        0xBE => Some("Period".into()),
        0xBF => Some("Slash".into()),
        0x20 => Some("Space".into()),
        0x09 => Some("Tab".into()),
        0x0D => Some("Enter".into()),
        0x1B => Some("Esc".into()),
        0x2D => Some("Insert".into()),
        0x2E => Some("Delete".into()),
        0x24 => Some("Home".into()),
        0x23 => Some("End".into()),
        0x21 => Some("PageUp".into()),
        0x22 => Some("PageDown".into()),
        0x26 => Some("Up".into()),
        0x28 => Some("Down".into()),
        0x25 => Some("Left".into()),
        0x27 => Some("Right".into()),
        0x05 => Some("Mouse4".into()),
        0x06 => Some("Mouse5".into()),
        0x04 => Some("MouseMiddle".into()),
        _ => None,
    }
}

/// Parse an accelerator string such as `"Alt+M"`, `"F7"`, `"Ctrl+Shift+Backquote"`,
/// `"Numpad1"`, or `"Mouse4"` into a Windows virtual-key + modifier specification.
/// Returns `None` for `"disabled"` / `"none"` / empty / multi-key / invalid input.
pub fn parse_hotkey_spec(spec: &str) -> Option<HotkeySpec> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("disabled")
        || trimmed.eq_ignore_ascii_case("none")
    {
        return None;
    }

    let mut alt = false;
    let mut ctrl = false;
    let mut shift = false;
    let mut key_token: Option<&str> = None;

    for raw in trimmed.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return None;
        }
        let lower = token.to_ascii_lowercase();
        match lower.as_str() {
            "alt" => alt = true,
            "ctrl" | "control" | "cmdorcontrol" | "cmdorctrl" => ctrl = true,
            "shift" => shift = true,
            _ => {
                if key_token.is_some() {
                    return None;
                }
                key_token = Some(token);
            }
        }
    }

    let key = key_token?.trim();
    let upper = key.to_ascii_uppercase();
    let vk: i32 = if let Some(num) = upper
        .strip_prefix('F')
        .filter(|s| !s.is_empty() && !s.starts_with('0'))
        .and_then(|s| s.parse::<u32>().ok())
    {
        if (1..=24).contains(&num) {
            0x70 + (num as i32 - 1) // VK_F1 = 0x70
        } else {
            return None;
        }
    } else if let Some(num) = upper
        .strip_prefix("NUMPAD")
        .and_then(|s| (s.len() == 1).then(|| s.as_bytes()[0]))
        .filter(|b| b.is_ascii_digit())
    {
        0x60 + (num - b'0') as i32
    } else if let Some(ch) = upper
        .strip_prefix("KEY")
        .and_then(|s| (s.len() == 1).then(|| s.as_bytes()[0]))
        .filter(|b| b.is_ascii_uppercase())
    {
        ch as i32
    } else if let Some(ch) = upper
        .strip_prefix("DIGIT")
        .and_then(|s| (s.len() == 1).then(|| s.as_bytes()[0]))
        .filter(|b| b.is_ascii_digit())
    {
        ch as i32
    } else if upper.len() == 1 {
        match upper.as_bytes()[0] {
            ch @ (b'A'..=b'Z' | b'0'..=b'9') => ch as i32,
            b'`' | b'~' => 0xC0,
            b'-' => 0xBD,
            b'=' => 0xBB,
            b'[' => 0xDB,
            b']' => 0xDD,
            b'\\' => 0xDC,
            b';' => 0xBA,
            b'\'' => 0xDE,
            b',' => 0xBC,
            b'.' => 0xBE,
            b'/' => 0xBF,
            _ => return None,
        }
    } else {
        match upper.as_str() {
            // Numpad operators
            "NUMPADMULTIPLY" => 0x6A,
            "NUMPADADD" => 0x6B,
            "NUMPADSUBTRACT" => 0x6D,
            "NUMPADDECIMAL" => 0x6E,
            "NUMPADDIVIDE" => 0x6F,
            // OEM / Punctuation
            "BACKQUOTE" => 0xC0,
            "MINUS" => 0xBD,
            "EQUAL" => 0xBB,
            "BRACKETLEFT" => 0xDB,
            "BRACKETRIGHT" => 0xDD,
            "BACKSLASH" => 0xDC,
            "SEMICOLON" => 0xBA,
            "QUOTE" => 0xDE,
            "COMMA" => 0xBC,
            "PERIOD" => 0xBE,
            "SLASH" => 0xBF,
            // Navigation / Control
            "SPACE" => 0x20,
            "TAB" => 0x09,
            "ENTER" | "RETURN" => 0x0D,
            "ESC" | "ESCAPE" => 0x1B,
            "INSERT" | "INS" => 0x2D,
            "DELETE" | "DEL" => 0x2E,
            "HOME" => 0x24,
            "END" => 0x23,
            "PAGEUP" => 0x21,
            "PAGEDOWN" => 0x22,
            "UP" | "ARROWUP" => 0x26,
            "DOWN" | "ARROWDOWN" => 0x28,
            "LEFT" | "ARROWLEFT" => 0x25,
            "RIGHT" | "ARROWRIGHT" => 0x27,
            // Mouse buttons
            "MOUSE4" | "XBUTTON1" => 0x05,
            "MOUSE5" | "XBUTTON2" => 0x06,
            "MOUSEMIDDLE" | "MIDDLECLICK" => 0x04,
            _ => return None,
        }
    };

    Some(HotkeySpec {
        alt,
        ctrl,
        shift,
        vk,
    })
}

/// Validate and normalize a user-supplied hotkey string into canonical `Ctrl+Alt+Shift+<Key>` form.
/// `"disabled"` / `"none"` / `""` normalize to `"disabled"`. Rejects bare `Esc`.
pub fn canonicalize_hotkey_spec(spec: &str) -> Result<String, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("disabled")
        || trimmed.eq_ignore_ascii_case("none")
    {
        return Ok("disabled".into());
    }

    let parsed =
        parse_hotkey_spec(trimmed).ok_or_else(|| format!("不支持的快捷键格式：{trimmed}"))?;

    if parsed.vk == 0x1B && !parsed.ctrl && !parsed.alt && !parsed.shift {
        return Err("不能单独使用 Esc 作为快捷键，请改用其他按键或搭配修饰键".into());
    }

    let key_name = canonical_vk_name(parsed.vk)
        .ok_or_else(|| format!("不支持的按键代码：0x{:02X}", parsed.vk))?;

    let mut parts: Vec<&str> = Vec::with_capacity(4);
    if parsed.ctrl {
        parts.push("Ctrl");
    }
    if parsed.alt {
        parts.push("Alt");
    }
    if parsed.shift {
        parts.push("Shift");
    }
    parts.push(&key_name);
    Ok(parts.join("+"))
}

/// Convert a hotkey string into a Tauri `global_shortcut` accelerator string.
/// Returns `None` for `"disabled"`, invalid inputs, or mouse buttons (`Mouse4`/`Mouse5`/`MouseMiddle`)
/// which are handled directly via `GetAsyncKeyState` polling.
pub fn tauri_shortcut_str(canonical: &str) -> Option<String> {
    let normalized = canonicalize_hotkey_spec(canonical).ok()?;
    if normalized == "disabled" {
        return None;
    }
    let spec = parse_hotkey_spec(&normalized)?;
    if is_mouse_hotkey(spec) {
        return None;
    }
    Some(normalized)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunProcessResult {
    Exited(u32),
    CancelledByUser,
    Failed(String),
}

/// Parse `--wait-pid <pid>` or `--wait-pid=<pid>` from process arguments.
/// Returns `None` if absent, malformed, or `0`.
pub fn parse_wait_pid_arg<I, S>(args: I) -> Option<u32>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        if let Some(val) = s.strip_prefix("--wait-pid=") {
            if let Ok(pid) = val.trim().parse::<u32>() {
                if pid > 0 {
                    return Some(pid);
                }
            }
        } else if s == "--wait-pid" {
            if let Some(next) = iter.next() {
                if let Ok(pid) = next.as_ref().trim().parse::<u32>() {
                    if pid > 0 {
                        return Some(pid);
                    }
                }
            }
        }
    }
    None
}

/// Returns true only for Starbond Atlas's own main / overlay window titles,
/// strictly rejecting File Explorer folder titles such as `星原探索地图-3.1.2-Windows-x64`.
pub fn is_companion_window_title(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed.contains("Starbond Atlas")
        || trimmed.starts_with("星原探索地图 ·")
        || trimmed.contains("悬浮辅助地图")
}

#[cfg_attr(not(windows), allow(dead_code))]
fn should_use_async_window_pos(target_pid: u32, current_pid: u32) -> bool {
    target_pid != 0 && target_pid != current_pid
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::{BOOL, PCWSTR, w};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM,
        LRESULT, POINT, RECT, S_FALSE, S_OK, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, GetRegionData,
        GetWindowRgn, GetWindowRgnBox, HRGN, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromWindow, RGN_ERROR, RGN_OR, RGNDATA, RGNDATAHEADER, SetWindowRgn,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        CreateMutexW, GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcess,
        OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        WaitForSingleObject,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS,
        KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS,
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_MOVE_NOCOALESCE, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
        MapVirtualKeyW, SendInput, VK_CONTROL, VK_F8, VK_LBUTTON, VK_MENU, VK_SHIFT,
    };
    use windows::Win32::UI::Shell::{
        IVirtualDesktopManager, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
        ShellExecuteW, VirtualDesktopManager,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GA_ROOT, GW_HWNDNEXT, GWL_EXSTYLE, GetAncestor, GetClientRect, GetClipCursor,
        GetForegroundWindow, GetParent, GetSystemMetrics, GetWindow, GetWindowLongW,
        GetWindowPlacement, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IDOK,
        IsIconic, IsWindowVisible, IsZoomed, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_OKCANCEL,
        MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_RESTORE,
        SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
        SetForegroundWindow, SetWindowPlacement, SetWindowPos, ShowWindow, ShowWindowAsync,
        WINDOWPLACEMENT, WS_EX_TOPMOST, WindowFromPoint,
    };

    /// RAII STA COM apartment initializer for Shell APIs (`ShellExecuteExW`, `IVirtualDesktopManager`).
    /// Only calls `CoUninitialize` when `CoInitializeEx` returned `S_OK` or `S_FALSE`.
    struct StaComGuard {
        should_uninit: bool,
    }

    impl StaComGuard {
        fn enter() -> Self {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            Self {
                should_uninit: hr == S_OK || hr == S_FALSE,
            }
        }
    }

    impl Drop for StaComGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    fn is_external_process_window(hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        tid != 0 && should_use_async_window_pos(pid, std::process::id())
    }

    fn is_hwnd_responsive(hwnd: HWND) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let mut ignored = 0usize;
        unsafe {
            SendMessageTimeoutW(
                hwnd,
                0,
                WPARAM(0),
                LPARAM(0),
                SMTO_BLOCK | SMTO_ABORTIFHUNG,
                180,
                Some(&mut ignored),
            ) != LRESULT(0)
        }
    }

    #[derive(Debug, Clone)]
    pub struct GameWindowHandle {
        pub id: WindowIdentity,
        pub original_outer: Option<Rect>,
        pub docked_outer: Option<Rect>,
    }

    impl GameWindowHandle {
        pub fn hwnd(&self) -> HWND {
            HWND(self.id.hwnd as *mut core::ffi::c_void)
        }

        pub fn owns_window(&self) -> bool {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(self.hwnd(), Some(&mut pid)) != 0 && pid == self.id.pid }
        }

        pub fn is_minimized(&self) -> Option<bool> {
            if !self.owns_window() {
                return None;
            }
            Some(unsafe { IsIconic(self.hwnd()).as_bool() })
        }

        pub fn is_foreground(&self) -> bool {
            self.owns_window() && unsafe { GetForegroundWindow() == self.hwnd() }
        }

        pub fn is_maximized(&self) -> bool {
            self.owns_window() && unsafe { IsZoomed(self.hwnd()).as_bool() }
        }

        pub fn monitor_rect(&self) -> Option<Rect> {
            if !self.owns_window() {
                return None;
            }
            monitor_rect_for_hwnd(self.id.hwnd)
        }

        pub fn is_borderless_fullscreen(&self) -> bool {
            if !self.owns_window() || self.is_minimized() == Some(true) {
                return false;
            }
            let Some((outer, client)) = read_window_rects(self.hwnd()) else {
                return false;
            };
            let Some(mon_rect) = self.monitor_rect() else {
                return false;
            };
            is_borderless_fullscreen_rect(outer, client, mon_rect)
        }

        pub fn is_maximized_or_borderless_fullscreen(&self) -> bool {
            self.is_maximized() || self.is_borderless_fullscreen()
        }

        pub fn ensure_docked_bounds(&self) -> bool {
            let Some(target) = self.docked_outer else {
                return false;
            };
            if !self.owns_window()
                || self.is_minimized() == Some(true)
                || self.is_maximized_or_borderless_fullscreen()
            {
                return false;
            }
            if let Some((outer, _)) = read_window_rects(self.hwnd()) {
                if !rects_within_tolerance(outer, target, 2) {
                    return self.set_bounds(target);
                }
            }
            false
        }

        pub fn is_responsive(&self) -> bool {
            is_hwnd_responsive(self.hwnd())
        }

        pub fn work_area(&self) -> Rect {
            work_area_for_hwnd(self.id.hwnd).unwrap_or(Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            })
        }

        pub fn read_bounds(&self) -> Result<(Rect, Rect), String> {
            if !self.owns_window() || !unsafe { IsWindowVisible(self.hwnd()).as_bool() } {
                return Err("游戏窗口已关闭或隐藏，请重新连接。".into());
            }
            if unsafe { IsIconic(self.hwnd()).as_bool() } {
                return Err("游戏窗口已最小化，请还原游戏窗口。".into());
            }
            let (outer, client) = read_window_rects(self.hwnd())
                .ok_or_else(|| "无法读取游戏窗口坐标。".to_string())?;
            validate_capture_client_rect(outer, client).map(|()| (outer, client))
        }

        pub fn set_bounds(&self, target: Rect) -> bool {
            if !self.owns_window() || !self.is_responsive() {
                return false;
            }
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            if is_external_process_window(self.hwnd()) {
                flags |= SWP_ASYNCWINDOWPOS;
            }
            unsafe {
                SetWindowPos(
                    self.hwnd(),
                    None,
                    target.x,
                    target.y,
                    target.width,
                    target.height,
                    flags,
                )
                .is_ok()
            }
        }

        pub fn snap_dock(&mut self, min_companion_w: i32) -> Result<SnapLayout, String> {
            if self.is_maximized_or_borderless_fullscreen() {
                return Err("游戏处于最大化或无边框全屏状态，请先切为 16:9 窗口模式后再停靠。".into());
            }
            let (outer, client) = self.read_bounds()?;
            let frame_w = outer.width - client.width;
            let frame_h = outer.height - client.height;
            let work = self.work_area();
            let layout = compute_snap_dock_layout(work, frame_w, frame_h, min_companion_w)?;
            let prev_original = self.original_outer;
            let prev_docked = self.docked_outer;
            if self.original_outer.is_none() {
                self.original_outer = Some(outer);
            }
            if outer != layout.game_outer && !self.set_bounds(layout.game_outer) {
                rollback_dock_state(
                    &mut self.original_outer,
                    &mut self.docked_outer,
                    prev_original,
                    prev_docked,
                );
                return Err("游戏窗口拒绝调整大小，已保持独立模式。".into());
            }
            self.docked_outer = Some(layout.game_outer);
            Ok(layout)
        }

        pub fn dock_l_frame(
            &mut self,
            companion_outer: Option<Rect>,
            min_left_w: i32,
            min_top_h: i32,
        ) -> Result<LFrameLayout, String> {
            if let Some(explicit) = companion_outer {
                // Reject minimized/sentinel or too-small host bounds FIRST before inspecting or
                // mutating the game window.
                let _ = validate_explicit_companion_outer(explicit, min_left_w, min_top_h)?;
                if self.is_minimized() == Some(true) {
                    return Err("游戏窗口已最小化，跳过 L 型重停靠。".into());
                }
            } else {
                if self.is_maximized_or_borderless_fullscreen() {
                    return Err("游戏处于最大化或无边框全屏状态，请先切为 16:9 窗口模式后再停靠。".into());
                }
                if self.is_minimized() == Some(true) {
                    let _ = self.set_minimized(false);
                    std::thread::sleep(std::time::Duration::from_millis(120));
                }
            }
            if self.is_maximized_or_borderless_fullscreen() {
                return Err("游戏处于最大化或无边框全屏状态，请先切为 16:9 窗口模式后再停靠。".into());
            }
            let (outer, client) = self.read_bounds()?;
            let frame_w = outer.width - client.width;
            let frame_h = outer.height - client.height;
            let host_bounds = companion_outer.unwrap_or_else(|| self.work_area());
            let layout = compute_l_frame_layout(host_bounds, frame_w, frame_h, min_left_w, min_top_h)?;
            let prev_original = self.original_outer;
            let prev_docked = self.docked_outer;
            if self.original_outer.is_none() {
                self.original_outer = Some(outer);
            }
            if outer != layout.game_outer && !self.set_bounds(layout.game_outer) {
                rollback_dock_state(
                    &mut self.original_outer,
                    &mut self.docked_outer,
                    prev_original,
                    prev_docked,
                );
                return Err("游戏窗口拒绝调整大小，已保持独立模式。".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(35));
            let Some((actual_outer, actual_client)) = read_window_rects(self.hwnd()) else {
                rollback_dock_state(
                    &mut self.original_outer,
                    &mut self.docked_outer,
                    prev_original,
                    prev_docked,
                );
                return Err("无法读取停靠后的游戏窗口坐标。".into());
            };
            let final_layout = match reconcile_docked_l_frame_layout_ex(
                layout.companion_outer,
                layout,
                actual_outer,
                actual_client,
                min_left_w,
                min_top_h,
                companion_outer.is_none(),
            ) {
                Ok(reconciled) => reconciled,
                Err(msg) => {
                    if outer != actual_outer {
                        let _ = self.set_bounds(outer);
                    }
                    rollback_dock_state(
                        &mut self.original_outer,
                        &mut self.docked_outer,
                        prev_original,
                        prev_docked,
                    );
                    return Err(msg);
                }
            };
            if !rects_within_tolerance(actual_outer, final_layout.game_outer, 2)
                && !self.set_bounds(final_layout.game_outer)
            {
                if outer != actual_outer {
                    let _ = self.set_bounds(outer);
                }
                rollback_dock_state(
                    &mut self.original_outer,
                    &mut self.docked_outer,
                    prev_original,
                    prev_docked,
                );
                return Err("游戏窗口拒绝精调停靠位置，已保持原状态。".into());
            }
            self.docked_outer = Some(final_layout.game_outer);
            Ok(final_layout)
        }

        pub fn restore(&mut self) {
            let orig = self.original_outer.take();
            let was_docked = self.docked_outer.take().is_some();
            let Some(orig) = orig else {
                return;
            };
            if !was_docked || !self.owns_window() {
                return;
            }
            if self.is_maximized() || self.is_borderless_fullscreen() {
                return;
            }
            if self.is_minimized() == Some(true) {
                let mut wp = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                unsafe {
                    if GetWindowPlacement(self.hwnd(), &mut wp).is_ok() {
                        wp.rcNormalPosition = RECT {
                            left: orig.x,
                            top: orig.y,
                            right: orig.right(),
                            bottom: orig.bottom(),
                        };
                        let _ = SetWindowPlacement(self.hwnd(), &wp);
                    }
                }
                return;
            }
            let _ = self.set_bounds(orig);
        }

        pub fn set_minimized(&self, minimized: bool) -> bool {
            if !self.owns_window() {
                return false;
            }
            unsafe {
                ShowWindowAsync(
                    self.hwnd(),
                    if minimized {
                        SW_SHOWMINNOACTIVE
                    } else {
                        SW_SHOWNOACTIVATE
                    },
                )
                .as_bool()
            }
        }

        pub fn activate(&self) -> Result<Rect, Win32Error> {
            let (_, client) = self
                .read_bounds()
                .map_err(Win32Error::WindowUnavailable)?;
            if !self.is_foreground() {
                unsafe {
                    let _ = SetForegroundWindow(self.hwnd());
                }
            }
            Ok(client)
        }

        pub fn owns_screen_point(&self, x: i32, y: i32) -> bool {
            unsafe {
                let hit = WindowFromPoint(POINT { x, y });
                hit == self.hwnd() || (!hit.0.is_null() && GetAncestor(hit, GA_ROOT) == self.hwnd())
            }
        }

        pub fn require_clickable(&self, expected_client: Rect, sx: i32, sy: i32) -> Result<(), Win32Error> {
            let (_, client) = self
                .read_bounds()
                .map_err(Win32Error::WindowUnavailable)?;
            if !self.is_foreground() {
                return Err(Win32Error::WindowUnavailable("游戏已失去焦点，操作已停止。".into()));
            }
            if client != expected_client {
                return Err(Win32Error::WindowUnavailable("游戏窗口位置或大小已变动，请重新开始。".into()));
            }
            if !self.owns_screen_point(sx, sy) {
                return Err(Win32Error::PointOccluded);
            }
            let mut clip = RECT::default();
            if unsafe { GetClipCursor(&mut clip).is_ok() } {
                let cr = Rect {
                    x: clip.left,
                    y: clip.top,
                    width: clip.right - clip.left,
                    height: clip.bottom - clip.top,
                };
                if !cr.contains(sx, sy) {
                    return Err(Win32Error::InputRejected("游戏当前限制了鼠标移动范围。".into()));
                }
            }
            Ok(())
        }

        pub fn send_key(&self, expected_client: Rect, vk: u16) -> Result<(), Win32Error> {
            let (_, client) = self.read_bounds().map_err(Win32Error::WindowUnavailable)?;
            if !self.is_foreground() {
                return Err(Win32Error::WindowUnavailable("游戏已失去焦点，操作已停止。".into()));
            }
            if client != expected_client {
                return Err(Win32Error::WindowUnavailable("游戏窗口已变动。".into()));
            }
            let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
            if scan == 0 {
                return Err(Win32Error::InputRejected("无效按键扫描码。".into()));
            }
            let down = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: Default::default(),
                        wScan: scan,
                        dwFlags: KEYEVENTF_SCANCODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let up = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: Default::default(),
                        wScan: scan,
                        dwFlags: KEYBD_EVENT_FLAGS(KEYEVENTF_SCANCODE.0 | KEYEVENTF_KEYUP.0),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let sent = unsafe { SendInput(&[down], std::mem::size_of::<INPUT>() as i32) };
            if sent != 1 {
                return Err(Win32Error::InputRejected(
                    "Windows 未接收对游戏的按键，请确认权限一致。".into(),
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(85));
            let _ = unsafe { SendInput(&[up], std::mem::size_of::<INPUT>() as i32) };
            Ok(())
        }

        pub fn click_ref(
            &self,
            expected_client: Rect,
            ref_x: i32,
            ref_y: i32,
            hover_ms: u64,
        ) -> Result<(), Win32Error> {
            let (sx, sy) = account_screen_point(expected_client, ref_x, ref_y);
            self.require_clickable(expected_client, sx, sy)?;
            let (ax, ay) = to_absolute_mouse(sx, sy)?;
            let mv = mouse_move_input(ax, ay);
            if unsafe { SendInput(&[mv], std::mem::size_of::<INPUT>() as i32) } != 1 {
                return Err(Win32Error::InputRejected("鼠标移动未生效。".into()));
            }
            std::thread::sleep(std::time::Duration::from_millis(hover_ms));
            self.require_clickable(expected_client, sx, sy)?;
            let down = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: MOUSEEVENTF_LEFTDOWN,
                        ..Default::default()
                    },
                },
            };
            let up = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: MOUSEEVENTF_LEFTUP,
                        ..Default::default()
                    },
                },
            };
            let written = unsafe { SendInput(&[mv, down, up], std::mem::size_of::<INPUT>() as i32) };
            if written == 2 {
                let _ = unsafe { SendInput(&[up], std::mem::size_of::<INPUT>() as i32) };
            }
            if written != 3 {
                return Err(Win32Error::InputRejected("游戏点击未生效。".into()));
            }
            Ok(())
        }

        pub fn scroll_catalog(&self, expected_client: Rect, notches: i32) -> Result<(), Win32Error> {
            let (sx, sy) = account_screen_point(expected_client, 1412, 940);
            self.require_clickable(expected_client, sx, sy)?;
            let (ax, ay) = to_absolute_mouse(sx, sy)?;
            let mut inputs = Vec::with_capacity(notches.unsigned_abs() as usize + 1);
            inputs.push(mouse_move_input(ax, ay));
            let delta = (120 * notches.signum()) as u32;
            for _ in 0..notches.abs() {
                inputs.push(INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            mouseData: delta,
                            dwFlags: MOUSEEVENTF_WHEEL,
                            ..Default::default()
                        },
                    },
                });
            }
            let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
            if sent as usize != inputs.len() {
                return Err(Win32Error::InputRejected("图鉴滚轮输入未生效。".into()));
            }
            Ok(())
        }

        pub fn move_companion_to_game_desktop(&self, companion_hwnd: isize) -> bool {
            let _com_guard = StaComGuard::enter();
            // Scope COM interface inside a dedicated block so `IVirtualDesktopManager`
            // is strictly released BEFORE `StaComGuard::drop` calls `CoUninitialize()`.
            let moved = unsafe {
                match CoCreateInstance::<_, IVirtualDesktopManager>(
                    &VirtualDesktopManager,
                    None,
                    CLSCTX_ALL,
                ) {
                    Ok(mgr) => match mgr.GetWindowDesktopId(self.hwnd()) {
                        Ok(desktop_id) => mgr
                            .MoveWindowToDesktop(
                                HWND(companion_hwnd as *mut core::ffi::c_void),
                                &desktop_id,
                            )
                            .is_ok(),
                        Err(_) => false,
                    },
                    Err(_) => false,
                }
            };
            moved
        }
    }

    pub fn monitor_rect_for_hwnd(hwnd: isize) -> Option<Rect> {
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let mon = MonitorFromWindow(
                HWND(hwnd as *mut core::ffi::c_void),
                MONITOR_DEFAULTTONEAREST,
            );
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut info).as_bool() {
                let r = info.rcMonitor;
                Some(Rect {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                })
            } else {
                None
            }
        }
    }

    pub fn work_area_for_hwnd(hwnd: isize) -> Option<Rect> {
        if hwnd == 0 {
            return None;
        }
        unsafe {
            let mon = MonitorFromWindow(
                HWND(hwnd as *mut core::ffi::c_void),
                MONITOR_DEFAULTTONEAREST,
            );
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut info).as_bool() {
                let r = info.rcWork;
                Some(Rect {
                    x: r.left,
                    y: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                })
            } else {
                None
            }
        }
    }

    pub fn set_window_bounds_noactivate(hwnd: isize, target: Rect) -> bool {
        if hwnd == 0 || target.width <= 0 || target.height <= 0 {
            return false;
        }
        let h = HWND(hwnd as *mut core::ffi::c_void);
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if is_external_process_window(h) {
            if !is_hwnd_responsive(h) {
                return false;
            }
            flags |= SWP_ASYNCWINDOWPOS;
        }
        unsafe {
            SetWindowPos(
                h,
                None,
                target.x,
                target.y,
                target.width,
                target.height,
                flags,
            )
            .is_ok()
        }
    }

    pub fn apply_l_frame_cutout(hwnd: isize, width: i32, height: i32, left_w: i32, top_h: i32) {
        if hwnd == 0 {
            return;
        }
        if width <= 0 || height <= 0 || left_w <= 0 || top_h <= 0 || left_w >= width || top_h >= height {
            clear_window_cutout(hwnd);
            return;
        }
        unsafe {
            let rgn_top = RgnGuard(CreateRectRgn(0, 0, width, top_h));
            let rgn_left = RgnGuard(CreateRectRgn(0, top_h, left_w, height));
            let combined = CreateRectRgn(0, 0, 0, 0);
            if rgn_top.0.is_invalid() || rgn_left.0.is_invalid() || combined.is_invalid() {
                if !combined.is_invalid() {
                    let _ = DeleteObject(combined.into());
                }
                return;
            }
            let combine_res = CombineRgn(Some(combined), Some(rgn_top.0), Some(rgn_left.0), RGN_OR);
            drop(rgn_top);
            drop(rgn_left);
            if combine_res == RGN_ERROR {
                let _ = DeleteObject(combined.into());
                return;
            }
            // Windows takes ownership of `combined` on success
            if SetWindowRgn(HWND(hwnd as *mut core::ffi::c_void), Some(combined), true) == 0 {
                let _ = DeleteObject(combined.into());
            }
        }
    }

    pub fn clear_window_cutout(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let _ = SetWindowRgn(HWND(hwnd as *mut core::ffi::c_void), None, true);
        }
    }

    pub fn is_window_minimized(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe { IsIconic(HWND(hwnd as *mut core::ffi::c_void)).as_bool() }
    }

    pub fn set_window_minimized_noactivate(hwnd: isize, minimized: bool) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe {
            ShowWindowAsync(
                HWND(hwnd as *mut core::ffi::c_void),
                if minimized {
                    SW_SHOWMINNOACTIVE
                } else {
                    SW_SHOWNOACTIVATE
                },
            )
            .as_bool()
        }
    }

    pub fn get_foreground_hwnd() -> isize {
        unsafe { GetForegroundWindow().0 as isize }
    }

    pub fn is_left_mouse_down() -> bool {
        unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 }
    }

    /// Returns true if `follower` is already the first visible top-level window directly behind `leader`.
    pub fn is_directly_behind(follower: isize, leader: isize) -> bool {
        if follower == 0 || leader == 0 || follower == leader {
            return false;
        }
        let follower_h = HWND(follower as *mut core::ffi::c_void);
        let mut cur = HWND(leader as *mut core::ffi::c_void);
        unsafe {
            for _ in 0..64 {
                let Ok(next) = GetWindow(cur, GW_HWNDNEXT) else {
                    return false;
                };
                if next.0.is_null() {
                    return false;
                }
                if next == follower_h {
                    return true;
                }
                if IsWindowVisible(next).as_bool() && !IsIconic(next).as_bool() {
                    let mut r = RECT::default();
                    if GetWindowRect(next, &mut r).is_ok()
                        && (r.right - r.left) >= 60
                        && (r.bottom - r.top) >= 60
                    {
                        return false;
                    }
                }
                cur = next;
            }
        }
        false
    }

    /// Place `follower` directly behind `leader` in Z-order without activating or moving either window.
    /// For cross-process target windows, guards responsiveness and uses `SWP_ASYNCWINDOWPOS` so a
    /// momentary game stutter/shader-compile can never block the Guardian thread or `mode_transition`.
    /// Same-process companion windows stay synchronous so L-dock Z-order snapping stays flicker-free.
    pub fn place_behind(follower: isize, leader: isize) -> bool {
        if follower == 0 || leader == 0 || follower == leader {
            return false;
        }
        let follower_h = HWND(follower as *mut core::ffi::c_void);
        let leader_h = HWND(leader as *mut core::ffi::c_void);
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if is_external_process_window(follower_h) {
            if !is_hwnd_responsive(follower_h) {
                return false;
            }
            flags |= SWP_ASYNCWINDOWPOS;
        }
        unsafe {
            SetWindowPos(
                follower_h,
                Some(leader_h),
                0,
                0,
                0,
                0,
                flags,
            )
            .is_ok()
        }
    }

    pub fn is_f8_pressed() -> bool {
        unsafe { (GetAsyncKeyState(VK_F8.0 as i32) as u16 & 0x8000) != 0 }
    }

    pub fn is_hotkey_pressed(spec: HotkeySpec) -> bool {
        unsafe {
            let main_down = (GetAsyncKeyState(spec.vk) as u16 & 0x8000) != 0;
            if !main_down {
                return false;
            }
            let alt_down = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift_down = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
            alt_down == spec.alt && ctrl_down == spec.ctrl && shift_down == spec.shift
        }
    }

    pub fn bring_window_to_foreground(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let h = HWND(hwnd as *mut core::ffi::c_void);
        unsafe {
            if IsIconic(h).as_bool() {
                let _ = ShowWindow(h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(h);
        }
    }

    fn mouse_move_input(ax: i32, ay: i32) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: ax,
                    dy: ay,
                    dwFlags: MOUSE_EVENT_FLAGS(
                        MOUSEEVENTF_MOVE.0
                            | MOUSEEVENTF_MOVE_NOCOALESCE.0
                            | MOUSEEVENTF_VIRTUALDESK.0
                            | MOUSEEVENTF_ABSOLUTE.0,
                    ),
                    ..Default::default()
                },
            },
        }
    }

    fn to_absolute_mouse(sx: i32, sy: i32) -> Result<(i32, i32), Win32Error> {
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        if vw <= 0 || vh <= 0 {
            return Err(Win32Error::InputRejected("无法读取虚拟桌面尺寸。".into()));
        }
        let ax = (((sx - vx) as i64 * 65536 + vw as i64 - 1) / vw as i64) as i32;
        let ay = (((sy - vy) as i64 * 65536 + vh as i64 - 1) / vh as i64) as i32;
        Ok((ax, ay))
    }

    pub fn read_window_rects(hwnd: HWND) -> Option<(Rect, Rect)> {
        let mut wr = RECT::default();
        let mut cr = RECT::default();
        let mut pt = POINT::default();
        unsafe {
            if GetWindowRect(hwnd, &mut wr).is_err()
                || GetClientRect(hwnd, &mut cr).is_err()
                || !ClientToScreen(hwnd, &mut pt).as_bool()
            {
                return None;
            }
        }
        let outer = Rect {
            x: wr.left,
            y: wr.top,
            width: wr.right - wr.left,
            height: wr.bottom - wr.top,
        };
        let client = Rect {
            x: pt.x,
            y: pt.y,
            width: cr.right - cr.left,
            height: cr.bottom - cr.top,
        };
        Some((outer, client))
    }

    fn find_process_pids(exe_name: &str) -> Vec<u32> {
        let mut pids = Vec::new();
        let target = exe_name.to_ascii_lowercase();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return pids;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    let len = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let name = OsString::from_wide(&entry.szExeFile[..len])
                        .to_string_lossy()
                        .to_ascii_lowercase();
                    if name == target || name == format!("{target}.exe") {
                        pids.push(entry.th32ProcessID);
                    }
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = windows::Win32::Foundation::CloseHandle(snap);
        }
        pids
    }

    struct EnumCtx {
        pids: Vec<u32>,
        found: Vec<(isize, u32)>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut EnumCtx) };
        if !unsafe { IsWindowVisible(hwnd).as_bool() } {
            return BOOL(1);
        }
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if ctx.pids.contains(&pid) {
            ctx.found.push((hwnd.0 as isize, pid));
        }
        BOOL(1)
    }

    pub fn find_game_window(process_name: &str) -> Result<GameWindowHandle, String> {
        let pids = find_process_pids(process_name);
        if pids.is_empty() {
            return Err("未检测到 AzurPromilia 运行。请先启动游戏（支持 16:9 窗口或无边框全屏）。".into());
        }
        let mut ctx = EnumCtx {
            pids,
            found: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM((&mut ctx as *mut EnumCtx) as isize));
        }
        let mut candidates = Vec::new();
        let mut last_err = "找不到可见的 16:9 游戏窗口。".to_string();
        for (hwnd, pid) in ctx.found {
            let cand = GameWindowHandle {
                id: WindowIdentity { hwnd, pid },
                original_outer: None,
                docked_outer: None,
            };
            match cand.read_bounds() {
                Ok(_) => candidates.push(cand),
                Err(e) => {
                    if cand.is_minimized() == Some(true) {
                        candidates.push(cand);
                    } else {
                        last_err = e;
                    }
                }
            }
        }
        match candidates.len() {
            0 => Err(last_err),
            1 => Ok(candidates.remove(0)),
            _ => Err("检测到多个符合尺寸的游戏窗口，请只保留一个。".into()),
        }
    }

    struct RgnGuard(HRGN);

    impl Drop for RgnGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                unsafe {
                    let _ = DeleteObject(self.0.into());
                }
            }
        }
    }

    fn read_window_rgn_diagnostic(hwnd: HWND) -> WindowRgnDiagnostic {
        if hwnd.0.is_null() {
            return WindowRgnDiagnostic {
                region_type: classify_region_type(0).to_string(),
                bounding_box: None,
                rect_count: 0,
                rects: Vec::new(),
            };
        }
        let mut box_rc = RECT::default();
        let box_code = unsafe { GetWindowRgnBox(hwnd, &mut box_rc) }.0;
        let bounding_box = if box_code != 0 {
            Some(Rect {
                x: box_rc.left,
                y: box_rc.top,
                width: box_rc.right - box_rc.left,
                height: box_rc.bottom - box_rc.top,
            })
        } else {
            None
        };

        let mut region_code = box_code;
        let mut rect_count = 0usize;
        let mut rects = Vec::new();

        let hrgn_guard = RgnGuard(unsafe { CreateRectRgn(0, 0, 0, 0) });
        if !hrgn_guard.0.0.is_null() {
            let rgn_code = unsafe { GetWindowRgn(hwnd, hrgn_guard.0) }.0;
            if rgn_code != 0 {
                region_code = rgn_code;
                let hdr_size = std::mem::size_of::<RGNDATAHEADER>();
                let rect_size = std::mem::size_of::<RECT>();
                let needed = unsafe { GetRegionData(hrgn_guard.0, 0, None) } as usize;
                if needed >= hdr_size && needed <= 16 * 1024 * 1024 {
                    let mut buf = vec![0u32; needed.div_ceil(std::mem::size_of::<u32>())];
                    let buf_byte_len = buf.len().saturating_mul(std::mem::size_of::<u32>());
                    let written = unsafe {
                        GetRegionData(
                            hrgn_guard.0,
                            needed as u32,
                            Some(buf.as_mut_ptr() as *mut RGNDATA),
                        )
                    } as usize;
                    if written >= hdr_size && written <= buf_byte_len {
                        let bytes = unsafe {
                            std::slice::from_raw_parts(buf.as_ptr() as *const u8, written)
                        };
                        let header = unsafe {
                            std::ptr::read_unaligned(bytes.as_ptr() as *const RGNDATAHEADER)
                        };
                        let hdr_offset = (header.dwSize as usize).max(hdr_size);
                        let count = header.nCount as usize;
                        rect_count = count;
                        for i in 0..count.min(8) {
                            let Some(off) = i
                                .checked_mul(rect_size)
                                .and_then(|delta| hdr_offset.checked_add(delta))
                            else {
                                break;
                            };
                            let Some(end) = off.checked_add(rect_size) else {
                                break;
                            };
                            if end <= written {
                                let r = unsafe {
                                    std::ptr::read_unaligned(bytes.as_ptr().add(off) as *const RECT)
                                };
                                rects.push(Rect {
                                    x: r.left,
                                    y: r.top,
                                    width: r.right - r.left,
                                    height: r.bottom - r.top,
                                });
                            }
                        }
                    }
                }
            }
        }

        WindowRgnDiagnostic {
            region_type: classify_region_type(region_code).to_string(),
            bounding_box,
            rect_count,
            rects,
        }
    }

    fn read_game_window_metrics(
        hwnd: HWND,
    ) -> (Option<Rect>, Option<Rect>, Option<i32>, bool, bool, bool) {
        let (outer, client) = match read_window_rects(hwnd) {
            Some((o, c)) => (Some(o), Some(c)),
            None => (None, None),
        };
        let ratio_diff = client.map(|c| (c.width * 9 - c.height * 16).abs());
        let minimized = unsafe { IsIconic(hwnd).as_bool() };
        let maximized = unsafe { IsZoomed(hwnd).as_bool() };
        let has_parent = unsafe { GetParent(hwnd).is_ok_and(|p| !p.0.is_null()) };
        (outer, client, ratio_diff, minimized, maximized, has_parent)
    }

    pub fn collect_win32_diagnostics(
        companion_hwnd: isize,
        connected_game_hwnd: Option<isize>,
        connected_game_pid: Option<u32>,
        process_name: &str,
    ) -> Win32DesktopDiagnostics {
        let (companion_outer, companion_client, companion_minimized, companion_topmost, companion_rgn) =
            if companion_hwnd != 0 {
                let comp_h = HWND(companion_hwnd as *mut core::ffi::c_void);
                let (outer, client) = match read_window_rects(comp_h) {
                    Some((o, c)) => (Some(o), Some(c)),
                    None => (None, None),
                };
                let minimized = is_window_minimized(companion_hwnd);
                let topmost = unsafe {
                    (GetWindowLongW(comp_h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) != 0
                };
                let rgn = read_window_rgn_diagnostic(comp_h);
                (outer, client, minimized, topmost, rgn)
            } else {
                (
                    None,
                    None,
                    false,
                    false,
                    WindowRgnDiagnostic {
                        region_type: classify_region_type(0).to_string(),
                        bounding_box: None,
                        rect_count: 0,
                        rects: Vec::new(),
                    },
                )
            };

        let valid_connected = connected_game_hwnd.filter(|&gh| gh != 0).and_then(|gh| {
            let h = HWND(gh as *mut core::ffi::c_void);
            let mut pid = 0u32;
            let tid = unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            if tid != 0 && connected_game_pid.is_none_or(|expected| expected == pid) {
                Some((gh, pid, h))
            } else {
                None
            }
        });

        let (
            game_probe_ok,
            game_probe_error,
            game_hwnd,
            game_pid,
            game_outer,
            game_client,
            game_ratio_diff_16x9,
            game_minimized,
            game_maximized,
            game_has_parent,
        ) = if let Some((gh, pid, h)) = valid_connected {
            let (outer, client, diff, min, max, has_parent) = read_game_window_metrics(h);
            (
                true,
                None,
                Some(gh),
                Some(pid),
                outer,
                client,
                diff,
                min,
                max,
                has_parent,
            )
        } else {
            match find_game_window(process_name) {
                Ok(handle) => {
                    let h = handle.hwnd();
                    let (outer, client, diff, min, max, has_parent) = read_game_window_metrics(h);
                    (
                        true,
                        None,
                        Some(handle.id.hwnd),
                        Some(handle.id.pid),
                        outer,
                        client,
                        diff,
                        min,
                        max,
                        has_parent,
                    )
                }
                Err(err) => (
                    false,
                    Some(err),
                    None,
                    None,
                    None,
                    None,
                    None,
                    false,
                    false,
                    false,
                ),
            }
        };

        let foreground_hwnd = get_foreground_hwnd();
        let foreground_role =
            classify_foreground_role(foreground_hwnd, companion_hwnd, game_hwnd).to_string();
        let companion_directly_behind_game =
            game_hwnd.is_some_and(|gh| is_directly_behind(companion_hwnd, gh));
        let game_directly_behind_companion =
            game_hwnd.is_some_and(|gh| is_directly_behind(gh, companion_hwnd));

        Win32DesktopDiagnostics {
            companion_hwnd,
            companion_outer,
            companion_client,
            companion_minimized,
            companion_topmost,
            companion_rgn,
            game_probe_ok,
            game_probe_error,
            game_hwnd,
            game_pid,
            game_outer,
            game_client,
            game_ratio_diff_16x9,
            game_minimized,
            game_maximized,
            game_has_parent,
            foreground_hwnd,
            foreground_role,
            companion_directly_behind_game,
            game_directly_behind_companion,
        }
    }

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.0.0.is_null() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    fn win32_error_code(err: &windows::core::Error) -> u32 {
        let hr = err.code().0 as u32;
        if (hr & 0xFFFF_0000) == 0x8007_0000 {
            hr & 0x0000_FFFF
        } else {
            unsafe { GetLastError().0 }
        }
    }

    fn is_process_elevated_by_handle(h_proc: HANDLE) -> Result<bool, u32> {
        let mut token = HANDLE::default();
        if let Err(err) = unsafe { OpenProcessToken(h_proc, TOKEN_QUERY, &mut token) } {
            return Err(win32_error_code(&err));
        }
        let _token_guard = HandleGuard(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        if let Err(err) = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elevation as *mut TOKEN_ELEVATION).cast()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            )
        } {
            return Err(win32_error_code(&err));
        }
        Ok(elevation.TokenIsElevated != 0)
    }

    pub fn check_elevation_status(process_name: &str) -> ElevationStatus {
        let app_elevated =
            is_process_elevated_by_handle(unsafe { GetCurrentProcess() }).unwrap_or(false);
        let pids = find_process_pids(process_name);
        let game_running = !pids.is_empty();
        let mut game_elevated: Option<bool> = None;

        for pid in pids {
            match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                Ok(h_proc) => {
                    let _proc_guard = HandleGuard(h_proc);
                    match is_process_elevated_by_handle(h_proc) {
                        Ok(true) => {
                            game_elevated = Some(true);
                            break;
                        }
                        Ok(false) => {
                            game_elevated = Some(false);
                        }
                        Err(code) if !app_elevated && code == ERROR_ACCESS_DENIED.0 => {
                            game_elevated = Some(true);
                            break;
                        }
                        Err(_) => {}
                    }
                }
                Err(err) => {
                    if !app_elevated && win32_error_code(&err) == ERROR_ACCESS_DENIED.0 {
                        game_elevated = Some(true);
                        break;
                    }
                }
            }
        }

        ElevationStatus::new(app_elevated, game_running, game_elevated)
    }

    /// Wait up to `timeout_ms` for process `pid` to exit.
    /// Safe no-op if `pid == 0`, matches the current process, or has already exited.
    pub fn wait_for_pid_exit(pid: u32, timeout_ms: u32) {
        if pid == 0 || pid == std::process::id() {
            return;
        }
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
            let _guard = HandleGuard(handle);
            unsafe {
                let _ = WaitForSingleObject(handle, timeout_ms);
            }
        }
    }

    /// Process-lifetime guard backed by a Windows named mutex (`Local\StarbondAtlas_SingleInstance_v1`).
    /// Releases the handle automatically on `Drop`.
    pub struct SingleInstanceGuard {
        _handle: HandleGuard,
    }

    impl SingleInstanceGuard {
        pub fn acquire() -> Result<Option<Self>, String> {
            match unsafe { CreateMutexW(None, false, w!("Local\\StarbondAtlas_SingleInstance_v1")) } {
                Ok(handle) => {
                    let last_err = unsafe { GetLastError() };
                    let guard = HandleGuard(handle);
                    if last_err == ERROR_ALREADY_EXISTS {
                        return Ok(None);
                    }
                    Ok(Some(Self { _handle: guard }))
                }
                Err(err) => {
                    // If an elevated instance already owns the mutex, a standard-privilege
                    // CreateMutexW call fails with ERROR_ACCESS_DENIED.
                    if win32_error_code(&err) == ERROR_ACCESS_DENIED.0 {
                        return Ok(None);
                    }
                    Err(format!("创建单实例互斥锁失败: {err}"))
                }
            }
        }
    }

    struct CompanionWindowSearch {
        current_pid: u32,
        sibling_pids: Vec<u32>,
        visible_main: Option<HWND>,
        hidden_main: Option<HWND>,
        visible_overlay: Option<HWND>,
    }

    unsafe extern "system" fn enum_companion_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut CompanionWindowSearch) };
        let mut pid = 0u32;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if tid == 0 || pid == 0 || pid == ctx.current_pid {
            return BOOL(1);
        }
        if !ctx.sibling_pids.is_empty() && !ctx.sibling_pids.contains(&pid) {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if len <= 0 {
            return BOOL(1);
        }
        let capped = (len as usize).min(buf.len());
        let title = String::from_utf16_lossy(&buf[..capped]);
        if !crate::is_companion_window_title(&title) {
            return BOOL(1);
        }
        let is_overlay = title.contains("悬浮");
        let is_visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        if !is_overlay && is_visible {
            ctx.visible_main.get_or_insert(hwnd);
        } else if !is_overlay {
            ctx.hidden_main.get_or_insert(hwnd);
        } else if is_visible {
            ctx.visible_overlay.get_or_insert(hwnd);
        }
        BOOL(1)
    }

    /// Finds an existing top-level companion window belonging to another Starbond Atlas process
    /// (verified by executable PID + strict app title match so File Explorer windows are never matched)
    /// and restores/focuses it.
    pub fn focus_existing_companion_window() -> bool {
        let current_pid = std::process::id();
        let mut sibling_pids = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(name) = exe.file_name().and_then(|n| n.to_str()) {
                sibling_pids.extend(find_process_pids(name));
            }
        }
        for known in ["星原探索地图.exe", "starbond-atlas.exe"] {
            sibling_pids.extend(find_process_pids(known));
        }
        sibling_pids.retain(|&pid| pid != 0 && pid != current_pid);
        sibling_pids.sort_unstable();
        sibling_pids.dedup();
        if sibling_pids.is_empty() {
            return false;
        }

        let mut ctx = CompanionWindowSearch {
            current_pid,
            sibling_pids,
            visible_main: None,
            hidden_main: None,
            visible_overlay: None,
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_companion_window_proc),
                LPARAM((&mut ctx as *mut CompanionWindowSearch) as isize),
            );
        }
        let Some(target) = ctx.visible_main.or(ctx.hidden_main).or(ctx.visible_overlay) else {
            return false;
        };
        unsafe {
            if IsIconic(target).as_bool() || !IsWindowVisible(target).as_bool() {
                let _ = ShowWindow(target, SW_RESTORE);
            }
            let fg_ok = SetForegroundWindow(target).as_bool();
            fg_ok || GetForegroundWindow() == target
        }
    }

    pub fn relaunch_as_administrator() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        let dir = exe
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let exe_w: Vec<u16> = exe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let params = format!("--wait-pid {}", std::process::id());
        let params_w: Vec<u16> = params.encode_utf16().chain(std::iter::once(0)).collect();
        let dir_w: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let _com = StaComGuard::enter();
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: 0,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe_w.as_ptr()),
            lpParameters: PCWSTR(params_w.as_ptr()),
            lpDirectory: PCWSTR(dir_w.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };

        if let Err(err) = unsafe { ShellExecuteExW(&mut sei) } {
            let last_err = win32_error_code(&err);
            if last_err == ERROR_ACCESS_DENIED.0 || last_err == 1223 {
                return Err("已取消管理员授权，当前保持普通权限运行。".into());
            }
            return Err(format!(
                "以管理员身份重启失败（系统错误 {last_err}）: {err}，请右键程序选择「以管理员身份运行」。"
            ));
        }
        Ok(())
    }

    pub fn show_message_box(title: &str, message: &str, ok_cancel: bool, is_error: bool) -> bool {
        let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let message_w: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
        let buttons = if ok_cancel { MB_OKCANCEL } else { MB_OK };
        let icon = if is_error {
            MB_ICONERROR
        } else {
            MB_ICONINFORMATION
        };
        let res = unsafe {
            MessageBoxW(
                None,
                PCWSTR(message_w.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                buttons | icon | MB_SETFOREGROUND | MB_TOPMOST,
            )
        };
        res == IDOK
    }

    pub fn run_executable_and_wait(
        exe_path: &std::path::Path,
        args: &str,
        elevate: bool,
    ) -> RunProcessResult {
        let file_w: Vec<u16> = exe_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let args_w: Vec<u16> = args.encode_utf16().chain(std::iter::once(0)).collect();
        let dir_w: Option<Vec<u16>> = exe_path.parent().map(|p| {
            p.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        });

        let _com = StaComGuard::enter();
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: if elevate { w!("runas") } else { w!("open") },
            lpFile: PCWSTR(file_w.as_ptr()),
            lpParameters: if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args_w.as_ptr())
            },
            lpDirectory: dir_w
                .as_ref()
                .map(|v| PCWSTR(v.as_ptr()))
                .unwrap_or(PCWSTR::null()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };

        let ok = unsafe { ShellExecuteExW(&mut sei) };
        if let Err(err) = ok {
            let last_err = win32_error_code(&err);
            if last_err == 1223 {
                return RunProcessResult::CancelledByUser;
            }
            return RunProcessResult::Failed(format!(
                "启动安装程序失败（系统错误 {last_err}）: {err}"
            ));
        }

        if sei.hProcess.is_invalid() || sei.hProcess.0.is_null() {
            return RunProcessResult::Exited(0);
        }

        let _proc_guard = HandleGuard(sei.hProcess);
        unsafe {
            let _ = WaitForSingleObject(sei.hProcess, INFINITE);
            let mut exit_code = 0u32;
            let _ = GetExitCodeProcess(sei.hProcess, &mut exit_code);
            RunProcessResult::Exited(exit_code)
        }
    }

    pub fn open_url_in_browser(url: &str) {
        let _com_guard = StaComGuard::enter();
        let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(url_w.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

#[cfg(windows)]
pub use imp::*;

#[cfg(not(windows))]
pub fn wait_for_pid_exit(_pid: u32, _timeout_ms: u32) {}

#[cfg(not(windows))]
pub struct SingleInstanceGuard;

#[cfg(not(windows))]
impl SingleInstanceGuard {
    pub fn acquire() -> Result<Option<Self>, String> {
        Ok(Some(Self))
    }
}

#[cfg(not(windows))]
pub fn focus_existing_companion_window() -> bool {
    false
}

#[cfg(not(windows))]
pub fn show_message_box(_title: &str, _message: &str, _ok_cancel: bool, _is_error: bool) -> bool {
    false
}

#[cfg(not(windows))]
pub fn run_executable_and_wait(
    _exe_path: &std::path::Path,
    _args: &str,
    _elevate: bool,
) -> RunProcessResult {
    RunProcessResult::Failed("仅支持 Windows 平台。".into())
}

#[cfg(not(windows))]
pub fn open_url_in_browser(_url: &str) {}

#[cfg(not(windows))]
pub fn is_hotkey_pressed(_spec: HotkeySpec) -> bool {
    false
}

#[cfg(not(windows))]
pub fn bring_window_to_foreground(_hwnd: isize) {}

#[cfg(not(windows))]
pub fn monitor_rect_for_hwnd(_hwnd: isize) -> Option<Rect> {
    None
}

#[cfg(not(windows))]
pub fn work_area_for_hwnd(_hwnd: isize) -> Option<Rect> {
    None
}

#[cfg(not(windows))]
pub fn set_window_bounds_noactivate(_hwnd: isize, _target: Rect) -> bool {
    false
}

#[cfg(not(windows))]
pub fn check_elevation_status(_process_name: &str) -> ElevationStatus {
    ElevationStatus {
        app_elevated: false,
        game_running: false,
        game_elevated: None,
        needs_elevation: false,
    }
}

#[cfg(not(windows))]
pub fn relaunch_as_administrator() -> Result<(), String> {
    Err("管理员提权重启仅支持 Windows 平台。".into())
}

#[cfg(not(windows))]
pub fn collect_win32_diagnostics(
    companion_hwnd: isize,
    connected_game_hwnd: Option<isize>,
    connected_game_pid: Option<u32>,
    _process_name: &str,
) -> Win32DesktopDiagnostics {
    Win32DesktopDiagnostics {
        companion_hwnd,
        companion_outer: None,
        companion_client: None,
        companion_minimized: false,
        companion_topmost: false,
        companion_rgn: WindowRgnDiagnostic {
            region_type: classify_region_type(0).to_string(),
            bounding_box: None,
            rect_count: 0,
            rects: Vec::new(),
        },
        game_probe_ok: false,
        game_probe_error: Some("Win32 桌面诊断仅支持 Windows 平台。".into()),
        game_hwnd: connected_game_hwnd,
        game_pid: connected_game_pid,
        game_outer: None,
        game_client: None,
        game_ratio_diff_16x9: None,
        game_minimized: false,
        game_maximized: false,
        game_has_parent: false,
        foreground_hwnd: 0,
        foreground_role: "other".into(),
        companion_directly_behind_game: false,
        game_directly_behind_companion: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_dock_computes_clean_side_by_side() {
        let work = Rect {
            x: 0,
            y: 0,
            width: 2048,
            height: 1104,
        };
        let layout = compute_snap_dock_layout(work, 16, 39, 420).unwrap();
        assert!(layout.companion_outer.width >= 420);
        assert_eq!(layout.companion_outer.height, 1104);
        assert_eq!(layout.game_client.width * 9, layout.game_client.height * 16);
        assert_eq!(
            layout.companion_outer.right(),
            layout.game_outer.x
        );
    }

    #[test]
    fn l_frame_layout_leaves_generous_left_map_and_top_ribbon() {
        let work = Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1392,
        };
        let layout = compute_l_frame_layout(work, 16, 39, 500, 295).unwrap();
        assert!(layout.left_width >= 500);
        assert!(layout.top_height >= 295);
        assert_eq!(layout.game_client.width * 9, layout.game_client.height * 16);
        assert_eq!(layout.game_outer.right(), 2560);
        assert_eq!(layout.game_outer.bottom(), 1392);
    }

    #[test]
    fn window_minimize_link_syncs_both_directions_without_ping_pong() {
        let mut link = WindowMinimizeLink::default();
        assert_eq!(link.observe(false, false, 100), None);
        // User minimizes companion -> game follows
        assert_eq!(
            link.observe(true, false, 200),
            Some(MinimizeChange {
                target: PairedWindow::Game,
                minimized: true
            })
        );
        // While async minimize is in flight, do not re-emit or flip back
        assert_eq!(link.observe(true, false, 350), None);
        // Game finishes minimizing -> both agreed minimized
        assert_eq!(link.observe(true, true, 500), None);
        // User restores game -> companion follows
        assert_eq!(
            link.observe(true, false, 700),
            Some(MinimizeChange {
                target: PairedWindow::Companion,
                minimized: false
            })
        );
        // Companion finishes restoring -> both agreed restored
        assert_eq!(link.observe(false, false, 900), None);
    }

    #[test]
    fn region_type_and_foreground_role_helpers() {
        assert_eq!(classify_region_type(0), "none");
        assert_eq!(classify_region_type(1), "empty");
        assert_eq!(classify_region_type(2), "simple");
        assert_eq!(classify_region_type(3), "complex");
        assert_eq!(classify_region_type(-1), "none");

        assert_eq!(classify_foreground_role(200, 100, Some(200)), "game");
        assert_eq!(classify_foreground_role(100, 100, Some(200)), "companion");
        assert_eq!(classify_foreground_role(300, 100, Some(200)), "other");
        assert_eq!(classify_foreground_role(0, 0, None), "other");
    }

    #[test]
    fn win32_diagnostics_serializes_with_camel_case_fields() {
        let diag = Win32DesktopDiagnostics {
            companion_hwnd: 1001,
            companion_outer: Some(Rect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1392,
            }),
            companion_client: Some(Rect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1392,
            }),
            companion_minimized: false,
            companion_topmost: false,
            companion_rgn: WindowRgnDiagnostic {
                region_type: "complex".into(),
                bounding_box: Some(Rect {
                    x: 0,
                    y: 0,
                    width: 2560,
                    height: 1392,
                }),
                rect_count: 2,
                rects: vec![
                    Rect {
                        x: 0,
                        y: 0,
                        width: 2560,
                        height: 300,
                    },
                    Rect {
                        x: 0,
                        y: 300,
                        width: 640,
                        height: 1092,
                    },
                ],
            },
            game_probe_ok: true,
            game_probe_error: None,
            game_hwnd: Some(2002),
            game_pid: Some(4242),
            game_outer: Some(Rect {
                x: 640,
                y: 300,
                width: 1920,
                height: 1092,
            }),
            game_client: Some(Rect {
                x: 640,
                y: 312,
                width: 1920,
                height: 1080,
            }),
            game_ratio_diff_16x9: Some(0),
            game_minimized: false,
            game_maximized: false,
            game_has_parent: false,
            foreground_hwnd: 2002,
            foreground_role: "game".into(),
            companion_directly_behind_game: true,
            game_directly_behind_companion: false,
        };

        let val = serde_json::to_value(&diag).unwrap();
        assert_eq!(val["companionHwnd"], 1001);
        assert_eq!(val["companionTopmost"], false);
        assert_eq!(val["companionRgn"]["regionType"], "complex");
        assert_eq!(val["companionRgn"]["rectCount"], 2);
        assert_eq!(val["gameProbeOk"], true);
        assert_eq!(val["gameRatioDiff16x9"], 0);
        assert_eq!(val["foregroundRole"], "game");
        assert_eq!(val["companionDirectlyBehindGame"], true);

        let roundtrip: Win32DesktopDiagnostics = serde_json::from_value(val).unwrap();
        assert_eq!(roundtrip, diag);
    }

    #[test]
    fn elevation_status_serializes_camel_case_and_computes_needs_elevation() {
        let non_admin = ElevationStatus::new(false, true, Some(true));
        assert!(non_admin.needs_elevation);
        let val = serde_json::to_value(non_admin).unwrap();
        assert_eq!(val["appElevated"], false);
        assert_eq!(val["gameRunning"], true);
        assert_eq!(val["gameElevated"], true);
        assert_eq!(val["needsElevation"], true);
        let decoded: ElevationStatus = serde_json::from_value(val).unwrap();
        assert_eq!(decoded, non_admin);

        let admin = ElevationStatus::new(true, false, None);
        assert!(!admin.needs_elevation);
        let val2 = serde_json::to_value(admin).unwrap();
        assert_eq!(val2["appElevated"], true);
        assert_eq!(val2["gameRunning"], false);
        assert!(val2["gameElevated"].is_null());
        assert_eq!(val2["needsElevation"], false);
    }

    #[test]
    fn parse_hotkey_spec_handles_all_supported_presets_and_disabled() {
        assert_eq!(
            parse_hotkey_spec("Alt+M"),
            Some(HotkeySpec {
                alt: true,
                ctrl: false,
                shift: false,
                vk: b'M' as i32,
            })
        );
        assert_eq!(
            parse_hotkey_spec("F7"),
            Some(HotkeySpec {
                alt: false,
                ctrl: false,
                shift: false,
                vk: 0x76,
            })
        );
        assert_eq!(
            parse_hotkey_spec("F6"),
            Some(HotkeySpec {
                alt: false,
                ctrl: false,
                shift: false,
                vk: 0x75,
            })
        );
        assert_eq!(
            parse_hotkey_spec("F9"),
            Some(HotkeySpec {
                alt: false,
                ctrl: false,
                shift: false,
                vk: 0x78,
            })
        );
        assert_eq!(
            parse_hotkey_spec("Alt+G"),
            Some(HotkeySpec {
                alt: true,
                ctrl: false,
                shift: false,
                vk: b'G' as i32,
            })
        );
        assert_eq!(parse_hotkey_spec("disabled"), None);
        assert_eq!(parse_hotkey_spec("None"), None);
        assert_eq!(parse_hotkey_spec(""), None);
    }

    #[test]
    fn parse_hotkey_spec_supports_extended_keys_mouse_buttons_and_rejects_multi_key() {
        // Mouse buttons
        let m4 = parse_hotkey_spec("Mouse4").unwrap();
        assert_eq!(m4, HotkeySpec { alt: false, ctrl: false, shift: false, vk: 0x05 });
        assert_eq!(parse_hotkey_spec("XButton1"), Some(m4));
        assert!(is_mouse_hotkey(m4));

        let m5 = parse_hotkey_spec("Alt+Mouse5").unwrap();
        assert_eq!(m5, HotkeySpec { alt: true, ctrl: false, shift: false, vk: 0x06 });
        assert_eq!(parse_hotkey_spec("alt + xbutton2"), Some(m5));
        assert!(is_mouse_hotkey(m5));

        let mm = parse_hotkey_spec("MouseMiddle").unwrap();
        assert_eq!(mm, HotkeySpec { alt: false, ctrl: false, shift: false, vk: 0x04 });
        assert_eq!(parse_hotkey_spec("MiddleClick"), Some(mm));
        assert!(is_mouse_hotkey(mm));

        assert!(!is_mouse_hotkey(parse_hotkey_spec("F7").unwrap()));

        // OEM / punctuation
        for (input, vk) in [
            ("Backquote", 0xC0),
            ("`", 0xC0),
            ("~", 0xC0),
            ("Minus", 0xBD),
            ("-", 0xBD),
            ("Equal", 0xBB),
            ("=", 0xBB),
            ("BracketLeft", 0xDB),
            ("[", 0xDB),
            ("BracketRight", 0xDD),
            ("]", 0xDD),
            ("Backslash", 0xDC),
            ("\\", 0xDC),
            ("Semicolon", 0xBA),
            (";", 0xBA),
            ("Quote", 0xDE),
            ("'", 0xDE),
            ("Comma", 0xBC),
            (",", 0xBC),
            ("Period", 0xBE),
            (".", 0xBE),
            ("Slash", 0xBF),
            ("/", 0xBF),
        ] {
            let parsed = parse_hotkey_spec(input).unwrap_or_else(|| panic!("failed on {input}"));
            assert_eq!(parsed.vk, vk, "vk mismatch for {input}");
        }

        // Numpad
        for d in 0..=9 {
            let s = format!("Numpad{d}");
            assert_eq!(parse_hotkey_spec(&s).unwrap().vk, 0x60 + d);
        }
        assert_eq!(parse_hotkey_spec("NumpadMultiply").unwrap().vk, 0x6A);
        assert_eq!(parse_hotkey_spec("NumpadAdd").unwrap().vk, 0x6B);
        assert_eq!(parse_hotkey_spec("NumpadSubtract").unwrap().vk, 0x6D);
        assert_eq!(parse_hotkey_spec("NumpadDecimal").unwrap().vk, 0x6E);
        assert_eq!(parse_hotkey_spec("NumpadDivide").unwrap().vk, 0x6F);

        // Arrows, navigation, F1..F24, single letter F
        assert_eq!(parse_hotkey_spec("ArrowUp").unwrap().vk, 0x26);
        assert_eq!(parse_hotkey_spec("Up").unwrap().vk, 0x26);
        assert_eq!(parse_hotkey_spec("ArrowDown").unwrap().vk, 0x28);
        assert_eq!(parse_hotkey_spec("ArrowLeft").unwrap().vk, 0x25);
        assert_eq!(parse_hotkey_spec("ArrowRight").unwrap().vk, 0x27);
        assert_eq!(parse_hotkey_spec("F1").unwrap().vk, 0x70);
        assert_eq!(parse_hotkey_spec("F24").unwrap().vk, 0x87);
        assert_eq!(parse_hotkey_spec("F").unwrap().vk, b'F' as i32);
        assert_eq!(parse_hotkey_spec("F0"), None);
        assert_eq!(parse_hotkey_spec("F25"), None);

        // Multi-key and malformed inputs must be rejected
        assert_eq!(parse_hotkey_spec("A+B"), None);
        assert_eq!(parse_hotkey_spec("Ctrl+A+B"), None);
        assert_eq!(parse_hotkey_spec("F7+F8"), None);
        assert_eq!(parse_hotkey_spec("Mouse4+Mouse5"), None);
        assert_eq!(parse_hotkey_spec("Ctrl"), None);
        assert_eq!(parse_hotkey_spec("Ctrl+Alt"), None);
        assert_eq!(parse_hotkey_spec("Ctrl+"), None);
        assert_eq!(parse_hotkey_spec("+M"), None);
        assert_eq!(parse_hotkey_spec("Ctrl++M"), None);
    }

    #[test]
    fn canonicalize_hotkey_spec_and_tauri_shortcut_str_behave_consistently() {
        assert_eq!(canonicalize_hotkey_spec("disabled").unwrap(), "disabled");
        assert_eq!(canonicalize_hotkey_spec("None").unwrap(), "disabled");
        assert_eq!(canonicalize_hotkey_spec("  ").unwrap(), "disabled");

        assert_eq!(canonicalize_hotkey_spec("ctrl + alt + m").unwrap(), "Ctrl+Alt+M");
        assert_eq!(
            canonicalize_hotkey_spec("shift+alt+cmdorctrl+g").unwrap(),
            "Ctrl+Alt+Shift+G"
        );
        assert_eq!(canonicalize_hotkey_spec("mouse4").unwrap(), "Mouse4");
        assert_eq!(canonicalize_hotkey_spec("XButton2").unwrap(), "Mouse5");
        assert_eq!(canonicalize_hotkey_spec("MiddleClick").unwrap(), "MouseMiddle");
        assert_eq!(canonicalize_hotkey_spec("~").unwrap(), "Backquote");
        assert_eq!(canonicalize_hotkey_spec("`").unwrap(), "Backquote");
        assert_eq!(canonicalize_hotkey_spec("ArrowUp").unwrap(), "Up");
        assert_eq!(canonicalize_hotkey_spec("Return").unwrap(), "Enter");
        assert_eq!(canonicalize_hotkey_spec("Del").unwrap(), "Delete");
        assert_eq!(canonicalize_hotkey_spec("Ins").unwrap(), "Insert");
        assert_eq!(canonicalize_hotkey_spec("Ctrl+Esc").unwrap(), "Ctrl+Esc");

        // Bare Esc / Escape and multi-key strings must fail canonicalization
        assert!(canonicalize_hotkey_spec("Esc").is_err());
        assert!(canonicalize_hotkey_spec("Escape").is_err());
        assert!(canonicalize_hotkey_spec("A+B").is_err());
        assert!(canonicalize_hotkey_spec("Ctrl").is_err());

        // Tauri shortcut string conversion
        assert_eq!(tauri_shortcut_str("disabled"), None);
        assert_eq!(tauri_shortcut_str("Mouse4"), None);
        assert_eq!(tauri_shortcut_str("Alt+Mouse5"), None);
        assert_eq!(tauri_shortcut_str("MouseMiddle"), None);
        assert_eq!(tauri_shortcut_str("alt+m").as_deref(), Some("Alt+M"));
        assert_eq!(tauri_shortcut_str("~").as_deref(), Some("Backquote"));
        assert_eq!(tauri_shortcut_str("Numpad1").as_deref(), Some("Numpad1"));
        assert_eq!(tauri_shortcut_str("ArrowLeft").as_deref(), Some("Left"));
    }

    #[test]
    fn async_window_pos_applies_only_to_external_process_windows() {
        assert!(!should_use_async_window_pos(0, 1234));
        assert!(!should_use_async_window_pos(1234, 1234));
        assert!(should_use_async_window_pos(5678, 1234));
    }

    #[test]
    fn parse_wait_pid_arg_handles_separated_equals_and_invalid_inputs() {
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid", "12345"]), Some(12345));
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid=67890"]), Some(67890));
        assert_eq!(
            parse_wait_pid_arg(["app.exe", "--flag", "--wait-pid", "42", "--other"]),
            Some(42)
        );
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid= 99 "]), Some(99));
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid"]), None);
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid", "0"]), None);
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid=0"]), None);
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid=abc"]), None);
        assert_eq!(parse_wait_pid_arg(["app.exe", "--wait-pid=-5"]), None);
        assert_eq!(parse_wait_pid_arg(["app.exe", "--unrelated=123"]), None);
        let empty: [&str; 0] = [];
        assert_eq!(parse_wait_pid_arg(empty), None);
    }

    #[test]
    fn is_companion_window_title_matches_app_and_rejects_explorer_folder_titles() {
        assert!(is_companion_window_title("星原探索地图 · Starbond Atlas"));
        assert!(is_companion_window_title("星原探索地图 3.1.3 · 悬浮辅助地图"));
        assert!(is_companion_window_title("Starbond Atlas"));
        assert!(!is_companion_window_title("星原探索地图-3.1.2-Windows-x64"));
        assert!(!is_companion_window_title("星原探索地图-3.1.3-Windows-x64"));
        assert!(!is_companion_window_title("星原探索地图"));
        assert!(!is_companion_window_title(""));
    }
}
