/// Pure state machine governing the 160ms Auto-Nesting & Auto-Tracking guardian loop.
///
/// Design goals:
/// 1. Prevent 1.2s L-frame dock retry spam when docking is unsupported (e.g. 720p / 1366×768
///    monitor too narrow for L-frame) or when the user is running maximized/borderless fullscreen.
/// 2. Ensure live minimap tracking still auto-starts once per game launch even if L-frame docking
///    fails, is skipped, or is disabled — while respecting any subsequent manual pause by the user.
/// 3. Reset cleanly whenever the game closes or relaunches so the next session auto-nests and
///    auto-tracks automatically.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AutoGuardianPolicy {
    auto_nest_attempted_hwnd: Option<isize>,
    auto_tracked_hwnd: Option<isize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuardianAction {
    pub try_dock: bool,
    pub auto_start_tracking: bool,
}

impl AutoGuardianPolicy {
    pub fn on_game_absent(&mut self) {
        self.auto_nest_attempted_hwnd = None;
        self.auto_tracked_hwnd = None;
    }

    pub fn on_manual_dock_reset(&mut self) {
        self.auto_nest_attempted_hwnd = None;
    }

    pub fn decide(
        &mut self,
        hwnd: isize,
        auto_nest_enabled: bool,
        game_maximized: bool,
    ) -> GuardianAction {
        let try_dock = auto_nest_enabled
            && !game_maximized
            && self.auto_nest_attempted_hwnd != Some(hwnd);
        if try_dock {
            self.auto_nest_attempted_hwnd = Some(hwnd);
        }
        let auto_start_tracking = self.auto_tracked_hwnd != Some(hwnd);
        if auto_start_tracking {
            self.auto_tracked_hwnd = Some(hwnd);
        }
        GuardianAction {
            try_dock,
            auto_start_tracking,
        }
    }
}

/// Guard for `main` window `Moved`/`Resized` events while in `SnapDock` mode:
/// rejects minimized windows, Windows' `(-32000, -32000)` sentinel coordinates, zero sizes,
/// and transient tiny dimensions that cannot safely host an L-frame cavity.
pub fn should_accept_snap_dock_event(
    minimized: bool,
    outer: starbond_win32::Rect,
    min_left_phys: i32,
    min_top_phys: i32,
) -> bool {
    if minimized {
        return false;
    }
    if outer.width <= 0 || outer.height <= 0 || outer.x <= -30_000 || outer.y <= -30_000 {
        return false;
    }
    if outer.width < min_left_phys + 600 || outer.height < min_top_phys + 340 {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_windowed_launch_attempts_dock_and_tracking_once_only() {
        let mut policy = AutoGuardianPolicy::default();
        let hwnd = 0x1001;

        assert_eq!(
            policy.decide(hwnd, true, false),
            GuardianAction {
                try_dock: true,
                auto_start_tracking: true,
            }
        );

        // Subsequent 1.2s probes must not retry docking or override a user's manual tracking pause
        for _ in 0..5 {
            assert_eq!(
                policy.decide(hwnd, true, false),
                GuardianAction {
                    try_dock: false,
                    auto_start_tracking: false,
                }
            );
        }
    }

    #[test]
    fn failed_l_frame_dock_on_720p_still_tracks_once_without_dock_spam() {
        let mut policy = AutoGuardianPolicy::default();
        let hwnd = 0x2002;

        // First probe on 1366x768 / 720p: tries dock once (caller fails L-frame) AND starts tracking
        let first = policy.decide(hwnd, true, false);
        assert!(first.try_dock);
        assert!(first.auto_start_tracking);

        // Subsequent probes stay quiet: no 1.2s dock retry spam, no re-enabling if user pauses tracking
        let second = policy.decide(hwnd, true, false);
        assert_eq!(
            second,
            GuardianAction {
                try_dock: false,
                auto_start_tracking: false,
            }
        );

        // Manual dock reset allows one fresh dock attempt without re-triggering tracking
        policy.on_manual_dock_reset();
        assert_eq!(
            policy.decide(hwnd, true, false),
            GuardianAction {
                try_dock: true,
                auto_start_tracking: false,
            }
        );
    }

    #[test]
    fn maximized_or_borderless_fullscreen_skips_dock_but_auto_starts_tracking_once() {
        let mut policy = AutoGuardianPolicy::default();
        let hwnd = 0x3003;

        assert_eq!(
            policy.decide(hwnd, true, true),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: true,
            }
        );

        // Next maximized probe stays quiet
        assert_eq!(
            policy.decide(hwnd, true, true),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: false,
            }
        );

        // If the user later restores from maximized to windowed, one dock attempt is allowed
        // while tracking is still untouched
        assert_eq!(
            policy.decide(hwnd, true, false),
            GuardianAction {
                try_dock: true,
                auto_start_tracking: false,
            }
        );
    }

    #[test]
    fn standalone_with_auto_nest_disabled_still_auto_tracks_once() {
        let mut policy = AutoGuardianPolicy::default();
        let hwnd = 0x4004;

        assert_eq!(
            policy.decide(hwnd, false, false),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: true,
            }
        );
        assert_eq!(
            policy.decide(hwnd, false, false),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: false,
            }
        );
    }

    #[test]
    fn game_close_and_relaunch_resets_for_same_or_new_hwnd() {
        let mut policy = AutoGuardianPolicy::default();
        let hwnd_a = 0x5005;
        let hwnd_b = 0x6006;

        assert_eq!(
            policy.decide(hwnd_a, true, false),
            GuardianAction {
                try_dock: true,
                auto_start_tracking: true,
            }
        );

        // Relaunch with new HWND (even if absence wasn't observed between polls)
        assert_eq!(
            policy.decide(hwnd_b, true, false),
            GuardianAction {
                try_dock: true,
                auto_start_tracking: true,
            }
        );

        // Close observed via on_game_absent, then OS reuses the exact same HWND
        policy.on_game_absent();
        assert_eq!(
            policy.decide(hwnd_b, true, false),
            GuardianAction {
                try_dock: true,
                auto_start_tracking: true,
            }
        );
    }

    #[test]
    fn overlay_mode_guardian_auto_tracks_on_launch_and_restart_without_docking() {
        let mut policy = AutoGuardianPolicy::default();
        let hwnd_1 = 0x7001;
        let hwnd_2 = 0x7002;

        // Overlay mode passes auto_nest_enabled = false
        assert_eq!(
            policy.decide(hwnd_1, false, false),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: true,
            }
        );
        // Repeated probes stay quiet
        assert_eq!(
            policy.decide(hwnd_1, false, false),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: false,
            }
        );
        // Game closes and relaunches while still in Overlay mode -> auto-tracks again
        policy.on_game_absent();
        assert_eq!(
            policy.decide(hwnd_2, false, true),
            GuardianAction {
                try_dock: false,
                auto_start_tracking: true,
            }
        );
    }

    #[test]
    fn should_accept_snap_dock_event_blocks_minimized_sentinels_zero_and_tiny_sizes() {
        use starbond_win32::Rect;
        let valid = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        assert!(should_accept_snap_dock_event(false, valid, 410, 244));
        // Minimized flag always rejected even with valid-looking rect
        assert!(!should_accept_snap_dock_event(true, valid, 410, 244));
        // Windows minimize sentinel coords (-32000, -32000) rejected
        assert!(!should_accept_snap_dock_event(
            false,
            Rect {
                x: -32000,
                y: -32000,
                width: 1920,
                height: 1040,
            },
            410,
            244,
        ));
        // Zero width / height rejected
        assert!(!should_accept_snap_dock_event(
            false,
            Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 1040,
            },
            410,
            244,
        ));
        assert!(!should_accept_snap_dock_event(
            false,
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 0,
            },
            410,
            244,
        ));
        // Tiny window below min_left_phys + 600 or min_top_phys + 340 rejected
        assert!(!should_accept_snap_dock_event(
            false,
            Rect {
                x: 100,
                y: 100,
                width: 1009,
                height: 900,
            },
            410,
            244,
        ));
        assert!(!should_accept_snap_dock_event(
            false,
            Rect {
                x: 100,
                y: 100,
                width: 1600,
                height: 583,
            },
            410,
            244,
        ));
        // Legitimate negative secondary-monitor coordinates accepted
        assert!(should_accept_snap_dock_event(
            false,
            Rect {
                x: -1920,
                y: 0,
                width: 1920,
                height: 1040,
            },
            410,
            244,
        ));
    }
}
