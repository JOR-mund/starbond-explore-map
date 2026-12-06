use crate::{LFrameLayout, MIN_SIXTEEN_UNITS, Rect};

/// Validate that a captured game client rectangle is a usable landscape viewport
/// contained inside its outer window rect.
/// Accepts standard 16:9, 16:10, clamped 720p windowed frames (e.g. 1264×681, 1280×718),
/// and 21:9 ultrawide while rejecting tiny, portrait, or splash/launcher windows.
pub fn validate_capture_client_rect(outer: Rect, client: Rect) -> Result<(), String> {
    if client.width >= MIN_SIXTEEN_UNITS * 16
        && client.height >= MIN_SIXTEEN_UNITS * 9
        && outer.contains_rect(client)
    {
        let ratio = client.width as f64 / client.height as f64;
        if (1.55..=2.45).contains(&ratio) {
            return Ok(());
        }
    }
    Err(format!(
        "游戏客户区为 {}×{}，请使用至少 800×450 的横屏窗口或无边框窗口模式。",
        client.width, client.height
    ))
}

/// Check whether two rectangles match within `tol_px` on position and size.
pub fn rects_within_tolerance(a: Rect, b: Rect, tol_px: i32) -> bool {
    (a.x - b.x).abs() <= tol_px
        && (a.y - b.y).abs() <= tol_px
        && (a.width - b.width).abs() <= tol_px
        && (a.height - b.height).abs() <= tol_px
}

/// Returns `true` when a frameless (`WS_POPUP`) window (`outer == client`) covers the full
/// monitor bounds (`rcMonitor`) within `<= 2px` on all 4 edges on a valid display (`>= 800×450`).
pub fn is_borderless_fullscreen_rect(outer: Rect, client: Rect, monitor_rect: Rect) -> bool {
    if monitor_rect.width < 800 || monitor_rect.height < 450 {
        return false;
    }
    outer == client
        && outer.x <= monitor_rect.x + 2
        && outer.y <= monitor_rect.y + 2
        && outer.right() >= monitor_rect.right() - 2
        && outer.bottom() >= monitor_rect.bottom() - 2
}

/// Pre-validate an explicit companion host rectangle (from a `Moved`/`Resized` re-dock event)
/// before touching the game window at all. Rejects Windows minimized sentinel coordinates
/// (`-32000, -32000`), zero dimensions, and rectangles too small to host an L-frame cavity.
pub fn validate_explicit_companion_outer(
    explicit: Rect,
    min_left_w: i32,
    min_top_h: i32,
) -> Result<LFrameLayout, String> {
    if explicit.x <= -30000
        || explicit.y <= -30000
        || explicit.width <= 0
        || explicit.height <= 0
    {
        return Err("宿主窗口处于最小化或无效坐标，跳过 L 型重停靠。".into());
    }
    crate::compute_l_frame_layout(explicit, 0, 0, min_left_w, min_top_h)
}

/// Reconcile the actual window rect after attempting an L-frame dock resize.
/// If the game accepted the target size (within ±2px DWM tolerance), keep `intended`.
/// If the game clamped/locked its window size (e.g. fixed 1280×720 or 1920×1080 on a 4K screen),
/// re-anchor it cleanly into the bottom-right cavity if the companion still meets
/// `min_left_w` / `min_top_h`.
pub fn reconcile_docked_l_frame_layout(
    companion_outer: Rect,
    intended: LFrameLayout,
    actual_outer: Rect,
    actual_client: Rect,
    min_left_w: i32,
    min_top_h: i32,
) -> Result<LFrameLayout, String> {
    reconcile_docked_l_frame_layout_ex(
        companion_outer,
        intended,
        actual_outer,
        actual_client,
        min_left_w,
        min_top_h,
        false,
    )
}

/// Extended reconciliation supporting `auto_fit_companion`:
/// When auto-fitting on large screens (e.g. 4K / 5K) and the game locks its window to a smaller
/// preset (e.g. 1920×1080 or 1280×720), tighten `companion_outer` snugly around the locked game
/// so the top ribbon never stretches to half the screen ("four-quarter split").
pub fn reconcile_docked_l_frame_layout_ex(
    companion_outer: Rect,
    intended: LFrameLayout,
    actual_outer: Rect,
    actual_client: Rect,
    min_left_w: i32,
    min_top_h: i32,
    auto_fit_companion: bool,
) -> Result<LFrameLayout, String> {
    if (actual_outer.width - intended.game_outer.width).abs() <= 2
        && (actual_outer.height - intended.game_outer.height).abs() <= 2
    {
        return Ok(intended);
    }

    let avail_left = companion_outer.width - actual_outer.width;
    let avail_top = companion_outer.height - actual_outer.height;
    if actual_outer.width > 0
        && actual_outer.height > 0
        && avail_left >= min_left_w
        && avail_top >= min_top_h
    {
        let max_comfortable_top = min_top_h + (min_top_h / 4).max(48);
        let (final_companion, left_width, top_height) =
            if auto_fit_companion && avail_top > max_comfortable_top {
                let preferred_left = ((min_left_w as f64 * 1.4).round() as i32)
                    .max(min_left_w)
                    .min(avail_left);
                let comp_w = (actual_outer.width + preferred_left).min(companion_outer.width);
                let comp_h = (actual_outer.height + min_top_h).min(companion_outer.height);
                let comp_x = companion_outer.x + (companion_outer.width - comp_w) / 2;
                let comp_y = companion_outer.y + (companion_outer.height - comp_h) / 2;
                (
                    Rect {
                        x: comp_x,
                        y: comp_y,
                        width: comp_w,
                        height: comp_h,
                    },
                    comp_w - actual_outer.width,
                    comp_h - actual_outer.height,
                )
            } else {
                (companion_outer, avail_left, avail_top)
            };

        let game_x = final_companion.x + left_width;
        let game_y = final_companion.y + top_height;
        Ok(LFrameLayout {
            companion_outer: final_companion,
            game_outer: Rect {
                x: game_x,
                y: game_y,
                width: actual_outer.width,
                height: actual_outer.height,
            },
            game_client: Rect {
                x: game_x + (actual_client.x - actual_outer.x),
                y: game_y + (actual_client.y - actual_outer.y),
                width: actual_client.width,
                height: actual_client.height,
            },
            left_width,
            top_height,
        })
    } else {
        Err(format!(
            "游戏窗口锁定为 {}×{}，当前屏幕可用空间不足以 L 型停靠，已保持独立模式。",
            actual_client.width, actual_client.height
        ))
    }
}

/// Restore `original_outer` and `docked_outer` to their pre-call snapshot when an L-frame
/// dock or re-dock attempt fails.
/// - First-dock failure (`prev_original = None, prev_docked = None`) clears both fields cleanly.
/// - Already-docked re-dock failure (`prev_original = Some(_), prev_docked = Some(_)`) preserves
///   both fields so `ensure_docked_bounds()` and `restore()` continue to work intact.
pub fn rollback_dock_state(
    original_outer: &mut Option<Rect>,
    docked_outer: &mut Option<Rect>,
    prev_original: Option<Rect>,
    prev_docked: Option<Rect>,
) {
    *original_outer = prev_original;
    *docked_outer = prev_docked;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compute_l_frame_layout, compute_snap_dock_layout};

    fn framed_window(client_w: i32, client_h: i32) -> (Rect, Rect) {
        let outer = Rect {
            x: 100,
            y: 80,
            width: client_w + 16,
            height: client_h + 39,
        };
        let client = Rect {
            x: 108,
            y: 111,
            width: client_w,
            height: client_h,
        };
        (outer, client)
    }

    #[test]
    fn validate_capture_client_rect_accepts_supported_landscape_resolutions() {
        for (w, h) in [
            (800, 450),
            (1280, 720),
            (1264, 681),
            (1280, 718),
            (1280, 800),
            (1920, 1080),
            (2560, 1080),
            (2560, 1440),
            (2688, 1512),
            (2976, 1674),
            (3840, 1600),
            (3840, 2160),
        ] {
            let (outer, client) = framed_window(w, h);
            assert!(
                validate_capture_client_rect(outer, client).is_ok(),
                "expected {w}x{h} to be accepted"
            );
            // Also accept borderless where outer == client
            assert!(
                validate_capture_client_rect(client, client).is_ok(),
                "expected borderless {w}x{h} to be accepted"
            );
        }
    }

    #[test]
    fn validate_capture_client_rect_rejects_tiny_portrait_extreme_and_uncontained_rects() {
        for (w, h) in [
            (799, 450),
            (800, 449),
            (640, 360),
            (600, 800),
            (900, 1200),
            (1024, 768),
            (3840, 1080),
        ] {
            let (outer, client) = framed_window(w, h);
            let err = validate_capture_client_rect(outer, client)
                .expect_err(&format!("expected {w}x{h} to be rejected"));
            assert!(err.contains(&format!("{w}×{h}")));
        }

        // Client extending outside outer rect must be rejected
        let outer = Rect {
            x: 100,
            y: 100,
            width: 1280,
            height: 720,
        };
        let client = Rect {
            x: 101,
            y: 100,
            width: 1280,
            height: 720,
        };
        assert!(validate_capture_client_rect(outer, client).is_err());
    }

    #[test]
    fn rects_within_tolerance_checks_all_four_edges() {
        let base = Rect {
            x: 640,
            y: 300,
            width: 1296,
            height: 759,
        };
        assert!(rects_within_tolerance(base, base, 0));
        assert!(rects_within_tolerance(
            base,
            Rect {
                x: 642,
                y: 298,
                width: 1294,
                height: 761,
            },
            2
        ));
        assert!(!rects_within_tolerance(
            base,
            Rect {
                x: 643,
                ..base
            },
            2
        ));
        assert!(!rects_within_tolerance(
            base,
            Rect {
                y: 297,
                ..base
            },
            2
        ));
        assert!(!rects_within_tolerance(
            base,
            Rect {
                width: 1299,
                ..base
            },
            2
        ));
        assert!(!rects_within_tolerance(
            base,
            Rect {
                height: 756,
                ..base
            },
            2
        ));
    }

    #[test]
    fn reconcile_docked_l_frame_keeps_intended_when_size_matches_within_tolerance() {
        let companion = Rect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1392,
        };
        let intended = compute_l_frame_layout(companion, 16, 39, 500, 295).unwrap();
        let actual_outer = Rect {
            x: intended.game_outer.x + 1,
            y: intended.game_outer.y - 1,
            width: intended.game_outer.width - 2,
            height: intended.game_outer.height + 1,
        };
        let actual_client = Rect {
            x: actual_outer.x + 8,
            y: actual_outer.y + 31,
            width: intended.game_client.width - 2,
            height: intended.game_client.height + 1,
        };
        let reconciled = reconcile_docked_l_frame_layout(
            companion,
            intended,
            actual_outer,
            actual_client,
            500,
            295,
        )
        .unwrap();
        assert_eq!(reconciled, intended);
    }

    #[test]
    fn reconcile_docked_l_frame_reanchors_locked_size_when_it_fits() {
        let companion = Rect {
            x: 1920,
            y: 0,
            width: 2560,
            height: 1392,
        };
        let intended = compute_l_frame_layout(companion, 16, 39, 500, 295).unwrap();
        // Suppose game refused resize and stayed locked at 1280x720 client (1296x759 outer)
        let actual_outer = Rect {
            x: intended.game_outer.x,
            y: intended.game_outer.y,
            width: 1296,
            height: 759,
        };
        let actual_client = Rect {
            x: actual_outer.x + 8,
            y: actual_outer.y + 31,
            width: 1280,
            height: 720,
        };
        let reconciled = reconcile_docked_l_frame_layout(
            companion,
            intended,
            actual_outer,
            actual_client,
            500,
            295,
        )
        .unwrap();

        assert_eq!(reconciled.companion_outer, companion);
        assert_eq!(reconciled.left_width, 2560 - 1296);
        assert_eq!(reconciled.top_height, 1392 - 759);
        assert_eq!(
            reconciled.game_outer,
            Rect {
                x: 1920 + (2560 - 1296),
                y: 1392 - 759,
                width: 1296,
                height: 759,
            }
        );
        assert_eq!(reconciled.game_outer.right(), companion.right());
        assert_eq!(reconciled.game_outer.bottom(), companion.bottom());
        assert_eq!(
            reconciled.game_client,
            Rect {
                x: reconciled.game_outer.x + 8,
                y: reconciled.game_outer.y + 31,
                width: 1280,
                height: 720,
            }
        );
    }

    #[test]
    fn reconcile_docked_l_frame_rejects_locked_size_overflow() {
        let companion = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let intended = compute_l_frame_layout(companion, 16, 39, 500, 295).unwrap();
        // Game locked to 1600x900 client (1616x939 outer): leaves only 304 left & 101 top
        let actual_outer = Rect {
            x: intended.game_outer.x,
            y: intended.game_outer.y,
            width: 1616,
            height: 939,
        };
        let actual_client = Rect {
            x: actual_outer.x + 8,
            y: actual_outer.y + 31,
            width: 1600,
            height: 900,
        };
        let err = reconcile_docked_l_frame_layout(
            companion,
            intended,
            actual_outer,
            actual_client,
            500,
            295,
        )
        .unwrap_err();
        assert!(err.contains("1600×900"));
        assert!(err.contains("L 型停靠"));
    }

    #[test]
    fn rollback_dock_state_clears_first_dock_and_preserves_redock_state() {
        let orig = Rect {
            x: 100,
            y: 100,
            width: 1296,
            height: 759,
        };
        let prev_dock = Rect {
            x: 624,
            y: 281,
            width: 1296,
            height: 759,
        };

        // Case 1: First dock fails -> clears newly recorded original_outer and leaves docked_outer None
        let mut original_outer = Some(orig);
        let mut docked_outer = None;
        rollback_dock_state(&mut original_outer, &mut docked_outer, None, None);
        assert_eq!(original_outer, None);
        assert_eq!(docked_outer, None);

        // Case 2: Already docked re-dock fails -> preserves both original_outer and previous docked_outer
        let mut original_outer = Some(orig);
        let mut docked_outer = Some(prev_dock);
        rollback_dock_state(&mut original_outer, &mut docked_outer, Some(orig), Some(prev_dock));
        assert_eq!(original_outer, Some(orig));
        assert_eq!(docked_outer, Some(prev_dock));
    }

    #[test]
    fn l_frame_layout_scales_cleanly_across_4k_dpi_factors_without_1080p_cap() {
        let profiles = [
            ("4K@100%", 3840, 2120, 1.0_f64),
            ("4K@150%", 3840, 2100, 1.5_f64),
            ("4K@200%", 3840, 2080, 2.0_f64),
            ("4K@225%", 3840, 2070, 2.25_f64),
            ("4K@250%", 3840, 2060, 2.5_f64),
        ];

        for (label, work_w, work_h, scale) in profiles {
            let companion = Rect {
                x: 0,
                y: 0,
                width: work_w,
                height: work_h,
            };
            let min_left_phys = (410.0 * scale).round() as i32;
            let min_top_phys = (244.0 * scale).round() as i32;

            // Check both standard Win32 framed window (16x39 scaled) and borderless (0x0)
            for (frame_w, frame_h) in [
                (16, 39),
                ((16.0 * scale).round() as i32, (39.0 * scale).round() as i32),
                (0, 0),
            ] {
                let layout =
                    compute_l_frame_layout(companion, frame_w, frame_h, min_left_phys, min_top_phys)
                        .unwrap_or_else(|e| panic!("{label} frame={frame_w}x{frame_h} failed: {e}"));

                assert_eq!(
                    layout.game_client.width * 9,
                    layout.game_client.height * 16,
                    "{label}: client must be strictly 16:9"
                );
                assert!(
                    layout.game_client.width >= 2400,
                    "{label} frame={frame_w}x{frame_h}: expected >=2400px game width on 4K, got {}x{}",
                    layout.game_client.width,
                    layout.game_client.height
                );

                let logical_top = layout.top_height as f64 / scale;
                let logical_left = layout.left_width as f64 / scale;
                assert!(
                    (244.0..=265.0).contains(&logical_top),
                    "{label} frame={frame_w}x{frame_h}: logical top_height {logical_top:.2} out of 244..=265"
                );
                assert!(
                    logical_left >= 410.0,
                    "{label} frame={frame_w}x{frame_h}: logical left_width {logical_left:.2} < 410"
                );
                assert_eq!(layout.game_outer.right(), companion.right());
                assert_eq!(layout.game_outer.bottom(), companion.bottom());
            }
        }
    }

    #[test]
    fn snap_dock_layout_supports_4k_above_1080p_cap() {
        let work_4k = Rect {
            x: 0,
            y: 0,
            width: 3840,
            height: 2080,
        };
        let min_companion = (420.0 * 2.0_f64).round() as i32;
        let layout = compute_snap_dock_layout(work_4k, 16, 39, min_companion).unwrap();
        assert_eq!(layout.game_client.width * 9, layout.game_client.height * 16);
        assert!(
            layout.game_client.width >= 2900,
            "4K snap dock should exceed old 1920 cap, got {}x{}",
            layout.game_client.width,
            layout.game_client.height
        );
        assert!(layout.companion_outer.width >= min_companion);
        assert_eq!(layout.companion_outer.right(), layout.game_outer.x);
    }

    #[test]
    fn auto_fit_reconcile_prevents_four_quarter_split_for_locked_game_on_4k() {
        // 4K @ 100% monitor with game locked to 1920x1080 windowed (outer 1936x1119)
        let work_4k = Rect {
            x: 0,
            y: 0,
            width: 3840,
            height: 2120,
        };
        let min_left = 410;
        let min_top = 244;
        let intended = compute_l_frame_layout(work_4k, 16, 39, min_left, min_top).unwrap();
        let locked_outer = Rect {
            x: 100,
            y: 100,
            width: 1936,
            height: 1119,
        };
        let locked_client = Rect {
            x: 108,
            y: 131,
            width: 1920,
            height: 1080,
        };
        let reconciled = reconcile_docked_l_frame_layout_ex(
            work_4k,
            intended,
            locked_outer,
            locked_client,
            min_left,
            min_top,
            true,
        )
        .unwrap();

        // Must tighten companion around locked 1080p game rather than stretching top_height to 1001px
        assert_eq!(reconciled.top_height, min_top);
        assert!(reconciled.left_width >= min_left && reconciled.left_width <= 600);
        assert!(work_4k.contains_rect(reconciled.companion_outer));
        assert_eq!(reconciled.game_outer.width, 1936);
        assert_eq!(reconciled.game_outer.height, 1119);
        assert_eq!(
            reconciled.game_outer.right(),
            reconciled.companion_outer.right()
        );
        assert_eq!(
            reconciled.game_outer.bottom(),
            reconciled.companion_outer.bottom()
        );

        // 4K @ 150% monitor with game locked to 1280x720 windowed (outer 1304x778)
        let work_4k_150 = Rect {
            x: 0,
            y: 0,
            width: 3840,
            height: 2100,
        };
        let min_left_150 = 615;
        let min_top_150 = 366;
        let intended_150 =
            compute_l_frame_layout(work_4k_150, 24, 58, min_left_150, min_top_150).unwrap();
        let locked_720_outer = Rect {
            x: 50,
            y: 50,
            width: 1304,
            height: 778,
        };
        let locked_720_client = Rect {
            x: 62,
            y: 96,
            width: 1280,
            height: 720,
        };
        let reconciled_720 = reconcile_docked_l_frame_layout_ex(
            work_4k_150,
            intended_150,
            locked_720_outer,
            locked_720_client,
            min_left_150,
            min_top_150,
            true,
        )
        .unwrap();
        assert_eq!(reconciled_720.top_height, min_top_150);
        assert!((reconciled_720.top_height as f64 / 1.5 - 244.0).abs() < 1.0);
        assert!(work_4k_150.contains_rect(reconciled_720.companion_outer));
    }

    #[test]
    fn l_frame_layout_handles_16x10_ultrawide_21x9_and_5k_cleanly() {
        // 16:10 laptop (2560x1600 @ 150% DPI -> work 2560x1540)
        let lay_16x10 = compute_l_frame_layout(
            Rect { x: 0, y: 0, width: 2560, height: 1540 },
            24,
            58,
            615,
            366,
        )
        .unwrap();
        assert_eq!(lay_16x10.game_client.width, 1920);
        assert_eq!(lay_16x10.game_client.height, 1080);

        // 21:9 ultrawide (3440x1440 @ 100% -> work 3440x1400)
        let lay_uw = compute_l_frame_layout(
            Rect { x: 0, y: 0, width: 3440, height: 1400 },
            16,
            39,
            410,
            244,
        )
        .unwrap();
        assert_eq!(lay_uw.game_client.width * 9, lay_uw.game_client.height * 16);
        assert!((244..=260).contains(&lay_uw.top_height));
        assert!(lay_uw.left_width >= 1000);

        // 5K (5120x2880 @ 200% -> work 5120x2800)
        let lay_5k = compute_l_frame_layout(
            Rect { x: 0, y: 0, width: 5120, height: 2800 },
            32,
            78,
            820,
            488,
        )
        .unwrap();
        assert_eq!(lay_5k.game_client.width * 9, lay_5k.game_client.height * 16);
        assert!(lay_5k.game_client.width >= 3840);
        assert!((244.0..=265.0).contains(&(lay_5k.top_height as f64 / 2.0)));
    }

    #[test]
    fn borderless_fullscreen_rect_detects_1080p_4k_and_rejects_windowed_or_smaller() {
        let mon_1080 = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let mon_4k_sec = Rect {
            x: 1920,
            y: 0,
            width: 3840,
            height: 2160,
        };

        // Exact 1080p and 4K secondary borderless fullscreen -> true
        assert!(is_borderless_fullscreen_rect(mon_1080, mon_1080, mon_1080));
        assert!(is_borderless_fullscreen_rect(
            mon_4k_sec, mon_4k_sec, mon_4k_sec
        ));

        // Within <=2px tolerance on all 4 edges -> true
        let inset_2px = Rect {
            x: 2,
            y: 2,
            width: 1916,
            height: 1076,
        };
        assert!(is_borderless_fullscreen_rect(
            inset_2px, inset_2px, mon_1080
        ));

        // Slightly overhanging monitor edges -> still covers monitor -> true
        let overhang = Rect {
            x: -1,
            y: -1,
            width: 1922,
            height: 1082,
        };
        assert!(is_borderless_fullscreen_rect(overhang, overhang, mon_1080));

        // Framed window (outer != client) even covering monitor -> false
        let framed_outer = mon_1080;
        let framed_client = Rect {
            x: 8,
            y: 31,
            width: 1904,
            height: 1041,
        };
        assert!(!is_borderless_fullscreen_rect(
            framed_outer,
            framed_client,
            mon_1080
        ));

        // Smaller borderless window (1280x720 on 1080p monitor) -> false
        let borderless_720 = Rect {
            x: 320,
            y: 180,
            width: 1280,
            height: 720,
        };
        assert!(!is_borderless_fullscreen_rect(
            borderless_720,
            borderless_720,
            mon_1080
        ));

        // Work-area sized borderless (excludes 40px taskbar -> gap > 2px) -> false
        let work_area_only = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        assert!(!is_borderless_fullscreen_rect(
            work_area_only,
            work_area_only,
            mon_1080
        ));

        // Exceeding 2px tolerance on left edge (x=3) -> false
        let inset_3px = Rect {
            x: 3,
            y: 0,
            width: 1917,
            height: 1080,
        };
        assert!(!is_borderless_fullscreen_rect(
            inset_3px, inset_3px, mon_1080
        ));

        // Invalid/tiny monitor rect (< 800x450) -> false
        let tiny_mon = Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 480,
        };
        assert!(!is_borderless_fullscreen_rect(
            tiny_mon, tiny_mon, tiny_mon
        ));
    }

    #[test]
    fn validate_explicit_companion_outer_rejects_minimized_sentinel_and_tiny_rects() {
        // Minimized Windows sentinel (-32000, -32000, 160x28)
        assert!(validate_explicit_companion_outer(
            Rect {
                x: -32000,
                y: -32000,
                width: 160,
                height: 28,
            },
            410,
            244,
        )
        .is_err());

        // Zero width / height
        assert!(validate_explicit_companion_outer(
            Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 1040,
            },
            410,
            244,
        )
        .is_err());
        assert!(validate_explicit_companion_outer(
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 0,
            },
            410,
            244,
        )
        .is_err());

        // Too small to host minimum 800x450 game cavity + L-frame
        assert!(validate_explicit_companion_outer(
            Rect {
                x: 100,
                y: 100,
                width: 900,
                height: 600,
            },
            410,
            244,
        )
        .is_err());

        // Valid 1080p work area succeeds
        assert!(validate_explicit_companion_outer(
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            },
            410,
            244,
        )
        .is_ok());
    }
}
