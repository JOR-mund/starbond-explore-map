use base64::Engine as _;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use starbond_automation::{
    AssetRepository, AutomationProgressEvent, EngineLiveDiagnostics, TrackerEngine,
};
use starbond_domain::{
    AccountProfile, ChipoAreaRosterFile, ChipoCatalogFile, DesktopMode, EffectiveChipoProgress,
    LOCAL_ACCOUNT_HASH, MapCatalogFile, MapDataset, PointCompletionKind, PointProgressRecord,
    ScanRunSummary, TrackingTelemetry, parse_wiki_backup, resolve_effective_progress,
};
use starbond_ocr::{RecognitionState, check_chinese_ocr};
use starbond_storage::{AtlasStore, UndoPointEntry};
use starbond_vision::Landmark;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WindowEvent};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockLayoutState {
    pub docked: bool,
    pub left_width: f64,
    pub top_height: f64,
    pub game_width: f64,
    pub game_height: f64,
}

impl Default for DockLayoutState {
    fn default() -> Self {
        Self {
            docked: false,
            left_width: 440.0,
            top_height: 244.0,
            game_width: 0.0,
            game_height: 0.0,
        }
    }
}

struct AppContext {
    assets: Arc<AssetRepository>,
    store: Arc<AtlasStore>,
    engine: Arc<TrackerEngine>,
    http_client: reqwest::Client,
    data_dir: PathBuf,
    desktop_mode: Mutex<DesktopMode>,
    dock_layout: Mutex<DockLayoutState>,
    auto_nest_enabled: AtomicBool,
    minimize_link: Mutex<starbond_win32::WindowMinimizeLink>,
    repositioning: AtomicBool,
    overlay_payload: Mutex<OverlayHudPayload>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayHudPayload {
    pub map_name: String,
    pub area_name: Option<String>,
    pub tracking_fresh: bool,
    pub status_text: String,
    pub target_name: Option<String>,
    pub target_category: Option<String>,
    pub target_distance: Option<f64>,
    pub target_landmark: Option<String>,
    pub target_scene_image: Option<String>,
    pub hotkey_label: String,
    pub toast_message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapPayload {
    maps: MapCatalogFile,
    chipo_catalog: ChipoCatalogFile,
    area_roster: ChipoAreaRosterFile,
    account: AccountProfile,
    accounts: Vec<AccountProfile>,
    ocr_state: RecognitionState,
    desktop_mode: DesktopMode,
    dock_layout: DockLayoutState,
    scan_runs: Vec<ScanRunSummary>,
    telemetry: TrackingTelemetry,
    guide_hotkey: String,
    theme: String,
    assets_root: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MapDataBundle {
    dataset: MapDataset,
    progress: Vec<PointProgressRecord>,
    custom_images: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDiagnosticsSnapshot {
    pub timestamp_ms: i64,
    pub pid: u32,
    pub desktop_mode: DesktopMode,
    pub auto_nest_enabled: bool,
    pub dock_layout: DockLayoutState,
    pub win32: starbond_win32::Win32DesktopDiagnostics,
    pub engine: EngineLiveDiagnostics,
}

fn collect_live_diagnostics(app: &AppHandle, ctx: &AppContext) -> LiveDiagnosticsSnapshot {
    let timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let companion_hwnd = {
        #[cfg(target_os = "windows")]
        {
            app.get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0 as isize)
                .unwrap_or(0)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = app;
            0
        }
    };
    let desktop_mode = *ctx.desktop_mode.lock();
    let auto_nest_enabled = ctx.auto_nest_enabled.load(Ordering::SeqCst);
    let dock_layout = *ctx.dock_layout.lock();
    let connected_game_hwnd = ctx.engine.game_hwnd();
    let connected_game_pid = ctx.engine.game_pid();
    let win32 = starbond_win32::collect_win32_diagnostics(
        companion_hwnd,
        connected_game_hwnd,
        connected_game_pid,
        "AzurPromilia",
    );
    let engine = ctx.engine.live_diagnostics();
    LiveDiagnosticsSnapshot {
        timestamp_ms,
        pid: std::process::id(),
        desktop_mode,
        auto_nest_enabled,
        dock_layout,
        win32,
        engine,
    }
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn write_live_diagnostics_atomic(data_dir: &Path, snapshot: &LiveDiagnosticsSnapshot) {
    let Ok(bytes) = serde_json::to_vec_pretty(snapshot) else {
        return;
    };
    let _ = std::fs::create_dir_all(data_dir);
    let tmp = data_dir.join("live-diagnostics.json.tmp");
    let dest = data_dir.join("live-diagnostics.json");
    if std::fs::write(&tmp, &bytes).is_ok() {
        if std::fs::rename(&tmp, &dest).is_err() {
            let _ = std::fs::write(&dest, &bytes);
            let _ = std::fs::remove_file(&tmp);
        }
    } else {
        let _ = std::fs::write(&dest, &bytes);
    }
}

fn resolve_assets_dir(app: &AppHandle) -> PathBuf {
    let has_catalog = |p: &Path| p.join("maps").join("catalog.json").exists();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("assets-3217420"),
                dir.join("resources").join("assets-3217420"),
            ] {
                if has_catalog(&candidate) {
                    return candidate;
                }
            }
        }
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        let candidate = res_dir.join("assets-3217420");
        if has_catalog(&candidate) {
            return candidate;
        }
    }
    let dev_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("assets-3217420");
    if has_catalog(&dev_candidate) {
        return dev_candidate;
    }
    PathBuf::from("resources/assets-3217420")
}

fn custom_photo_filename(point_id: &str) -> String {
    let mut h = Sha256::new();
    h.update(point_id.as_bytes());
    let hex: String = h.finalize().iter().map(|b| format!("{b:02X}")).collect();
    format!("{hex}.img")
}

fn scan_custom_images(data_dir: &Path, map_id: &str, dataset: &MapDataset) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let dir = data_dir.join("custom-scenes").join(map_id);
    if !dir.exists() {
        return out;
    }
    for p in &dataset.points {
        let f = dir.join(custom_photo_filename(&p.id));
        if f.exists() {
            out.insert(p.id.clone(), f.to_string_lossy().to_string());
        }
    }
    out
}

#[tauri::command]
fn get_bootstrap_data(ctx: State<'_, AppContext>) -> Result<BootstrapPayload, String> {
    let (acc_hash, _) = ctx.engine.active_account();
    let account = ctx.store.get_account(&acc_hash).map_err(|e| e.to_string())?;
    let accounts = ctx.store.list_accounts().map_err(|e| e.to_string())?;
    let scan_runs = ctx.store.list_scan_runs(20).map_err(|e| e.to_string())?;
    let guide_hotkey = ctx
        .store
        .get_setting("guide_hotkey")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<String>(&s).ok())
        .unwrap_or_else(|| "F7".into());
    let theme = ctx
        .store
        .get_setting("theme")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<String>(&s).ok())
        .unwrap_or_else(|| "dark".into());

    Ok(BootstrapPayload {
        maps: ctx.assets.catalog.clone(),
        chipo_catalog: ctx.assets.chipo_catalog.clone(),
        area_roster: ctx.assets.area_roster.clone(),
        account,
        accounts,
        ocr_state: check_chinese_ocr(),
        desktop_mode: *ctx.desktop_mode.lock(),
        dock_layout: *ctx.dock_layout.lock(),
        scan_runs,
        telemetry: ctx.engine.telemetry(),
        guide_hotkey,
        theme,
        assets_root: ctx.assets.root.to_string_lossy().to_string(),
    })
}

#[tauri::command]
fn get_map_bundle(ctx: State<'_, AppContext>, map_id: String) -> Result<MapDataBundle, String> {
    let dataset = ctx
        .assets
        .maps
        .get(&map_id)
        .cloned()
        .ok_or_else(|| format!("未找到地图数据: {map_id}"))?;
    let progress = ctx
        .store
        .list_point_progress(LOCAL_ACCOUNT_HASH, &map_id)
        .map_err(|e| e.to_string())?;
    let custom_images = scan_custom_images(&ctx.data_dir, &map_id, &dataset);
    Ok(MapDataBundle {
        dataset,
        progress,
        custom_images,
    })
}

#[tauri::command]
fn get_chipo_progress_list(
    ctx: State<'_, AppContext>,
    archive_run_id: Option<String>,
) -> Result<Vec<EffectiveChipoProgress>, String> {
    let (acc_hash, verified) = ctx.engine.active_account();
    let mut stored = ctx
        .store
        .list_chipo_progress(&acc_hash)
        .map_err(|e| e.to_string())?;
    // If active verified account has no scan rows yet, seamlessly merge fallback from `local`
    // so scans taken from inside the catalog screen are never hidden when UID switches.
    if acc_hash != LOCAL_ACCOUNT_HASH
        && !stored.values().any(|s| s.scan_status.is_some())
    {
        if let Ok(local_map) = ctx.store.list_chipo_progress(LOCAL_ACCOUNT_HASH) {
            for (k, v) in local_map {
                stored.entry(k).or_insert(v);
            }
        }
    }

    if let Some(run_id) = archive_run_id {
        let recs = ctx
            .store
            .get_scan_run_records(&run_id)
            .map_err(|e| e.to_string())?;
        let by_id: HashMap<String, _> = recs.into_iter().map(|r| (r.species_id.clone(), r)).collect();
        return Ok(ctx
            .assets
            .chipo_catalog
            .items
            .iter()
            .map(|sp| {
                let fav = stored.get(&sp.id).is_some_and(|s| s.is_favorite);
                let rec = by_id.get(&sp.id);
                let synth = rec.map(|r| starbond_domain::StoredChipoProgress {
                    species_id: sp.id.clone(),
                    scan_status: Some(r.status),
                    scan_remaining: r.remaining,
                    scan_updated_at: Some(1),
                    live_remaining: None,
                    live_updated_at: None,
                    manual_caught: None,
                    is_favorite: fav,
                });
                let mut eff = resolve_effective_progress(sp, synth.as_ref(), false);
                if rec.is_some() {
                    eff.source = starbond_domain::ProgressSource::HistoricalArchive;
                }
                eff
            })
            .collect());
    }

    Ok(ctx
        .assets
        .chipo_catalog
        .items
        .iter()
        .map(|sp| resolve_effective_progress(sp, stored.get(&sp.id), verified))
        .collect())
}

#[tauri::command]
fn set_point_completed(
    ctx: State<'_, AppContext>,
    map_id: String,
    point_key: String,
    label: String,
    completed: bool,
) -> Result<Option<UndoPointEntry>, String> {
    let status = if completed {
        PointCompletionKind::Manual
    } else {
        PointCompletionKind::Uncompleted
    };
    ctx.store
        .set_point_status(LOCAL_ACCOUNT_HASH, &map_id, &point_key, status, &label, completed)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn undo_last_point(
    ctx: State<'_, AppContext>,
    only_automatic: Option<bool>,
) -> Result<Option<UndoPointEntry>, String> {
    ctx.store
        .undo_last_point(LOCAL_ACCOUNT_HASH, only_automatic)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn restore_automatic_point(
    ctx: State<'_, AppContext>,
    map_id: String,
    point_key: String,
) -> Result<bool, String> {
    ctx.store
        .restore_automatic_point(LOCAL_ACCOUNT_HASH, &map_id, &point_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_point_aerial(
    ctx: State<'_, AppContext>,
    map_id: String,
    point_key: String,
) -> Result<bool, String> {
    ctx.store
        .toggle_aerial(LOCAL_ACCOUNT_HASH, &map_id, &point_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn import_wiki_progress(ctx: State<'_, AppContext>, file_path: String) -> Result<usize, String> {
    let text = std::fs::read_to_string(&file_path).map_err(|e| format!("读取备份失败: {e}"))?;
    let backup = parse_wiki_backup(&text).map_err(|e| e.to_string())?;
    ctx.store
        .import_wiki_completed(LOCAL_ACCOUNT_HASH, &backup.maps)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_custom_scene_photo(
    ctx: State<'_, AppContext>,
    map_id: String,
    point_id: String,
    source_path: String,
) -> Result<String, String> {
    let bytes = std::fs::read(&source_path).map_err(|e| format!("读取图片失败: {e}"))?;
    if bytes.len() > 15 * 1024 * 1024 {
        return Err("请选择 15MB 以内的 PNG 或 JPG 图片。".into());
    }
    let _ = image::load_from_memory(&bytes).map_err(|_| "无效的图片格式，请选择 PNG 或 JPG。".to_string())?;
    let dir = ctx.data_dir.join("custom-scenes").join(&map_id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(custom_photo_filename(&point_id));
    std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().to_string())
}

#[tauri::command]
fn toggle_favorite_chipo(ctx: State<'_, AppContext>, species_id: String) -> Result<bool, String> {
    let (acc, _) = ctx.engine.active_account();
    ctx.store
        .toggle_favorite_chipo(&acc, &species_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_manual_chipo_caught(
    ctx: State<'_, AppContext>,
    species_id: String,
    caught: Option<i32>,
) -> Result<(), String> {
    let (acc, _) = ctx.engine.active_account();
    ctx.store
        .set_manual_chipo_caught(&acc, &species_id, caught)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_account_levels(
    ctx: State<'_, AppContext>,
    star_level: Option<i32>,
    home_level: Option<i32>,
) -> Result<AccountProfile, String> {
    let (acc, _) = ctx.engine.active_account();
    ctx.store
        .update_account_info(&acc, star_level, home_level, None, None, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_story_image_b64(ctx: State<'_, AppContext>) -> Result<Option<String>, String> {
    let (acc, _) = ctx.engine.active_account();
    let img = ctx.store.get_story_image(&acc).map_err(|e| e.to_string())?;
    Ok(img.map(|b| base64::engine::general_purpose::STANDARD.encode(b)))
}

#[tauri::command]
fn list_scan_runs(ctx: State<'_, AppContext>) -> Result<Vec<ScanRunSummary>, String> {
    ctx.store.list_scan_runs(30).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_setting(ctx: State<'_, AppContext>, key: String, value: String) -> Result<(), String> {
    let json = serde_json::to_string(&value).map_err(|e| e.to_string())?;
    ctx.store.set_setting(&key, &json).map_err(|e| e.to_string())
}

#[tauri::command]
fn connect_game(ctx: State<'_, AppContext>) -> Result<TrackingTelemetry, String> {
    ctx.engine.connect_game()
}

#[tauri::command]
fn disconnect_game(ctx: State<'_, AppContext>) {
    ctx.engine.disconnect_game();
}

#[tauri::command]
fn set_tracking_config(
    ctx: State<'_, AppContext>,
    enabled: bool,
    auto_region: bool,
    map_id: Option<String>,
) {
    ctx.engine.set_tracking_config(enabled, auto_region, map_id);
}

#[tauri::command]
fn trigger_relocate(ctx: State<'_, AppContext>, anchor_point_id: Option<String>) {
    ctx.engine.trigger_relocate(anchor_point_id);
}

#[tauri::command]
fn get_minimap_preview(ctx: State<'_, AppContext>) -> Option<String> {
    ctx.engine.minimap_preview_png_b64()
}

#[tauri::command]
fn apply_manual_calibration(
    ctx: State<'_, AppContext>,
    map_id: String,
    landmarks: Vec<Landmark>,
) -> Result<f64, String> {
    ctx.engine.apply_manual_calibration(&map_id, &landmarks)
}

#[tauri::command]
fn register_custom_encounter(
    ctx: State<'_, AppContext>,
    map_id: String,
    mini_x: f64,
    mini_y: f64,
    label: Option<String>,
) -> Result<String, String> {
    ctx.engine
        .register_custom_encounter_from_minimap(&map_id, mini_x, mini_y, label)
}

#[tauri::command]
fn start_read_account_info(app: AppHandle, ctx: State<'_, AppContext>) -> Result<(), String> {
    let engine = ctx.engine.clone();
    std::thread::spawn(move || {
        let app_clone = app.clone();
        let _ = engine.run_read_account_info(move |ev: AutomationProgressEvent| {
            let _ = app_clone.emit("automation-progress", ev);
        });
    });
    Ok(())
}

#[tauri::command]
fn start_catalog_scan(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    supplement_run_id: Option<String>,
) -> Result<(), String> {
    let engine = ctx.engine.clone();
    std::thread::spawn(move || {
        let app_clone = app.clone();
        let _ = engine.run_catalog_scan(supplement_run_id, move |ev: AutomationProgressEvent| {
            let _ = app_clone.emit("automation-progress", ev);
        });
    });
    Ok(())
}

#[tauri::command]
fn stop_automation(ctx: State<'_, AppContext>) {
    ctx.engine.stop_automation();
}

fn apply_l_frame_dock(
    app: &AppHandle,
    ctx: &AppContext,
    explicit_outer: Option<starbond_win32::Rect>,
) -> Result<DockLayoutState, String> {
    let main_win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    let scale = main_win.scale_factor().unwrap_or(1.0).max(1.0);
    let min_left_phys = (410.0 * scale).round() as i32;
    let min_top_phys = (244.0 * scale).round() as i32;

    let layout = ctx
        .engine
        .dock_l_frame_game(explicit_outer, min_left_phys, min_top_phys)?;

    ctx.repositioning.store(true, Ordering::SeqCst);
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = main_win.hwnd() {
        let _ = ctx.engine.move_companion_to_game_desktop(hwnd.0 as isize);
    }
    let _ = main_win.set_always_on_top(false);
    if explicit_outer.is_none() {
        let _ = main_win.unmaximize();
        let _ = main_win.set_position(PhysicalPosition::new(
            layout.companion_outer.x,
            layout.companion_outer.y,
        ));
        let _ = main_win.set_size(PhysicalSize::new(
            layout.companion_outer.width.max(min_left_phys) as u32,
            layout.companion_outer.height.max(min_top_phys) as u32,
        ));
    }
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = main_win.hwnd() {
        starbond_win32::apply_l_frame_cutout(
            hwnd.0 as isize,
            layout.companion_outer.width,
            layout.companion_outer.height,
            layout.left_width,
            layout.top_height,
        );
    }
    let _ = main_win.show();
    #[cfg(target_os = "windows")]
    if let (Ok(comp_hwnd), Some(game_hwnd)) = (main_win.hwnd(), ctx.engine.game_hwnd()) {
        let ch = comp_hwnd.0 as isize;
        let fg = starbond_win32::get_foreground_hwnd();
        if fg == game_hwnd {
            let _ = starbond_win32::place_behind(ch, game_hwnd);
        } else {
            let _ = starbond_win32::place_behind(game_hwnd, ch);
        }
        ctx.minimize_link
            .lock()
            .reset(starbond_win32::is_window_minimized(ch));
    }
    ctx.repositioning.store(false, Ordering::SeqCst);

    let dock_state = DockLayoutState {
        docked: true,
        left_width: (layout.left_width as f64 / scale).round(),
        top_height: (layout.top_height as f64 / scale).round(),
        game_width: (layout.game_outer.width as f64 / scale).round(),
        game_height: (layout.game_outer.height as f64 / scale).round(),
    };
    *ctx.dock_layout.lock() = dock_state;
    let _ = app.emit("dock-layout-changed", dock_state);
    Ok(dock_state)
}

#[tauri::command]
fn set_desktop_mode(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    mode: DesktopMode,
) -> Result<DesktopMode, String> {
    let main_win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    let overlay_win = app.get_webview_window("overlay");

    match mode {
        DesktopMode::Standalone => {
            ctx.auto_nest_enabled.store(false, Ordering::SeqCst);
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = main_win.hwnd() {
                starbond_win32::clear_window_cutout(hwnd.0 as isize);
            }
            ctx.engine.restore_game_window();
            if let Some(ov) = overlay_win {
                let _ = ov.hide();
            }
            let _ = main_win.set_always_on_top(false);
            let _ = main_win.show();
            let undocked = DockLayoutState::default();
            *ctx.dock_layout.lock() = undocked;
            let _ = app.emit("dock-layout-changed", undocked);
        }
        DesktopMode::Overlay => {
            ctx.auto_nest_enabled.store(false, Ordering::SeqCst);
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = main_win.hwnd() {
                starbond_win32::clear_window_cutout(hwnd.0 as isize);
            }
            ctx.engine.restore_game_window();
            if let Some(ov) = overlay_win {
                let _ = ov.set_ignore_cursor_events(true);
                let _ = ov.show();
            }
            let _ = main_win.set_always_on_top(true);
            let undocked = DockLayoutState::default();
            *ctx.dock_layout.lock() = undocked;
            let _ = app.emit("dock-layout-changed", undocked);
        }
        DesktopMode::SnapDock => {
            ctx.auto_nest_enabled.store(true, Ordering::SeqCst);
            if let Some(ov) = overlay_win {
                let _ = ov.hide();
            }
            let _ = apply_l_frame_dock(&app, &ctx, None)?;
        }
    }

    *ctx.desktop_mode.lock() = mode;
    let _ = app.emit("desktop-mode-changed", mode);
    Ok(mode)
}

#[tauri::command]
fn sync_overlay_hud(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    payload: OverlayHudPayload,
) -> Result<(), String> {
    *ctx.overlay_payload.lock() = payload.clone();
    let _ = app.emit("overlay-hud-update", payload);
    Ok(())
}

#[tauri::command]
fn get_overlay_hud(ctx: State<'_, AppContext>) -> OverlayHudPayload {
    ctx.overlay_payload.lock().clone()
}

#[tauri::command]
fn get_live_diagnostics(
    app: AppHandle,
    ctx: State<'_, AppContext>,
) -> LiveDiagnosticsSnapshot {
    collect_live_diagnostics(&app, &ctx)
}

#[tauri::command]
fn move_to_game_desktop(app: AppHandle, ctx: State<'_, AppContext>) -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Some(win) = app.get_webview_window("main") {
            if let Ok(hwnd) = win.hwnd() {
                return ctx.engine.move_companion_to_game_desktop(hwnd.0 as isize);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (&app, &ctx);
    false
}

#[tauri::command]
fn toggle_main_window_visibility(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    let visible = win.is_visible().unwrap_or(true);
    if visible {
        let _ = win.hide();
        Ok(false)
    } else {
        let _ = win.show();
        let _ = win.set_focus();
        Ok(true)
    }
}

#[tauri::command]
async fn fetch_remote_tile(
    ctx: State<'_, AppContext>,
    map_id: String,
    z: i32,
    x: i32,
    y: i32,
) -> Result<String, String> {
    let ds = ctx
        .assets
        .maps
        .get(&map_id)
        .ok_or_else(|| "未知地图".to_string())?;
    let Some(ref template) = ds.map.tile_url else {
        return Err("PERMANENT:该地图无远程瓦片".into());
    };
    let cache_path = ctx
        .data_dir
        .join("tile-cache")
        .join(&map_id)
        .join(z.to_string())
        .join(format!("{x}_{y}.png"));
    if let Ok(meta) = std::fs::metadata(&cache_path) {
        if meta.len() > 100 {
            return Ok(cache_path.to_string_lossy().to_string());
        }
        let _ = std::fs::remove_file(&cache_path);
    }
    let url = template
        .replace("{z}", &z.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string());

    let mut last_err = String::from("网络请求失败");
    for attempt in 0..3u32 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(250 * attempt as u64)).await;
        }
        match ctx.http_client.get(&url).send().await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if resp.status().is_success() {
                    match resp.bytes().await {
                        Ok(bytes) if bytes.len() > 100 => {
                            if let Some(parent) = cache_path.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            let tmp = cache_path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
                            std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
                            let _ = std::fs::rename(&tmp, &cache_path).or_else(|_| {
                                let res = std::fs::write(&cache_path, &bytes);
                                let _ = std::fs::remove_file(&tmp);
                                res
                            });
                            return Ok(cache_path.to_string_lossy().to_string());
                        }
                        Ok(_) => last_err = "瓦片内容为空".into(),
                        Err(e) => last_err = e.to_string(),
                    }
                } else if code == 404 || code == 403 {
                    return Err(format!("PERMANENT:HTTP {code}"));
                } else {
                    last_err = format!("HTTP {code}");
                }
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
    }
    Err(last_err)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info")
        .try_init();

    // Capture any unexpected panic into %LOCALAPPDATA%\com.starbond.atlas\startup.log
    std::panic::set_hook(Box::new(|info| {
        let msg = format!("PANIC: {info}\n");
        eprintln!("{msg}");
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let dir = PathBuf::from(local).join("com.starbond.atlas");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("startup.log"))
                .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
        }
    }));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle();
            let data_dir = handle
                .path()
                .app_local_data_dir()
                .unwrap_or_else(|_| PathBuf::from("."));
            let _ = std::fs::create_dir_all(&data_dir);
            let log_path = data_dir.join("startup.log");
            let log = |msg: &str| {
                eprintln!("[starbond] {msg}");
                let _ = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log_path)
                    .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{msg}\n").as_bytes()));
            };

            let assets_dir = resolve_assets_dir(handle);
            log(&format!("assets_dir = {}", assets_dir.display()));
            let assets = Arc::new(AssetRepository::load(assets_dir).map_err(|e| {
                log(&format!("AssetRepository::load failed: {e:#}"));
                e
            })?);
            log("assets loaded OK");
            let store = Arc::new(AtlasStore::open(&data_dir.join("atlas.db")).map_err(|e| {
                log(&format!("AtlasStore::open failed: {e:#}"));
                e
            })?);
            log("store opened OK");
            let _ = store.ensure_account(LOCAL_ACCOUNT_HASH);
            let engine = Arc::new(TrackerEngine::new(assets.clone(), store.clone()));

            // Show and focus main workstation window cleanly (no Mica so SetWindowRgn L-cutout edges stay crisp)
            if let Some(win) = handle.get_webview_window("main") {
                let _ = win.show();
                let _ = win.set_focus();
                log("main window shown & focused");
            } else {
                log("WARNING: main window handle was None!");
            }

            // Spawn 90ms real-time minimap tracking loop
            let track_engine = engine.clone();
            let track_app = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(90));
                let (tele, auto_events) = track_engine.tick_tracking();
                let _ = track_app.emit("tracking-telemetry", &tele);
                for ev in auto_events {
                    let _ = track_app.emit("encounter-auto-completed", &ev);
                }
            });

            // Spawn 110ms live field multi-card starbond reward & throttled UID watcher loop
            let reward_engine = engine.clone();
            let reward_app = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(110));
                let comp_hwnd = {
                    #[cfg(target_os = "windows")]
                    {
                        reward_app
                            .get_webview_window("main")
                            .and_then(|w| w.hwnd().ok())
                            .map(|h| h.0 as isize)
                            .unwrap_or(0)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        0
                    }
                };
                for ev in reward_engine.tick_live_rewards(comp_hwnd) {
                    let _ = reward_app.emit("live-reward-detected", &ev);
                }
            });

            let http_client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .pool_max_idle_per_host(8)
                .user_agent("StarbondAtlas/2.0")
                .build()
                .unwrap_or_else(|_| reqwest::Client::new());

            app.manage(AppContext {
                assets,
                store,
                engine,
                http_client,
                data_dir,
                desktop_mode: Mutex::new(DesktopMode::Standalone),
                dock_layout: Mutex::new(DockLayoutState::default()),
                auto_nest_enabled: AtomicBool::new(true),
                minimize_link: Mutex::new(starbond_win32::WindowMinimizeLink::default()),
                repositioning: AtomicBool::new(false),
                overlay_payload: Mutex::new(OverlayHudPayload {
                    hotkey_label: "F7".into(),
                    status_text: "等待连接游戏".into(),
                    ..Default::default()
                }),
            });

            // Spawn 160ms Auto-Nesting & Unified Window Pairing Guardian (Windows):
            // 1. Automatically nests running/newly-launched 16:9 AzurPromilia into the L-frame cavity & starts live tracking.
            // 2. Pairs Z-order bidirectionally so Companion + Game move as one unified window (no HWND_TOPMOST or SetParent!).
            // 3. Links minimize/restore bidirectionally via WindowMinimizeLink without ping-pong loops.
            // 4. Keeps game window cleanly aligned in the L-frame slot and restores cleanly if the game exits.
            #[cfg(target_os = "windows")]
            {
                let guard_app = handle.clone();
                std::thread::spawn(move || {
                    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
                    std::thread::sleep(Duration::from_millis(380));
                    let mut last_auto_probe = Instant::now() - Duration::from_secs(5);
                    let mut last_bounds_fix = Instant::now() - Duration::from_secs(5);
                    let mut last_diag_write = Instant::now() - Duration::from_secs(5);

                    loop {
                        std::thread::sleep(Duration::from_millis(160));
                        let Some(ctx) = guard_app.try_state::<AppContext>() else {
                            continue;
                        };
                        let Some(main_win) = guard_app.get_webview_window("main") else {
                            continue;
                        };
                        let Ok(comp_hwnd_raw) = main_win.hwnd() else {
                            continue;
                        };
                        let comp_hwnd = comp_hwnd_raw.0 as isize;
                        let mode = *ctx.desktop_mode.lock();
                        let now_ms = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_millis() as i64)
                            .unwrap_or(0);

                        if mode == DesktopMode::SnapDock {
                            if ctx.engine.clear_stale_game_if_closed() || ctx.engine.game_hwnd().is_none() {
                                starbond_win32::clear_window_cutout(comp_hwnd);
                                let undocked = DockLayoutState::default();
                                *ctx.dock_layout.lock() = undocked;
                                *ctx.desktop_mode.lock() = DesktopMode::Standalone;
                                ctx.minimize_link.lock().reset(false);
                                let _ = guard_app.emit("dock-layout-changed", undocked);
                                let _ = guard_app.emit("desktop-mode-changed", DesktopMode::Standalone);
                            } else if let Some(game_hwnd) = ctx.engine.game_hwnd() {
                                if !ctx.repositioning.load(Ordering::SeqCst) {
                                    // Bidirectional minimize / restore sync
                                    let comp_min = starbond_win32::is_window_minimized(comp_hwnd);
                                    let game_min = ctx.engine.game_is_minimized().unwrap_or(false);
                                    let change = ctx.minimize_link.lock().observe(comp_min, game_min, now_ms);
                                    if let Some(ch) = change {
                                        let ok = match ch.target {
                                            starbond_win32::PairedWindow::Game => {
                                                ctx.engine.set_game_minimized(ch.minimized)
                                            }
                                            starbond_win32::PairedWindow::Companion => {
                                                starbond_win32::set_window_minimized_noactivate(
                                                    comp_hwnd,
                                                    ch.minimized,
                                                )
                                            }
                                            starbond_win32::PairedWindow::None => true,
                                        };
                                        if !ok {
                                            ctx.minimize_link.lock().mark_failed(now_ms);
                                        }
                                    }
                                    if !comp_min && !game_min {
                                        // Unified Z-order pairing (skip while dragging with left mouse button)
                                        let lmb = starbond_win32::is_left_mouse_down();
                                        if !lmb {
                                            let fg = starbond_win32::get_foreground_hwnd();
                                            if fg == game_hwnd {
                                                if !starbond_win32::is_directly_behind(comp_hwnd, game_hwnd) {
                                                    let _ = starbond_win32::place_behind(comp_hwnd, game_hwnd);
                                                }
                                            } else if fg == comp_hwnd {
                                                if !starbond_win32::is_directly_behind(game_hwnd, comp_hwnd) {
                                                    let _ = starbond_win32::place_behind(game_hwnd, comp_hwnd);
                                                }
                                            }
                                        }

                                        // Gentle bounds drift guard (re-aligns if game restores from minimize or shifts)
                                        if !lmb
                                            && !ctx.engine.automation_running.load(Ordering::Relaxed)
                                            && last_bounds_fix.elapsed() >= Duration::from_millis(650)
                                        {
                                            if ctx.engine.ensure_game_docked_bounds() {
                                                last_bounds_fix = Instant::now();
                                            }
                                        }
                                    }
                                }
                            }
                        } else if mode == DesktopMode::Standalone
                            && ctx.auto_nest_enabled.load(Ordering::SeqCst)
                            && last_auto_probe.elapsed() >= Duration::from_millis(1200)
                        {
                            last_auto_probe = Instant::now();
                            if !starbond_win32::is_window_minimized(comp_hwnd)
                                && !ctx.engine.automation_running.load(Ordering::Relaxed)
                            {
                                if let Ok(cand) = starbond_win32::find_game_window("AzurPromilia") {
                                    if cand.is_minimized() != Some(true)
                                        && !cand.is_maximized()
                                        && cand.read_bounds().is_ok()
                                    {
                                        if apply_l_frame_dock(&guard_app, &ctx, None).is_ok() {
                                            *ctx.desktop_mode.lock() = DesktopMode::SnapDock;
                                            let _ = guard_app.emit(
                                                "desktop-mode-changed",
                                                DesktopMode::SnapDock,
                                            );
                                            if !ctx.engine.is_tracking_enabled() {
                                                ctx.engine.set_tracking_config(true, true, None);
                                                ctx.engine.trigger_relocate(None);
                                                let _ = guard_app.emit(
                                                    "tracking-telemetry",
                                                    &ctx.engine.telemetry(),
                                                );
                                            }
                                            last_bounds_fix = Instant::now();
                                        }
                                    }
                                }
                            }
                        }

                        // Throttled read-only live diagnostics snapshot (>= 1500ms) across all states
                        if last_diag_write.elapsed() >= Duration::from_millis(1500) {
                            last_diag_write = Instant::now();
                            let snapshot = collect_live_diagnostics(&guard_app, &ctx);
                            write_live_diagnostics_atomic(&ctx.data_dir, &snapshot);
                        }
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let app = window.app_handle();
            let Some(ctx) = app.try_state::<AppContext>() else {
                return;
            };
            match event {
                WindowEvent::CloseRequested { .. } => {
                    #[cfg(target_os = "windows")]
                    if let Ok(hwnd) = window.hwnd() {
                        starbond_win32::clear_window_cutout(hwnd.0 as isize);
                    }
                    ctx.engine.restore_game_window();
                    app.exit(0);
                }
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    if *ctx.desktop_mode.lock() == DesktopMode::SnapDock
                        && !ctx.repositioning.load(Ordering::SeqCst)
                    {
                        if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
                            let outer = starbond_win32::Rect {
                                x: pos.x,
                                y: pos.y,
                                width: size.width as i32,
                                height: size.height as i32,
                            };
                            let _ = apply_l_frame_dock(app, &ctx, Some(outer));
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_data,
            get_map_bundle,
            get_chipo_progress_list,
            set_point_completed,
            undo_last_point,
            restore_automatic_point,
            toggle_point_aerial,
            import_wiki_progress,
            save_custom_scene_photo,
            toggle_favorite_chipo,
            set_manual_chipo_caught,
            update_account_levels,
            get_story_image_b64,
            list_scan_runs,
            save_setting,
            connect_game,
            disconnect_game,
            set_tracking_config,
            trigger_relocate,
            get_minimap_preview,
            apply_manual_calibration,
            register_custom_encounter,
            start_read_account_info,
            start_catalog_scan,
            stop_automation,
            set_desktop_mode,
            move_to_game_desktop,
            sync_overlay_hud,
            get_overlay_hud,
            get_live_diagnostics,
            toggle_main_window_visibility,
            fetch_remote_tile,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Starbond Atlas");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_live_diagnostics_atomic_persists_valid_snapshot_json() {
        let dir = std::env::temp_dir().join(format!(
            "starbond-diag-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let snapshot = LiveDiagnosticsSnapshot {
            timestamp_ms: 1_700_000_000_000,
            pid: 4242,
            desktop_mode: DesktopMode::SnapDock,
            auto_nest_enabled: true,
            dock_layout: DockLayoutState {
                docked: true,
                left_width: 640.0,
                top_height: 300.0,
                game_width: 1920.0,
                game_height: 1092.0,
            },
            win32: starbond_win32::Win32DesktopDiagnostics {
                companion_hwnd: 1001,
                companion_outer: None,
                companion_client: None,
                companion_minimized: false,
                companion_topmost: false,
                companion_rgn: starbond_win32::WindowRgnDiagnostic {
                    region_type: "complex".into(),
                    bounding_box: None,
                    rect_count: 2,
                    rects: Vec::new(),
                },
                game_probe_ok: true,
                game_probe_error: None,
                game_hwnd: Some(2002),
                game_pid: Some(9001),
                game_outer: None,
                game_client: None,
                game_ratio_diff_16x9: Some(0),
                game_minimized: false,
                game_maximized: false,
                game_has_parent: false,
                foreground_hwnd: 2002,
                foreground_role: "game".into(),
                companion_directly_behind_game: true,
                game_directly_behind_companion: false,
            },
            engine: EngineLiveDiagnostics {
                telemetry: TrackingTelemetry::default(),
                tracking_enabled: true,
                auto_region: true,
                selected_map_id: "tc-100000".into(),
                stable_frames: 5,
                searching: false,
                automation_running: false,
                has_latest_minimap_frame: true,
                last_minimap_usable: true,
                capture_ok_count: 12,
                capture_err_count: 0,
                last_capture_error: None,
                last_capture_size: Some((1920, 1080)),
                last_reliable_ms: 1_700_000_000_000,
                candidate_samples: 0,
                last_live_tick_ms: 1_700_000_000_000,
                last_live_foreground: true,
                last_live_uid_seen: true,
                last_live_uid_hash: Some("TESTHASH".into()),
                ocr_state: RecognitionState::Ready,
                auto_completed_count: 3,
                last_auto_completed: Some("花苞 (worldmap_100.json:400248)".into()),
                live_reward_count: 2,
                last_live_rewards: vec!["苗鸡(500023) rem=4".into()],
                last_live_strip_hits: 2,
                last_live_raw_lines: vec![
                    "y=644 prog=奇波星结进度:1/5 bonus=+奖励 => ok:苗鸡(rem=4)".into(),
                ],
            },
        };

        write_live_diagnostics_atomic(&dir, &snapshot);

        let dest = dir.join("live-diagnostics.json");
        let tmp = dir.join("live-diagnostics.json.tmp");
        assert!(dest.exists());
        assert!(!tmp.exists());

        let raw = std::fs::read_to_string(&dest).unwrap();
        let decoded: LiveDiagnosticsSnapshot = serde_json::from_str(&raw).unwrap();
        assert_eq!(decoded.pid, 4242);
        assert_eq!(decoded.desktop_mode, DesktopMode::SnapDock);
        assert_eq!(decoded.win32.companion_rgn.rect_count, 2);
        assert_eq!(decoded.engine.capture_ok_count, 12);
        assert_eq!(decoded.engine.last_live_uid_hash.as_deref(), Some("TESTHASH"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
