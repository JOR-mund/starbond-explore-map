use serde::{Deserialize, Serialize};
use starbond_win32::Rect;

pub const OVERLAY_DEFAULT_WIDTH: i32 = 340;
pub const OVERLAY_DEFAULT_HEIGHT: i32 = 476;
pub const OVERLAY_DEFAULT_ZOOM: f64 = 0.50;
pub const OVERLAY_MIN_ZOOM: f64 = 0.22;
pub const OVERLAY_MAX_ZOOM: f64 = 1.25;

fn default_overlay_zoom() -> f64 {
    OVERLAY_DEFAULT_ZOOM
}

fn default_overlay_mode() -> String {
    "explore".into()
}

fn default_shiny_radar_enabled() -> bool {
    true
}

fn default_toggle_hotkey_label() -> String {
    "Alt+M".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayMapMarker {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub color: String,
    pub kind: String,
    pub is_target: bool,
    #[serde(default)]
    pub is_conditional: bool,
    #[serde(default)]
    pub is_aerial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayChipoQuickItem {
    pub id: String,
    pub name: String,
    pub number: String,
    #[serde(default)]
    pub portrait: Option<starbond_domain::PortraitRect>,
    #[serde(default)]
    pub remaining: Option<i32>,
    #[serde(default)]
    pub goal: i32,
    #[serde(default)]
    pub has_spawns_in_current_map: bool,
    #[serde(default)]
    pub is_favorite: bool,
}

impl PartialEq for OverlayChipoQuickItem {
    fn eq(&self, other: &Self) -> bool {
        let portrait_eq = match (&self.portrait, &other.portrait) {
            (Some(a), Some(b)) => a.x == b.x && a.y == b.y && a.w == b.w && a.h == b.h,
            (None, None) => true,
            _ => false,
        };
        self.id == other.id
            && self.name == other.name
            && self.number == other.number
            && portrait_eq
            && self.remaining == other.remaining
            && self.goal == other.goal
            && self.has_spawns_in_current_map == other.has_spawns_in_current_map
            && self.is_favorite == other.is_favorite
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayRouteQuickItem {
    pub id: String,
    pub map_id: String,
    pub category: String,
    pub name: String,
    pub segment_count: usize,
    pub distance_meters: i32,
    pub completed_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayRouteOtherSegment {
    pub index: usize,
    pub completed: bool,
    pub points: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayRoutePayload {
    pub route_id: String,
    pub route_name: String,
    pub category: String,
    pub completion_mode: String,
    pub units_per_meter: f64,
    pub phase: String,
    pub active_segment_index: usize,
    pub active_segment_label: String,
    pub segment_count: usize,
    pub completed_count: usize,
    pub segment_progress_pct: i32,
    #[serde(default)]
    pub show_radar_100m: bool,
    #[serde(default)]
    pub current_points: Vec<[f64; 2]>,
    #[serde(default)]
    pub other_segments: Vec<OverlayRouteOtherSegment>,
    #[serde(default)]
    pub target_point_ids: Vec<String>,
    #[serde(default)]
    pub tips: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayTeleportHint {
    pub reason: String,
    pub target_map_id: String,
    pub target_map_name: String,
    pub is_cross_map: bool,
    #[serde(default)]
    pub teleport_id: Option<String>,
    pub teleport_name: String,
    #[serde(default)]
    pub facility_pos: Option<[f64; 2]>,
    #[serde(default)]
    pub landing_pos: Option<[f64; 2]>,
    #[serde(default)]
    pub entry_line_to: Option<[f64; 2]>,
    #[serde(default)]
    pub direct_dist_meters: Option<i32>,
    #[serde(default)]
    pub after_teleport_dist_meters: Option<i32>,
    pub headline: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayOverviewArea {
    pub name: String,
    pub cx: f64,
    pub cy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayOverviewTeleport {
    pub id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OverlayAction {
    SwitchExplore,
    ToggleEncounterKind {
        kind: String,
    },
    ToggleOnlyAerial,
    #[serde(rename_all = "camelCase")]
    SelectChipo {
        species_id: String,
    },
    SwitchRoute,
    #[serde(rename_all = "camelCase")]
    SelectRoute {
        route_id: String,
    },
    StepRouteSegment {
        delta: i32,
    },
    Relocate,
    StartCatalogScan,
    StartReadAccount,
    StopAutomation,
    ToggleMainWindow,
    ToggleShinyRadar,
    ToggleShinySound,
    SwitchDesktopMode {
        mode: starbond_domain::DesktopMode,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayHudPayload {
    #[serde(default)]
    pub map_id: String,
    #[serde(default)]
    pub map_name: String,
    #[serde(default)]
    pub map_width: i32,
    #[serde(default)]
    pub map_height: i32,
    #[serde(default)]
    pub overview_image: Option<String>,
    #[serde(default)]
    pub tile_grid: Option<starbond_domain::TileGridDef>,
    #[serde(default)]
    pub tile_base_url: Option<String>,
    #[serde(default)]
    pub area_name: Option<String>,
    #[serde(default)]
    pub tracking_fresh: bool,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub player_x: Option<f64>,
    #[serde(default)]
    pub player_y: Option<f64>,
    #[serde(default)]
    pub player_heading: Option<f64>,
    #[serde(default)]
    pub target_x: Option<f64>,
    #[serde(default)]
    pub target_y: Option<f64>,
    #[serde(default)]
    pub target_name: Option<String>,
    #[serde(default)]
    pub target_category: Option<String>,
    #[serde(default)]
    pub target_distance: Option<f64>,
    #[serde(default)]
    pub target_landmark: Option<String>,
    #[serde(default)]
    pub target_scene_image: Option<String>,
    #[serde(default)]
    pub hotkey_label: String,
    #[serde(default = "default_toggle_hotkey_label")]
    pub toggle_hotkey_label: String,
    #[serde(default)]
    pub toast_message: Option<String>,
    #[serde(default)]
    pub markers: Vec<OverlayMapMarker>,
    #[serde(default)]
    pub remaining_count: usize,
    #[serde(default)]
    pub interactive: bool,
    #[serde(default = "default_overlay_zoom")]
    pub zoom: f64,
    #[serde(default = "default_overlay_mode")]
    pub mode: String,
    #[serde(default)]
    pub enabled_kinds: Vec<String>,
    #[serde(default)]
    pub only_aerial: bool,
    #[serde(default)]
    pub chipo_species_id: Option<String>,
    #[serde(default)]
    pub chipo_name: Option<String>,
    #[serde(default)]
    pub chipo_portrait: Option<starbond_domain::PortraitRect>,
    #[serde(default)]
    pub chipo_portrait_sheet: Option<String>,
    #[serde(default)]
    pub chipo_starbond_label: Option<String>,
    #[serde(default)]
    pub chipo_quick_list: Vec<OverlayChipoQuickItem>,
    #[serde(default)]
    pub automation_running: bool,
    #[serde(default)]
    pub automation_stage: Option<String>,
    #[serde(default)]
    pub active_route: Option<OverlayRoutePayload>,
    #[serde(default)]
    pub teleport_hint: Option<OverlayTeleportHint>,
    #[serde(default)]
    pub route_quick_list: Vec<OverlayRouteQuickItem>,
    #[serde(default)]
    pub overview_areas: Vec<OverlayOverviewArea>,
    #[serde(default)]
    pub overview_teleports: Vec<OverlayOverviewTeleport>,
    #[serde(default)]
    pub active_shiny: Option<starbond_domain::ShinySightingEvent>,
    #[serde(default = "default_shiny_radar_enabled")]
    pub shiny_radar_enabled: bool,
    #[serde(default)]
    pub shiny_sound_enabled: bool,
}

impl Default for OverlayHudPayload {
    fn default() -> Self {
        Self {
            map_id: String::new(),
            map_name: String::new(),
            map_width: 0,
            map_height: 0,
            overview_image: None,
            tile_grid: None,
            tile_base_url: None,
            area_name: None,
            tracking_fresh: false,
            status_text: String::new(),
            player_x: None,
            player_y: None,
            player_heading: None,
            target_x: None,
            target_y: None,
            target_name: None,
            target_category: None,
            target_distance: None,
            target_landmark: None,
            target_scene_image: None,
            hotkey_label: String::new(),
            toggle_hotkey_label: default_toggle_hotkey_label(),
            toast_message: None,
            markers: Vec::new(),
            remaining_count: 0,
            interactive: false,
            zoom: OVERLAY_DEFAULT_ZOOM,
            mode: default_overlay_mode(),
            enabled_kinds: Vec::new(),
            only_aerial: false,
            chipo_species_id: None,
            chipo_name: None,
            chipo_portrait: None,
            chipo_portrait_sheet: None,
            chipo_starbond_label: None,
            chipo_quick_list: Vec::new(),
            automation_running: false,
            automation_stage: None,
            active_route: None,
            teleport_hint: None,
            route_quick_list: Vec::new(),
            overview_areas: Vec::new(),
            overview_teleports: Vec::new(),
            active_shiny: None,
            shiny_radar_enabled: default_shiny_radar_enabled(),
            shiny_sound_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct OverlayPosition {
    pub x: i32,
    pub y: i32,
}

/// Sanitize a monitor DPI scale factor so non-finite or `< 1.0` values safely fall back to `1.0`.
pub fn sanitize_scale_factor(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() && scale_factor >= 1.0 {
        scale_factor
    } else {
        1.0
    }
}

/// Place the overlay along the right safe margin with DPI-scaled spacing so 1080p and 4K
/// displays (100%~250% DPI) keep consistent visual distance from screen edges and game HUD icons.
pub fn compute_default_overlay_position_scaled(
    work_area: Rect,
    overlay_w: i32,
    overlay_h: i32,
    scale_factor: f64,
) -> OverlayPosition {
    let s = sanitize_scale_factor(scale_factor);
    let right_margin = (20.0 * s).round() as i32;
    let top_offset = (84.0 * s).round() as i32;
    let edge_pad = (12.0 * s).round() as i32;
    let bottom_pad = (16.0 * s).round() as i32;
    let min_top_pad = (8.0 * s).round() as i32;
    let x = (work_area.right() - overlay_w - right_margin).max(work_area.x + edge_pad);
    let y = (work_area.y + top_offset)
        .min((work_area.bottom() - overlay_h - bottom_pad).max(work_area.y + min_top_pad));
    OverlayPosition { x, y }
}

/// Place the overlay along the right safe margin so it never covers the game's
/// top-left minimap or left quest/reward notification strip.
pub fn compute_default_overlay_position(
    work_area: Rect,
    overlay_w: i32,
    overlay_h: i32,
) -> OverlayPosition {
    compute_default_overlay_position_scaled(work_area, overlay_w, overlay_h, 1.0)
}

/// Clamp a saved overlay position so the entire overlay remains visible inside `work_area`
/// with a DPI-scaled edge inset.
pub fn clamp_overlay_position_scaled(
    pos: OverlayPosition,
    work_area: Rect,
    overlay_w: i32,
    overlay_h: i32,
    scale_factor: f64,
) -> OverlayPosition {
    let inset = (8.0 * sanitize_scale_factor(scale_factor)).round() as i32;
    let min_x = work_area.x + inset;
    let max_x = (work_area.right() - overlay_w - inset).max(min_x);
    let min_y = work_area.y + inset;
    let max_y = (work_area.bottom() - overlay_h - inset).max(min_y);
    OverlayPosition {
        x: pos.x.clamp(min_x, max_x),
        y: pos.y.clamp(min_y, max_y),
    }
}

/// Clamp a saved overlay position so the entire overlay remains visible inside `work_area`.
pub fn clamp_overlay_position(
    pos: OverlayPosition,
    work_area: Rect,
    overlay_w: i32,
    overlay_h: i32,
) -> OverlayPosition {
    clamp_overlay_position_scaled(pos, work_area, overlay_w, overlay_h, 1.0)
}

/// Clamp overlay map zoom to valid bounds, falling back to `OVERLAY_DEFAULT_ZOOM`
/// for non-finite or non-positive values.
pub fn clamp_overlay_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() || zoom <= 0.0 {
        OVERLAY_DEFAULT_ZOOM
    } else {
        zoom.clamp(OVERLAY_MIN_ZOOM, OVERLAY_MAX_ZOOM)
    }
}

/// Compute physical pixel dimensions for the default logical overlay window size.
pub fn physical_overlay_size(scale_factor: f64) -> (i32, i32) {
    let scale = sanitize_scale_factor(scale_factor);
    let w = (OVERLAY_DEFAULT_WIDTH as f64 * scale).round() as i32;
    let h = (OVERLAY_DEFAULT_HEIGHT as f64 * scale).round() as i32;
    (w, h)
}

/// Resolve the target overlay position from an optional persisted coordinate or the
/// DPI-scaled default right-edge placement, clamped to the active monitor work area.
pub fn resolve_overlay_position_scaled(
    saved: Option<OverlayPosition>,
    work_area: Rect,
    overlay_w: i32,
    overlay_h: i32,
    scale_factor: f64,
) -> OverlayPosition {
    match saved {
        Some(pos) => {
            clamp_overlay_position_scaled(pos, work_area, overlay_w, overlay_h, scale_factor)
        }
        None => compute_default_overlay_position_scaled(
            work_area,
            overlay_w,
            overlay_h,
            scale_factor,
        ),
    }
}

/// Resolve the target overlay position from an optional persisted coordinate or the
/// default right-edge placement, clamped to the active monitor work area.
pub fn resolve_overlay_position(
    saved: Option<OverlayPosition>,
    work_area: Rect,
    overlay_w: i32,
    overlay_h: i32,
) -> OverlayPosition {
    resolve_overlay_position_scaled(saved, work_area, overlay_w, overlay_h, 1.0)
}

/// Pick the monitor work area matching a persisted overlay position in multi-monitor setups.
/// Checks `(pos.x + 16, pos.y + 16)` first (avoiding border overhang onto an adjacent monitor),
/// falls back to `(pos.x, pos.y)`, and returns `fallback` when no monitor matches.
pub fn pick_monitor_work_area(
    saved: Option<OverlayPosition>,
    monitors: &[Rect],
    fallback: Rect,
) -> Rect {
    if let Some(pos) = saved {
        let probe_x = pos.x.saturating_add(16);
        let probe_y = pos.y.saturating_add(16);
        if let Some(&m) = monitors.iter().find(|m| m.contains(probe_x, probe_y)) {
            return m;
        }
        if let Some(&m) = monitors.iter().find(|m| m.contains(pos.x, pos.y)) {
            return m;
        }
    }
    fallback
}

pub const MINIMIZED_SENTINEL_COORD: i32 = -30_000;

/// Returns `true` when window coordinates represent Windows' minimized/offscreen sentinel
/// (e.g. `(-32000, -32000)`). Legitimate negative secondary-monitor coordinates (e.g. `-3840`)
/// are NOT treated as sentinels.
pub fn is_sentinel_position(x: i32, y: i32) -> bool {
    x <= MINIMIZED_SENTINEL_COORD || y <= MINIMIZED_SENTINEL_COORD
}

/// Returns `true` when `next` is a valid non-sentinel coordinate and differs from `prev`
/// by at least `min_delta_px` on either axis (avoids hammering SQLite on 0–1px jitter).
pub fn should_persist_overlay_position(
    prev: Option<OverlayPosition>,
    next: OverlayPosition,
    min_delta_px: i32,
) -> bool {
    if is_sentinel_position(next.x, next.y) {
        return false;
    }
    match prev {
        None => true,
        Some(p) => (next.x - p.x).abs() >= min_delta_px || (next.y - p.y).abs() >= min_delta_px,
    }
}

/// Pick the DPI scale factor of the monitor matching `target` (e.g. the game's work area).
/// Prefers an exact work-area match, then center containment, then top-left interior match via
/// `pick_monitor_work_area`, and finally `fallback_scale`.
pub fn pick_monitor_scale_for_rect(
    target: Rect,
    monitors: &[(Rect, f64)],
    fallback_scale: f64,
) -> f64 {
    if let Some(&(_, scale)) = monitors.iter().find(|(r, _)| *r == target) {
        return sanitize_scale_factor(scale);
    }
    let center_x = target.x.saturating_add(target.width / 2);
    let center_y = target.y.saturating_add(target.height / 2);
    if let Some(&(_, scale)) = monitors
        .iter()
        .find(|(r, _)| r.contains(center_x, center_y))
    {
        return sanitize_scale_factor(scale);
    }
    let rects: Vec<Rect> = monitors.iter().map(|(r, _)| *r).collect();
    let sentinel_fallback = Rect {
        x: i32::MIN,
        y: i32::MIN,
        width: 0,
        height: 0,
    };
    let matched = pick_monitor_work_area(
        Some(OverlayPosition {
            x: target.x,
            y: target.y,
        }),
        &rects,
        sentinel_fallback,
    );
    if matched != sentinel_fallback {
        if let Some(&(_, scale)) = monitors.iter().find(|(r, _)| *r == matched) {
            return sanitize_scale_factor(scale);
        }
    }
    sanitize_scale_factor(fallback_scale)
}

/// Parse persisted `overlay_zoom` setting JSON (accepts JSON number or stringified number).
pub fn parse_saved_overlay_zoom(raw: Option<&str>) -> f64 {
    let parsed = raw.and_then(|s| {
        serde_json::from_str::<f64>(s)
            .ok()
            .or_else(|| serde_json::from_str::<String>(s).ok().and_then(|v| v.parse::<f64>().ok()))
    });
    parsed.map(clamp_overlay_zoom).unwrap_or(OVERLAY_DEFAULT_ZOOM)
}

/// Parse persisted `overlay_position` setting JSON, rejecting Windows minimized sentinel coords.
pub fn parse_saved_overlay_position(raw: Option<&str>) -> Option<OverlayPosition> {
    raw.and_then(|s| serde_json::from_str::<OverlayPosition>(s).ok())
        .filter(|pos| !is_sentinel_position(pos.x, pos.y))
}

/// Merge an incoming frontend HUD payload while keeping backend-authoritative
/// `interactive` and persisted `zoom` (which are mutated exclusively by
/// `set_overlay_interactive`, `set_overlay_zoom`, startup load, and backup restore).
pub fn merge_synced_payload(
    mut incoming: OverlayHudPayload,
    backend_interactive: bool,
    existing_zoom: f64,
) -> OverlayHudPayload {
    incoming.interactive = backend_interactive;
    incoming.zoom = clamp_overlay_zoom(existing_zoom);
    incoming
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_position_places_right_margin_without_covering_left_hud_strip() {
        let monitors = [
            Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            },
            Rect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1392,
            },
            Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 680,
            },
        ];

        for wa in monitors {
            let pos = compute_default_overlay_position(
                wa,
                OVERLAY_DEFAULT_WIDTH,
                OVERLAY_DEFAULT_HEIGHT,
            );
            // Zero overlap with top-left minimap / left reward strip x=[0..320]
            assert!(
                pos.x >= wa.x + 320,
                "overlay x={} overlapped left safe strip on {}x{}",
                pos.x,
                wa.width,
                wa.height
            );
            assert_eq!(pos.x, wa.right() - OVERLAY_DEFAULT_WIDTH - 20);
            assert_eq!(pos.y, wa.y + 84);
            assert!(pos.x + OVERLAY_DEFAULT_WIDTH <= wa.right());
            assert!(pos.y + OVERLAY_DEFAULT_HEIGHT <= wa.bottom());
        }

        // Very short work area compresses y upward so bottom stays inside work area
        let short_wa = Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 520,
        };
        let short_pos = compute_default_overlay_position(
            short_wa,
            OVERLAY_DEFAULT_WIDTH,
            OVERLAY_DEFAULT_HEIGHT,
        );
        assert_eq!(short_pos.x, 1280 - OVERLAY_DEFAULT_WIDTH - 20);
        assert_eq!(short_pos.y, 520 - OVERLAY_DEFAULT_HEIGHT - 16);
        assert!(short_pos.y + OVERLAY_DEFAULT_HEIGHT <= short_wa.bottom());
    }

    #[test]
    fn clamp_overlay_position_recovers_disconnected_second_monitor_and_negative_coords() {
        let wa = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let expected_max_x = 1920 - OVERLAY_DEFAULT_WIDTH - 8;
        let expected_max_y = 1040 - OVERLAY_DEFAULT_HEIGHT - 8;

        // Disconnected monitor to the right (e.g. x=3500, y=200)
        let from_right = clamp_overlay_position(
            OverlayPosition { x: 3500, y: 200 },
            wa,
            OVERLAY_DEFAULT_WIDTH,
            OVERLAY_DEFAULT_HEIGHT,
        );
        assert_eq!(
            from_right,
            OverlayPosition {
                x: expected_max_x,
                y: 200
            }
        );

        // Disconnected monitor to the left/above (negative coords)
        let from_left = clamp_overlay_position(
            OverlayPosition { x: -1600, y: -400 },
            wa,
            OVERLAY_DEFAULT_WIDTH,
            OVERLAY_DEFAULT_HEIGHT,
        );
        assert_eq!(from_left, OverlayPosition { x: 8, y: 8 });

        // Below taskbar
        let from_bottom = clamp_overlay_position(
            OverlayPosition { x: 900, y: 2000 },
            wa,
            OVERLAY_DEFAULT_WIDTH,
            OVERLAY_DEFAULT_HEIGHT,
        );
        assert_eq!(
            from_bottom,
            OverlayPosition {
                x: 900,
                y: expected_max_y
            }
        );

        // Non-zero origin monitor (e.g. secondary monitor at x=1920, y=40)
        let secondary_wa = Rect {
            x: 1920,
            y: 40,
            width: 1920,
            height: 1040,
        };
        let inside = clamp_overlay_position(
            OverlayPosition { x: 2400, y: 120 },
            secondary_wa,
            OVERLAY_DEFAULT_WIDTH,
            OVERLAY_DEFAULT_HEIGHT,
        );
        assert_eq!(inside, OverlayPosition { x: 2400, y: 120 });

        let clamped_sec = clamp_overlay_position(
            OverlayPosition { x: 100, y: 10 },
            secondary_wa,
            OVERLAY_DEFAULT_WIDTH,
            OVERLAY_DEFAULT_HEIGHT,
        );
        assert_eq!(clamped_sec, OverlayPosition { x: 1928, y: 48 });
    }

    #[test]
    fn clamp_overlay_zoom_handles_bounds_zero_negative_and_non_finite() {
        assert!((clamp_overlay_zoom(0.50) - 0.50).abs() < 1e-9);
        assert!((clamp_overlay_zoom(0.10) - OVERLAY_MIN_ZOOM).abs() < 1e-9);
        assert!((clamp_overlay_zoom(3.50) - OVERLAY_MAX_ZOOM).abs() < 1e-9);
        assert!((clamp_overlay_zoom(0.0) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
        assert!((clamp_overlay_zoom(-0.4) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
        assert!((clamp_overlay_zoom(f64::NAN) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
        assert!((clamp_overlay_zoom(f64::INFINITY) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
        assert!((clamp_overlay_zoom(f64::NEG_INFINITY) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
    }

    #[test]
    fn overlay_hud_payload_camel_case_serde_roundtrip_and_defaults() {
        let payload = OverlayHudPayload {
            map_id: "tc-100000".into(),
            map_name: "新芽山谷".into(),
            map_width: 8192,
            map_height: 8192,
            overview_image: Some("maps/tc-100000-overview.webp".into()),
            tile_grid: Some(starbond_domain::TileGridDef {
                zoom: 5,
                left: 0,
                right: 15,
                top: 0,
                bottom: 15,
            }),
            tile_base_url: Some("https://tiles.example.com/{z}/{x}/{y}.png".into()),
            area_name: Some("风铃原野".into()),
            tracking_fresh: true,
            status_text: "实时追踪中".into(),
            player_x: Some(3840.5),
            player_y: Some(7450.25),
            player_heading: Some(-0.75),
            target_x: Some(3920.0),
            target_y: Some(7390.0),
            target_name: Some("花苞解谜".into()),
            target_category: Some("奇波解谜".into()),
            target_distance: Some(100.2),
            target_landmark: Some("风车南坡".into()),
            target_scene_image: Some("scenes/400248.webp".into()),
            hotkey_label: "F7".into(),
            toggle_hotkey_label: "Ctrl+Alt+M".into(),
            toast_message: Some("已自动标记".into()),
            markers: vec![OverlayMapMarker {
                id: "worldmap_100.json:400248".into(),
                x: 3920.0,
                y: 7390.0,
                color: "#38bdf8".into(),
                kind: "ChipoPuzzle".into(),
                is_target: true,
                is_conditional: false,
                is_aerial: true,
            }],
            remaining_count: 14,
            interactive: true,
            zoom: 0.72,
            mode: "chipo".into(),
            enabled_kinds: vec!["ChipoPuzzle".into(), "Umi".into()],
            only_aerial: true,
            chipo_species_id: Some("500023".into()),
            chipo_name: Some("苗鸡".into()),
            chipo_portrait: Some(starbond_domain::PortraitRect {
                x: 64,
                y: 128,
                w: 64,
                h: 64,
            }),
            chipo_portrait_sheet: Some("chipo/portraits.webp".into()),
            chipo_starbond_label: Some("剩 3/5".into()),
            chipo_quick_list: vec![OverlayChipoQuickItem {
                id: "500023".into(),
                name: "苗鸡".into(),
                number: "012".into(),
                portrait: Some(starbond_domain::PortraitRect {
                    x: 64,
                    y: 128,
                    w: 64,
                    h: 64,
                }),
                remaining: Some(3),
                goal: 5,
                has_spawns_in_current_map: true,
                is_favorite: true,
            }],
            automation_running: true,
            automation_stage: Some("正在扫描图鉴".into()),
            active_route: Some(OverlayRoutePayload {
                route_id: "xysg-egg-thief".into(),
                route_name: "新芽 · 每日偷蛋（10 点）".into(),
                category: "egg_thief".into(),
                completion_mode: "interact_waypoints".into(),
                units_per_meter: 3.900952,
                phase: "navigate_segment".into(),
                active_segment_index: 0,
                active_segment_label: "沐风小径·东侧蛋点".into(),
                segment_count: 9,
                completed_count: 2,
                segment_progress_pct: 45,
                show_radar_100m: true,
                current_points: vec![[4408.4, 5212.3], [4828.1, 5158.9]],
                other_segments: vec![OverlayRouteOtherSegment {
                    index: 1,
                    completed: false,
                    points: vec![[3927.5, 6203.1], [4593.7, 5988.2]],
                }],
                target_point_ids: vec!["worldmap_100.json:4800021".into()],
                tips: Some("落地直飞目标点".into()),
            }),
            teleport_hint: Some(OverlayTeleportHint {
                reason: "route_start".into(),
                target_map_id: "tc-100000".into(),
                target_map_name: "新芽山谷".into(),
                is_cross_map: false,
                teleport_id: Some("worldmap_100.json:201075".into()),
                teleport_name: "沐风小径·简易节点".into(),
                facility_pos: Some([4455.6, 5230.0]),
                landing_pos: Some([4408.4, 5212.3]),
                entry_line_to: Some([4828.1, 5158.9]),
                direct_dist_meters: Some(520),
                after_teleport_dist_meters: Some(108),
                headline: "建议传送：沐风小径·简易节点".into(),
            }),
            route_quick_list: vec![OverlayRouteQuickItem {
                id: "xysg-egg-thief".into(),
                map_id: "tc-100000".into(),
                category: "egg_thief".into(),
                name: "新芽 · 每日偷蛋（10 点）".into(),
                segment_count: 9,
                distance_meters: 1205,
                completed_count: 2,
            }],
            overview_areas: vec![OverlayOverviewArea {
                name: "雾叶密林".into(),
                cx: 2210.0,
                cy: 3879.0,
            }],
            overview_teleports: vec![OverlayOverviewTeleport {
                id: "worldmap_100.json:201075".into(),
                name: "沐风小径·简易节点".into(),
                x: 4455.6,
                y: 5230.0,
            }],
            active_shiny: Some(starbond_domain::ShinySightingEvent {
                id: "shiny-3".into(),
                active: true,
                is_new_alert: false,
                channel: starbond_domain::ShinyAlertChannel::Both,
                confidence: 0.91,
                map_id: Some("tc-100000".into()),
                world_x: Some(4510.0),
                world_y: Some(5180.0),
                minimap_dx: Some(27.0),
                minimap_dy: Some(-25.0),
                compass_dir: Some("东北".into()),
                distance_meters: Some(19),
                world_screen_x: Some(0.68),
                world_screen_y: Some(0.31),
                detected_at_ms: 1000,
                last_seen_ms: 1500,
            }),
            shiny_radar_enabled: false,
            shiny_sound_enabled: true,
        };

        let val = serde_json::to_value(&payload).unwrap();
        assert_eq!(val["mapId"], "tc-100000");
        assert_eq!(val["mapWidth"], 8192);
        assert_eq!(val["tileGrid"]["zoom"], 5);
        assert_eq!(val["tileGrid"]["right"], 15);
        assert_eq!(val["playerX"], 3840.5);
        assert_eq!(val["remainingCount"], 14);
        assert_eq!(val["interactive"], true);
        assert_eq!(val["zoom"], 0.72);
        assert_eq!(val["markers"][0]["isTarget"], true);
        assert_eq!(val["markers"][0]["isConditional"], false);
        assert_eq!(val["markers"][0]["isAerial"], true);
        assert_eq!(val["mode"], "chipo");
        assert_eq!(val["enabledKinds"], serde_json::json!(["ChipoPuzzle", "Umi"]));
        assert_eq!(val["onlyAerial"], true);
        assert_eq!(val["chipoSpeciesId"], "500023");
        assert_eq!(val["chipoName"], "苗鸡");
        assert_eq!(val["chipoPortrait"]["x"], 64);
        assert_eq!(val["chipoPortrait"]["y"], 128);
        assert_eq!(val["chipoPortraitSheet"], "chipo/portraits.webp");
        assert_eq!(val["chipoStarbondLabel"], "剩 3/5");
        assert_eq!(val["chipoQuickList"][0]["id"], "500023");
        assert_eq!(val["chipoQuickList"][0]["name"], "苗鸡");
        assert_eq!(val["chipoQuickList"][0]["number"], "012");
        assert_eq!(val["chipoQuickList"][0]["remaining"], 3);
        assert_eq!(val["chipoQuickList"][0]["goal"], 5);
        assert_eq!(val["chipoQuickList"][0]["hasSpawnsInCurrentMap"], true);
        assert_eq!(val["chipoQuickList"][0]["isFavorite"], true);
        assert_eq!(val["automationRunning"], true);
        assert_eq!(val["automationStage"], "正在扫描图鉴");
        assert_eq!(val["activeRoute"]["routeId"], "xysg-egg-thief");
        assert_eq!(val["activeRoute"]["completionMode"], "interact_waypoints");
        assert_eq!(val["overviewAreas"][0]["name"], "雾叶密林");
        assert_eq!(val["overviewAreas"][0]["cx"], 2210.0);
        assert_eq!(val["overviewTeleports"][0]["id"], "worldmap_100.json:201075");
        assert_eq!(val["overviewTeleports"][0]["x"], 4455.6);
        assert_eq!(val["activeRoute"]["showRadar100m"], true);
        assert_eq!(val["activeRoute"]["segmentProgressPct"], 45);
        assert_eq!(val["activeRoute"]["otherSegments"][0]["index"], 1);
        assert_eq!(val["activeRoute"]["targetPointIds"][0], "worldmap_100.json:4800021");
        assert_eq!(val["teleportHint"]["reason"], "route_start");
        assert_eq!(val["teleportHint"]["isCrossMap"], false);
        assert_eq!(val["teleportHint"]["afterTeleportDistMeters"], 108);
        assert_eq!(val["routeQuickList"][0]["id"], "xysg-egg-thief");
        assert_eq!(val["routeQuickList"][0]["distanceMeters"], 1205);
        assert_eq!(val["routeQuickList"][0]["completedCount"], 2);
        assert_eq!(val["activeShiny"]["id"], "shiny-3");
        assert_eq!(val["activeShiny"]["channel"], "both");
        assert_eq!(val["activeShiny"]["compassDir"], "东北");
        assert_eq!(val["shinyRadarEnabled"], false);
        assert_eq!(val["shinySoundEnabled"], true);
        assert_eq!(val["hotkeyLabel"], "F7");
        assert_eq!(val["toggleHotkeyLabel"], "Ctrl+Alt+M");

        let decoded: OverlayHudPayload = serde_json::from_value(val).unwrap();
        assert_eq!(decoded.map_id, "tc-100000");
        assert_eq!(decoded.map_name, "新芽山谷");
        assert_eq!(decoded.markers, payload.markers);
        assert!(decoded.interactive);
        assert!((decoded.zoom - 0.72).abs() < 1e-9);
        assert_eq!(decoded.tile_grid.as_ref().unwrap().bottom, 15);
        assert_eq!(decoded.mode, "chipo");
        assert_eq!(decoded.enabled_kinds, vec!["ChipoPuzzle", "Umi"]);
        assert!(decoded.only_aerial);
        assert_eq!(decoded.chipo_species_id.as_deref(), Some("500023"));
        assert_eq!(decoded.chipo_name.as_deref(), Some("苗鸡"));
        assert_eq!(decoded.chipo_portrait_sheet.as_deref(), Some("chipo/portraits.webp"));
        assert_eq!(decoded.chipo_starbond_label.as_deref(), Some("剩 3/5"));
        assert_eq!(decoded.chipo_quick_list, payload.chipo_quick_list);
        assert!(decoded.automation_running);
        assert_eq!(decoded.automation_stage.as_deref(), Some("正在扫描图鉴"));
        assert_eq!(decoded.active_route, payload.active_route);
        assert_eq!(decoded.teleport_hint, payload.teleport_hint);
        assert_eq!(decoded.route_quick_list, payload.route_quick_list);
        assert_eq!(decoded.active_shiny, payload.active_shiny);
        assert!(!decoded.shiny_radar_enabled);
        assert!(decoded.shiny_sound_enabled);
        assert_eq!(decoded.hotkey_label, "F7");
        assert_eq!(decoded.toggle_hotkey_label, "Ctrl+Alt+M");

        // Minimal JSON deserialization must fill defaults including zoom = OVERLAY_DEFAULT_ZOOM and mode = "explore"
        let minimal: OverlayHudPayload = serde_json::from_str("{}").unwrap();
        assert_eq!(minimal.map_id, "");
        assert_eq!(minimal.toggle_hotkey_label, "Alt+M");
        assert!(!minimal.interactive);
        assert!((minimal.zoom - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
        assert!(minimal.markers.is_empty());
        assert_eq!(minimal.mode, "explore");
        assert!(minimal.enabled_kinds.is_empty());
        assert!(!minimal.only_aerial);
        assert!(minimal.chipo_species_id.is_none());
        assert!(minimal.chipo_name.is_none());
        assert!(minimal.chipo_portrait.is_none());
        assert!(minimal.chipo_portrait_sheet.is_none());
        assert!(minimal.chipo_starbond_label.is_none());
        assert!(minimal.chipo_quick_list.is_empty());
        assert!(!minimal.automation_running);
        assert!(minimal.automation_stage.is_none());
        assert!(minimal.active_route.is_none());
        assert!(minimal.teleport_hint.is_none());
        assert!(minimal.route_quick_list.is_empty());
        assert!(minimal.active_shiny.is_none());
        assert!(minimal.shiny_radar_enabled);
        assert!(!minimal.shiny_sound_enabled);

        let def = OverlayHudPayload::default();
        assert_eq!(def.mode, "explore");
        assert_eq!(def.toggle_hotkey_label, "Alt+M");
        assert!(def.chipo_quick_list.is_empty());
        assert!(!def.automation_running);
        assert!(def.active_route.is_none());
        assert!(def.teleport_hint.is_none());
        assert!(def.route_quick_list.is_empty());
        assert!(def.active_shiny.is_none());
        assert!(def.shiny_radar_enabled);
        assert!(!def.shiny_sound_enabled);
    }

    #[test]
    fn overlay_action_serde_exact_json_contract() {
        let cases: Vec<(OverlayAction, serde_json::Value)> = vec![
            (
                OverlayAction::SwitchExplore,
                serde_json::json!({ "type": "switch_explore" }),
            ),
            (
                OverlayAction::ToggleEncounterKind {
                    kind: "ChipoPuzzle".into(),
                },
                serde_json::json!({ "type": "toggle_encounter_kind", "kind": "ChipoPuzzle" }),
            ),
            (
                OverlayAction::ToggleOnlyAerial,
                serde_json::json!({ "type": "toggle_only_aerial" }),
            ),
            (
                OverlayAction::SelectChipo {
                    species_id: "500023".into(),
                },
                serde_json::json!({ "type": "select_chipo", "speciesId": "500023" }),
            ),
            (
                OverlayAction::SwitchRoute,
                serde_json::json!({ "type": "switch_route" }),
            ),
            (
                OverlayAction::SelectRoute {
                    route_id: "xysg-egg-thief".into(),
                },
                serde_json::json!({ "type": "select_route", "routeId": "xysg-egg-thief" }),
            ),
            (
                OverlayAction::StepRouteSegment { delta: 1 },
                serde_json::json!({ "type": "step_route_segment", "delta": 1 }),
            ),
            (
                OverlayAction::StepRouteSegment { delta: -1 },
                serde_json::json!({ "type": "step_route_segment", "delta": -1 }),
            ),
            (
                OverlayAction::Relocate,
                serde_json::json!({ "type": "relocate" }),
            ),
            (
                OverlayAction::StartCatalogScan,
                serde_json::json!({ "type": "start_catalog_scan" }),
            ),
            (
                OverlayAction::StartReadAccount,
                serde_json::json!({ "type": "start_read_account" }),
            ),
            (
                OverlayAction::StopAutomation,
                serde_json::json!({ "type": "stop_automation" }),
            ),
            (
                OverlayAction::ToggleMainWindow,
                serde_json::json!({ "type": "toggle_main_window" }),
            ),
            (
                OverlayAction::ToggleShinyRadar,
                serde_json::json!({ "type": "toggle_shiny_radar" }),
            ),
            (
                OverlayAction::ToggleShinySound,
                serde_json::json!({ "type": "toggle_shiny_sound" }),
            ),
            (
                OverlayAction::SwitchDesktopMode {
                    mode: starbond_domain::DesktopMode::Standalone,
                },
                serde_json::json!({ "type": "switch_desktop_mode", "mode": "standalone" }),
            ),
            (
                OverlayAction::SwitchDesktopMode {
                    mode: starbond_domain::DesktopMode::Overlay,
                },
                serde_json::json!({ "type": "switch_desktop_mode", "mode": "overlay" }),
            ),
            (
                OverlayAction::SwitchDesktopMode {
                    mode: starbond_domain::DesktopMode::SnapDock,
                },
                serde_json::json!({ "type": "switch_desktop_mode", "mode": "snap_dock" }),
            ),
        ];

        for (action, expected_json) in cases {
            let serialized = serde_json::to_value(&action).unwrap();
            assert_eq!(serialized, expected_json);
            let deserialized: OverlayAction = serde_json::from_value(expected_json).unwrap();
            assert_eq!(deserialized, action);
        }

        // Verify exact raw JSON string deserialization for SelectChipo & 3.1 Route actions
        let parsed: OverlayAction =
            serde_json::from_str(r#"{"type":"select_chipo","speciesId":"500023"}"#).unwrap();
        assert_eq!(
            parsed,
            OverlayAction::SelectChipo {
                species_id: "500023".into()
            }
        );
        let parsed_route: OverlayAction =
            serde_json::from_str(r#"{"type":"select_route","routeId":"xysg-quick-sweep"}"#)
                .unwrap();
        assert_eq!(
            parsed_route,
            OverlayAction::SelectRoute {
                route_id: "xysg-quick-sweep".into()
            }
        );
        let parsed_step: OverlayAction =
            serde_json::from_str(r#"{"type":"step_route_segment","delta":-1}"#).unwrap();
        assert_eq!(parsed_step, OverlayAction::StepRouteSegment { delta: -1 });
    }

    #[test]
    fn overlay_chipo_quick_item_defaults_and_equality() {
        let minimal: OverlayChipoQuickItem =
            serde_json::from_str(r#"{"id":"500023","name":"苗鸡","number":"012"}"#).unwrap();
        assert_eq!(minimal.id, "500023");
        assert!(minimal.portrait.is_none());
        assert_eq!(minimal.remaining, None);
        assert_eq!(minimal.goal, 0);
        assert!(!minimal.has_spawns_in_current_map);
        assert!(!minimal.is_favorite);

        let a = OverlayChipoQuickItem {
            portrait: Some(starbond_domain::PortraitRect {
                x: 10,
                y: 20,
                w: 64,
                h: 64,
            }),
            ..minimal.clone()
        };
        let b = OverlayChipoQuickItem {
            portrait: Some(starbond_domain::PortraitRect {
                x: 10,
                y: 20,
                w: 64,
                h: 64,
            }),
            ..minimal.clone()
        };
        let c = OverlayChipoQuickItem {
            portrait: Some(starbond_domain::PortraitRect {
                x: 11,
                y: 20,
                w: 64,
                h: 64,
            }),
            ..minimal
        };
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn merge_synced_payload_preserves_backend_authoritative_interactive_and_zoom() {
        // Incoming default zoom (0.50) from freshly booted App.tsx MUST NOT clobber persisted 0.85 zoom
        let mut incoming = OverlayHudPayload::default();
        incoming.map_id = "tc-100000".into();
        incoming.interactive = false;
        incoming.zoom = OVERLAY_DEFAULT_ZOOM;

        let merged = merge_synced_payload(incoming, true, 0.85);
        assert!(merged.interactive);
        assert!((merged.zoom - 0.85).abs() < 1e-9);

        // Any arbitrary incoming zoom (e.g. stale 1.80) is also ignored in favor of clamped backend zoom
        let mut stale = OverlayHudPayload::default();
        stale.interactive = true;
        stale.zoom = 1.80;
        let merged2 = merge_synced_payload(stale, false, 0.92);
        assert!(!merged2.interactive);
        assert!((merged2.zoom - 0.92).abs() < 1e-9);

        // Invalid backend zoom still sanitizes safely to OVERLAY_DEFAULT_ZOOM
        let merged3 = merge_synced_payload(OverlayHudPayload::default(), false, f64::NAN);
        assert!((merged3.zoom - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
    }

    #[test]
    fn parse_saved_settings_handles_valid_and_malformed_json() {
        assert!((parse_saved_overlay_zoom(None) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);
        assert!((parse_saved_overlay_zoom(Some("0.78")) - 0.78).abs() < 1e-9);
        assert!((parse_saved_overlay_zoom(Some("\"0.64\"")) - 0.64).abs() < 1e-9);
        assert!((parse_saved_overlay_zoom(Some("9.9")) - OVERLAY_MAX_ZOOM).abs() < 1e-9);
        assert!((parse_saved_overlay_zoom(Some("not-json")) - OVERLAY_DEFAULT_ZOOM).abs() < 1e-9);

        assert_eq!(
            parse_saved_overlay_position(Some(r#"{"x":1560,"y":84}"#)),
            Some(OverlayPosition { x: 1560, y: 84 })
        );
        assert_eq!(parse_saved_overlay_position(Some("bad")), None);
        assert_eq!(parse_saved_overlay_position(None), None);
    }

    #[test]
    fn physical_overlay_size_scales_and_guards_invalid_factor() {
        assert_eq!(physical_overlay_size(1.0), (340, 476));
        assert_eq!(physical_overlay_size(1.25), (425, 595));
        assert_eq!(physical_overlay_size(1.5), (510, 714));
        assert_eq!(physical_overlay_size(2.0), (680, 952));
        assert_eq!(physical_overlay_size(2.25), (765, 1071));
        assert_eq!(physical_overlay_size(0.5), (340, 476));
        assert_eq!(physical_overlay_size(f64::NAN), (340, 476));

        assert!((sanitize_scale_factor(1.5) - 1.5).abs() < 1e-9);
        assert!((sanitize_scale_factor(0.75) - 1.0).abs() < 1e-9);
        assert!((sanitize_scale_factor(-2.0) - 1.0).abs() < 1e-9);
        assert!((sanitize_scale_factor(f64::NAN) - 1.0).abs() < 1e-9);
        assert!((sanitize_scale_factor(f64::INFINITY) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn scaled_4k_overlay_placement_keeps_consistent_visual_margins() {
        let profiles = [
            ("4K@100%", Rect { x: 0, y: 0, width: 3840, height: 2120 }, 1.0_f64),
            ("4K@150%", Rect { x: 0, y: 0, width: 3840, height: 2100 }, 1.5_f64),
            ("4K@200%", Rect { x: 0, y: 0, width: 3840, height: 2080 }, 2.0_f64),
            ("4K@225%", Rect { x: 0, y: 0, width: 3840, height: 2070 }, 2.25_f64),
        ];

        for (label, wa, scale) in profiles {
            let (phys_w, phys_h) = physical_overlay_size(scale);
            let pos = resolve_overlay_position_scaled(None, wa, phys_w, phys_h, scale);
            let expected_right_margin = (20.0 * scale).round() as i32;
            let expected_top_offset = (84.0 * scale).round() as i32;

            assert_eq!(
                pos.x,
                wa.right() - phys_w - expected_right_margin,
                "{label}: right margin mismatch"
            );
            assert_eq!(
                pos.y,
                wa.y + expected_top_offset,
                "{label}: top offset mismatch"
            );
            assert!(pos.x + phys_w <= wa.right(), "{label}: exceeds right bound");
            assert!(pos.y + phys_h <= wa.bottom(), "{label}: exceeds bottom bound");

            // Visual logical margin stays exact (~20px right, ~84px top)
            let logical_right_gap = (wa.right() - (pos.x + phys_w)) as f64 / scale;
            let logical_top_gap = (pos.y - wa.y) as f64 / scale;
            assert!((logical_right_gap - 20.0).abs() <= 0.5, "{label}: right gap={logical_right_gap}");
            assert!((logical_top_gap - 84.0).abs() <= 0.5, "{label}: top gap={logical_top_gap}");

            // Clamping respects DPI-scaled inset
            let expected_inset = (8.0 * scale).round() as i32;
            let clamped_tl = clamp_overlay_position_scaled(
                OverlayPosition { x: -200, y: -200 },
                wa,
                phys_w,
                phys_h,
                scale,
            );
            assert_eq!(
                clamped_tl,
                OverlayPosition {
                    x: wa.x + expected_inset,
                    y: wa.y + expected_inset,
                },
                "{label}: top-left clamp inset mismatch"
            );
            let clamped_br = clamp_overlay_position_scaled(
                OverlayPosition { x: 9999, y: 9999 },
                wa,
                phys_w,
                phys_h,
                scale,
            );
            assert_eq!(
                clamped_br,
                OverlayPosition {
                    x: wa.right() - phys_w - expected_inset,
                    y: wa.bottom() - phys_h - expected_inset,
                },
                "{label}: bottom-right clamp inset mismatch"
            );
        }
    }

    #[test]
    fn pick_monitor_work_area_handles_4k_and_1080p_multi_monitor_layouts() {
        // Layout 1: 4K primary (left) + 1080p secondary (right)
        let primary_4k = Rect {
            x: 0,
            y: 0,
            width: 3840,
            height: 2080,
        };
        let secondary_1080p = Rect {
            x: 3840,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let monitors_a = [primary_4k, secondary_1080p];

        // No saved position -> returns fallback
        assert_eq!(pick_monitor_work_area(None, &monitors_a, primary_4k), primary_4k);
        // Saved on 4K primary -> stays on 4K primary
        assert_eq!(
            pick_monitor_work_area(Some(OverlayPosition { x: 3120, y: 168 }), &monitors_a, secondary_1080p),
            primary_4k
        );
        // Saved on 1080p secondary -> restores onto 1080p secondary instead of snapping back to primary
        assert_eq!(
            pick_monitor_work_area(Some(OverlayPosition { x: 5400, y: 84 }), &monitors_a, primary_4k),
            secondary_1080p
        );
        // Slight border overhang across boundary (x = 3834, interior x+16 = 3850 on secondary) -> picks secondary
        assert_eq!(
            pick_monitor_work_area(Some(OverlayPosition { x: 3834, y: 100 }), &monitors_a, primary_4k),
            secondary_1080p
        );
        // Disconnected third monitor -> returns fallback
        assert_eq!(
            pick_monitor_work_area(Some(OverlayPosition { x: 7200, y: 200 }), &monitors_a, primary_4k),
            primary_4k
        );

        // Layout 2: 1080p primary (origin 0,0) + 4K secondary (left negative coordinates)
        let primary_1080p = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let secondary_4k_left = Rect {
            x: -3840,
            y: 0,
            width: 3840,
            height: 2100,
        };
        let monitors_b = [primary_1080p, secondary_4k_left];

        // Saved on left 4K secondary -> restores onto 4K secondary
        assert_eq!(
            pick_monitor_work_area(Some(OverlayPosition { x: -540, y: 126 }), &monitors_b, primary_1080p),
            secondary_4k_left
        );
        // Saved on 1080p primary -> stays on 1080p primary
        assert_eq!(
            pick_monitor_work_area(Some(OverlayPosition { x: 1560, y: 84 }), &monitors_b, secondary_4k_left),
            primary_1080p
        );
    }

    #[test]
    fn parse_saved_overlay_position_rejects_minimized_sentinels_but_allows_left_monitor() {
        assert_eq!(
            parse_saved_overlay_position(Some(r#"{"x":-32000,"y":-32000}"#)),
            None
        );
        assert_eq!(
            parse_saved_overlay_position(Some(r#"{"x":-30000,"y":120}"#)),
            None
        );
        assert_eq!(
            parse_saved_overlay_position(Some(r#"{"x":120,"y":-30000}"#)),
            None
        );
        // Legitimate negative secondary monitor coordinate must still be accepted
        assert_eq!(
            parse_saved_overlay_position(Some(r#"{"x":-1560,"y":84}"#)),
            Some(OverlayPosition { x: -1560, y: 84 })
        );
    }

    #[test]
    fn should_persist_overlay_position_throttles_jitter_and_blocks_sentinels() {
        let p0 = OverlayPosition { x: 1500, y: 100 };
        assert!(should_persist_overlay_position(None, p0, 2));
        // 0–1px jitter skipped
        assert!(!should_persist_overlay_position(Some(p0), p0, 2));
        assert!(!should_persist_overlay_position(
            Some(p0),
            OverlayPosition { x: 1501, y: 99 },
            2
        ));
        // >= 2px change persists
        assert!(should_persist_overlay_position(
            Some(p0),
            OverlayPosition { x: 1502, y: 100 },
            2
        ));
        assert!(should_persist_overlay_position(
            Some(p0),
            OverlayPosition { x: 1500, y: 102 },
            2
        ));
        // Sentinel always blocked
        assert!(!should_persist_overlay_position(
            Some(p0),
            OverlayPosition {
                x: -32000,
                y: -32000
            },
            2
        ));
    }

    #[test]
    fn pick_monitor_scale_for_rect_matches_mixed_dpi_multi_monitor_work_areas() {
        let mon_1080 = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let mon_4k_right = Rect {
            x: 1920,
            y: 0,
            width: 3840,
            height: 2080,
        };
        let mon_4k_left = Rect {
            x: -3840,
            y: 0,
            width: 3840,
            height: 2100,
        };
        let monitors = [(mon_1080, 1.0), (mon_4k_right, 2.0), (mon_4k_left, 1.5)];

        // Exact work-area match on 4K@200% right monitor even when main_win fallback is 1.0
        assert!((pick_monitor_scale_for_rect(mon_4k_right, &monitors, 1.0) - 2.0).abs() < 1e-9);
        // Exact work-area match on left negative-origin 4K@150% monitor
        assert!((pick_monitor_scale_for_rect(mon_4k_left, &monitors, 1.0) - 1.5).abs() < 1e-9);
        // Slightly different taskbar height (2120 vs 2080) still matches via center containment
        let slightly_different_wa = Rect {
            x: 1920,
            y: 0,
            width: 3840,
            height: 2120,
        };
        assert!(
            (pick_monitor_scale_for_rect(slightly_different_wa, &monitors, 1.0) - 2.0).abs() < 1e-9
        );
        // Unknown monitor falls back cleanly
        let disconnected = Rect {
            x: 9000,
            y: 0,
            width: 1920,
            height: 1040,
        };
        assert!((pick_monitor_scale_for_rect(disconnected, &monitors, 1.25) - 1.25).abs() < 1e-9);
    }
}
