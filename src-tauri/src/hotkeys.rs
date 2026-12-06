use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use starbond_storage::AtlasStore;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const DEFAULT_GUIDE_HOTKEY: &str = "F7";
pub const DEFAULT_TOGGLE_HOTKEY: &str = "Alt+M";
pub const DEFAULT_STOP_HOTKEY: &str = "F8";

pub fn default_guide_hotkey() -> String {
    DEFAULT_GUIDE_HOTKEY.into()
}

pub fn default_toggle_hotkey() -> String {
    DEFAULT_TOGGLE_HOTKEY.into()
}

pub fn default_stop_hotkey() -> String {
    DEFAULT_STOP_HOTKEY.into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyBindings {
    #[serde(default = "default_guide_hotkey")]
    pub guide_hotkey: String,
    #[serde(default = "default_toggle_hotkey")]
    pub toggle_hotkey: String,
    #[serde(default = "default_stop_hotkey")]
    pub stop_hotkey: String,
}

impl Default for HotkeyBindings {
    fn default() -> Self {
        Self {
            guide_hotkey: default_guide_hotkey(),
            toggle_hotkey: default_toggle_hotkey(),
            stop_hotkey: default_stop_hotkey(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyCommand {
    Update(HotkeyBindings),
    SetRecording(bool),
}

/// Canonicalize all 3 hotkey slots and reject invalid keys, bare `Esc`, or conflicts
/// among any two active (non-`"disabled"`) bindings.
pub fn validate_and_normalize_bindings(raw: &HotkeyBindings) -> Result<HotkeyBindings, String> {
    let guide_hotkey = starbond_win32::canonicalize_hotkey_spec(&raw.guide_hotkey)
        .map_err(|e| format!("「完成指引点」快捷键无效：{e}"))?;
    let toggle_hotkey = starbond_win32::canonicalize_hotkey_spec(&raw.toggle_hotkey)
        .map_err(|e| format!("「呼出/收起大地图」快捷键无效：{e}"))?;
    let stop_hotkey = starbond_win32::canonicalize_hotkey_spec(&raw.stop_hotkey)
        .map_err(|e| format!("「急停自动化」快捷键无效：{e}"))?;

    let guide_spec = starbond_win32::parse_hotkey_spec(&guide_hotkey);
    let toggle_spec = starbond_win32::parse_hotkey_spec(&toggle_hotkey);
    let stop_spec = starbond_win32::parse_hotkey_spec(&stop_hotkey);

    if toggle_spec.is_some() && toggle_spec == guide_spec {
        return Err("「呼出/收起大地图」与「完成指引点」快捷键冲突，请设置不同按键".into());
    }
    if toggle_spec.is_some() && toggle_spec == stop_spec {
        return Err("「呼出/收起大地图」与「急停自动化」快捷键冲突，请设置不同按键".into());
    }
    if guide_spec.is_some() && guide_spec == stop_spec {
        return Err("「完成指引点」与「急停自动化」快捷键冲突，请设置不同按键".into());
    }

    Ok(HotkeyBindings {
        guide_hotkey,
        toggle_hotkey,
        stop_hotkey,
    })
}

fn read_persisted_hotkey(store: &AtlasStore, key: &str, default_val: &str) -> String {
    store
        .get_setting(key)
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<String>(&s).ok())
        .and_then(|s| starbond_win32::canonicalize_hotkey_spec(&s).ok())
        .unwrap_or_else(|| default_val.into())
}

/// Load persisted hotkey bindings from SQLite, normalizing valid entries and falling back
/// to defaults if missing or malformed.
pub fn load_bindings_from_store(store: &AtlasStore) -> HotkeyBindings {
    HotkeyBindings {
        guide_hotkey: read_persisted_hotkey(store, "guide_hotkey", DEFAULT_GUIDE_HOTKEY),
        toggle_hotkey: read_persisted_hotkey(store, "toggle_hotkey", DEFAULT_TOGGLE_HOTKEY),
        stop_hotkey: read_persisted_hotkey(store, "stop_hotkey", DEFAULT_STOP_HOTKEY),
    }
}

#[derive(Default)]
struct HotkeyFireTracker {
    toggle_last_fired: Option<Instant>,
    guide_last_fired: Option<Instant>,
}

const HOTKEY_COOLDOWN_MS: u128 = 320;
const HOTKEY_FALLBACK_GRACE_MS: u128 = 75;
const HOTKEY_POLL_FAST_MS: u64 = 30;
const HOTKEY_POLL_IDLE_NO_GAME_MS: u64 = 100;
const HOTKEY_POLL_OS_DRIVEN_MS: u64 = 250;

#[allow(clippy::too_many_arguments)]
fn compute_hotkey_poll_interval(
    local_paused: bool,
    automation_running: bool,
    game_connected: bool,
    app_elevated: bool,
    has_mouse_binding: bool,
    toggle_needs_fallback: bool,
    guide_needs_fallback: bool,
    has_pending_edge: bool,
) -> Duration {
    if local_paused {
        return Duration::from_millis(HOTKEY_POLL_OS_DRIVEN_MS);
    }
    if automation_running || has_pending_edge {
        return Duration::from_millis(HOTKEY_POLL_FAST_MS);
    }
    let os_covers_all = !has_mouse_binding && !toggle_needs_fallback && !guide_needs_fallback;
    if !os_covers_all {
        return Duration::from_millis(HOTKEY_POLL_FAST_MS);
    }
    if app_elevated {
        return Duration::from_millis(HOTKEY_POLL_OS_DRIVEN_MS);
    }
    if game_connected {
        Duration::from_millis(HOTKEY_POLL_FAST_MS)
    } else {
        Duration::from_millis(HOTKEY_POLL_IDLE_NO_GAME_MS)
    }
}

fn try_claim_hotkey_fire(slot: &mut Option<Instant>) -> bool {
    let now = Instant::now();
    if slot.is_some_and(|prev| now.duration_since(prev).as_millis() < HOTKEY_COOLDOWN_MS) {
        return false;
    }
    *slot = Some(now);
    true
}

fn os_already_handled_edge(last_fired: Option<Instant>, edge_at: Instant) -> bool {
    last_fired.is_some_and(|t| t + Duration::from_millis(200) >= edge_at)
}

fn bind_global_hotkeys(
    app: &AppHandle,
    bindings: &HotkeyBindings,
    tracker: &Arc<Mutex<HotkeyFireTracker>>,
    recording_paused: &Arc<AtomicBool>,
) -> (bool, bool) {
    let _ = app.global_shortcut().unregister_all();

    let toggle_os_ok = if let Some(shortcut_str) =
        starbond_win32::tauri_shortcut_str(&bindings.toggle_hotkey)
    {
        let toggle_tracker = tracker.clone();
        let toggle_paused = recording_paused.clone();
        app.global_shortcut()
            .on_shortcut(shortcut_str.as_str(), move |app_handle, _shortcut, ev| {
                if ev.state == ShortcutState::Pressed && !toggle_paused.load(Ordering::SeqCst) {
                    let claimed = {
                        let mut guard = toggle_tracker.lock();
                        try_claim_hotkey_fire(&mut guard.toggle_last_fired)
                    };
                    if claimed {
                        let _ = crate::toggle_main_window_visibility_impl(app_handle);
                    }
                }
            })
            .is_ok()
    } else {
        false
    };

    let guide_os_ok =
        if let Some(shortcut_str) = starbond_win32::tauri_shortcut_str(&bindings.guide_hotkey) {
            let guide_tracker = tracker.clone();
            let guide_paused = recording_paused.clone();
            let key_label = bindings.guide_hotkey.clone();
            app.global_shortcut()
                .on_shortcut(shortcut_str.as_str(), move |app_handle, _shortcut, ev| {
                    if ev.state == ShortcutState::Pressed && !guide_paused.load(Ordering::SeqCst) {
                        let claimed = {
                            let mut guard = guide_tracker.lock();
                            try_claim_hotkey_fire(&mut guard.guide_last_fired)
                        };
                        if claimed {
                            let _ = app_handle.emit_to("main", "hotkey-complete-target", &key_label);
                        }
                    }
                })
                .is_ok()
        } else {
            false
        };

    #[cfg(target_os = "windows")]
    crate::append_early_startup_log(&format!(
        "Global hotkeys bound: toggle='{}' (os={toggle_os_ok}), guide='{}' (os={guide_os_ok}), stop='{}'",
        bindings.toggle_hotkey, bindings.guide_hotkey, bindings.stop_hotkey
    ));

    (toggle_os_ok, guide_os_ok)
}

pub(crate) fn spawn_hotkey_manager(
    app: AppHandle,
    initial_bindings: HotkeyBindings,
    recording_paused: Arc<AtomicBool>,
    rx: std::sync::mpsc::Receiver<HotkeyCommand>,
    app_elevated: bool,
) {
    std::thread::spawn(move || {
        use std::sync::mpsc::RecvTimeoutError;

        // Let the main event loop finish starting so run_on_main_thread inside global_shortcut never stalls.
        std::thread::sleep(Duration::from_millis(120));

        let tracker = Arc::new(Mutex::new(HotkeyFireTracker::default()));
        let mut bindings = initial_bindings;
        let mut toggle_spec = starbond_win32::parse_hotkey_spec(&bindings.toggle_hotkey);
        let mut guide_spec = starbond_win32::parse_hotkey_spec(&bindings.guide_hotkey);
        let mut stop_spec = starbond_win32::parse_hotkey_spec(&bindings.stop_hotkey);

        let mut local_paused = recording_paused.load(Ordering::SeqCst);
        let (mut toggle_os_ok, mut guide_os_ok) = if local_paused {
            (false, false)
        } else {
            crate::catch_worker_panic("hotkey-init", || {
                bind_global_hotkeys(&app, &bindings, &tracker, &recording_paused)
            })
            .unwrap_or((false, false))
        };

        let mut toggle_was_down = toggle_spec.is_some_and(starbond_win32::is_hotkey_pressed);
        let mut toggle_pending_edge: Option<Instant> = None;
        let mut guide_was_down = guide_spec.is_some_and(starbond_win32::is_hotkey_pressed);
        let mut guide_pending_edge: Option<Instant> = None;

        loop {
            let mut pending_bindings: Option<HotkeyBindings> = None;
            let mut pending_recording: Option<bool> = None;

            let (automation_running, game_connected) = app
                .try_state::<crate::AppContext>()
                .map(|ctx| {
                    (
                        ctx.engine.automation_running.load(Ordering::Relaxed),
                        ctx.engine.game_hwnd().is_some(),
                    )
                })
                .unwrap_or((false, false));
            let has_mouse_binding = toggle_spec.is_some_and(starbond_win32::is_mouse_hotkey)
                || guide_spec.is_some_and(starbond_win32::is_mouse_hotkey);
            let toggle_needs_fallback = toggle_spec.is_some() && !toggle_os_ok;
            let guide_needs_fallback = guide_spec.is_some() && !guide_os_ok;
            let has_pending_edge = toggle_pending_edge.is_some() || guide_pending_edge.is_some();
            let poll_timeout = compute_hotkey_poll_interval(
                local_paused || recording_paused.load(Ordering::Relaxed),
                automation_running,
                game_connected,
                app_elevated,
                has_mouse_binding,
                toggle_needs_fallback,
                guide_needs_fallback,
                has_pending_edge,
            );

            match rx.recv_timeout(poll_timeout) {
                Ok(first) => {
                    match first {
                        HotkeyCommand::Update(b) => pending_bindings = Some(b),
                        HotkeyCommand::SetRecording(p) => pending_recording = Some(p),
                    }
                    // Drain burst commands while preserving the latest of each kind.
                    while let Ok(newer) = rx.try_recv() {
                        match newer {
                            HotkeyCommand::Update(b) => pending_bindings = Some(b),
                            HotkeyCommand::SetRecording(p) => pending_recording = Some(p),
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }

            let _ = crate::catch_worker_panic("hotkey", || {
                let mut need_rebind = false;
                let state_changed = pending_bindings.is_some() || pending_recording.is_some();

                if let Some(next_bindings) = pending_bindings {
                    bindings = next_bindings;
                    toggle_spec = starbond_win32::parse_hotkey_spec(&bindings.toggle_hotkey);
                    guide_spec = starbond_win32::parse_hotkey_spec(&bindings.guide_hotkey);
                    stop_spec = starbond_win32::parse_hotkey_spec(&bindings.stop_hotkey);
                    need_rebind = true;
                }

                if let Some(paused) = pending_recording {
                    if paused {
                        local_paused = true;
                        // Unregister OS RegisterHotKey hooks while recording so WebView2
                        // receives currently bound keys (e.g. Alt+M / F7) cleanly in JS.
                        let _ = app.global_shortcut().unregister_all();
                        toggle_os_ok = false;
                        guide_os_ok = false;
                        need_rebind = false;
                    } else {
                        local_paused = false;
                        need_rebind = true;
                    }
                }

                if need_rebind && !local_paused {
                    let (t_ok, g_ok) =
                        bind_global_hotkeys(&app, &bindings, &tracker, &recording_paused);
                    toggle_os_ok = t_ok;
                    guide_os_ok = g_ok;
                }

                if state_changed {
                    toggle_pending_edge = None;
                    guide_pending_edge = None;
                    toggle_was_down = toggle_spec.is_some_and(starbond_win32::is_hotkey_pressed);
                    guide_was_down = guide_spec.is_some_and(starbond_win32::is_hotkey_pressed);
                }

                if local_paused || recording_paused.load(Ordering::SeqCst) {
                    toggle_pending_edge = None;
                    guide_pending_edge = None;
                    toggle_was_down = toggle_spec.is_some_and(starbond_win32::is_hotkey_pressed);
                    guide_was_down = guide_spec.is_some_and(starbond_win32::is_hotkey_pressed);
                    return;
                }

                // 1. Instant stop hotkey guard while automation is running
                if let Some(spec) = stop_spec {
                    if let Some(ctx) = app.try_state::<crate::AppContext>() {
                        if ctx.engine.automation_running.load(Ordering::Relaxed)
                            && starbond_win32::is_hotkey_pressed(spec)
                        {
                            ctx.engine.stop_automation();
                        }
                    }
                }

                // 2. Deduplicated GetAsyncKeyState fallback for toggle hotkey
                // Handles RegisterHotKey conflicts (NVIDIA/QQ/WeChat), elevated/anti-cheat games,
                // and mouse side buttons (Mouse4/Mouse5/MouseMiddle).
                if let Some(spec) = toggle_spec {
                    let down = starbond_win32::is_hotkey_pressed(spec);
                    if down && !toggle_was_down {
                        if !toggle_os_ok {
                            let claimed = {
                                let mut guard = tracker.lock();
                                try_claim_hotkey_fire(&mut guard.toggle_last_fired)
                            };
                            if claimed {
                                let _ = crate::toggle_main_window_visibility_impl(&app);
                            }
                        } else {
                            toggle_pending_edge = Some(Instant::now());
                        }
                    }
                    toggle_was_down = down;

                    if let Some(edge_at) = toggle_pending_edge {
                        let already_handled = {
                            let guard = tracker.lock();
                            os_already_handled_edge(guard.toggle_last_fired, edge_at)
                        };
                        if already_handled {
                            toggle_pending_edge = None;
                        } else if edge_at.elapsed().as_millis() >= HOTKEY_FALLBACK_GRACE_MS {
                            toggle_pending_edge = None;
                            let claimed = {
                                let mut guard = tracker.lock();
                                try_claim_hotkey_fire(&mut guard.toggle_last_fired)
                            };
                            if claimed {
                                let _ = crate::toggle_main_window_visibility_impl(&app);
                            }
                        }
                    }
                }

                // 3. Deduplicated GetAsyncKeyState fallback for guide completion hotkey
                if let Some(spec) = guide_spec {
                    let down = starbond_win32::is_hotkey_pressed(spec);
                    if down && !guide_was_down {
                        if !guide_os_ok {
                            let claimed = {
                                let mut guard = tracker.lock();
                                try_claim_hotkey_fire(&mut guard.guide_last_fired)
                            };
                            if claimed {
                                let _ = app.emit_to(
                                    "main",
                                    "hotkey-complete-target",
                                    &bindings.guide_hotkey,
                                );
                            }
                        } else {
                            guide_pending_edge = Some(Instant::now());
                        }
                    }
                    guide_was_down = down;

                    if let Some(edge_at) = guide_pending_edge {
                        let already_handled = {
                            let guard = tracker.lock();
                            os_already_handled_edge(guard.guide_last_fired, edge_at)
                        };
                        if already_handled {
                            guide_pending_edge = None;
                        } else if edge_at.elapsed().as_millis() >= HOTKEY_FALLBACK_GRACE_MS {
                            guide_pending_edge = None;
                            let claimed = {
                                let mut guard = tracker.lock();
                                try_claim_hotkey_fire(&mut guard.guide_last_fired)
                            };
                            if claimed {
                                let _ = app.emit_to(
                                    "main",
                                    "hotkey-complete-target",
                                    &bindings.guide_hotkey,
                                );
                            }
                        }
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn hotkey_dedup_prevents_double_fire_and_recognizes_os_handling() {
        let mut slot = None;
        assert!(try_claim_hotkey_fire(&mut slot));
        // Immediate second trigger inside cooldown must be suppressed
        assert!(!try_claim_hotkey_fire(&mut slot));

        let now = Instant::now();
        assert!(os_already_handled_edge(Some(now), now));
        assert!(!os_already_handled_edge(None, now));
        assert!(!os_already_handled_edge(
            Some(now - Duration::from_secs(1)),
            now
        ));
    }

    #[test]
    fn validate_and_normalize_bindings_handles_conflicts_normalization_disabled_and_mouse() {
        // Normalization of mixed casing, aliases, symbols, arrows, mouse side buttons
        let normalized = validate_and_normalize_bindings(&HotkeyBindings {
            guide_hotkey: "mouse4".into(),
            toggle_hotkey: "ctrl + alt + ~".into(),
            stop_hotkey: "shift + arrowup".into(),
        })
        .unwrap();
        assert_eq!(
            normalized,
            HotkeyBindings {
                guide_hotkey: "Mouse4".into(),
                toggle_hotkey: "Ctrl+Alt+Backquote".into(),
                stop_hotkey: "Shift+Up".into(),
            }
        );

        // Multiple disabled slots are allowed and never conflict
        let all_disabled = validate_and_normalize_bindings(&HotkeyBindings {
            guide_hotkey: "disabled".into(),
            toggle_hotkey: "none".into(),
            stop_hotkey: "".into(),
        })
        .unwrap();
        assert_eq!(
            all_disabled,
            HotkeyBindings {
                guide_hotkey: "disabled".into(),
                toggle_hotkey: "disabled".into(),
                stop_hotkey: "disabled".into(),
            }
        );

        // Conflict: toggle vs guide (even with different aliases)
        let err_tg = validate_and_normalize_bindings(&HotkeyBindings {
            guide_hotkey: "XButton1".into(),
            toggle_hotkey: "mouse4".into(),
            stop_hotkey: "F8".into(),
        })
        .unwrap_err();
        assert!(err_tg.contains("呼出/收起大地图") && err_tg.contains("完成指引点"));

        // Conflict: toggle vs stop
        let err_ts = validate_and_normalize_bindings(&HotkeyBindings {
            guide_hotkey: "F7".into(),
            toggle_hotkey: "alt + m".into(),
            stop_hotkey: "Alt+M".into(),
        })
        .unwrap_err();
        assert!(err_ts.contains("呼出/收起大地图") && err_ts.contains("急停自动化"));

        // Conflict: guide vs stop
        let err_gs = validate_and_normalize_bindings(&HotkeyBindings {
            guide_hotkey: "~".into(),
            toggle_hotkey: "Alt+M".into(),
            stop_hotkey: "Backquote".into(),
        })
        .unwrap_err();
        assert!(err_gs.contains("完成指引点") && err_gs.contains("急停自动化"));

        // Bare Esc must be rejected
        assert!(
            validate_and_normalize_bindings(&HotkeyBindings {
                guide_hotkey: "Esc".into(),
                toggle_hotkey: "Alt+M".into(),
                stop_hotkey: "F8".into(),
            })
            .is_err()
        );
    }

    #[test]
    fn hotkey_bindings_camel_case_serde_and_defaults() {
        let minimal: HotkeyBindings = serde_json::from_str("{}").unwrap();
        assert_eq!(minimal, HotkeyBindings::default());
        assert_eq!(minimal.guide_hotkey, "F7");
        assert_eq!(minimal.toggle_hotkey, "Alt+M");
        assert_eq!(minimal.stop_hotkey, "F8");

        let val = serde_json::to_value(&minimal).unwrap();
        assert_eq!(val["guideHotkey"], "F7");
        assert_eq!(val["toggleHotkey"], "Alt+M");
        assert_eq!(val["stopHotkey"], "F8");
    }

    #[test]
    fn tauri_shortcut_str_produces_valid_global_shortcut_for_all_supported_keyboard_keys() {
        let samples = [
            "Alt+M",
            "Ctrl+Shift+G",
            "F1",
            "F7",
            "F12",
            "F24",
            "A",
            "Z",
            "0",
            "9",
            "Numpad0",
            "Numpad9",
            "NumpadMultiply",
            "NumpadAdd",
            "NumpadSubtract",
            "NumpadDecimal",
            "NumpadDivide",
            "Backquote",
            "Minus",
            "Equal",
            "BracketLeft",
            "BracketRight",
            "Backslash",
            "Semicolon",
            "Quote",
            "Comma",
            "Period",
            "Slash",
            "Space",
            "Tab",
            "Enter",
            "Ctrl+Esc",
            "Insert",
            "Delete",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Up",
            "Down",
            "Left",
            "Right",
        ];

        for sample in samples {
            let shortcut_str = starbond_win32::tauri_shortcut_str(sample)
                .unwrap_or_else(|| panic!("expected Some shortcut for {sample}"));
            tauri_plugin_global_shortcut::Shortcut::from_str(&shortcut_str).unwrap_or_else(|e| {
                panic!("tauri global_shortcut rejected '{shortcut_str}' (from '{sample}'): {e}")
            });
        }
    }

    #[test]
    fn adaptive_hotkey_poll_interval_scales_by_elevation_bindings_and_game_state() {
        let fast = Duration::from_millis(HOTKEY_POLL_FAST_MS);
        let idle_no_game = Duration::from_millis(HOTKEY_POLL_IDLE_NO_GAME_MS);
        let os_driven = Duration::from_millis(HOTKEY_POLL_OS_DRIVEN_MS);

        // Elevated + OS shortcuts OK + no mouse binding + no automation -> 250ms regardless of game
        assert_eq!(
            compute_hotkey_poll_interval(false, false, true, true, false, false, false, false),
            os_driven
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, true, false, false, false, false),
            os_driven
        );

        // Recording paused -> 250ms (instant 0ms wakeup on SetRecording(false))
        assert_eq!(
            compute_hotkey_poll_interval(true, true, true, false, true, true, true, true),
            os_driven
        );

        // Automation running -> always 30ms for instant emergency stop
        assert_eq!(
            compute_hotkey_poll_interval(false, true, true, true, false, false, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, true, false, true, false, false, false, false),
            fast
        );

        // Pending OS-fallback edge -> always 30ms to meet 75ms grace window
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, true, false, false, false, true),
            fast
        );

        // Mouse binding or failed OS registration: ALWAYS 30ms even when game is not connected
        // (prevents <100ms short-press drops on mouse side/middle buttons or OS-conflict fallbacks)
        assert_eq!(
            compute_hotkey_poll_interval(false, false, true, true, true, false, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, true, true, false, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, false, true, false, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, true, true, false, true, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, true, false, true, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, true, true, false, false, true, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, true, false, false, true, false),
            fast
        );

        // Non-elevated with all keyboard hotkeys covered by OS hooks: 30ms when game connected, 100ms when not
        assert_eq!(
            compute_hotkey_poll_interval(false, false, true, false, false, false, false, false),
            fast
        );
        assert_eq!(
            compute_hotkey_poll_interval(false, false, false, false, false, false, false, false),
            idle_no_game
        );
    }
}
