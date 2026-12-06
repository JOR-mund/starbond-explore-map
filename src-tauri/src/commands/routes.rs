use crate::AppContext;
use starbond_domain::{
    PresetRouteDetail, RouteCatalogFile, RouteProgressRecord, game_day_key_beijing_04,
};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn resolve_day_key(day_key: Option<String>) -> String {
    day_key
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| game_day_key_beijing_04(now_unix_secs()))
}

#[tauri::command]
pub fn get_route_catalog(ctx: State<'_, AppContext>) -> RouteCatalogFile {
    ctx.assets.route_catalog.clone()
}

#[tauri::command]
pub fn get_route_detail(
    ctx: State<'_, AppContext>,
    route_id: String,
) -> Result<PresetRouteDetail, String> {
    ctx.assets
        .route_details
        .get(&route_id)
        .cloned()
        .ok_or_else(|| format!("未找到预设路线: {route_id}"))
}

#[tauri::command]
pub fn get_route_progress(
    ctx: State<'_, AppContext>,
    day_key: Option<String>,
) -> Result<Vec<RouteProgressRecord>, String> {
    let (acc_hash, _) = ctx.engine.active_account();
    let day = resolve_day_key(day_key);
    ctx.store
        .list_route_progress(&acc_hash, &day)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_route_progress(
    ctx: State<'_, AppContext>,
    route_id: String,
    day_key: Option<String>,
    completed_segment_ids: Vec<String>,
    completed_point_ids: Vec<String>,
    active_segment_index: usize,
) -> Result<RouteProgressRecord, String> {
    let (acc_hash, _) = ctx.engine.active_account();
    let day = resolve_day_key(day_key);
    ctx.store
        .save_route_progress(
            &acc_hash,
            &route_id,
            &day,
            &completed_segment_ids,
            &completed_point_ids,
            active_segment_index,
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reset_route_progress(
    ctx: State<'_, AppContext>,
    route_id: Option<String>,
    day_key: Option<String>,
) -> Result<(), String> {
    let (acc_hash, _) = ctx.engine.active_account();
    let day = resolve_day_key(day_key);
    ctx.store
        .reset_route_progress(&acc_hash, route_id.as_deref(), &day)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_route_guidance_active(ctx: State<'_, AppContext>, active: bool) {
    ctx.engine.set_encounter_auto_complete_suppressed(active);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_day_key_trims_explicit_value_and_falls_back_to_beijing_04() {
        assert_eq!(
            resolve_day_key(Some("  2026-04-01  ".into())),
            "2026-04-01"
        );
        let fallback_blank = resolve_day_key(Some("   ".into()));
        let fallback_none = resolve_day_key(None);
        assert_eq!(fallback_blank.len(), 10);
        assert_eq!(fallback_none.len(), 10);
        assert_eq!(&fallback_none[4..5], "-");
        assert_eq!(&fallback_none[7..8], "-");
    }
}
