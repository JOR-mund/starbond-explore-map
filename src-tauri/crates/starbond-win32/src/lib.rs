use anyhow::Result;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const EXPECTED_WIDTH: i32 = 1920;
pub const EXPECTED_HEIGHT: i32 = 1080;
pub const MIN_SIXTEEN_UNITS: i32 = 50; // 800x450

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

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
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
    let units = (EXPECTED_WIDTH / 16)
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
    let units = (EXPECTED_WIDTH / 16)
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

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, GetRegionData,
        GetWindowRgn, GetWindowRgnBox, HRGN, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromWindow, RGN_OR, RGNDATA, RGNDATAHEADER, SetWindowRgn,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS,
        KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS,
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_MOVE_NOCOALESCE, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
        MapVirtualKeyW, SendInput, VK_F8, VK_LBUTTON,
    };
    use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GA_ROOT, GW_HWNDNEXT, GWL_EXSTYLE, GetAncestor, GetClientRect, GetClipCursor,
        GetForegroundWindow, GetParent, GetSystemMetrics, GetWindow, GetWindowLongW,
        GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
        SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
        SMTO_ABORTIFHUNG, SMTO_BLOCK, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SendMessageTimeoutW,
        SetForegroundWindow, SetWindowPos, ShowWindowAsync, WS_EX_TOPMOST, WindowFromPoint,
    };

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

        pub fn ensure_docked_bounds(&self) -> bool {
            let Some(target) = self.docked_outer else {
                return false;
            };
            if !self.owns_window() || self.is_minimized() == Some(true) || self.is_maximized() {
                return false;
            }
            if let Some((outer, _)) = read_window_rects(self.hwnd()) {
                if outer != target {
                    return self.set_bounds(target);
                }
            }
            false
        }

        pub fn is_responsive(&self) -> bool {
            let mut ignored = 0usize;
            unsafe {
                SendMessageTimeoutW(
                    self.hwnd(),
                    0,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_BLOCK | SMTO_ABORTIFHUNG,
                    180,
                    Some(&mut ignored),
                ) != LRESULT(0)
            }
        }

        pub fn work_area(&self) -> Rect {
            unsafe {
                let mon = MonitorFromWindow(self.hwnd(), MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut info).as_bool() {
                    let r = info.rcWork;
                    Rect {
                        x: r.left,
                        y: r.top,
                        width: r.right - r.left,
                        height: r.bottom - r.top,
                    }
                } else {
                    Rect {
                        x: 0,
                        y: 0,
                        width: 1920,
                        height: 1040,
                    }
                }
            }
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
            if client.width >= MIN_SIXTEEN_UNITS * 16
                && client.height >= MIN_SIXTEEN_UNITS * 9
                && (client.width * 9 - client.height * 16).abs() <= 16
                && outer.contains_rect(client)
            {
                Ok((outer, client))
            } else {
                Err(format!(
                    "游戏客户区为 {}×{}，请使用至少 800×450 的 16:9 窗口或无边框窗口模式。",
                    client.width, client.height
                ))
            }
        }

        pub fn set_bounds(&self, target: Rect) -> bool {
            if !self.owns_window() || !self.is_responsive() {
                return false;
            }
            unsafe {
                SetWindowPos(
                    self.hwnd(),
                    None,
                    target.x,
                    target.y,
                    target.width,
                    target.height,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                )
                .is_ok()
            }
        }

        pub fn snap_dock(&mut self, min_companion_w: i32) -> Result<SnapLayout, String> {
            if unsafe { IsZoomed(self.hwnd()).as_bool() } {
                return Err("游戏处于最大化状态，请先切为 16:9 窗口模式后再停靠。".into());
            }
            let (outer, client) = self.read_bounds()?;
            let frame_w = outer.width - client.width;
            let frame_h = outer.height - client.height;
            let work = self.work_area();
            let layout = compute_snap_dock_layout(work, frame_w, frame_h, min_companion_w)?;
            if self.original_outer.is_none() {
                self.original_outer = Some(outer);
            }
            if outer != layout.game_outer && !self.set_bounds(layout.game_outer) {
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
            if self.is_minimized() == Some(true) {
                let _ = self.set_minimized(false);
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            if unsafe { IsZoomed(self.hwnd()).as_bool() } {
                return Err("游戏处于最大化状态，请先切为 16:9 窗口模式后再停靠。".into());
            }
            let (outer, client) = self.read_bounds()?;
            let frame_w = outer.width - client.width;
            let frame_h = outer.height - client.height;
            let host_bounds = companion_outer.unwrap_or_else(|| self.work_area());
            let layout = compute_l_frame_layout(host_bounds, frame_w, frame_h, min_left_w, min_top_h)?;
            if self.original_outer.is_none() {
                self.original_outer = Some(outer);
            }
            if outer != layout.game_outer && !self.set_bounds(layout.game_outer) {
                return Err("游戏窗口拒绝调整大小，已保持独立模式。".into());
            }
            self.docked_outer = Some(layout.game_outer);
            Ok(layout)
        }

        pub fn restore(&mut self) {
            if let Some(orig) = self.original_outer.take() {
                if self.docked_outer.is_some() {
                    let _ = self.set_bounds(orig);
                }
            }
            self.docked_outer = None;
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
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let Ok(mgr): windows::core::Result<IVirtualDesktopManager> =
                    CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL)
                else {
                    return false;
                };
                let Ok(desktop_id) = mgr.GetWindowDesktopId(self.hwnd()) else {
                    return false;
                };
                mgr.MoveWindowToDesktop(
                    HWND(companion_hwnd as *mut core::ffi::c_void),
                    &desktop_id,
                )
                .is_ok()
            }
        }
    }

    pub fn apply_l_frame_cutout(hwnd: isize, width: i32, height: i32, left_w: i32, top_h: i32) {
        if width <= 0 || height <= 0 || left_w <= 0 || top_h <= 0 || left_w >= width || top_h >= height {
            clear_window_cutout(hwnd);
            return;
        }
        unsafe {
            let rgn_top = CreateRectRgn(0, 0, width, top_h);
            let rgn_left = CreateRectRgn(0, top_h, left_w, height);
            let combined = CreateRectRgn(0, 0, 0, 0);
            let _ = CombineRgn(Some(combined), Some(rgn_top), Some(rgn_left), RGN_OR);
            let _ = DeleteObject(rgn_top.into());
            let _ = DeleteObject(rgn_left.into());
            // Windows takes ownership of `combined` on success
            if SetWindowRgn(HWND(hwnd as *mut core::ffi::c_void), Some(combined), true) == 0 {
                let _ = DeleteObject(combined.into());
            }
        }
    }

    pub fn clear_window_cutout(hwnd: isize) {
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
    pub fn place_behind(follower: isize, leader: isize) -> bool {
        if follower == 0 || leader == 0 || follower == leader {
            return false;
        }
        unsafe {
            SetWindowPos(
                HWND(follower as *mut core::ffi::c_void),
                Some(HWND(leader as *mut core::ffi::c_void)),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
            .is_ok()
        }
    }

    pub fn is_f8_pressed() -> bool {
        unsafe { (GetAsyncKeyState(VK_F8.0 as i32) as u16 & 0x8000) != 0 }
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
                    let written = unsafe {
                        GetRegionData(
                            hrgn_guard.0,
                            needed as u32,
                            Some(buf.as_mut_ptr() as *mut RGNDATA),
                        )
                    } as usize;
                    if written >= hdr_size {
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
                            let off = hdr_offset + i * rect_size;
                            if off + rect_size <= written {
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
}

#[cfg(windows)]
pub use imp::*;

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
}
