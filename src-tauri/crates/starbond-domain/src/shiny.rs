use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShinyAlertChannel {
    Minimap,
    World3d,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShinySightingEvent {
    pub id: String,
    pub active: bool,
    pub is_new_alert: bool,
    pub channel: ShinyAlertChannel,
    pub confidence: f64,
    #[serde(default)]
    pub map_id: Option<String>,
    #[serde(default)]
    pub world_x: Option<f64>,
    #[serde(default)]
    pub world_y: Option<f64>,
    #[serde(default)]
    pub minimap_dx: Option<f64>,
    #[serde(default)]
    pub minimap_dy: Option<f64>,
    #[serde(default)]
    pub compass_dir: Option<String>,
    #[serde(default)]
    pub distance_meters: Option<i32>,
    #[serde(default)]
    pub world_screen_x: Option<f64>,
    #[serde(default)]
    pub world_screen_y: Option<f64>,
    pub detected_at_ms: i64,
    pub last_seen_ms: i64,
}

pub fn default_world3d_precheck_mode() -> String {
    "on_demand".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShinyRadarState {
    pub enabled: bool,
    #[serde(default)]
    pub active_sighting: Option<ShinySightingEvent>,
    #[serde(default = "default_world3d_precheck_mode")]
    pub world3d_precheck_mode: String,
}

/// Convert a 2D vector `(dx, dy)` where `+x` is East and `+y` is South into one of
/// 8 Chinese compass directions (`正东/东南/正南/西南/正西/西北/正北/东北`).
pub fn compass_direction_zh(dx: f64, dy: f64) -> &'static str {
    const DIRS: [&str; 8] = [
        "正东", "东南", "正南", "西南", "正西", "西北", "正北", "东北",
    ];
    if !dx.is_finite() || !dy.is_finite() {
        return "正北";
    }
    let angle = dy.atan2(dx);
    let sector = ((angle + std::f64::consts::FRAC_PI_8).rem_euclid(std::f64::consts::TAU)
        / std::f64::consts::FRAC_PI_4)
        .floor() as usize
        % 8;
    DIRS[sector]
}

/// World-map coordinate units per in-game meter for known maps.
pub fn map_units_per_meter(map_id: Option<&str>) -> f64 {
    match map_id {
        Some("tc-100000") => 3.900952,
        Some("tc-101000") => 3.2768,
        _ => 3.5,
    }
}

/// Project a minimap pixel offset `(minimap_dx, minimap_dy)` around `MINI_CENTER` into
/// world coordinates `(world_x, world_y)`, rounded in-game distance in meters, and Chinese
/// compass direction.
///
/// Follows the exact `starbond_vision::Similarity` convention (`a = scale * cos(angle)`,
/// `b = scale * sin(angle)`, `apply(MINI_CENTER + d) = player + (a*dx - b*dy, b*dx + a*dy)`),
/// where `mini_scale` is world units per minimap pixel and `minimap_rotation_rad` is
/// `fit.angle()`.
pub fn estimate_shiny_world_location(
    player_x: f64,
    player_y: f64,
    mini_scale: f64,
    minimap_rotation_rad: f64,
    minimap_dx: f64,
    minimap_dy: f64,
    map_id: Option<&str>,
) -> Option<(f64, f64, i32, &'static str)> {
    if !player_x.is_finite()
        || !player_y.is_finite()
        || !mini_scale.is_finite()
        || mini_scale <= 0.0
        || !minimap_rotation_rad.is_finite()
        || !minimap_dx.is_finite()
        || !minimap_dy.is_finite()
    {
        return None;
    }
    let cos_a = minimap_rotation_rad.cos();
    let sin_a = minimap_rotation_rad.sin();
    let world_dx = mini_scale * (cos_a * minimap_dx - sin_a * minimap_dy);
    let world_dy = mini_scale * (sin_a * minimap_dx + cos_a * minimap_dy);
    let world_x = player_x + world_dx;
    let world_y = player_y + world_dy;
    if !world_x.is_finite() || !world_y.is_finite() {
        return None;
    }
    let upm = map_units_per_meter(map_id);
    let distance_meters = (world_dx.hypot(world_dy) / upm)
        .round()
        .clamp(0.0, i32::MAX as f64) as i32;
    let compass_dir = compass_direction_zh(world_dx, world_dy);
    Some((world_x, world_y, distance_meters, compass_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    #[test]
    fn shiny_contract_serde_exact_json_roundtrip() {
        let ev = ShinySightingEvent {
            id: "shiny-7".into(),
            active: true,
            is_new_alert: true,
            channel: ShinyAlertChannel::Both,
            confidence: 0.92,
            map_id: Some("tc-100000".into()),
            world_x: Some(5812.5),
            world_y: Some(4690.25),
            minimap_dx: Some(24.0),
            minimap_dy: Some(-36.5),
            compass_dir: Some("东北".into()),
            distance_meters: Some(57),
            world_screen_x: Some(0.7125),
            world_screen_y: Some(0.365),
            detected_at_ms: 1_700_000_000_100,
            last_seen_ms: 1_700_000_000_450,
        };
        let state = ShinyRadarState {
            enabled: true,
            active_sighting: Some(ev.clone()),
            world3d_precheck_mode: default_world3d_precheck_mode(),
        };

        let val = serde_json::to_value(&state).unwrap();
        assert_eq!(val["enabled"], true);
        assert_eq!(val["world3dPrecheckMode"], "on_demand");
        let s = &val["activeSighting"];
        assert_eq!(s["id"], "shiny-7");
        assert_eq!(s["active"], true);
        assert_eq!(s["isNewAlert"], true);
        assert_eq!(s["channel"], "both");
        assert_eq!(s["confidence"], 0.92);
        assert_eq!(s["mapId"], "tc-100000");
        assert_eq!(s["worldX"], 5812.5);
        assert_eq!(s["worldY"], 4690.25);
        assert_eq!(s["minimapDx"], 24.0);
        assert_eq!(s["minimapDy"], -36.5);
        assert_eq!(s["compassDir"], "东北");
        assert_eq!(s["distanceMeters"], 57);
        assert_eq!(s["worldScreenX"], 0.7125);
        assert_eq!(s["worldScreenY"], 0.365);
        assert_eq!(s["detectedAtMs"], 1_700_000_000_100i64);
        assert_eq!(s["lastSeenMs"], 1_700_000_000_450i64);

        let decoded: ShinyRadarState = serde_json::from_value(val).unwrap();
        assert_eq!(decoded, state);

        // Verify all 3 snake_case channel variants
        for (ch, wire) in [
            (ShinyAlertChannel::Minimap, "\"minimap\""),
            (ShinyAlertChannel::World3d, "\"world3d\""),
            (ShinyAlertChannel::Both, "\"both\""),
        ] {
            assert_eq!(serde_json::to_string(&ch).unwrap(), wire);
            assert_eq!(serde_json::from_str::<ShinyAlertChannel>(wire).unwrap(), ch);
        }
    }

    #[test]
    fn shiny_radar_state_world3d_precheck_mode_defaults_on_legacy_json_and_roundtrips_always_3d() {
        // Legacy JSON missing `world3dPrecheckMode` defaults to `"on_demand"`
        let legacy: ShinyRadarState =
            serde_json::from_str(r#"{"enabled":true,"activeSighting":null}"#).unwrap();
        assert!(legacy.enabled);
        assert!(legacy.active_sighting.is_none());
        assert_eq!(legacy.world3d_precheck_mode, "on_demand");

        // Explicit `"always_3d"` serializes to camelCase `world3dPrecheckMode` and roundtrips
        let always = ShinyRadarState {
            enabled: true,
            active_sighting: None,
            world3d_precheck_mode: "always_3d".into(),
        };
        let val = serde_json::to_value(&always).unwrap();
        assert_eq!(val["world3dPrecheckMode"], "always_3d");
        let decoded: ShinyRadarState = serde_json::from_value(val).unwrap();
        assert_eq!(decoded, always);
    }

    #[test]
    fn compass_direction_zh_covers_all_eight_sectors() {
        assert_eq!(compass_direction_zh(10.0, 0.0), "正东");
        assert_eq!(compass_direction_zh(10.0, 10.0), "东南");
        assert_eq!(compass_direction_zh(0.0, 10.0), "正南");
        assert_eq!(compass_direction_zh(-10.0, 10.0), "西南");
        assert_eq!(compass_direction_zh(-10.0, 0.0), "正西");
        assert_eq!(compass_direction_zh(-10.0, -0.001), "正西");
        assert_eq!(compass_direction_zh(-10.0, -10.0), "西北");
        assert_eq!(compass_direction_zh(0.0, -10.0), "正北");
        assert_eq!(compass_direction_zh(10.0, -10.0), "东北");
        assert_eq!(compass_direction_zh(f64::NAN, 1.0), "正北");
    }

    #[test]
    fn map_units_per_meter_matches_known_maps_and_fallback() {
        assert!((map_units_per_meter(Some("tc-100000")) - 3.900952).abs() < 1e-9);
        assert!((map_units_per_meter(Some("tc-101000")) - 3.2768).abs() < 1e-9);
        assert!((map_units_per_meter(Some("unknown-map")) - 3.5).abs() < 1e-9);
        assert!((map_units_per_meter(None) - 3.5).abs() < 1e-9);
    }

    #[test]
    fn estimate_shiny_world_location_matches_north_up_and_rotated_similarity() {
        // North-up (angle = 0): +dx -> East, -dy -> North
        let (wx, wy, dist_m, dir) = estimate_shiny_world_location(
            4000.0,
            5000.0,
            2.0,
            0.0,
            30.0,
            -40.0,
            Some("tc-100000"),
        )
        .unwrap();
        assert!((wx - 4060.0).abs() < 1e-9);
        assert!((wy - 4920.0).abs() < 1e-9);
        // hypot(60, 80) = 100 units / 3.900952 = 25.63m -> 26m
        assert_eq!(dist_m, 26);
        assert_eq!(dir, "东北");

        // 90 deg rotation (angle = +PI/2): minimap +x maps to world +y (South)
        // matching Similarity::apply: a = scale*cos(PI/2)=0, b = scale*sin(PI/2)=scale
        // world_dx = a*dx - b*dy = -scale*dy, world_dy = b*dx + a*dy = scale*dx
        let (rwx, rwy, rdist_m, rdir) = estimate_shiny_world_location(
            1000.0,
            2000.0,
            3.2768,
            FRAC_PI_2,
            20.0,
            0.0,
            Some("tc-101000"),
        )
        .unwrap();
        assert!((rwx - 1000.0).abs() < 1e-9);
        assert!((rwy - (2000.0 + 20.0 * 3.2768)).abs() < 1e-9);
        assert_eq!(rdist_m, 20);
        assert_eq!(rdir, "正南");

        // Arbitrary rotation matches exact Similarity::at forward formula
        let angle = 0.35_f64;
        let scale = 2.5_f64;
        let dx = 18.0;
        let dy = -27.0;
        let a = scale * angle.cos();
        let b = scale * angle.sin();
        let expected_wx = 2400.0 + a * dx - b * dy;
        let expected_wy = 3100.0 + b * dx + a * dy;
        let (awx, awy, _, _) = estimate_shiny_world_location(
            2400.0,
            3100.0,
            scale,
            angle,
            dx,
            dy,
            Some("tc-100000"),
        )
        .unwrap();
        assert!((awx - expected_wx).abs() < 1e-9);
        assert!((awy - expected_wy).abs() < 1e-9);

        // 180 deg rotation: minimap up (-dy) becomes world South (+y)
        let (_, swy, _, sdir) =
            estimate_shiny_world_location(500.0, 500.0, 2.0, PI, 0.0, -25.0, None).unwrap();
        assert!((swy - 550.0).abs() < 1e-9);
        assert_eq!(sdir, "正南");

        // Invalid inputs rejected cleanly
        assert!(estimate_shiny_world_location(0.0, 0.0, 0.0, 0.0, 10.0, 10.0, None).is_none());
        assert!(estimate_shiny_world_location(0.0, 0.0, -1.5, 0.0, 10.0, 10.0, None).is_none());
        assert!(
            estimate_shiny_world_location(f64::NAN, 0.0, 2.0, 0.0, 10.0, 10.0, None).is_none()
        );
        assert!(
            estimate_shiny_world_location(0.0, 0.0, 2.0, f64::INFINITY, 10.0, 10.0, None).is_none()
        );
    }
}
