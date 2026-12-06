use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteCategory {
    QuickSweep,
    FullCoverage,
    HotCombo,
    EggThief,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteCompletionMode {
    SweepPolyline,
    InteractWaypoints,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapScaleSpec {
    pub units_per_meter: f64,
    pub ride_radius_m: f64,
    pub walk_radius_m: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteAttribution {
    pub author: String,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetRouteSummary {
    pub id: String,
    pub map_id: String,
    pub category: RouteCategory,
    pub completion_mode: RouteCompletionMode,
    pub name: String,
    pub short_desc: String,
    pub segment_count: usize,
    pub distance_meters: i32,
    pub estimated_minutes: f64,
    #[serde(default)]
    pub coverage_pct: Option<f64>,
    #[serde(default)]
    pub target_count: Option<usize>,
    #[serde(default)]
    pub attribution: Option<RouteAttribution>,
    pub file: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteCatalogFile {
    pub schema_version: String,
    pub package_version: String,
    #[serde(default)]
    pub map_scales: HashMap<String, MapScaleSpec>,
    #[serde(default)]
    pub routes: Vec<PresetRouteSummary>,
}

impl Default for RouteCatalogFile {
    fn default() -> Self {
        Self {
            schema_version: "starbond-routes/1".into(),
            package_version: crate::PACKAGE_VERSION.into(),
            map_scales: HashMap::new(),
            routes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSegment {
    pub id: String,
    pub index: usize,
    pub label: String,
    #[serde(default)]
    pub start_teleport_id: Option<String>,
    pub start_teleport_name: String,
    #[serde(default)]
    pub start_teleport_pos: Option<[f64; 2]>,
    #[serde(default)]
    pub start_teleport_landing_pos: Option<[f64; 2]>,
    pub distance_meters: i32,
    pub points: Vec<[f64; 2]>,
    #[serde(default)]
    pub target_point_ids: Vec<String>,
    #[serde(default)]
    pub tips: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetRouteDetail {
    pub schema_version: String,
    pub id: String,
    pub map_id: String,
    pub category: RouteCategory,
    pub completion_mode: RouteCompletionMode,
    pub name: String,
    pub short_desc: String,
    pub units_per_meter: f64,
    pub distance_meters: i32,
    pub estimated_minutes: f64,
    #[serde(default)]
    pub coverage_pct: Option<f64>,
    #[serde(default)]
    pub target_count: Option<usize>,
    pub segments: Vec<RouteSegment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteProgressRecord {
    pub account_hash: String,
    pub route_id: String,
    pub day_key: String,
    #[serde(default)]
    pub completed_segment_ids: Vec<String>,
    #[serde(default)]
    pub completed_point_ids: Vec<String>,
    #[serde(default)]
    pub active_segment_index: usize,
    #[serde(default)]
    pub updated_at: i64,
}

/// Compute the in-game daily reset key (`YYYY-MM-DD`) using Beijing 04:00 (`UTC+8 - 4h = UTC+4`).
/// Uses Howard Hinnant's civil-from-days algorithm with zero external date-crate dependency.
pub fn game_day_key_beijing_04(unix_secs: i64) -> String {
    const BEIJING_04_OFFSET_SECS: i64 = 4 * 3600;
    const SECS_PER_DAY: i64 = 86_400;

    let days = unix_secs
        .saturating_add(BEIJING_04_OFFSET_SECS)
        .div_euclid(SECS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn civil_from_days(days_since_unix_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_unix_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix_secs_from_utc(year: i64, month: u32, day: u32, hour: i64, min: i64, sec: i64) -> i64 {
        // Howard Hinnant's days_from_civil (inverse of civil_from_days) for exact test fixtures
        let y = year - if month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = (y - era * 400) as u64;
        let m = month as u64;
        let d = day as u64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + (doe as i64) - 719_468;
        days * 86_400 + hour * 3600 + min * 60 + sec
    }

    #[test]
    fn game_day_key_beijing_04_handles_reset_boundary_precisely() {
        // Beijing 2026-04-01 03:59:59 == UTC 2026-03-31 19:59:59 -> still belongs to 2026-03-31
        let before_reset = unix_secs_from_utc(2026, 3, 31, 19, 59, 59);
        assert_eq!(game_day_key_beijing_04(before_reset), "2026-03-31");

        // Beijing 2026-04-01 04:00:00 == UTC 2026-03-31 20:00:00 -> rolls over to 2026-04-01
        let at_reset = unix_secs_from_utc(2026, 3, 31, 20, 0, 0);
        assert_eq!(game_day_key_beijing_04(at_reset), "2026-04-01");

        // Beijing 2026-04-01 23:59:59 == UTC 2026-04-01 15:59:59 -> 2026-04-01
        let late_night = unix_secs_from_utc(2026, 4, 1, 15, 59, 59);
        assert_eq!(game_day_key_beijing_04(late_night), "2026-04-01");

        // Beijing 2026-04-02 00:00:00 == UTC 2026-04-01 16:00:00 -> still 2026-04-01 until 04:00
        let midnight_bj = unix_secs_from_utc(2026, 4, 1, 16, 0, 0);
        assert_eq!(game_day_key_beijing_04(midnight_bj), "2026-04-01");
    }

    #[test]
    fn game_day_key_beijing_04_handles_leap_years_and_year_rollover() {
        // 2024 leap year: Beijing 2024-02-29 03:59:59 (UTC 2024-02-28 19:59:59) -> 2024-02-28
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2024, 2, 28, 19, 59, 59)),
            "2024-02-28"
        );
        // Beijing 2024-02-29 04:00:00 (UTC 2024-02-28 20:00:00) -> 2024-02-29
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2024, 2, 28, 20, 0, 0)),
            "2024-02-29"
        );
        // Beijing 2024-03-01 03:59:59 (UTC 2024-02-29 19:59:59) -> 2024-02-29
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2024, 2, 29, 19, 59, 59)),
            "2024-02-29"
        );
        // Beijing 2024-03-01 04:00:00 (UTC 2024-02-29 20:00:00) -> 2024-03-01
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2024, 2, 29, 20, 0, 0)),
            "2024-03-01"
        );

        // 2000 leap century (divisible by 400)
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2000, 2, 29, 12, 0, 0)),
            "2000-02-29"
        );

        // 2100 non-leap century (divisible by 100, not 400): Feb 28 -> Mar 1
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2100, 2, 28, 19, 59, 59)),
            "2100-02-28"
        );
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2100, 2, 28, 20, 0, 0)),
            "2100-03-01"
        );

        // New Year rollover: Beijing 2027-01-01 03:59:59 -> 2026-12-31, 04:00:00 -> 2027-01-01
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2026, 12, 31, 19, 59, 59)),
            "2026-12-31"
        );
        assert_eq!(
            game_day_key_beijing_04(unix_secs_from_utc(2026, 12, 31, 20, 0, 0)),
            "2027-01-01"
        );

        // Unix epoch 0 = UTC 1970-01-01 00:00:00 = Beijing 1970-01-01 08:00:00 -> 1970-01-01
        assert_eq!(game_day_key_beijing_04(0), "1970-01-01");
    }

    #[test]
    fn route_types_camel_case_serde_roundtrip() {
        let catalog_json = r#"{
            "schemaVersion": "starbond-routes/1",
            "packageVersion": "3217420",
            "mapScales": {
                "tc-100000": { "unitsPerMeter": 3.900952, "rideRadiusM": 100, "walkRadiusM": 35 }
            },
            "routes": [{
                "id": "xysg-egg-thief",
                "mapId": "tc-100000",
                "category": "egg_thief",
                "completionMode": "interact_waypoints",
                "name": "新芽 · 每日偷蛋（10 点）",
                "shortDesc": "精确绑定 7 节点",
                "segmentCount": 9,
                "distanceMeters": 1205,
                "estimatedMinutes": 2.8,
                "coveragePct": null,
                "targetCount": 10,
                "attribution": { "author": "内置算法" },
                "file": "routes/xysg-egg-thief.json"
            }]
        }"#;
        let parsed: RouteCatalogFile = serde_json::from_str(catalog_json).unwrap();
        assert_eq!(parsed.routes.len(), 1);
        assert_eq!(parsed.routes[0].category, RouteCategory::EggThief);
        assert_eq!(
            parsed.routes[0].completion_mode,
            RouteCompletionMode::InteractWaypoints
        );
        assert_eq!(parsed.routes[0].coverage_pct, None);
        assert_eq!(
            parsed.routes[0].attribution.as_ref().unwrap().source_url,
            None
        );

        let val = serde_json::to_value(&parsed).unwrap();
        assert_eq!(val["mapScales"]["tc-100000"]["rideRadiusM"], 100.0);
        assert_eq!(val["routes"][0]["completionMode"], "interact_waypoints");

        // Segment without targetPointIds defaults cleanly to empty Vec
        let seg_json = r#"{
            "id": "seg-01",
            "index": 1,
            "label": "测试段",
            "startTeleportId": "worldmap_100.json:201078",
            "startTeleportName": "帝那图姆·简易节点",
            "startTeleportPos": [2455.2, 2437.5],
            "startTeleportLandingPos": [2462.9, 2484.6],
            "distanceMeters": 415,
            "points": [[2462.9, 2484.6], [2006.0, 2792.2]]
        }"#;
        let seg: RouteSegment = serde_json::from_str(seg_json).unwrap();
        assert!(seg.target_point_ids.is_empty());
        assert!(seg.tips.is_none());

        // RouteProgressRecord defaults
        let rec: RouteProgressRecord = serde_json::from_str(
            r#"{"accountHash":"local","routeId":"xysg-egg-thief","dayKey":"2026-04-01"}"#,
        )
        .unwrap();
        assert!(rec.completed_segment_ids.is_empty());
        assert!(rec.completed_point_ids.is_empty());
        assert_eq!(rec.active_segment_index, 0);
        assert_eq!(rec.updated_at, 0);
    }
}
