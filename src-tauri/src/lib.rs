use base64::Engine as _;

pub(crate) mod commands;
pub mod dock_policy;
pub mod hotkeys;
pub mod overlay_window;
pub use hotkeys::{HotkeyBindings, HotkeyCommand};
pub use overlay_window::{
    OverlayAction, OverlayChipoQuickItem, OverlayHudPayload, OverlayMapMarker,
    OverlayRouteOtherSegment, OverlayRoutePayload, OverlayRouteQuickItem, OverlayTeleportHint,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use starbond_automation::{
    AssetRepository, AutomationProgressEvent, EngineLiveDiagnostics, TrackerEngine,
};
use starbond_domain::{
    AccountProfile, ChipoAreaRosterFile, ChipoCatalogFile, DesktopMode, EffectiveChipoProgress,
    LOCAL_ACCOUNT_HASH, MapCatalogFile, MapDataset, PointCompletionKind, PointProgressRecord,
    ScanRunSummary, ShinyRadarState, ShinySightingEvent, TrackingTelemetry, parse_wiki_backup,
    resolve_effective_progress,
};
use starbond_ocr::{RecognitionState, check_chinese_ocr};
use starbond_storage::{AtlasStore, UndoPointEntry};
use starbond_vision::Landmark;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU64, Ordering};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WindowEvent};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// RAII guard for `AtomicBool` flags (`repositioning`, `overlay_repositioning`) so an early
/// error return or panic can never leave a flag stuck `true`.
struct AtomicFlagGuard<'a> {
    flag: &'a AtomicBool,
    prev: bool,
}

impl<'a> AtomicFlagGuard<'a> {
    fn new(flag: &'a AtomicBool) -> Self {
        let prev = flag.swap(true, Ordering::SeqCst);
        Self { flag, prev }
    }
}

impl Drop for AtomicFlagGuard<'_> {
    fn drop(&mut self) {
        self.flag.store(self.prev, Ordering::SeqCst);
    }
}

fn current_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn unique_temp_path(dest: &Path) -> PathBuf {
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    dest.with_file_name(format!("{name}.tmp.{pid}.{seq}"))
}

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

const DESKTOP_MODE_SNAP_DOCK: u8 = 0;
const DESKTOP_MODE_STANDALONE: u8 = 1;
const DESKTOP_MODE_OVERLAY: u8 = 2;

fn desktop_mode_to_u8(mode: DesktopMode) -> u8 {
    match mode {
        DesktopMode::SnapDock => DESKTOP_MODE_SNAP_DOCK,
        DesktopMode::Standalone => DESKTOP_MODE_STANDALONE,
        DesktopMode::Overlay => DESKTOP_MODE_OVERLAY,
    }
}

fn set_desktop_mode_state(ctx: &AppContext, mode: DesktopMode) {
    let mut guard = ctx.desktop_mode.lock();
    *guard = mode;
    ctx.desktop_mode_atomic
        .store(desktop_mode_to_u8(mode), Ordering::Release);
}

pub(crate) struct AppContext {
    pub(crate) assets: Arc<AssetRepository>,
    pub(crate) store: Arc<AtlasStore>,
    pub(crate) engine: Arc<TrackerEngine>,
    http_client: Option<reqwest::Client>,
    data_dir: PathBuf,
    app_elevated: bool,
    webview2_data_dir: Mutex<PathBuf>,
    mode_transition: Mutex<()>,
    desktop_mode: Mutex<DesktopMode>,
    desktop_mode_atomic: AtomicU8,
    dock_layout: Mutex<DockLayoutState>,
    auto_nest_enabled: AtomicBool,
    minimize_link: Mutex<starbond_win32::WindowMinimizeLink>,
    repositioning: AtomicBool,
    last_redock_ms: AtomicI64,
    pending_redock: AtomicBool,
    overlay_interactive: AtomicBool,
    overlay_repositioning: AtomicBool,
    last_saved_overlay_pos: Mutex<Option<overlay_window::OverlayPosition>>,
    overlay_payload: Mutex<OverlayHudPayload>,
    hotkey_recording: Arc<AtomicBool>,
    hotkey_tx: Mutex<Option<std::sync::mpsc::Sender<HotkeyCommand>>>,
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
    elevation: starbond_win32::ElevationStatus,
    desktop_mode: DesktopMode,
    dock_layout: DockLayoutState,
    scan_runs: Vec<ScanRunSummary>,
    telemetry: TrackingTelemetry,
    guide_hotkey: String,
    toggle_hotkey: String,
    stop_hotkey: String,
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
    pub elevation: starbond_win32::ElevationStatus,
    pub win32: starbond_win32::Win32DesktopDiagnostics,
    pub engine: EngineLiveDiagnostics,
}

fn collect_live_diagnostics_with_elevation(
    app: &AppHandle,
    ctx: &AppContext,
    elevation: starbond_win32::ElevationStatus,
) -> LiveDiagnosticsSnapshot {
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
        elevation,
        win32,
        engine,
    }
}

fn collect_live_diagnostics(app: &AppHandle, ctx: &AppContext) -> LiveDiagnosticsSnapshot {
    let elevation = starbond_win32::check_elevation_status("AzurPromilia");
    collect_live_diagnostics_with_elevation(app, ctx, elevation)
}

/// Deterministic structural hash of a diagnostics snapshot excluding monotonic heartbeat
/// timestamps (`timestamp_ms` and `engine.last_live_tick_ms`) so completely idle states perform
/// zero redundant disk writes.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn diagnostics_structural_fingerprint(snapshot: &LiveDiagnosticsSnapshot) -> Option<u64> {
    let mut normalized = snapshot.clone();
    normalized.timestamp_ms = 0;
    normalized.engine.last_live_tick_ms = 0;
    let bytes = serde_json::to_vec(&normalized).ok()?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in &bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    Some(hash)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn write_live_diagnostics_atomic(data_dir: &Path, snapshot: &LiveDiagnosticsSnapshot) {
    let Ok(bytes) = serde_json::to_vec_pretty(snapshot) else {
        return;
    };
    let _ = std::fs::create_dir_all(data_dir);
    let dest = data_dir.join("live-diagnostics.json");
    let tmp = unique_temp_path(&dest);
    if std::fs::write(&tmp, &bytes).is_ok() {
        if std::fs::rename(&tmp, &dest).is_err() {
            // If rename fails (e.g. reader sharing violation), remove temp and skip this
            // 1.5s tick instead of truncating `dest` in-place.
            let _ = std::fs::remove_file(&tmp);
        }
    } else {
        let _ = std::fs::remove_file(&tmp);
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
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return out;
    };
    let mut existing = std::collections::HashSet::new();
    for entry in entries.flatten() {
        if let Some(name) = entry.file_name().to_str() {
            existing.insert(name.to_ascii_uppercase());
        }
    }
    if existing.is_empty() {
        return out;
    }
    for p in &dataset.points {
        let fname = custom_photo_filename(&p.id);
        if existing.contains(&fname.to_ascii_uppercase()) {
            out.insert(p.id.clone(), dir.join(&fname).to_string_lossy().to_string());
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TelemetryEmitKey {
    connected: bool,
    tracking_active: bool,
    is_fresh: bool,
    is_loading_screen: bool,
    map_id: Option<String>,
    x_q: Option<i64>,
    y_q: Option<i64>,
    heading_q: Option<i64>,
    mini_scale_q: Option<i64>,
    match_score_q: Option<i64>,
    status_text: String,
    game_status: String,
    active_anchor_name: Option<String>,
    active_account_hash: Option<String>,
    account_verified: bool,
    client_width: Option<i32>,
    client_height: Option<i32>,
    resolution_tier: Option<starbond_domain::ResolutionTier>,
}

fn quantize_opt_f64(val: Option<f64>, step: f64) -> Option<i64> {
    val.filter(|v| v.is_finite()).map(|v| (v / step).round() as i64)
}

impl TelemetryEmitKey {
    fn from_telemetry(t: &TrackingTelemetry) -> Self {
        Self {
            connected: t.connected,
            tracking_active: t.tracking_active,
            is_fresh: t.is_fresh,
            is_loading_screen: t.is_loading_screen,
            map_id: t.map_id.clone(),
            x_q: quantize_opt_f64(t.x, 0.05),
            y_q: quantize_opt_f64(t.y, 0.05),
            heading_q: quantize_opt_f64(t.heading, 0.005),
            mini_scale_q: quantize_opt_f64(t.mini_scale, 0.005),
            match_score_q: quantize_opt_f64(t.match_score, 0.005),
            status_text: t.status_text.clone(),
            game_status: t.game_status.clone(),
            active_anchor_name: t.active_anchor_name.clone(),
            active_account_hash: t.active_account_hash.clone(),
            account_verified: t.account_verified,
            client_width: t.client_width,
            client_height: t.client_height,
            resolution_tier: t.resolution_tier,
        }
    }
}

fn should_emit_telemetry(
    prev_key: &Option<TelemetryEmitKey>,
    next_key: &TelemetryEmitKey,
    elapsed_since_emit: std::time::Duration,
) -> bool {
    prev_key.as_ref() != Some(next_key)
        || elapsed_since_emit >= std::time::Duration::from_millis(1000)
}

const TRACKING_LOOP_ACTIVE_MS: u64 = 90;
const TRACKING_LOOP_BACKGROUND_MS: u64 = 400;

fn tracking_loop_sleep_ms(
    game_hwnd: Option<isize>,
    game_minimized: bool,
    fg_hwnd: isize,
    main_hwnd: isize,
    overlay_hwnd: isize,
) -> u64 {
    let Some(gh) = game_hwnd.filter(|&h| h != 0) else {
        return TRACKING_LOOP_ACTIVE_MS;
    };
    if game_minimized {
        return TRACKING_LOOP_ACTIVE_MS;
    }
    let focused = fg_hwnd == gh
        || (main_hwnd != 0 && fg_hwnd == main_hwnd)
        || (overlay_hwnd != 0 && fg_hwnd == overlay_hwnd);
    if focused {
        TRACKING_LOOP_ACTIVE_MS
    } else {
        TRACKING_LOOP_BACKGROUND_MS
    }
}

fn compute_tracking_loop_sleep_ms(app: &AppHandle, engine: &TrackerEngine) -> u64 {
    #[cfg(target_os = "windows")]
    {
        let Some(gh) = engine.game_hwnd().filter(|&h| h != 0) else {
            return TRACKING_LOOP_ACTIVE_MS;
        };
        let game_minimized = engine.game_is_minimized().unwrap_or(false);
        if game_minimized {
            return TRACKING_LOOP_ACTIVE_MS;
        }
        let fg_hwnd = starbond_win32::get_foreground_hwnd();
        let main_hwnd = app
            .get_webview_window("main")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as isize)
            .unwrap_or(0);
        let overlay_hwnd = app
            .get_webview_window("overlay")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as isize)
            .unwrap_or(0);
        tracking_loop_sleep_ms(Some(gh), false, fg_hwnd, main_hwnd, overlay_hwnd)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, engine);
        TRACKING_LOOP_ACTIVE_MS
    }
}

#[tauri::command]
fn get_bootstrap_data(ctx: State<'_, AppContext>) -> Result<BootstrapPayload, String> {
    let (acc_hash, _) = ctx.engine.active_account();
    let account = ctx.store.get_account(&acc_hash).map_err(|e| e.to_string())?;
    let accounts = ctx.store.list_accounts().map_err(|e| e.to_string())?;
    let scan_runs = ctx.store.list_scan_runs(20).map_err(|e| e.to_string())?;
    let hotkeys = hotkeys::load_bindings_from_store(&ctx.store);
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
        elevation: starbond_win32::check_elevation_status("AzurPromilia"),
        desktop_mode: *ctx.desktop_mode.lock(),
        dock_layout: *ctx.dock_layout.lock(),
        scan_runs,
        telemetry: ctx.engine.telemetry(),
        guide_hotkey: hotkeys.guide_hotkey,
        toggle_hotkey: hotkeys.toggle_hotkey,
        stop_hotkey: hotkeys.stop_hotkey,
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

fn should_merge_local_chipo_fallback(
    acc_hash: &str,
    verified: bool,
    stored: &HashMap<String, starbond_domain::StoredChipoProgress>,
) -> bool {
    !verified
        && acc_hash != LOCAL_ACCOUNT_HASH
        && !stored.values().any(|s| s.scan_status.is_some())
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
    // Only merge `local` fallback when the active account is NOT UID-verified so a freshly
    // switched verified Account B never inherits cross-account `local` progress bleed.
    if should_merge_local_chipo_fallback(&acc_hash, verified, &stored) {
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

fn import_wiki_progress_from_file(store: &AtlasStore, file_path: &str) -> Result<usize, String> {
    let text = std::fs::read_to_string(file_path).map_err(|e| format!("读取备份失败: {e}"))?;
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if val.get("schemaVersion").and_then(|v| v.as_str())
            == Some(starbond_storage::BACKUP_SCHEMA_VERSION)
        {
            return Err(
                "检测到这是星原探索地图完整进度备份文件，请前往「同步」页使用「恢复备份」功能导入。"
                    .into(),
            );
        }
    }
    let backup = parse_wiki_backup(trimmed).map_err(|e| e.to_string())?;
    store
        .import_wiki_completed(LOCAL_ACCOUNT_HASH, &backup.maps)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn import_wiki_progress(ctx: State<'_, AppContext>, file_path: String) -> Result<usize, String> {
    import_wiki_progress_from_file(&ctx.store, &file_path)
}

#[tauri::command]
fn save_custom_scene_photo(
    ctx: State<'_, AppContext>,
    map_id: String,
    point_id: String,
    source_path: String,
) -> Result<String, String> {
    if !ctx.assets.maps.contains_key(&map_id) {
        return Err(format!("未知地图标识: {map_id}"));
    }
    let meta = std::fs::metadata(&source_path).map_err(|e| format!("读取图片失败: {e}"))?;
    if meta.len() > 15 * 1024 * 1024 {
        return Err("请选择 15MB 以内的 PNG 或 JPG 图片。".into());
    }
    let bytes = std::fs::read(&source_path).map_err(|e| format!("读取图片失败: {e}"))?;
    if bytes.len() > 15 * 1024 * 1024 {
        return Err("请选择 15MB 以内的 PNG 或 JPG 图片。".into());
    }
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| "无效的图片格式，请选择 PNG 或 JPG。".to_string())?
        .into_dimensions()
        .map_err(|_| "无效的图片格式，请选择 PNG 或 JPG。".to_string())?;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!(
            "图片尺寸超出限制（{width}×{height}），请选择不超过 8192×8192 的图片。"
        ));
    }
    let _ = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| "无效的图片格式，请选择 PNG 或 JPG。".to_string())?
        .decode()
        .map_err(|_| "无效的图片格式，请选择 PNG 或 JPG。".to_string())?;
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

fn apply_hotkey_bindings(
    app: &AppHandle,
    ctx: &AppContext,
    bindings: HotkeyBindings,
) -> Result<HotkeyBindings, String> {
    let normalized = hotkeys::validate_and_normalize_bindings(&bindings)?;
    for (key, value) in [
        ("guide_hotkey", &normalized.guide_hotkey),
        ("toggle_hotkey", &normalized.toggle_hotkey),
        ("stop_hotkey", &normalized.stop_hotkey),
    ] {
        let json = serde_json::to_string(value).map_err(|e| e.to_string())?;
        ctx.store
            .set_setting(key, &json)
            .map_err(|e| e.to_string())?;
    }
    ctx.engine.set_stop_hotkey(&normalized.stop_hotkey);
    if let Some(tx) = ctx.hotkey_tx.lock().as_ref() {
        let _ = tx.send(HotkeyCommand::Update(normalized.clone()));
    }
    let snapshot = {
        let mut guard = ctx.overlay_payload.lock();
        guard.hotkey_label = normalized.guide_hotkey.clone();
        guard.toggle_hotkey_label = normalized.toggle_hotkey.clone();
        guard.clone()
    };
    if is_overlay_window_active(app, ctx) {
        let _ = app.emit_to("overlay", "overlay-hud-update", &snapshot);
    }
    Ok(normalized)
}

#[tauri::command]
fn set_hotkeys(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    bindings: HotkeyBindings,
) -> Result<HotkeyBindings, String> {
    apply_hotkey_bindings(&app, &ctx, bindings)
}

#[tauri::command]
fn set_hotkey_recording(ctx: State<'_, AppContext>, active: bool) -> Result<(), String> {
    ctx.hotkey_recording.store(active, Ordering::SeqCst);
    if let Some(tx) = ctx.hotkey_tx.lock().as_ref() {
        let _ = tx.send(HotkeyCommand::SetRecording(active));
    }
    Ok(())
}

#[tauri::command]
fn save_setting(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    key: String,
    value: String,
) -> Result<(), String> {
    if matches!(
        key.as_str(),
        "guide_hotkey" | "toggle_hotkey" | "stop_hotkey"
    ) {
        let mut bindings = hotkeys::load_bindings_from_store(&ctx.store);
        match key.as_str() {
            "guide_hotkey" => bindings.guide_hotkey = value,
            "toggle_hotkey" => bindings.toggle_hotkey = value,
            "stop_hotkey" => bindings.stop_hotkey = value,
            _ => {}
        }
        let _ = apply_hotkey_bindings(&app, &ctx, bindings)?;
        return Ok(());
    }
    let json = serde_json::to_string(&value).map_err(|e| e.to_string())?;
    ctx.store.set_setting(&key, &json).map_err(|e| e.to_string())?;
    Ok(())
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

fn parse_saved_bool_setting(raw: Option<&str>, default: bool) -> bool {
    raw.and_then(|s| {
        serde_json::from_str::<bool>(s).ok().or_else(|| {
            serde_json::from_str::<String>(s)
                .ok()
                .and_then(|v| match v.as_str() {
                    "true" | "1" => Some(true),
                    "false" | "0" => Some(false),
                    _ => None,
                })
        })
    })
    .unwrap_or(default)
}

fn is_overlay_window_active(app: &AppHandle, ctx: &AppContext) -> bool {
    ctx.desktop_mode_atomic.load(Ordering::Acquire) == DESKTOP_MODE_OVERLAY
        && app.get_webview_window("overlay").is_some()
}

fn is_overlay_window_active_nonblocking(app: &AppHandle) -> bool {
    app.get_webview_window("overlay").is_some()
        && app
            .try_state::<AppContext>()
            .map(|ctx| ctx.desktop_mode_atomic.load(Ordering::Acquire) == DESKTOP_MODE_OVERLAY)
            .unwrap_or(false)
}

fn emit_to_main_and_active_overlay<S: Serialize + Clone>(
    app: &AppHandle,
    event: &str,
    payload: S,
) {
    let _ = app.emit_to("main", event, payload.clone());
    if is_overlay_window_active_nonblocking(app) {
        let _ = app.emit_to("overlay", event, payload);
    }
}

fn emit_shiny_sighting(app: &AppHandle, ev: &ShinySightingEvent) {
    emit_to_main_and_active_overlay(app, "shiny-sighting-updated", ev);
}

#[tauri::command]
fn set_shiny_radar_enabled(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    enabled: bool,
) -> Result<bool, String> {
    let json = serde_json::to_string(&enabled).map_err(|e| e.to_string())?;
    ctx.store
        .set_setting("shiny_radar_enabled", &json)
        .map_err(|e| e.to_string())?;
    let next = ctx.engine.set_shiny_radar_enabled(enabled);
    for ev in ctx.engine.drain_shiny_events() {
        emit_shiny_sighting(&app, &ev);
    }
    let snapshot = {
        let mut guard = ctx.overlay_payload.lock();
        guard.shiny_radar_enabled = next;
        if !next {
            guard.active_shiny = None;
        }
        guard.clone()
    };
    if is_overlay_window_active(&app, &ctx) {
        let _ = app.emit_to("overlay", "overlay-hud-update", &snapshot);
    }
    Ok(next)
}

#[tauri::command]
fn get_shiny_radar_state(ctx: State<'_, AppContext>) -> Result<ShinyRadarState, String> {
    Ok(ctx.engine.shiny_radar_state())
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
    if ctx.engine.automation_running.load(Ordering::SeqCst) {
        return Err("已有自动化任务正在运行，请先停止或等待完成。".into());
    }
    let engine = ctx.engine.clone();
    std::thread::spawn(move || {
        let app_clone = app.clone();
        let _ = engine.run_read_account_info(move |ev: AutomationProgressEvent| {
            let _ = app_clone.emit_to("main", "automation-progress", ev);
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
    if ctx.engine.automation_running.load(Ordering::SeqCst) {
        return Err("已有自动化任务正在运行，请先停止或等待完成。".into());
    }
    let engine = ctx.engine.clone();
    std::thread::spawn(move || {
        let app_clone = app.clone();
        let _ = engine.run_catalog_scan(supplement_run_id, move |ev: AutomationProgressEvent| {
            let _ = app_clone.emit_to("main", "automation-progress", ev);
        });
    });
    Ok(())
}

#[tauri::command]
fn stop_automation(ctx: State<'_, AppContext>) {
    ctx.engine.stop_automation();
}

fn resolve_l_frame_target_scale(
    app: &AppHandle,
    main_win: &tauri::WebviewWindow,
    ctx: &AppContext,
    explicit_outer: Option<starbond_win32::Rect>,
) -> f64 {
    let fallback = main_win.scale_factor().unwrap_or(1.0).clamp(0.5, 4.0);
    if explicit_outer.is_some() {
        return fallback;
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(wa) = ctx
            .engine
            .game_hwnd()
            .and_then(starbond_win32::work_area_for_hwnd)
        {
            let available: Vec<(starbond_win32::Rect, f64)> = main_win
                .available_monitors()
                .or_else(|_| app.available_monitors())
                .unwrap_or_default()
                .iter()
                .map(monitor_work_area_and_scale)
                .collect();
            return overlay_window::pick_monitor_scale_for_rect(wa, &available, fallback)
                .clamp(0.5, 4.0);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (app, ctx);
    fallback
}

fn apply_l_frame_dock(
    app: &AppHandle,
    ctx: &AppContext,
    explicit_outer: Option<starbond_win32::Rect>,
) -> Result<DockLayoutState, String> {
    let main_win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    if explicit_outer.is_none() && ctx.engine.game_hwnd().is_none() {
        let _ = ctx.engine.connect_game()?;
    }
    let target_scale = resolve_l_frame_target_scale(app, &main_win, ctx, explicit_outer);
    let min_left_phys = (410.0 * target_scale.max(1.0)).round() as i32;
    let min_top_phys = (244.0 * target_scale.max(1.0)).round() as i32;

    let layout = ctx
        .engine
        .dock_l_frame_game(explicit_outer, min_left_phys, min_top_phys)?;

    let final_scale = {
        let _repos = AtomicFlagGuard::new(&ctx.repositioning);
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = main_win.hwnd() {
            let _ = ctx.engine.move_companion_to_game_desktop(hwnd.0 as isize);
        }
        let _ = main_win.set_always_on_top(false);
        if explicit_outer.is_none() {
            if main_win.is_minimized().unwrap_or(false) {
                let _ = main_win.unminimize();
            }
            let _ = main_win.unmaximize();
            let before_scale = main_win.scale_factor().unwrap_or(target_scale);
            let target_w = layout.companion_outer.width.max(min_left_phys) as u32;
            let target_h = layout.companion_outer.height.max(min_top_phys) as u32;
            let _ = main_win.set_position(PhysicalPosition::new(
                layout.companion_outer.x,
                layout.companion_outer.y,
            ));
            let _ = main_win.set_size(PhysicalSize::new(target_w, target_h));
            let after_scale = main_win.scale_factor().unwrap_or(target_scale);
            if (after_scale - before_scale).abs() > 0.01 {
                let _ = main_win.set_position(PhysicalPosition::new(
                    layout.companion_outer.x,
                    layout.companion_outer.y,
                ));
                let _ = main_win.set_size(PhysicalSize::new(target_w, target_h));
            }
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
        main_win
            .scale_factor()
            .unwrap_or(target_scale)
            .clamp(0.5, 4.0)
    };

    let dock_state = DockLayoutState {
        docked: true,
        left_width: (layout.left_width as f64 / final_scale).round(),
        top_height: (layout.top_height as f64 / final_scale).round(),
        game_width: (layout.game_outer.width as f64 / final_scale).round(),
        game_height: (layout.game_outer.height as f64 / final_scale).round(),
    };
    *ctx.dock_layout.lock() = dock_state;
    ctx.last_redock_ms
        .store(current_unix_ms(), Ordering::Relaxed);
    let _ = app.emit_to("main", "dock-layout-changed", dock_state);
    Ok(dock_state)
}

fn monitor_work_area_and_scale(m: &tauri::Monitor) -> (starbond_win32::Rect, f64) {
    let scale = overlay_window::sanitize_scale_factor(m.scale_factor());
    let wa = m.work_area();
    if wa.size.width > 0 && wa.size.height > 0 {
        return (
            starbond_win32::Rect {
                x: wa.position.x,
                y: wa.position.y,
                width: wa.size.width as i32,
                height: wa.size.height as i32,
            },
            scale,
        );
    }
    let pos = m.position();
    let size = m.size();
    let taskbar_h = (48.0 * scale).round() as i32;
    let h = (size.height as i32 - taskbar_h).max(480);
    (
        starbond_win32::Rect {
            x: pos.x,
            y: pos.y,
            width: size.width as i32,
            height: h,
        },
        scale,
    )
}

fn resolve_overlay_work_area(
    ov: &tauri::WebviewWindow,
    main_win: &tauri::WebviewWindow,
    saved_pos: Option<overlay_window::OverlayPosition>,
) -> (starbond_win32::Rect, f64) {
    let default_monitor = main_win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| ov.current_monitor().ok().flatten())
        .or_else(|| main_win.primary_monitor().ok().flatten());

    let (fallback_rect, fallback_scale) = default_monitor
        .as_ref()
        .map(monitor_work_area_and_scale)
        .unwrap_or_else(|| {
            let scale = overlay_window::sanitize_scale_factor(
                main_win
                    .scale_factor()
                    .or_else(|_| ov.scale_factor())
                    .unwrap_or(1.0),
            );
            (
                starbond_win32::Rect {
                    x: 0,
                    y: 0,
                    width: 1920,
                    height: 1040,
                },
                scale,
            )
        });

    let available: Vec<(starbond_win32::Rect, f64)> = main_win
        .available_monitors()
        .or_else(|_| ov.available_monitors())
        .unwrap_or_default()
        .iter()
        .map(monitor_work_area_and_scale)
        .collect();
    let monitor_rects: Vec<starbond_win32::Rect> = available.iter().map(|(r, _)| *r).collect();
    let target_rect =
        overlay_window::pick_monitor_work_area(saved_pos, &monitor_rects, fallback_rect);
    let target_scale = available
        .iter()
        .find(|(r, _)| *r == target_rect)
        .map(|(_, s)| *s)
        .unwrap_or(fallback_scale);

    (target_rect, target_scale)
}

fn position_overlay_window_atomic(
    ov: &tauri::WebviewWindow,
    x: i32,
    y: i32,
    phys_w: i32,
    phys_h: i32,
) {
    let before_scale = ov.scale_factor().unwrap_or(1.0);
    let target = starbond_win32::Rect {
        x,
        y,
        width: phys_w.max(1),
        height: phys_h.max(1),
    };
    #[cfg(target_os = "windows")]
    {
        if let Ok(hwnd) = ov.hwnd() {
            let h = hwnd.0 as isize;
            if starbond_win32::set_window_bounds_noactivate(h, target) {
                // Re-apply once if crossing mixed-DPI monitors caused WM_DPICHANGED
                // to rescale the window to Windows' suggested rect.
                let after_scale = ov.scale_factor().unwrap_or(before_scale);
                if (after_scale - before_scale).abs() > 0.01 {
                    let _ = starbond_win32::set_window_bounds_noactivate(h, target);
                }
                return;
            }
        }
    }
    let _ = ov.set_position(PhysicalPosition::new(x, y));
    let _ = ov.set_size(PhysicalSize::new(phys_w.max(1) as u32, phys_h.max(1) as u32));
    let after_scale = ov.scale_factor().unwrap_or(before_scale);
    if (after_scale - before_scale).abs() > 0.01 {
        let _ = ov.set_position(PhysicalPosition::new(x, y));
        let _ = ov.set_size(PhysicalSize::new(phys_w.max(1) as u32, phys_h.max(1) as u32));
    }
}

fn ensure_overlay_window(
    app: &AppHandle,
    ctx: &AppContext,
) -> Result<tauri::WebviewWindow, String> {
    if let Some(existing) = app.get_webview_window("overlay") {
        return Ok(existing);
    }
    let ov_cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "overlay")
        .cloned()
        .ok_or_else(|| "悬浮窗配置缺失（overlay），已保持当前窗口模式。".to_string())?;
    let active_wv2_dir = ctx.webview2_data_dir.lock().clone();
    append_startup_log(&format!(
        "Lazily creating overlay window (wv2_dir={})",
        active_wv2_dir.display()
    ));
    match build_window_with_data_dir(app, &ov_cfg, &active_wv2_dir) {
        Ok(win) => {
            append_startup_log(&format!(
                "overlay window created OK (wv2_dir={})",
                active_wv2_dir.display()
            ));
            Ok(win)
        }
        Err(first_err) => {
            append_startup_log(&format!(
                "WARNING: overlay window creation failed with wv2_dir ({}): {first_err:?}",
                active_wv2_dir.display()
            ));
            if let Some(partial) = app.get_webview_window("overlay") {
                let _ = partial.destroy();
            }
            let fallback_wv2_dir = select_webview2_data_dir(&ctx.data_dir, ctx.app_elevated);
            if fallback_wv2_dir != active_wv2_dir {
                append_startup_log(&format!(
                    "Retrying overlay window build with fallback wv2_dir={}",
                    fallback_wv2_dir.display()
                ));
                if let Ok(win) = build_window_with_data_dir(app, &ov_cfg, &fallback_wv2_dir) {
                    append_startup_log(&format!(
                        "overlay window recovered OK (wv2_dir={})",
                        fallback_wv2_dir.display()
                    ));
                    return Ok(win);
                }
            }
            Err("悬浮窗组件在当前系统环境下未就绪，已保持当前窗口模式。".into())
        }
    }
}

fn prepare_overlay_payload_on_enter(
    payload: &mut OverlayHudPayload,
    current_map_id: &str,
    active_shiny: Option<ShinySightingEvent>,
) -> (OverlayHudPayload, bool) {
    if payload.map_id.is_empty() || payload.map_id != current_map_id {
        let prev_zoom = payload.zoom;
        let prev_hotkey = payload.hotkey_label.clone();
        let prev_toggle_hotkey = payload.toggle_hotkey_label.clone();
        let prev_shiny_enabled = payload.shiny_radar_enabled;
        let prev_shiny_sound = payload.shiny_sound_enabled;
        *payload = OverlayHudPayload {
            interactive: true,
            zoom: prev_zoom,
            hotkey_label: prev_hotkey,
            toggle_hotkey_label: prev_toggle_hotkey,
            shiny_radar_enabled: prev_shiny_enabled,
            shiny_sound_enabled: prev_shiny_sound,
            active_shiny,
            ..Default::default()
        };
        (payload.clone(), false)
    } else {
        payload.interactive = true;
        payload.active_shiny = active_shiny;
        (payload.clone(), true)
    }
}

fn set_desktop_mode_impl(
    app: &AppHandle,
    ctx: &AppContext,
    mode: DesktopMode,
) -> Result<DesktopMode, String> {
    let _mode_guard = ctx.mode_transition.lock();
    let main_win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    let overlay_win = app.get_webview_window("overlay");
    let mut overlay_active_shiny: Option<ShinySightingEvent> = None;

    match mode {
        DesktopMode::Standalone => {
            let _repos = AtomicFlagGuard::new(&ctx.repositioning);
            ctx.auto_nest_enabled.store(false, Ordering::SeqCst);
            ctx.pending_redock.store(false, Ordering::Relaxed);
            set_desktop_mode_state(ctx, DesktopMode::Standalone);
            ctx.overlay_interactive.store(false, Ordering::SeqCst);
            ctx.overlay_payload.lock().interactive = false;
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = main_win.hwnd() {
                starbond_win32::clear_window_cutout(hwnd.0 as isize);
            }
            ctx.engine.restore_game_window();
            ctx.minimize_link.lock().reset(false);
            if let Some(ov) = overlay_win {
                let _ = ov.set_ignore_cursor_events(true);
                let _ = ov.hide();
            }
            let _ = main_win.set_always_on_top(false);
            if main_win.is_minimized().unwrap_or(false) {
                let _ = main_win.unminimize();
            }
            let _ = main_win.show();
            let _ = main_win.set_focus();
            let undocked = DockLayoutState::default();
            *ctx.dock_layout.lock() = undocked;
            let _ = app.emit_to("main", "dock-layout-changed", undocked);
        }
        DesktopMode::Overlay => {
            // Create the overlay WebView2 window lazily on first transition into Overlay mode
            // BEFORE mutating current desktop state so failures leave Standalone/SnapDock intact.
            let ov = match overlay_win {
                Some(existing) => existing,
                None => ensure_overlay_window(app, ctx)?,
            };
            let _repos = AtomicFlagGuard::new(&ctx.repositioning);
            ctx.auto_nest_enabled.store(false, Ordering::SeqCst);
            ctx.pending_redock.store(false, Ordering::Relaxed);
            set_desktop_mode_state(ctx, DesktopMode::Overlay);
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = main_win.hwnd() {
                starbond_win32::clear_window_cutout(hwnd.0 as isize);
            }
            ctx.engine.restore_game_window();
            ctx.minimize_link.lock().reset(false);
            ctx.overlay_interactive.store(true, Ordering::SeqCst);
            {
                let saved_pos = overlay_window::parse_saved_overlay_position(
                    ctx.store
                        .get_setting("overlay_position")
                        .ok()
                        .flatten()
                        .as_deref(),
                );
                let (work_area, target_scale) =
                    resolve_overlay_work_area(&ov, &main_win, saved_pos);
                let (phys_w, phys_h) = overlay_window::physical_overlay_size(target_scale);
                let pos = overlay_window::resolve_overlay_position_scaled(
                    saved_pos,
                    work_area,
                    phys_w,
                    phys_h,
                    target_scale,
                );
                {
                    let _ov_repos = AtomicFlagGuard::new(&ctx.overlay_repositioning);
                    position_overlay_window_atomic(&ov, pos.x, pos.y, phys_w, phys_h);
                }
                *ctx.last_saved_overlay_pos.lock() = Some(pos);
                let _ = ov.set_ignore_cursor_events(false);
                let _ = ov.set_always_on_top(true);
                let _ = ov.show();
            }
            let current_map_id = ctx.engine.selected_map_id();
            overlay_active_shiny = ctx
                .engine
                .shiny_radar_state()
                .active_sighting
                .map(|mut ev| {
                    ev.is_new_alert = false;
                    ev
                });
            let (snapshot, push_to_overlay) = {
                let mut guard = ctx.overlay_payload.lock();
                prepare_overlay_payload_on_enter(
                    &mut guard,
                    &current_map_id,
                    overlay_active_shiny.clone(),
                )
            };
            let _ = app.emit_to("main", "overlay-hud-update", &snapshot);
            if push_to_overlay && is_overlay_window_active_nonblocking(app) {
                let _ = app.emit_to("overlay", "overlay-hud-update", &snapshot);
            }
            let _ = main_win.set_always_on_top(true);
            let _ = main_win.hide();
            let undocked = DockLayoutState::default();
            *ctx.dock_layout.lock() = undocked;
            let _ = app.emit_to("main", "dock-layout-changed", undocked);
        }
        DesktopMode::SnapDock => {
            // Validate and dock FIRST so a failed dock (e.g. game not running or screen too small)
            // leaves an active Overlay / Standalone mode completely untouched (atomic transition).
            let _ = apply_l_frame_dock(app, ctx, None)?;
            ctx.auto_nest_enabled.store(true, Ordering::SeqCst);
            let was_interactive = ctx.overlay_interactive.swap(false, Ordering::SeqCst);
            let snapshot = {
                let mut guard = ctx.overlay_payload.lock();
                guard.interactive = false;
                guard.clone()
            };
            if was_interactive {
                let _ = app.emit_to("main", "overlay-hud-update", snapshot);
            }
            if let Some(ov) = overlay_win {
                let _ = ov.set_ignore_cursor_events(true);
                let _ = ov.hide();
            }
            set_desktop_mode_state(ctx, DesktopMode::SnapDock);
        }
    }

    let _ = app.emit("desktop-mode-changed", mode);
    if let Some(ev) = overlay_active_shiny {
        let _ = app.emit_to("overlay", "shiny-sighting-updated", &ev);
    }
    Ok(mode)
}

#[tauri::command]
async fn set_desktop_mode(
    app: AppHandle,
    mode: DesktopMode,
) -> Result<DesktopMode, String> {
    // Run off the Win32 Main UI Thread so locking `ctx.mode_transition` can never ABBA-deadlock
    // with the 160ms guardian thread while it calls Tauri window getters / SetWindowRgn.
    tauri::async_runtime::spawn_blocking(move || {
        let Some(ctx) = app.try_state::<AppContext>() else {
            return Err("应用状态尚未就绪，请稍后重试。".into());
        };
        set_desktop_mode_impl(&app, &ctx, mode)
    })
    .await
    .map_err(|e| format!("切换窗口模式任务异常: {e}"))?
}

#[tauri::command]
fn sync_overlay_hud(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    payload: OverlayHudPayload,
) -> Result<(), String> {
    let interactive = ctx.overlay_interactive.load(Ordering::SeqCst);
    let merged = {
        let mut guard = ctx.overlay_payload.lock();
        let next = overlay_window::merge_synced_payload(payload, interactive, guard.zoom);
        *guard = next.clone();
        next
    };
    if is_overlay_window_active(&app, &ctx) {
        let _ = app.emit_to("overlay", "overlay-hud-update", &merged);
    }
    Ok(())
}

#[tauri::command]
fn get_overlay_hud(ctx: State<'_, AppContext>) -> OverlayHudPayload {
    ctx.overlay_payload.lock().clone()
}

#[tauri::command]
fn set_overlay_interactive(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    interactive: bool,
) -> Result<bool, String> {
    if let Some(ov) = app.get_webview_window("overlay") {
        ov.set_ignore_cursor_events(!interactive)
            .map_err(|e| format!("切换悬浮窗交互模式失败: {e}"))?;
        if interactive {
            let _ = ov.set_always_on_top(true);
            if *ctx.desktop_mode.lock() == DesktopMode::Overlay {
                let _ = ov.show();
            }
        }
    }
    ctx.overlay_interactive.store(interactive, Ordering::SeqCst);
    let snapshot = {
        let mut guard = ctx.overlay_payload.lock();
        guard.interactive = interactive;
        guard.clone()
    };
    emit_to_main_and_active_overlay(&app, "overlay-hud-update", snapshot);
    Ok(interactive)
}

#[tauri::command]
fn set_overlay_zoom(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    zoom: f64,
) -> Result<f64, String> {
    let clamped = overlay_window::clamp_overlay_zoom(zoom);
    let json = serde_json::to_string(&clamped).map_err(|e| e.to_string())?;
    ctx.store
        .set_setting("overlay_zoom", &json)
        .map_err(|e| e.to_string())?;
    let snapshot = {
        let mut guard = ctx.overlay_payload.lock();
        guard.zoom = clamped;
        guard.clone()
    };
    emit_to_main_and_active_overlay(&app, "overlay-hud-update", snapshot);
    Ok(clamped)
}

#[tauri::command]
fn dispatch_overlay_action(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    action: OverlayAction,
) -> Result<(), String> {
    match action {
        OverlayAction::ToggleMainWindow => {
            let _ = toggle_main_window_visibility_impl(&app)?;
            Ok(())
        }
        OverlayAction::StopAutomation => {
            // Stop directly in Rust without waiting on a hidden/throttled main WebView2,
            // while still forwarding the event so frontend UI status updates cleanly.
            ctx.engine.stop_automation();
            let _ = app.emit_to("main", "overlay-action", OverlayAction::StopAutomation);
            Ok(())
        }
        OverlayAction::StartCatalogScan | OverlayAction::StartReadAccount => {
            #[cfg(target_os = "windows")]
            if let Some(gh) = ctx.engine.game_hwnd() {
                starbond_win32::bring_window_to_foreground(gh);
            }
            #[cfg(not(target_os = "windows"))]
            let _ = &ctx;
            app.emit_to("main", "overlay-action", action)
                .map_err(|e| format!("派发悬浮窗操作失败: {e}"))?;
            Ok(())
        }
        other => {
            app.emit_to("main", "overlay-action", other)
                .map_err(|e| format!("派发悬浮窗操作失败: {e}"))?;
            Ok(())
        }
    }
}

#[tauri::command]
fn get_live_diagnostics(
    app: AppHandle,
    ctx: State<'_, AppContext>,
) -> LiveDiagnosticsSnapshot {
    collect_live_diagnostics(&app, &ctx)
}

#[tauri::command]
fn get_elevation_status() -> starbond_win32::ElevationStatus {
    starbond_win32::check_elevation_status("AzurPromilia")
}

#[tauri::command]
fn relaunch_as_admin(app: AppHandle, ctx: State<'_, AppContext>) -> Result<(), String> {
    if ctx.app_elevated {
        return Ok(());
    }
    starbond_win32::relaunch_as_administrator()?;
    #[cfg(target_os = "windows")]
    if let Some(main_win) = app.get_webview_window("main") {
        if let Ok(hwnd) = main_win.hwnd() {
            starbond_win32::clear_window_cutout(hwnd.0 as isize);
        }
    }
    ctx.engine.restore_game_window();
    // Release existing WebView2 controllers promptly so the elevated instance does not
    // contend on the shared EBWebView user data folder during UAC handoff.
    if let Some(overlay_win) = app.get_webview_window("overlay") {
        let _ = overlay_win.destroy();
    }
    let exit_app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(40));
        exit_app.exit(0);
    });
    Ok(())
}

fn export_progress_backup_to_file(
    store: &AtlasStore,
    active_account_hash: &str,
    file_path: &str,
) -> Result<starbond_storage::BackupExportSummary, String> {
    let backup = store
        .export_progress_backup(active_account_hash)
        .map_err(|e| format!("导出进度备份失败: {e}"))?;
    let json = serde_json::to_vec_pretty(&backup)
        .map_err(|e| format!("序列化备份 JSON 失败: {e}"))?;
    let dest = PathBuf::from(file_path);
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建备份目录失败: {e}"))?;
        }
    }
    let tmp = dest.with_extension(format!("tmp.{}", uuid::Uuid::new_v4().simple()));
    if std::fs::write(&tmp, &json).is_ok() {
        if std::fs::rename(&tmp, &dest).is_err() {
            std::fs::write(&dest, &json).map_err(|e| format!("写入备份文件失败: {e}"))?;
            let _ = std::fs::remove_file(&tmp);
        }
    } else {
        std::fs::write(&dest, &json).map_err(|e| format!("写入备份文件失败: {e}"))?;
    }
    Ok(starbond_storage::BackupExportSummary {
        file_path: file_path.to_string(),
        accounts_count: backup.accounts.len(),
        points_count: backup.point_progress.len(),
        chipos_count: backup.chipo_progress.len(),
        scan_runs_count: backup.scan_runs.len(),
    })
}

fn parse_progress_backup_text(text: &str) -> Result<starbond_storage::ProgressBackupFile, String> {
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if val.get("schemaVersion").and_then(|v| v.as_str())
            == Some("azpr-public-map-progress/1")
        {
            return Err(
                "检测到这是 Wiki 官方地图进度文件，请前往「探索」页使用「导入 Wiki」功能导入。"
                    .into(),
            );
        }
    }
    serde_json::from_str(trimmed)
        .map_err(|e| format!("备份文件 JSON 格式无效，请确认选择的是星原探索地图备份文件: {e}"))
}

fn import_progress_backup_from_file(
    store: &AtlasStore,
    file_path: &str,
) -> Result<starbond_storage::BackupRestoreSummary, String> {
    let text =
        std::fs::read_to_string(file_path).map_err(|e| format!("读取备份文件失败: {e}"))?;
    let backup = parse_progress_backup_text(&text)?;
    store
        .import_progress_backup(&backup)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_progress_backup(
    ctx: State<'_, AppContext>,
    file_path: String,
) -> Result<starbond_storage::BackupExportSummary, String> {
    let (acc_hash, _) = ctx.engine.active_account();
    export_progress_backup_to_file(&ctx.store, &acc_hash, &file_path)
}

#[tauri::command]
fn import_progress_backup(
    app: AppHandle,
    ctx: State<'_, AppContext>,
    file_path: String,
) -> Result<starbond_storage::BackupRestoreSummary, String> {
    let summary = import_progress_backup_from_file(&ctx.store, &file_path)?;
    ctx.engine.reset_runtime_progress_caches(true);

    // Sync restored hotkeys & overlay_zoom immediately to the global hotkey worker, engine & HUD payload
    let restored_hotkeys = hotkeys::load_bindings_from_store(&ctx.store);
    ctx.engine.set_stop_hotkey(&restored_hotkeys.stop_hotkey);
    let restored_zoom = overlay_window::parse_saved_overlay_zoom(
        ctx.store
            .get_setting("overlay_zoom")
            .ok()
            .flatten()
            .as_deref(),
    );
    *ctx.last_saved_overlay_pos.lock() = overlay_window::parse_saved_overlay_position(
        ctx.store
            .get_setting("overlay_position")
            .ok()
            .flatten()
            .as_deref(),
    );
    let restored_shiny_radar = parse_saved_bool_setting(
        ctx.store
            .get_setting("shiny_radar_enabled")
            .ok()
            .flatten()
            .as_deref(),
        true,
    );
    ctx.engine.set_shiny_radar_enabled(restored_shiny_radar);
    for ev in ctx.engine.drain_shiny_events() {
        emit_shiny_sighting(&app, &ev);
    }
    let snapshot = {
        let mut guard = ctx.overlay_payload.lock();
        guard.hotkey_label = restored_hotkeys.guide_hotkey.clone();
        guard.toggle_hotkey_label = restored_hotkeys.toggle_hotkey.clone();
        guard.zoom = restored_zoom;
        guard.shiny_radar_enabled = restored_shiny_radar;
        if !restored_shiny_radar {
            guard.active_shiny = None;
        }
        guard.clone()
    };
    emit_to_main_and_active_overlay(&app, "overlay-hud-update", snapshot);
    if let Some(tx) = ctx.hotkey_tx.lock().as_ref() {
        let _ = tx.send(HotkeyCommand::Update(restored_hotkeys));
    }

    Ok(summary)
}

#[tauri::command]
fn reset_progress(
    ctx: State<'_, AppContext>,
    scope: starbond_storage::ResetProgressScope,
) -> Result<starbond_storage::ResetProgressSummary, String> {
    let summary = ctx
        .store
        .reset_progress(scope)
        .map_err(|e| format!("重置进度失败: {e}"))?;
    ctx.engine.reset_runtime_progress_caches(false);
    *ctx.last_saved_overlay_pos.lock() = overlay_window::parse_saved_overlay_position(
        ctx.store
            .get_setting("overlay_position")
            .ok()
            .flatten()
            .as_deref(),
    );
    Ok(summary)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MainWindowToggleAction {
    ShowAndFocus,
    Hide,
    Minimize,
}

fn decide_main_window_toggle(
    desktop_mode: DesktopMode,
    visible: bool,
    minimized: bool,
    focused: bool,
) -> MainWindowToggleAction {
    match desktop_mode {
        DesktopMode::Overlay => {
            if !visible || minimized {
                MainWindowToggleAction::ShowAndFocus
            } else {
                MainWindowToggleAction::Hide
            }
        }
        DesktopMode::Standalone | DesktopMode::SnapDock => {
            if visible && !minimized && focused {
                MainWindowToggleAction::Minimize
            } else {
                MainWindowToggleAction::ShowAndFocus
            }
        }
    }
}

fn toggle_main_window_visibility_impl(app: &AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    let visible = win.is_visible().unwrap_or(true);
    let minimized = win.is_minimized().unwrap_or(false);
    let focused = win.is_focused().unwrap_or(false);
    let desktop_mode = app
        .try_state::<AppContext>()
        .map(|ctx| *ctx.desktop_mode.lock())
        .unwrap_or(DesktopMode::Standalone);

    match decide_main_window_toggle(desktop_mode, visible, minimized, focused) {
        MainWindowToggleAction::ShowAndFocus => {
            if minimized {
                let _ = win.unminimize();
            }
            let _ = win.show();
            let _ = win.set_focus();
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = win.hwnd() {
                starbond_win32::bring_window_to_foreground(hwnd.0 as isize);
            }
            Ok(true)
        }
        MainWindowToggleAction::Hide => {
            let _ = win.hide();
            Ok(false)
        }
        MainWindowToggleAction::Minimize => {
            let _ = win.minimize();
            Ok(false)
        }
    }
}

#[tauri::command]
fn toggle_main_window_visibility(app: AppHandle) -> Result<bool, String> {
    toggle_main_window_visibility_impl(&app)
}

fn is_valid_image_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 12 {
        return false;
    }
    // PNG: \x89PNG
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return true;
    }
    // JPEG: \xFF\xD8\xFF
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return true;
    }
    // WebP: RIFF....WEBP
    if &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return true;
    }
    false
}

fn is_valid_cached_tile_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if meta.len() <= 100 {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut header = [0u8; 12];
    use std::io::Read;
    f.read_exact(&mut header).is_ok() && is_valid_image_magic(&header)
}

fn persist_remote_tile_atomic(cache_path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    if bytes.len() <= 100 || !is_valid_image_magic(bytes) {
        return Err("远程瓦片不是有效的图片数据（PNG/JPEG/WebP）".into());
    }
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建瓦片缓存目录失败: {e}"))?;
    }
    let tmp = unique_temp_path(cache_path);
    std::fs::write(&tmp, bytes).map_err(|e| format!("写入瓦片临时文件失败: {e}"))?;
    match std::fs::rename(&tmp, cache_path) {
        Ok(()) => Ok(cache_path.to_path_buf()),
        Err(rename_err) => {
            let _ = std::fs::remove_file(&tmp);
            if is_valid_cached_tile_file(cache_path) {
                Ok(cache_path.to_path_buf())
            } else {
                Err(format!("保存瓦片缓存失败: {rename_err}"))
            }
        }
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
    if cache_path.exists() {
        if is_valid_cached_tile_file(&cache_path) {
            return Ok(cache_path.to_string_lossy().to_string());
        }
        let _ = std::fs::remove_file(&cache_path);
    }
    let url = template
        .replace("{z}", &z.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string());

    let Some(ref http_client) = ctx.http_client else {
        return Err("网络客户端初始化失败，远程瓦片暂不可用（离线地图不受影响）。".into());
    };

    let mut last_err = String::from("网络请求失败");
    for attempt in 0..3u32 {
        if attempt > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(250 * attempt as u64)).await;
        }
        match http_client.get(&url).send().await {
            Ok(resp) => {
                let code = resp.status().as_u16();
                if resp.status().is_success() {
                    match resp.bytes().await {
                        Ok(bytes) if bytes.len() > 100 && is_valid_image_magic(&bytes) => {
                            let saved = persist_remote_tile_atomic(&cache_path, &bytes)?;
                            return Ok(saved.to_string_lossy().to_string());
                        }
                        Ok(bytes) if bytes.len() <= 100 => last_err = "瓦片内容为空".into(),
                        Ok(_) => last_err = "远程瓦片返回非图片内容".into(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct BundledWebView2Installer {
    path: PathBuf,
    offline: bool,
}

fn find_bundled_fixed_webview2(base_dir: &Path) -> Option<PathBuf> {
    let direct_candidates = [
        base_dir.join("webview2"),
        base_dir.join("runtime").join("webview2"),
    ];
    for dir in direct_candidates {
        if dir.join("msedgewebview2.exe").is_file() {
            return Some(dir);
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let sub = entry.path();
                if sub.is_dir() && sub.join("msedgewebview2.exe").is_file() {
                    return Some(sub);
                }
            }
        }
    }
    None
}

fn find_bundled_webview2_installer(base_dir: &Path) -> Option<BundledWebView2Installer> {
    let candidates = [
        (
            base_dir
                .join("runtime")
                .join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe"),
            true,
        ),
        (
            base_dir.join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe"),
            true,
        ),
        (
            base_dir
                .join("runtime")
                .join("MicrosoftEdgeWebview2Setup.exe"),
            false,
        ),
        (base_dir.join("MicrosoftEdgeWebview2Setup.exe"), false),
    ];
    for (path, offline) in candidates {
        if path.is_file() {
            return Some(BundledWebView2Installer { path, offline });
        }
    }
    None
}

fn select_webview2_data_dir(data_dir: &Path, elevated: bool) -> PathBuf {
    if elevated {
        data_dir.join("wv2-admin")
    } else {
        data_dir.join("wv2-user")
    }
}

fn startup_log_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("com.starbond.atlas")
                .join("startup.log");
        }
    }
    std::env::temp_dir()
        .join("com.starbond.atlas")
        .join("startup.log")
}

fn append_startup_log(msg: &str) {
    eprintln!("[starbond] {msg}");
    let path = startup_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .and_then(|mut f| std::io::Write::write_all(&mut f, format!("{msg}\n").as_bytes()));
}

#[cfg(target_os = "windows")]
fn append_early_startup_log(msg: &str) {
    append_startup_log(msg);
}

thread_local! {
    static SUPPRESS_PANIC_DIALOG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct SuppressPanicDialogGuard(bool);

impl SuppressPanicDialogGuard {
    fn enter() -> Self {
        let prev = SUPPRESS_PANIC_DIALOG.with(|c| c.replace(true));
        Self(prev)
    }
}

impl Drop for SuppressPanicDialogGuard {
    fn drop(&mut self) {
        SUPPRESS_PANIC_DIALOG.with(|c| c.set(self.0));
    }
}

fn panic_payload_to_string(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

fn catch_worker_panic<T, F: FnOnce() -> T>(worker_name: &str, f: F) -> Option<T> {
    let _suppress = SuppressPanicDialogGuard::enter();
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(val) => Some(val),
        Err(payload) => {
            let detail = panic_payload_to_string(payload);
            append_startup_log(&format!(
                "Recovered panic in `{worker_name}` worker loop: {detail}"
            ));
            None
        }
    }
}

fn build_window_with_data_dir(
    handle: &AppHandle,
    cfg: &tauri::utils::config::WindowConfig,
    wv2_dir: &Path,
) -> tauri::Result<tauri::WebviewWindow> {
    let _ = std::fs::create_dir_all(wv2_dir);
    tauri::WebviewWindowBuilder::from_config(handle, cfg)?
        .data_directory(wv2_dir.to_path_buf())
        .build()
}

#[cfg(target_os = "windows")]
fn wait_for_webview2_ready(max_wait_ms: u64) -> Option<String> {
    let start = std::time::Instant::now();
    loop {
        if let Ok(ver) = tauri::webview_version() {
            return Some(ver);
        }
        if start.elapsed().as_millis() as u64 >= max_wait_ms {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

/// Pre-flight check before Tauri initializes WebView2:
/// 1. Auto-wires an optional portable Fixed Version runtime folder if present alongside the EXE.
/// 2. Checks whether WebView2 Runtime is available to the current Windows user account.
/// 3. If missing (or only installed under another account), offers one-click installation using
///    the bundled official Microsoft offline installer (`runtime\MicrosoftEdgeWebView2RuntimeInstallerX64.exe`)
///    and resumes startup seamlessly once installed.
#[cfg(target_os = "windows")]
fn ensure_webview2_runtime_ready() -> bool {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    if std::env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER").is_none() {
        if let Some(ref dir) = exe_dir {
            if let Some(fixed_dir) = find_bundled_fixed_webview2(dir) {
                append_early_startup_log(&format!(
                    "Using bundled Fixed Version WebView2 runtime: {}",
                    fixed_dir.display()
                ));
                // SAFETY: Called on main thread at startup before spawning any worker threads.
                unsafe {
                    std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &fixed_dir);
                }
            }
        }
    }

    if let Ok(ver) = tauri::webview_version() {
        append_early_startup_log(&format!("WebView2 runtime ready: {ver}"));
        return true;
    }

    append_early_startup_log("WebView2 runtime missing or unavailable for current account.");

    let Some(installer) = exe_dir
        .as_deref()
        .and_then(find_bundled_webview2_installer)
    else {
        let open_site = starbond_win32::show_message_box(
            "星原探索地图 · 缺少 WebView2 运行库",
            "检测到当前 Windows 账户缺少 Microsoft Edge WebView2 运行库，且未在程序目录下找到内置安装包（runtime\\MicrosoftEdgeWebView2RuntimeInstallerX64.exe）。\n\n请确认已完整解压压缩包（保留 runtime 文件夹），或点击「确定」打开微软官网下载安装后再启动程序。",
            true,
            true,
        );
        if open_site {
            starbond_win32::open_url_in_browser(
                "https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/#download-section",
            );
        }
        return false;
    };

    let mode_desc = if installer.offline {
        "微软官方完整离线安装包（无需联网）"
    } else {
        "微软官方引导安装程序（需联网下载）"
    };
    let prompt = format!(
        "检测到当前 Windows 账户缺少运行所需的 Microsoft Edge WebView2 运行库（未安装，或仅安装在其他 Windows 账户下）。\n\n本程序已内置{mode_desc}：\n{}\n\n点击「确定」将自动以管理员权限为所有账户安装（约需 15~30 秒），安装完成后将自动启动星原探索地图。",
        installer.path.display()
    );
    if !starbond_win32::show_message_box(
        "星原探索地图 · 缺少 WebView2 运行库",
        &prompt,
        true,
        false,
    ) {
        append_early_startup_log("User cancelled automatic WebView2 installation.");
        return false;
    }

    append_early_startup_log(&format!(
        "Launching bundled WebView2 installer (elevated): {}",
        installer.path.display()
    ));
    let mut run_result =
        starbond_win32::run_executable_and_wait(&installer.path, "/install", true);

    if matches!(run_result, starbond_win32::RunProcessResult::CancelledByUser) {
        let fallback_user = starbond_win32::show_message_box(
            "星原探索地图 · WebView2 安装方式",
            "已取消管理员授权。\n\n是否改为「仅当前账户」模式安装 WebView2 运行库？（无需管理员权限，点击「确定」继续安装）",
            true,
            false,
        );
        if !fallback_user {
            return false;
        }
        append_early_startup_log("Retrying WebView2 installer for current user (non-elevated).");
        run_result = starbond_win32::run_executable_and_wait(&installer.path, "/install", false);
    }

    match run_result {
        starbond_win32::RunProcessResult::Exited(code) => {
            append_early_startup_log(&format!("WebView2 installer exited with code {code}."));
        }
        starbond_win32::RunProcessResult::CancelledByUser => {
            append_early_startup_log("WebView2 installation cancelled by user.");
            return false;
        }
        starbond_win32::RunProcessResult::Failed(err) => {
            append_early_startup_log(&format!("WebView2 installer failed to start: {err}"));
            starbond_win32::show_message_box(
                "星原探索地图 · WebView2 安装失败",
                &format!(
                    "自动启动 WebView2 安装程序失败：{err}\n\n请手动右键以下文件并选择「以管理员身份运行」进行安装：\n{}",
                    installer.path.display()
                ),
                false,
                true,
            );
            return false;
        }
    }

    if let Some(ver) = wait_for_webview2_ready(6000) {
        append_early_startup_log(&format!("WebView2 runtime installed successfully: {ver}"));
        return true;
    }

    append_early_startup_log("WebView2 runtime still unavailable after installer exited.");
    starbond_win32::show_message_box(
        "星原探索地图 · WebView2 未就绪",
        &format!(
            "安装程序已结束，但当前账户仍未检测到可用的 WebView2 运行库。\n\n请手动右键以下文件并选择「以管理员身份运行」重新安装，完成后再启动星原探索地图：\n{}",
            installer.path.display()
        ),
        false,
        true,
    );
    false
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info")
        .try_init();

    // Capture any unexpected panic into %LOCALAPPDATA%\com.starbond.atlas\startup.log
    // and alert the user once on uncaught panics (with re-entrancy guard).
    static PANIC_DIALOG_SHOWN: AtomicBool = AtomicBool::new(false);
    std::panic::set_hook(Box::new(|info| {
        let full = format!("{info}");
        let log_path = startup_log_path();
        append_startup_log(&format!("PANIC [pid={}]: {full}", std::process::id()));
        if !SUPPRESS_PANIC_DIALOG.with(|c| c.get())
            && !PANIC_DIALOG_SHOWN.swap(true, Ordering::SeqCst)
        {
            let short_summary: String = full.chars().take(480).collect();
            starbond_win32::show_message_box(
                "星原探索地图 · 异常退出",
                &format!(
                    "程序遇到未预期的内部异常：\n{short_summary}\n\n完整崩溃日志已写入：\n{}",
                    log_path.display()
                ),
                false,
                true,
            );
        }
    }));

    // Wait cleanly for previous process during UAC relaunch handoff (--wait-pid <pid>)
    if let Some(wait_pid) = starbond_win32::parse_wait_pid_arg(std::env::args()) {
        append_startup_log(&format!(
            "Waiting up to 6000ms for previous process pid={wait_pid} to exit..."
        ));
        starbond_win32::wait_for_pid_exit(wait_pid, 6000);
    }

    // Enforce single-instance guard so overlapping instances never collide on WebView2 / SQLite
    let _single_instance_guard = match starbond_win32::SingleInstanceGuard::acquire() {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            let focused = starbond_win32::focus_existing_companion_window();
            let elevated = starbond_win32::check_elevation_status("AzurPromilia").app_elevated;
            if elevated {
                append_startup_log(
                    "Another instance is already running while launching elevated; informing user and exiting.",
                );
                starbond_win32::show_message_box(
                    "星原探索地图 · 已在运行中",
                    "检测到星原探索地图已在运行中（如在悬浮窗模式可按 Alt+M 呼出）。\n\n如需以管理员身份重新启动，请先完全退出正在运行的旧窗口后再打开。",
                    false,
                    false,
                );
                return;
            }
            if focused {
                append_startup_log(
                    "Another instance is already running; focused existing companion window and exiting.",
                );
                return;
            }
            append_startup_log(
                "Another instance is already running (could not focus existing window); informing user and exiting.",
            );
            starbond_win32::show_message_box(
                "星原探索地图 · 已在运行中",
                "检测到星原探索地图已在运行中（如在悬浮窗模式可按 Alt+M 呼出主窗口）。",
                false,
                false,
            );
            return;
        }
        Err(err) => {
            append_startup_log(&format!("SingleInstanceGuard acquire warning: {err}"));
            None
        }
    };

    #[cfg(target_os = "windows")]
    if !ensure_webview2_runtime_ready() {
        return;
    }

    let run_result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle();
            let data_dir = handle
                .path()
                .app_local_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("com.starbond.atlas"));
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
            if !assets_dir.join("maps").join("catalog.json").is_file() {
                log(&format!(
                    "ERROR: offline assets missing catalog.json under {}",
                    assets_dir.display()
                ));
                starbond_win32::show_message_box(
                    "星原探索地图 · 缺少离线地图资产",
                    "未找到离线地图资产目录 assets-3217420。\n\n请先将整个压缩包完整解压到普通文件夹（不要直接在压缩软件预览中双击 .exe），确保星原探索地图.exe 与 assets-3217420 文件夹在同一目录下后重新运行。",
                    false,
                    true,
                );
                handle.exit(1);
                return Ok(());
            }

            let _ = handle
                .asset_protocol_scope()
                .allow_directory(&assets_dir, true);
            let _ = handle
                .asset_protocol_scope()
                .allow_directory(&data_dir, true);

            let assets = match AssetRepository::load(assets_dir.clone()) {
                Ok(repo) => {
                    log("assets loaded OK");
                    Arc::new(repo)
                }
                Err(e) => {
                    log(&format!("AssetRepository::load failed: {e:#}"));
                    starbond_win32::show_message_box(
                        "星原探索地图 · 离线资产加载失败",
                        &format!(
                            "加载离线地图资产失败：{e}\n\n资产目录：{}\n请重新完整解压发布压缩包，确保 assets-3217420 目录文件完整无损坏。\n详细日志：{}",
                            assets_dir.display(),
                            log_path.display()
                        ),
                        false,
                        true,
                    );
                    handle.exit(1);
                    return Ok(());
                }
            };

            let db_path = data_dir.join("atlas.db");
            let store = match AtlasStore::open(&db_path) {
                Ok(st) => {
                    log("store opened OK");
                    Arc::new(st)
                }
                Err(e) => {
                    log(&format!("AtlasStore::open failed: {e:#}"));
                    starbond_win32::show_message_box(
                        "星原探索地图 · 本地数据库打开失败",
                        &format!(
                            "无法打开本地进度数据库：{e}\n\n数据库路径：{}\n请确认没有其他进程占用该文件，且当前账户对该目录具有读写权限。\n详细日志：{}",
                            db_path.display(),
                            log_path.display()
                        ),
                        false,
                        true,
                    );
                    handle.exit(1);
                    return Ok(());
                }
            };

            let _ = store.ensure_account(LOCAL_ACCOUNT_HASH);
            let engine = Arc::new(TrackerEngine::new(assets.clone(), store.clone()));

            let http_client = match reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .pool_max_idle_per_host(8)
                .user_agent(concat!("StarbondAtlas/", env!("CARGO_PKG_VERSION")))
                .build()
            {
                Ok(client) => Some(client),
                Err(e) => {
                    log(&format!(
                        "WARNING: reqwest::Client build failed (remote tiles disabled): {e}"
                    ));
                    None
                }
            };

            let saved_hotkeys = hotkeys::load_bindings_from_store(&store);
            engine.set_stop_hotkey(&saved_hotkeys.stop_hotkey);
            let saved_overlay_zoom = overlay_window::parse_saved_overlay_zoom(
                store.get_setting("overlay_zoom").ok().flatten().as_deref(),
            );
            let saved_overlay_pos = overlay_window::parse_saved_overlay_position(
                store
                    .get_setting("overlay_position")
                    .ok()
                    .flatten()
                    .as_deref(),
            );
            let saved_shiny_radar_enabled = parse_saved_bool_setting(
                store
                    .get_setting("shiny_radar_enabled")
                    .ok()
                    .flatten()
                    .as_deref(),
                true,
            );
            engine.set_shiny_radar_enabled(saved_shiny_radar_enabled);
            let _ = engine.drain_shiny_events();

            let (hotkey_tx, hotkey_rx) = std::sync::mpsc::channel::<HotkeyCommand>();
            let hotkey_recording = Arc::new(AtomicBool::new(false));

            // Query process elevation ONCE at startup (a process's token elevation never changes)
            // and derive the elevation-isolated WebView2 profile (`wv2-admin` vs `wv2-user`).
            let is_elevated = starbond_win32::check_elevation_status("AzurPromilia").app_elevated;
            let primary_wv2_dir = select_webview2_data_dir(&data_dir, is_elevated);

            // Manage AppContext BEFORE creating or showing any webview windows so early
            // frontend IPC calls can never race unmanaged state.
            app.manage(AppContext {
                assets,
                store,
                engine: engine.clone(),
                http_client,
                data_dir: data_dir.clone(),
                app_elevated: is_elevated,
                webview2_data_dir: Mutex::new(primary_wv2_dir.clone()),
                mode_transition: Mutex::new(()),
                desktop_mode: Mutex::new(DesktopMode::Standalone),
                desktop_mode_atomic: AtomicU8::new(desktop_mode_to_u8(DesktopMode::Standalone)),
                dock_layout: Mutex::new(DockLayoutState::default()),
                auto_nest_enabled: AtomicBool::new(true),
                minimize_link: Mutex::new(starbond_win32::WindowMinimizeLink::default()),
                repositioning: AtomicBool::new(false),
                last_redock_ms: AtomicI64::new(0),
                pending_redock: AtomicBool::new(false),
                overlay_interactive: AtomicBool::new(false),
                overlay_repositioning: AtomicBool::new(false),
                last_saved_overlay_pos: Mutex::new(saved_overlay_pos),
                overlay_payload: Mutex::new(OverlayHudPayload {
                    hotkey_label: saved_hotkeys.guide_hotkey.clone(),
                    toggle_hotkey_label: saved_hotkeys.toggle_hotkey.clone(),
                    status_text: "等待连接游戏".into(),
                    zoom: saved_overlay_zoom,
                    shiny_radar_enabled: saved_shiny_radar_enabled,
                    ..Default::default()
                }),
                hotkey_recording: hotkey_recording.clone(),
                hotkey_tx: Mutex::new(Some(hotkey_tx)),
            });

            // Create main window programmatically using elevation-isolated WebView2
            // data directories (`wv2-admin` vs `wv2-user`) so High-IL and Medium-IL runs never collide.
            // The secondary `overlay` WebView2 window is created lazily on first transition to Overlay mode.
            let main_cfg = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .cloned();

            let Some(main_cfg) = main_cfg else {
                log("ERROR: missing `main` window config in tauri.conf.json");
                starbond_win32::show_message_box(
                    "星原探索地图 · 配置错误",
                    "内部窗口配置缺失（main），请重新安装或解压程序。",
                    false,
                    true,
                );
                handle.exit(1);
                return Ok(());
            };

            log(&format!(
                "Creating main window (elevated={is_elevated}, wv2_dir={})",
                primary_wv2_dir.display()
            ));

            let (main_win, active_wv2_dir) =
                match build_window_with_data_dir(handle, &main_cfg, &primary_wv2_dir) {
                    Ok(win) => (win, primary_wv2_dir),
                    Err(first_err) => {
                        log(&format!(
                            "Main window build failed with primary wv2_dir ({}): {first_err:?}",
                            primary_wv2_dir.display()
                        ));
                        if let Some(partial) = handle.get_webview_window("main") {
                            let _ = partial.destroy();
                        }
                        let recovery_wv2_dir =
                            data_dir.join(format!("wv2-recovery-{}", std::process::id()));
                        log(&format!(
                            "Retrying main window build with recovery wv2_dir={}",
                            recovery_wv2_dir.display()
                        ));
                        match build_window_with_data_dir(handle, &main_cfg, &recovery_wv2_dir) {
                            Ok(win) => {
                                log("Main window recovered successfully with fallback wv2_dir");
                                (win, recovery_wv2_dir)
                            }
                            Err(second_err) => {
                                log(&format!(
                                    "Main window recovery build failed: {second_err:?}"
                                ));
                                #[cfg(target_os = "windows")]
                                {
                                    let exe_dir = std::env::current_exe()
                                        .ok()
                                        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
                                    if let Some(installer) = exe_dir
                                        .as_deref()
                                        .and_then(find_bundled_webview2_installer)
                                    {
                                        let repair = starbond_win32::show_message_box(
                                            "星原探索地图 · WebView2 初始化失败",
                                            &format!(
                                                "主窗口 WebView2 初始化失败（已自动尝试独立恢复目录）：\n{second_err}\n\n检测到内置 WebView2 运行库安装包：\n{}\n\n点击「确定」立即修复安装 WebView2 运行库，完成后请重新启动程序。\n详细日志：{}",
                                                installer.path.display(),
                                                log_path.display()
                                            ),
                                            true,
                                            true,
                                        );
                                        if repair {
                                            log(&format!(
                                                "Running bundled WebView2 repair installer: {}",
                                                installer.path.display()
                                            ));
                                            let res = starbond_win32::run_executable_and_wait(
                                                &installer.path,
                                                "/install",
                                                true,
                                            );
                                            log(&format!("WebView2 repair result: {res:?}"));
                                            if matches!(
                                                res,
                                                starbond_win32::RunProcessResult::Exited(_)
                                            ) {
                                                starbond_win32::show_message_box(
                                                    "星原探索地图 · WebView2 修复完成",
                                                    "WebView2 运行库安装程序已执行完毕，请重新双击启动星原探索地图。",
                                                    false,
                                                    false,
                                                );
                                            }
                                        }
                                    } else {
                                        starbond_win32::show_message_box(
                                            "星原探索地图 · WebView2 初始化失败",
                                            &format!(
                                                "主窗口 WebView2 初始化失败（已自动尝试独立恢复目录）：\n{second_err}\n\n可能原因：系统 WebView2 运行库损坏、安全软件拦截或目录权限受限。\n请尝试重新安装 Microsoft Edge WebView2 运行库后重启程序。\n详细日志：{}",
                                                log_path.display()
                                            ),
                                            false,
                                            true,
                                        );
                                    }
                                }
                                #[cfg(not(target_os = "windows"))]
                                {
                                    starbond_win32::show_message_box(
                                        "星原探索地图 · 主窗口初始化失败",
                                        &format!(
                                            "主窗口初始化失败：{second_err}\n\n详细日志：{}",
                                            log_path.display()
                                        ),
                                        false,
                                        true,
                                    );
                                }
                                handle.exit(1);
                                return Ok(());
                            }
                        }
                    }
                };

            // Record the exact WebView2 data directory that succeeded for `main` (including any
            // recovery fallback) so lazy `overlay` creation shares the identical profile.
            {
                let ctx = handle.state::<AppContext>();
                *ctx.webview2_data_dir.lock() = active_wv2_dir.clone();
            }

            // Show and focus main workstation window cleanly (no Mica so SetWindowRgn L-cutout edges stay crisp)
            let _ = main_win.show();
            let _ = main_win.set_focus();
            log("main window shown & focused");

            // Only create the secondary `overlay` WebView2 window eagerly when starting in Overlay
            // mode; in Standalone / SnapDock it stays uncreated until first switch (saves 80-160MB RAM).
            let initial_mode = *handle.state::<AppContext>().desktop_mode.lock();
            if initial_mode == DesktopMode::Overlay {
                let ctx = handle.state::<AppContext>();
                if let Err(ov_err) = ensure_overlay_window(handle, &ctx) {
                    log(&format!(
                        "WARNING: initial overlay window creation failed (continuing with main window only): {ov_err}"
                    ));
                }
            } else {
                log("Deferring overlay WebView2 creation until DesktopMode::Overlay");
            }

            // Spawn 90ms real-time minimap tracking loop (throttling to 400ms while Alt-Tabbed away
            // from both game and companion, and suppressing redundant identical IPC emits with a
            // 1000ms keep-alive heartbeat while keeping active movement 90ms real-time).
            let track_engine = engine.clone();
            let track_app = handle.clone();
            std::thread::spawn(move || {
                let mut last_emitted_key: Option<TelemetryEmitKey> = None;
                let mut last_emit_at = std::time::Instant::now();
                loop {
                    let sleep_ms = compute_tracking_loop_sleep_ms(&track_app, &track_engine);
                    std::thread::sleep(std::time::Duration::from_millis(sleep_ms));
                    let _ = catch_worker_panic("tracking", || {
                        let (tele, auto_events) = track_engine.tick_tracking();
                        let next_key = TelemetryEmitKey::from_telemetry(&tele);
                        if should_emit_telemetry(
                            &last_emitted_key,
                            &next_key,
                            last_emit_at.elapsed(),
                        ) {
                            emit_to_main_and_active_overlay(
                                &track_app,
                                "tracking-telemetry",
                                &tele,
                            );
                            last_emitted_key = Some(next_key);
                            last_emit_at = std::time::Instant::now();
                        }
                        for ev in auto_events {
                            let _ = track_app.emit_to("main", "encounter-auto-completed", &ev);
                        }
                        for ev in track_engine.drain_shiny_events() {
                            emit_shiny_sighting(&track_app, &ev);
                        }
                    });
                }
            });

            // Spawn 160ms live field multi-card starbond reward & throttled UID watcher loop
            let reward_engine = engine.clone();
            let reward_app = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(160));
                let _ = catch_worker_panic("live_reward", || {
                    let (comp_hwnd, overlay_hwnd) = {
                        #[cfg(target_os = "windows")]
                        {
                            let main_h = reward_app
                                .get_webview_window("main")
                                .and_then(|w| w.hwnd().ok())
                                .map(|h| h.0 as isize)
                                .unwrap_or(0);
                            let overlay_h = reward_app
                                .get_webview_window("overlay")
                                .and_then(|w| w.hwnd().ok())
                                .map(|h| h.0 as isize)
                                .unwrap_or(0);
                            (main_h, overlay_h)
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            (0, 0)
                        }
                    };
                    for ev in reward_engine.tick_live_rewards(comp_hwnd, overlay_hwnd) {
                        let _ = reward_app.emit_to("main", "live-reward-detected", &ev);
                    }
                    for ev in reward_engine.drain_shiny_events() {
                        emit_shiny_sighting(&reward_app, &ev);
                    }
                });
            });

            hotkeys::spawn_hotkey_manager(
                handle.clone(),
                saved_hotkeys,
                hotkey_recording,
                hotkey_rx,
                is_elevated,
            );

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
                    let mut last_auto_probe: Option<Instant> = None;
                    let mut last_bounds_fix: Option<Instant> = None;
                    let mut last_diag_write: Option<Instant> = None;
                    let mut last_diag_fingerprint: Option<u64> = None;
                    let mut last_elev_game_pid: Option<u32> = None;
                    let mut cached_elevation: Option<(starbond_win32::ElevationStatus, Instant)> =
                        None;
                    let mut guardian_policy = dock_policy::AutoGuardianPolicy::default();

                    loop {
                        std::thread::sleep(Duration::from_millis(160));
                        let _ = catch_worker_panic("guardian", || {
                            let Some(ctx) = guard_app.try_state::<AppContext>() else {
                                return;
                            };
                            let Some(main_win) = guard_app.get_webview_window("main") else {
                                return;
                            };
                            let Ok(comp_hwnd_raw) = main_win.hwnd() else {
                                return;
                            };
                            let comp_hwnd = comp_hwnd_raw.0 as isize;
                            let mode = *ctx.desktop_mode.lock();
                            let now_ms = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .map(|d| d.as_millis() as i64)
                                .unwrap_or(0);

                            if mode == DesktopMode::SnapDock {
                                if let Some(_mode_guard) = ctx.mode_transition.try_lock() {
                                    if *ctx.desktop_mode.lock() == DesktopMode::SnapDock {
                                        if ctx.engine.clear_stale_game_if_closed()
                                            || ctx.engine.game_hwnd().is_none()
                                        {
                                            guardian_policy.on_game_absent();
                                            ctx.pending_redock.store(false, Ordering::Relaxed);
                                            starbond_win32::clear_window_cutout(comp_hwnd);
                                            let undocked = DockLayoutState::default();
                                            *ctx.dock_layout.lock() = undocked;
                                            set_desktop_mode_state(&ctx, DesktopMode::Standalone);
                                            ctx.minimize_link.lock().reset(false);
                                            let _ = guard_app.emit_to(
                                                "main",
                                                "dock-layout-changed",
                                                undocked,
                                            );
                                            let _ = guard_app.emit(
                                                "desktop-mode-changed",
                                                DesktopMode::Standalone,
                                            );
                                        } else if let Some(game_hwnd) = ctx.engine.game_hwnd() {
                                            if !ctx.repositioning.load(Ordering::SeqCst) {
                                                // Bidirectional minimize / restore sync
                                                let comp_min =
                                                    starbond_win32::is_window_minimized(comp_hwnd);
                                                let game_min =
                                                    ctx.engine.game_is_minimized().unwrap_or(false);
                                                let change = ctx
                                                    .minimize_link
                                                    .lock()
                                                    .observe(comp_min, game_min, now_ms);
                                                if let Some(ch) = change {
                                                    let ok = match ch.target {
                                                        starbond_win32::PairedWindow::Game => {
                                                            ctx.engine
                                                                .set_game_minimized(ch.minimized)
                                                        }
                                                        starbond_win32::PairedWindow::Companion => {
                                                            let _repos = AtomicFlagGuard::new(
                                                                &ctx.repositioning,
                                                            );
                                                            starbond_win32::set_window_minimized_noactivate(
                                                                comp_hwnd,
                                                                ch.minimized,
                                                            )
                                                        }
                                                        starbond_win32::PairedWindow::None => true,
                                                    };
                                                    if !ok {
                                                        ctx.minimize_link
                                                            .lock()
                                                            .mark_failed(now_ms);
                                                    }
                                                }
                                                if !comp_min && !game_min {
                                                    let lmb = starbond_win32::is_left_mouse_down();
                                                    // Execute deferred Move/Resize redock off the Win32 UI thread once drag settles
                                                    if !lmb
                                                        && !main_win.is_minimized().unwrap_or(false)
                                                        && ctx
                                                            .pending_redock
                                                            .swap(false, Ordering::AcqRel)
                                                    {
                                                        if let (Ok(pos), Ok(size)) = (
                                                            main_win.outer_position(),
                                                            main_win.outer_size(),
                                                        ) {
                                                            let outer = starbond_win32::Rect {
                                                                x: pos.x,
                                                                y: pos.y,
                                                                width: size.width as i32,
                                                                height: size.height as i32,
                                                            };
                                                            let scale = main_win
                                                                .scale_factor()
                                                                .unwrap_or(1.0)
                                                                .max(1.0);
                                                            let min_left_phys =
                                                                (410.0 * scale).round() as i32;
                                                            let min_top_phys =
                                                                (244.0 * scale).round() as i32;
                                                            if dock_policy::should_accept_snap_dock_event(
                                                                false,
                                                                outer,
                                                                min_left_phys,
                                                                min_top_phys,
                                                            ) {
                                                                let _ = apply_l_frame_dock(
                                                                    &guard_app,
                                                                    &ctx,
                                                                    Some(outer),
                                                                );
                                                                last_bounds_fix =
                                                                    Some(Instant::now());
                                                            }
                                                        }
                                                    }

                                                    // Unified Z-order pairing (skip while dragging with left mouse button)
                                                    if !lmb {
                                                        let fg =
                                                            starbond_win32::get_foreground_hwnd();
                                                        if fg == game_hwnd {
                                                            if !starbond_win32::is_directly_behind(
                                                                comp_hwnd, game_hwnd,
                                                            ) {
                                                                let _ =
                                                                    starbond_win32::place_behind(
                                                                        comp_hwnd, game_hwnd,
                                                                    );
                                                            }
                                                        } else if fg == comp_hwnd {
                                                            if !starbond_win32::is_directly_behind(
                                                                game_hwnd, comp_hwnd,
                                                            ) {
                                                                let _ =
                                                                    starbond_win32::place_behind(
                                                                        game_hwnd, comp_hwnd,
                                                                    );
                                                            }
                                                        }
                                                    }

                                                    // Gentle bounds drift guard (re-aligns if game restores from minimize or shifts)
                                                    if !lmb
                                                        && !ctx
                                                            .engine
                                                            .automation_running
                                                            .load(Ordering::Relaxed)
                                                        && last_bounds_fix.is_none_or(|t| {
                                                            t.elapsed()
                                                                >= Duration::from_millis(650)
                                                        })
                                                    {
                                                        if ctx.engine.ensure_game_docked_bounds() {
                                                            last_bounds_fix = Some(Instant::now());
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if matches!(mode, DesktopMode::Standalone | DesktopMode::Overlay)
                                && last_auto_probe
                                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(1200))
                            {
                                last_auto_probe = Some(Instant::now());
                                let allow_probe = mode == DesktopMode::Overlay
                                    || !starbond_win32::is_window_minimized(comp_hwnd);
                                if allow_probe
                                    && !ctx.engine.automation_running.load(Ordering::Relaxed)
                                {
                                    let auto_nest = mode == DesktopMode::Standalone
                                        && ctx.auto_nest_enabled.load(Ordering::SeqCst);
                                    match starbond_win32::find_game_window("AzurPromilia") {
                                        Ok(cand) => {
                                            if cand.is_minimized() != Some(true)
                                                && cand.read_bounds().is_ok()
                                            {
                                                let action = guardian_policy.decide(
                                                    cand.id.hwnd,
                                                    auto_nest,
                                                    cand.is_maximized_or_borderless_fullscreen(),
                                                );
                                                if action.try_dock {
                                                    if let Some(_mode_guard) =
                                                        ctx.mode_transition.try_lock()
                                                    {
                                                        if *ctx.desktop_mode.lock()
                                                            == DesktopMode::Standalone
                                                            && ctx
                                                                .auto_nest_enabled
                                                                .load(Ordering::SeqCst)
                                                        {
                                                            if apply_l_frame_dock(
                                                                &guard_app, &ctx, None,
                                                            )
                                                            .is_ok()
                                                            {
                                                                set_desktop_mode_state(
                                                                    &ctx,
                                                                    DesktopMode::SnapDock,
                                                                );
                                                                let _ = guard_app.emit(
                                                                    "desktop-mode-changed",
                                                                    DesktopMode::SnapDock,
                                                                );
                                                                last_bounds_fix =
                                                                    Some(Instant::now());
                                                            }
                                                        }
                                                    }
                                                }
                                                if action.auto_start_tracking {
                                                    if ctx.engine.game_hwnd() != Some(cand.id.hwnd)
                                                    {
                                                        let _ =
                                                            ctx.engine.clear_stale_game_if_closed();
                                                        let _ = ctx.engine.connect_game();
                                                    }
                                                    if ctx.engine.game_hwnd().is_some()
                                                        && !ctx.engine.is_tracking_enabled()
                                                    {
                                                        ctx.engine
                                                            .set_tracking_config(true, true, None);
                                                        ctx.engine.trigger_relocate(None);
                                                        emit_to_main_and_active_overlay(
                                                            &guard_app,
                                                            "tracking-telemetry",
                                                            &ctx.engine.telemetry(),
                                                        );
                                                    } else if ctx.engine.game_hwnd().is_some() {
                                                        emit_to_main_and_active_overlay(
                                                            &guard_app,
                                                            "tracking-telemetry",
                                                            &ctx.engine.telemetry(),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                        Err(_) => {
                                            guardian_policy.on_game_absent();
                                            if ctx.engine.clear_stale_game_if_closed() {
                                                emit_to_main_and_active_overlay(
                                                    &guard_app,
                                                    "tracking-telemetry",
                                                    &ctx.engine.telemetry(),
                                                );
                                            }
                                        }
                                    }
                                }
                            }

                            // Throttled read-only live diagnostics snapshot (>= 10s) across all states:
                            // - Caches process/game elevation (CreateToolhelp32Snapshot) unless game_pid
                            //   changes or >= 30s elapsed.
                            // - Skips disk write completely when structural diagnostics are unchanged!
                            if last_diag_write
                                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
                            {
                                last_diag_write = Some(Instant::now());
                                let cur_game_pid = ctx.engine.game_pid();
                                let need_elev_refresh = cached_elevation
                                    .as_ref()
                                    .is_none_or(|(_, at)| at.elapsed() >= Duration::from_secs(30))
                                    || cur_game_pid != last_elev_game_pid;
                                let elevation = if need_elev_refresh {
                                    let fresh =
                                        starbond_win32::check_elevation_status("AzurPromilia");
                                    last_elev_game_pid = cur_game_pid;
                                    cached_elevation = Some((fresh, Instant::now()));
                                    fresh
                                } else {
                                    cached_elevation.unwrap().0
                                };
                                let snapshot = collect_live_diagnostics_with_elevation(
                                    &guard_app, &ctx, elevation,
                                );
                                let fingerprint = diagnostics_structural_fingerprint(&snapshot);
                                if fingerprint.is_none() || fingerprint != last_diag_fingerprint {
                                    write_live_diagnostics_atomic(&ctx.data_dir, &snapshot);
                                    last_diag_fingerprint = fingerprint;
                                }
                            }
                        });
                    }
                });
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            let Some(ctx) = app.try_state::<AppContext>() else {
                return;
            };
            if window.label() == "overlay" {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        // Prevent Alt+F4 on an interactive overlay from permanently destroying the HUD window
                        // or stranding the app with both windows hidden and no taskbar entry.
                        api.prevent_close();
                        ctx.overlay_interactive.store(false, Ordering::SeqCst);
                        let snapshot = {
                            let mut guard = ctx.overlay_payload.lock();
                            guard.interactive = false;
                            guard.clone()
                        };
                        let _ = app.emit_to("main", "overlay-hud-update", snapshot);
                        let _ = window.set_ignore_cursor_events(true);
                        let _ = window.hide();
                        if let Some(_mode_guard) = ctx.mode_transition.try_lock() {
                            let was_overlay = {
                                let mut mode_guard = ctx.desktop_mode.lock();
                                if *mode_guard == DesktopMode::Overlay {
                                    *mode_guard = DesktopMode::Standalone;
                                    ctx.desktop_mode_atomic.store(
                                        desktop_mode_to_u8(DesktopMode::Standalone),
                                        Ordering::Release,
                                    );
                                    true
                                } else {
                                    false
                                }
                            };
                            if was_overlay {
                                if let Some(main_win) = app.get_webview_window("main") {
                                    let _ = main_win.set_always_on_top(false);
                                    let _ = main_win.unminimize();
                                    let _ = main_win.show();
                                    let _ = main_win.set_focus();
                                }
                                let _ = app.emit("desktop-mode-changed", DesktopMode::Standalone);
                            }
                        }
                    }
                    WindowEvent::Moved(pos) => {
                        if !ctx.overlay_repositioning.load(Ordering::SeqCst)
                            && ctx.overlay_interactive.load(Ordering::SeqCst)
                            && !window.is_minimized().unwrap_or(false)
                            && !overlay_window::is_sentinel_position(pos.x, pos.y)
                        {
                            let saved = overlay_window::OverlayPosition { x: pos.x, y: pos.y };
                            let should_save = {
                                let mut last = ctx.last_saved_overlay_pos.lock();
                                if overlay_window::should_persist_overlay_position(*last, saved, 2) {
                                    *last = Some(saved);
                                    true
                                } else {
                                    false
                                }
                            };
                            if should_save {
                                if let Ok(json) = serde_json::to_string(&saved) {
                                    let _ = ctx.store.set_setting("overlay_position", &json);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                return;
            }
            if window.label() != "main" {
                return;
            }
            match event {
                WindowEvent::CloseRequested { .. } => {
                    if let Some(ov) = app.get_webview_window("overlay") {
                        let _ = ov.hide();
                    }
                    #[cfg(target_os = "windows")]
                    if let Ok(hwnd) = window.hwnd() {
                        starbond_win32::clear_window_cutout(hwnd.0 as isize);
                    }
                    ctx.engine.restore_game_window();
                    app.exit(0);
                }
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                    if window.is_minimized().unwrap_or(false) {
                        return;
                    }
                    if ctx.desktop_mode_atomic.load(Ordering::Acquire) != DESKTOP_MODE_SNAP_DOCK
                        || ctx.repositioning.load(Ordering::SeqCst)
                    {
                        return;
                    }
                    let Ok(pos) = window.outer_position() else {
                        return;
                    };
                    let Ok(size) = window.outer_size() else {
                        return;
                    };
                    if size.width == 0
                        || size.height == 0
                        || pos.x <= -30_000
                        || pos.y <= -30_000
                    {
                        return;
                    }
                    let outer = starbond_win32::Rect {
                        x: pos.x,
                        y: pos.y,
                        width: size.width as i32,
                        height: size.height as i32,
                    };
                    let scale = window.scale_factor().unwrap_or(1.0).max(1.0);
                    let min_left_phys = (410.0 * scale).round() as i32;
                    let min_top_phys = (244.0 * scale).round() as i32;
                    if !dock_policy::should_accept_snap_dock_event(
                        false,
                        outer,
                        min_left_phys,
                        min_top_phys,
                    ) {
                        return;
                    }
                    // Defer L-frame redock to the 160ms Guardian thread so Win32 WndProc
                    // never blocks synchronously on cross-process SetWindowPos / sleeps.
                    ctx.pending_redock.store(true, Ordering::Release);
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
            set_hotkeys,
            set_hotkey_recording,
            connect_game,
            disconnect_game,
            set_tracking_config,
            set_shiny_radar_enabled,
            get_shiny_radar_state,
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
            set_overlay_interactive,
            set_overlay_zoom,
            dispatch_overlay_action,
            get_live_diagnostics,
            get_elevation_status,
            relaunch_as_admin,
            export_progress_backup,
            import_progress_backup,
            reset_progress,
            toggle_main_window_visibility,
            fetch_remote_tile,
            commands::routes::get_route_catalog,
            commands::routes::get_route_detail,
            commands::routes::get_route_progress,
            commands::routes::save_route_progress,
            commands::routes::reset_route_progress,
            commands::routes::set_route_guidance_active,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = run_result {
        let log_path = startup_log_path();
        append_startup_log(&format!("Tauri runtime exited with error: {err:?}"));
        starbond_win32::show_message_box(
            "星原探索地图 · 运行时启动失败",
            &format!(
                "程序运行时初始化或运行失败：{err}\n\n请检查 WebView2 运行库是否完整，或查看日志：\n{}",
                log_path.display()
            ),
            false,
            true,
        );
    }

    drop(_single_instance_guard);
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
            elevation: starbond_win32::ElevationStatus::new(true, true, Some(true)),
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
                last_client_size: Some((1920, 1080)),
                last_resolution_tier: Some(starbond_domain::ResolutionTier::Standard1080),
                last_minimap_diagnostics: Some(starbond_capture::MinimapExtractDiagnostics {
                    client_width: 1920,
                    client_height: 1080,
                    resolution_tier: Some(starbond_domain::ResolutionTier::Standard1080),
                    aspect_class: Some(starbond_domain::AspectClass::Standard16x9),
                    ring_found: true,
                    ring_score: 14.5,
                    terrain_ok: true,
                    matched_prior: Some("standard_height".into()),
                    used_catmull_rom: false,
                    ..Default::default()
                }),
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
        assert!(dest.exists());
        // Ensure zero leftover `.tmp.` files exist after atomic rename
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty(), "unexpected temp files: {leftovers:?}");

        let raw = std::fs::read_to_string(&dest).unwrap();
        let decoded: LiveDiagnosticsSnapshot = serde_json::from_str(&raw).unwrap();
        assert_eq!(decoded.pid, 4242);
        assert_eq!(decoded.desktop_mode, DesktopMode::SnapDock);
        assert_eq!(decoded.win32.companion_rgn.rect_count, 2);
        assert_eq!(decoded.engine.capture_ok_count, 12);
        assert_eq!(decoded.engine.last_client_size, Some((1920, 1080)));
        assert_eq!(
            decoded.engine.last_resolution_tier,
            Some(starbond_domain::ResolutionTier::Standard1080)
        );
        assert_eq!(
            decoded
                .engine
                .last_minimap_diagnostics
                .as_ref()
                .and_then(|d| d.matched_prior.as_deref()),
            Some("standard_height")
        );
        assert_eq!(decoded.engine.last_live_uid_hash.as_deref(), Some("TESTHASH"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_webview2_installer_prefers_offline_x64_in_runtime_dir() {
        let dir = std::env::temp_dir().join(format!(
            "starbond-wv2-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let runtime_dir = dir.join("runtime");
        std::fs::create_dir_all(&runtime_dir).unwrap();
        assert_eq!(find_bundled_webview2_installer(&dir), None);

        let bootstrap = runtime_dir.join("MicrosoftEdgeWebview2Setup.exe");
        std::fs::write(&bootstrap, b"stub").unwrap();
        assert_eq!(
            find_bundled_webview2_installer(&dir),
            Some(BundledWebView2Installer {
                path: bootstrap,
                offline: false,
            })
        );

        let offline = runtime_dir.join("MicrosoftEdgeWebView2RuntimeInstallerX64.exe");
        std::fs::write(&offline, b"stub").unwrap();
        assert_eq!(
            find_bundled_webview2_installer(&dir),
            Some(BundledWebView2Installer {
                path: offline,
                offline: true,
            })
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bundled_fixed_webview2_detects_direct_and_nested_folder() {
        let dir = std::env::temp_dir().join(format!(
            "starbond-wv2-fixed-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let nested = dir
            .join("webview2")
            .join("Microsoft.WebView2.FixedVersionRuntime.130.0.x64");
        std::fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_bundled_fixed_webview2(&dir), None);

        std::fs::write(nested.join("msedgewebview2.exe"), b"stub").unwrap();
        assert_eq!(find_bundled_fixed_webview2(&dir), Some(nested));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_file_export_and_import_roundtrip_handles_chinese_path_utf8_bom_and_settings() {
        let dir = std::env::temp_dir().join(format!(
            "starbond-备份测试-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let src_db = dir.join("src_atlas.db");
        let dst_db = dir.join("dst_atlas.db");
        let backup_path = dir.join("星原进度备份.json");
        let bom_backup_path = dir.join("星原进度备份_BOM.json");

        let uid = "TEST_VERIFIED_UID_ROUNDTRIP";
        let src = AtlasStore::open(&src_db).unwrap();
        src.update_account_info(
            uid,
            Some(55),
            Some(14),
            Some("星原旅谣"),
            Some("前往弗利斯城邦"),
            Some(&[0x89, 0x50, 0x4E, 0x47, 1, 2, 3]),
        )
        .unwrap();
        src.set_point_status(
            LOCAL_ACCOUNT_HASH,
            "tc-100000",
            "worldmap_100.json:1001",
            PointCompletionKind::Manual,
            "花苞",
            true,
        )
        .unwrap();
        src.toggle_aerial(LOCAL_ACCOUNT_HASH, "tc-100000", "worldmap_100.json:1001")
            .unwrap();
        src.set_point_status(
            LOCAL_ACCOUNT_HASH,
            "tc-101000",
            "worldmap_101.json:2002",
            PointCompletionKind::Automatic,
            "星尘谜题",
            true,
        )
        .unwrap();
        src.save_scan_run(
            Some(uid),
            true,
            false,
            true,
            215,
            12345,
            &[starbond_storage::ScannedEntryRecord {
                species_id: "500023".into(),
                status: starbond_domain::StarbondStatus::Remaining,
                remaining: Some(3),
            }],
        )
        .unwrap();
        src.record_live_chipo_reward(uid, "500023", 2).unwrap();
        src.toggle_favorite_chipo(uid, "500023").unwrap();
        src.set_setting("guide_hotkey", "\"F9\"").unwrap();
        src.set_setting("toggle_hotkey", "\"Ctrl+Shift+M\"").unwrap();
        src.set_setting("stop_hotkey", "\"Mouse4\"").unwrap();
        src.set_setting("theme", "\"light\"").unwrap();

        let exported =
            export_progress_backup_to_file(&src, uid, &backup_path.to_string_lossy()).unwrap();
        assert_eq!(exported.accounts_count, 2);
        assert_eq!(exported.points_count, 2);
        assert_eq!(exported.chipos_count, 1);
        assert_eq!(exported.scan_runs_count, 1);
        assert!(backup_path.is_file());

        // Write a copy prefixed with a UTF-8 BOM (as Notepad / PowerShell UTF8 often saves)
        let raw_json = std::fs::read_to_string(&backup_path).unwrap();
        std::fs::write(&bom_backup_path, format!("\u{feff}{raw_json}")).unwrap();

        let dst = AtlasStore::open(&dst_db).unwrap();
        let restored =
            import_progress_backup_from_file(&dst, &bom_backup_path.to_string_lossy()).unwrap();
        assert_eq!(restored.restored_account_hash, uid);
        assert_eq!(restored.accounts_count, 2);
        assert_eq!(restored.points_count, 2);
        assert_eq!(restored.chipos_count, 1);
        assert_eq!(restored.scan_runs_count, 1);

        let acc = dst.get_account(uid).unwrap();
        assert_eq!(acc.star_level, Some(55));
        assert_eq!(acc.home_level, Some(14));
        assert_eq!(acc.main_story_title.as_deref(), Some("星原旅谣"));
        assert_eq!(
            dst.get_story_image(uid).unwrap().as_deref(),
            Some(&[0x89, 0x50, 0x4E, 0x47, 1, 2, 3][..])
        );
        let pts_100 = dst.list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000").unwrap();
        assert_eq!(pts_100.len(), 1);
        assert!(pts_100[0].is_aerial);
        let pts_101 = dst.list_point_progress(LOCAL_ACCOUNT_HASH, "tc-101000").unwrap();
        assert_eq!(pts_101.len(), 1);
        assert_eq!(pts_101[0].status, PointCompletionKind::Automatic);
        let chipo = dst.list_chipo_progress(uid).unwrap();
        assert_eq!(chipo["500023"].live_remaining, Some(2));
        assert!(chipo["500023"].is_favorite);
        assert_eq!(dst.get_setting("guide_hotkey").unwrap().as_deref(), Some("\"F9\""));
        assert_eq!(
            dst.get_setting("toggle_hotkey").unwrap().as_deref(),
            Some("\"Ctrl+Shift+M\"")
        );
        assert_eq!(
            dst.get_setting("stop_hotkey").unwrap().as_deref(),
            Some("\"Mouse4\"")
        );
        assert_eq!(
            hotkeys::load_bindings_from_store(&dst),
            HotkeyBindings {
                guide_hotkey: "F9".into(),
                toggle_hotkey: "Ctrl+Shift+M".into(),
                stop_hotkey: "Mouse4".into(),
            }
        );
        assert_eq!(dst.get_setting("theme").unwrap().as_deref(), Some("\"light\""));

        // Cross-format guard: Starbond backup fed to Wiki import should produce clear hint
        let err_cross =
            import_wiki_progress_from_file(&dst, &backup_path.to_string_lossy()).unwrap_err();
        assert!(err_cross.contains("恢复备份"));

        // Wiki JSON with UTF-8 BOM import + preserves existing Manual status
        let wiki_path = dir.join("wiki-progress.json");
        let wiki_json = format!(
            "\u{feff}{{\"schemaVersion\":\"azpr-public-map-progress/1\",\"sourcePackageVersion\":\"{}\",\"maps\":{{\"tc-100000\":[\"worldmap_100.json:1001\",\"worldmap_100.json:9999\"]}}}}",
            starbond_domain::PACKAGE_VERSION
        );
        std::fs::write(&wiki_path, wiki_json).unwrap();

        // Cross-format guard: Wiki JSON fed to Starbond restore should produce clear hint
        let err_wiki_as_backup =
            import_progress_backup_from_file(&dst, &wiki_path.to_string_lossy()).unwrap_err();
        assert!(err_wiki_as_backup.contains("导入 Wiki"));

        let imported_wiki =
            import_wiki_progress_from_file(&dst, &wiki_path.to_string_lossy()).unwrap();
        assert!(imported_wiki >= 1);
        let pts_after = dst.list_point_progress(LOCAL_ACCOUNT_HASH, "tc-100000").unwrap();
        let existing = pts_after
            .iter()
            .find(|p| p.point_key == "worldmap_100.json:1001")
            .unwrap();
        assert_eq!(existing.status, PointCompletionKind::Manual);
        let added = pts_after
            .iter()
            .find(|p| p.point_key == "worldmap_100.json:9999")
            .unwrap();
        assert_eq!(added.status, PointCompletionKind::WikiImport);

        drop(src);
        drop(dst);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn real_db_snapshot_export_import_roundtrip_if_env_provided() {
        let Ok(src_dir) = std::env::var("STARBOND_TEST_REAL_DB_DIR") else {
            return;
        };
        let src_dir = PathBuf::from(src_dir);
        let tmp = std::env::temp_dir().join(format!(
            "starbond-real-db-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        for name in ["atlas.db", "atlas.db-wal", "atlas.db-shm"] {
            let p = src_dir.join(name);
            if p.is_file() {
                std::fs::copy(&p, tmp.join(name)).unwrap();
            }
        }
        let src = AtlasStore::open(&tmp.join("atlas.db")).unwrap();
        let active = src
            .latest_verified_account()
            .unwrap()
            .unwrap_or_else(|| LOCAL_ACCOUNT_HASH.to_string());
        let backup_file = tmp.join("real-export.json");
        let exp =
            export_progress_backup_to_file(&src, &active, &backup_file.to_string_lossy()).unwrap();
        let dst = AtlasStore::open(&tmp.join("restored.db")).unwrap();
        let imp =
            import_progress_backup_from_file(&dst, &backup_file.to_string_lossy()).unwrap();

        eprintln!(
            "[real-db-roundtrip] exported: accounts={}, points={}, chipos={}, scan_runs={} | restored: accounts={}, points={}, chipos={}, scan_runs={}, active={}",
            exp.accounts_count,
            exp.points_count,
            exp.chipos_count,
            exp.scan_runs_count,
            imp.accounts_count,
            imp.points_count,
            imp.chipos_count,
            imp.scan_runs_count,
            imp.restored_account_hash
        );

        assert_eq!(exp.points_count, imp.points_count);
        assert_eq!(exp.chipos_count, imp.chipos_count);
        assert_eq!(exp.scan_runs_count, imp.scan_runs_count);
        assert!(imp.accounts_count >= exp.accounts_count.max(1));

        // Verify second re-export from restored DB matches point/chipo/scan counts identically
        let re_backup = tmp.join("re-export.json");
        let re_exp = export_progress_backup_to_file(
            &dst,
            &imp.restored_account_hash,
            &re_backup.to_string_lossy(),
        )
        .unwrap();
        assert_eq!(re_exp.points_count, exp.points_count);
        assert_eq!(re_exp.chipos_count, exp.chipos_count);
        assert_eq!(re_exp.scan_runs_count, exp.scan_runs_count);

        drop(src);
        drop(dst);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn atomic_flag_guard_resets_on_drop_nesting_and_panic() {
        let flag = AtomicBool::new(false);
        {
            let _outer = AtomicFlagGuard::new(&flag);
            assert!(flag.load(Ordering::SeqCst));
            {
                let _inner = AtomicFlagGuard::new(&flag);
                assert!(flag.load(Ordering::SeqCst));
            }
            // Inner drop restores previous `true` state while outer guard is still alive
            assert!(flag.load(Ordering::SeqCst));
        }
        assert!(!flag.load(Ordering::SeqCst));

        // Panic unwind must still release the flag cleanly
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = AtomicFlagGuard::new(&flag);
            assert!(flag.load(Ordering::SeqCst));
            panic!("simulated failure");
        }));
        assert!(res.is_err());
        assert!(!flag.load(Ordering::SeqCst));
    }

    #[test]
    fn decide_main_window_toggle_hides_only_in_overlay_and_minimizes_in_standalone_or_snap_dock() {
        // Overlay mode: toggles between ShowAndFocus and Hide
        assert_eq!(
            decide_main_window_toggle(DesktopMode::Overlay, false, false, false),
            MainWindowToggleAction::ShowAndFocus
        );
        assert_eq!(
            decide_main_window_toggle(DesktopMode::Overlay, true, true, false),
            MainWindowToggleAction::ShowAndFocus
        );
        assert_eq!(
            decide_main_window_toggle(DesktopMode::Overlay, true, false, false),
            MainWindowToggleAction::Hide
        );
        assert_eq!(
            decide_main_window_toggle(DesktopMode::Overlay, true, false, true),
            MainWindowToggleAction::Hide
        );

        // Standalone & SnapDock: NEVER hide (no tray icon); minimize only when visible + not minimized + focused
        for mode in [DesktopMode::Standalone, DesktopMode::SnapDock] {
            assert_eq!(
                decide_main_window_toggle(mode, true, false, true),
                MainWindowToggleAction::Minimize
            );
            assert_eq!(
                decide_main_window_toggle(mode, true, false, false),
                MainWindowToggleAction::ShowAndFocus
            );
            assert_eq!(
                decide_main_window_toggle(mode, true, true, false),
                MainWindowToggleAction::ShowAndFocus
            );
            assert_eq!(
                decide_main_window_toggle(mode, false, false, false),
                MainWindowToggleAction::ShowAndFocus
            );
        }
    }

    #[test]
    fn remote_tile_magic_validation_and_atomic_persistence_reject_html_and_use_unique_tmps() {
        let dir = std::env::temp_dir().join(format!(
            "starbond-tile-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let tile_path = dir.join("tc-100000").join("5").join("1_2.png");

        // Unique temp paths must not collide across rapid calls
        let t1 = unique_temp_path(&tile_path);
        let t2 = unique_temp_path(&tile_path);
        assert_ne!(t1, t2);
        assert!(t1.to_string_lossy().contains(".tmp."));

        // Valid magic headers: PNG, JPEG, WebP
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.resize(256, 0x42);
        assert!(is_valid_image_magic(&png));

        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpg.resize(256, 0x11);
        assert!(is_valid_image_magic(&jpg));

        let mut webp = b"RIFF\x00\x01\x02\x03WEBP".to_vec();
        webp.resize(256, 0x22);
        assert!(is_valid_image_magic(&webp));

        // HTML 200 error page must be rejected and NEVER written to cache
        let html = b"<!DOCTYPE html><html><body>502 Bad Gateway - CDN Error Page Padding Padding Padding Padding Padding Padding</body></html>";
        assert!(html.len() > 100);
        assert!(!is_valid_image_magic(html));
        assert!(persist_remote_tile_atomic(&tile_path, html).is_err());
        assert!(!tile_path.exists());

        // Valid PNG persists cleanly with no leftover temp files
        let saved = persist_remote_tile_atomic(&tile_path, &png).unwrap();
        assert_eq!(saved, tile_path);
        assert!(is_valid_cached_tile_file(&tile_path));
        let leftovers: Vec<_> = std::fs::read_dir(tile_path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
            .collect();
        assert!(leftovers.is_empty());

        // Poisoned HTML cache file on disk must be flagged invalid
        std::fs::write(&tile_path, html).unwrap();
        assert!(!is_valid_cached_tile_file(&tile_path));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn local_chipo_fallback_blocks_cross_account_bleed_into_verified_account() {
        let empty = HashMap::new();
        // Verified Account B with zero scan rows MUST NOT receive `local` fallback
        assert!(!should_merge_local_chipo_fallback(
            "ACCOUNT_B_VERIFIED",
            true,
            &empty
        ));
        // `local` itself never needs fallback
        assert!(!should_merge_local_chipo_fallback(
            LOCAL_ACCOUNT_HASH,
            false,
            &empty
        ));
        // Unverified non-local account without scan rows still falls back to `local`
        assert!(should_merge_local_chipo_fallback(
            "UNVERIFIED_ALIAS",
            false,
            &empty
        ));
        // Unverified account that already has scan rows does NOT overwrite/merge from `local`
        let mut with_scan = HashMap::new();
        with_scan.insert(
            "500023".to_string(),
            starbond_domain::StoredChipoProgress {
                species_id: "500023".to_string(),
                scan_status: Some(starbond_domain::StarbondStatus::Remaining),
                scan_remaining: Some(3),
                scan_updated_at: Some(1),
                live_remaining: None,
                live_updated_at: None,
                manual_caught: None,
                is_favorite: false,
            },
        );
        assert!(!should_merge_local_chipo_fallback(
            "UNVERIFIED_ALIAS",
            false,
            &with_scan
        ));
    }

    #[test]
    fn scan_custom_images_reads_dir_once_and_matches_hashed_files_only() {
        let dir = std::env::temp_dir().join(format!(
            "starbond-custom-img-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let make_point = |id: &str| starbond_domain::MapPoint {
            id: id.into(),
            name: id.into(),
            marker_type: "encounter".into(),
            keys: Vec::new(),
            x: 10.0,
            y: 20.0,
            feature: starbond_domain::WikiFeature::ChipoPuzzle,
            icon: starbond_domain::WikiFeature::ChipoPuzzle,
            region_counted: false,
            area_id: 0,
            teleport_landing_id: None,
            chipo_ids: Vec::new(),
            conditional_chipos: Vec::new(),
            story_condition: None,
            scene_image: None,
            landmark: None,
        };
        let dataset = MapDataset {
            map: starbond_domain::MapDefinition {
                id: "tc-100000".into(),
                name: "Test".into(),
                width: 100,
                height: 100,
                min_zoom: 1,
                max_zoom: 4,
                tile_url: None,
                overview_image: None,
                tile_grid: None,
            },
            areas: Vec::new(),
            points: vec![make_point("pt-1"), make_point("pt-2"), make_point("pt-3")],
        };

        // 1. Missing directory returns empty map immediately
        assert!(scan_custom_images(&dir, "tc-100000", &dataset).is_empty());

        // 2. Empty directory returns empty map immediately
        let scene_dir = dir.join("custom-scenes").join("tc-100000");
        std::fs::create_dir_all(&scene_dir).unwrap();
        assert!(scan_custom_images(&dir, "tc-100000", &dataset).is_empty());

        // 3. Only matching hashed files are returned
        let expected_file = scene_dir.join(custom_photo_filename("pt-2"));
        std::fs::write(&expected_file, b"stub").unwrap();
        std::fs::write(scene_dir.join("UNRELATED.img"), b"stub").unwrap();

        let found = scan_custom_images(&dir, "tc-100000", &dataset);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found.get("pt-2").map(String::as_str),
            Some(expected_file.to_string_lossy().as_ref())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn telemetry_emit_throttle_suppresses_identical_frames_and_keeps_movement_and_heartbeat_realtime() {
        let base = TrackingTelemetry {
            connected: true,
            game_status: "游戏已连接".into(),
            tracking_active: true,
            is_fresh: true,
            is_loading_screen: false,
            map_id: Some("tc-100000".into()),
            x: Some(1000.0),
            y: Some(2000.0),
            heading: Some(0.5),
            mini_scale: Some(2.273),
            match_score: Some(0.91),
            status_text: "实时平滑追踪中".into(),
            active_anchor_name: None,
            active_account_hash: Some("ACC1".into()),
            account_verified: true,
            client_width: Some(1920),
            client_height: Some(1080),
            resolution_tier: Some(starbond_domain::ResolutionTier::Standard1080),
        };
        let k0 = TelemetryEmitKey::from_telemetry(&base);

        // First tick always emits
        assert!(should_emit_telemetry(&None, &k0, std::time::Duration::from_millis(0)));

        // Identical frame within < 1000ms is suppressed
        assert!(!should_emit_telemetry(
            &Some(k0.clone()),
            &k0,
            std::time::Duration::from_millis(90)
        ));
        assert!(!should_emit_telemetry(
            &Some(k0.clone()),
            &k0,
            std::time::Duration::from_millis(999)
        ));

        // Heartbeat fires at >= 1000ms even when identical
        assert!(should_emit_telemetry(
            &Some(k0.clone()),
            &k0,
            std::time::Duration::from_millis(1000)
        ));

        // Real movement (>= 0.05 world units) emits immediately at 90ms
        let mut moved = base.clone();
        moved.x = Some(1000.12);
        let k_moved = TelemetryEmitKey::from_telemetry(&moved);
        assert!(should_emit_telemetry(
            &Some(k0.clone()),
            &k_moved,
            std::time::Duration::from_millis(90)
        ));

        // Sub-quantization noise (0.005 < 0.025) does not trigger spurious wakeups
        let mut jitter = base.clone();
        jitter.x = Some(1000.005);
        let k_jitter = TelemetryEmitKey::from_telemetry(&jitter);
        assert!(!should_emit_telemetry(
            &Some(k0.clone()),
            &k_jitter,
            std::time::Duration::from_millis(90)
        ));

        // Discrete status or resolution changes emit immediately
        let mut status_changed = base.clone();
        status_changed.status_text = "游戏已最小化，定位暂停".into();
        let k_status = TelemetryEmitKey::from_telemetry(&status_changed);
        assert!(should_emit_telemetry(
            &Some(k0.clone()),
            &k_status,
            std::time::Duration::from_millis(90)
        ));

        let mut resized = base;
        resized.client_width = Some(2560);
        let k_resized = TelemetryEmitKey::from_telemetry(&resized);
        assert!(should_emit_telemetry(
            &Some(k0),
            &k_resized,
            std::time::Duration::from_millis(90)
        ));
    }

    #[test]
    fn all_tauri_windows_share_identical_webview2_browser_args() {
        // Edge WebView2 fails with HRESULT(0x8007139F) ERROR_INVALID_STATE if two windows
        // sharing the same EBWebView user data folder pass different additionalBrowserArgs.
        // Also enforce `create: false` on all windows so `.setup()` owns creation with
        // elevation-isolated data directories, retry, and friendly error dialogs.
        let raw = include_str!("../tauri.conf.json");
        let parsed: serde_json::Value =
            serde_json::from_str(raw).expect("tauri.conf.json must be valid JSON");
        let windows = parsed["app"]["windows"]
            .as_array()
            .expect("app.windows must be an array");
        assert!(windows.len() >= 2, "expected main + overlay windows");
        let expected = windows[0]
            .get("additionalBrowserArgs")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        for win in windows {
            let label = win.get("label").and_then(|v| v.as_str()).unwrap_or("?");
            let actual = win
                .get("additionalBrowserArgs")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            assert_eq!(
                actual, expected,
                "window `{label}` additionalBrowserArgs mismatch would crash WebView2 with 0x8007139F"
            );
            assert_eq!(
                win.get("create").and_then(|v| v.as_bool()),
                Some(false),
                "window `{label}` must set `create: false` so setup creates it with isolated WebView2 data dir"
            );
            if label == "main" {
                assert_eq!(
                    win.get("visible").and_then(|v| v.as_bool()),
                    Some(false),
                    "main window must set `visible: false` until setup succeeds"
                );
            }
        }
    }

    #[test]
    fn select_webview2_data_dir_isolates_admin_and_standard_profiles() {
        let base = Path::new("C:\\Users\\Test\\AppData\\Local\\com.starbond.atlas");
        let admin_dir = select_webview2_data_dir(base, true);
        let user_dir = select_webview2_data_dir(base, false);
        assert_eq!(admin_dir, base.join("wv2-admin"));
        assert_eq!(user_dir, base.join("wv2-user"));
        assert_ne!(admin_dir, user_dir);
    }

    #[test]
    fn catch_worker_panic_recovers_cleanly_and_restores_suppress_flag() {
        assert!(!SUPPRESS_PANIC_DIALOG.with(|c| c.get()));
        let ok_res = catch_worker_panic("test-ok", || 42usize);
        assert_eq!(ok_res, Some(42));
        assert!(!SUPPRESS_PANIC_DIALOG.with(|c| c.get()));

        let panic_res: Option<usize> = catch_worker_panic("test-panic", || {
            panic!("simulated worker panic");
        });
        assert_eq!(panic_res, None);
        assert!(!SUPPRESS_PANIC_DIALOG.with(|c| c.get()));
    }

    #[test]
    fn tracking_loop_sleep_ms_throttles_when_alt_tabbed_and_snaps_back_on_focus() {
        // Not connected or minimized -> stays at 90ms (tick_tracking itself is a fast no-op)
        assert_eq!(tracking_loop_sleep_ms(None, false, 999, 100, 200), 90);
        assert_eq!(tracking_loop_sleep_ms(Some(0), false, 999, 100, 200), 90);
        assert_eq!(tracking_loop_sleep_ms(Some(500), true, 999, 100, 200), 90);

        // Focused on game, main companion, or overlay -> 90ms real-time
        assert_eq!(tracking_loop_sleep_ms(Some(500), false, 500, 100, 200), 90);
        assert_eq!(tracking_loop_sleep_ms(Some(500), false, 100, 100, 200), 90);
        assert_eq!(tracking_loop_sleep_ms(Some(500), false, 200, 100, 200), 90);

        // Alt-Tabbed to another app or desktop/lock-screen (fg=0 with uncreated overlay_hwnd=0) -> 400ms
        assert_eq!(tracking_loop_sleep_ms(Some(500), false, 999, 100, 200), 400);
        assert_eq!(tracking_loop_sleep_ms(Some(500), false, 999, 100, 0), 400);
        assert_eq!(tracking_loop_sleep_ms(Some(500), false, 0, 100, 0), 400);
    }

    #[test]
    fn diagnostics_structural_fingerprint_ignores_timestamps_and_detects_state_changes() {
        let base = LiveDiagnosticsSnapshot {
            timestamp_ms: 1_700_000_000_000,
            pid: 4242,
            desktop_mode: DesktopMode::Standalone,
            auto_nest_enabled: true,
            dock_layout: DockLayoutState::default(),
            elevation: starbond_win32::ElevationStatus::new(true, false, None),
            win32: starbond_win32::Win32DesktopDiagnostics {
                companion_hwnd: 1001,
                companion_outer: None,
                companion_client: None,
                companion_minimized: false,
                companion_topmost: false,
                companion_rgn: starbond_win32::WindowRgnDiagnostic {
                    region_type: "none".into(),
                    bounding_box: None,
                    rect_count: 0,
                    rects: Vec::new(),
                },
                game_probe_ok: false,
                game_probe_error: None,
                game_hwnd: None,
                game_pid: None,
                game_outer: None,
                game_client: None,
                game_ratio_diff_16x9: None,
                game_minimized: false,
                game_maximized: false,
                game_has_parent: false,
                foreground_hwnd: 1001,
                foreground_role: "companion".into(),
                companion_directly_behind_game: false,
                game_directly_behind_companion: false,
            },
            engine: EngineLiveDiagnostics {
                telemetry: TrackingTelemetry::default(),
                tracking_enabled: false,
                auto_region: true,
                selected_map_id: "tc-100000".into(),
                stable_frames: 0,
                searching: false,
                automation_running: false,
                has_latest_minimap_frame: false,
                last_minimap_usable: false,
                capture_ok_count: 0,
                capture_err_count: 0,
                last_capture_error: None,
                last_capture_size: None,
                last_client_size: None,
                last_resolution_tier: None,
                last_minimap_diagnostics: None,
                last_reliable_ms: 0,
                candidate_samples: 0,
                last_live_tick_ms: 1_700_000_000_000,
                last_live_foreground: false,
                last_live_uid_seen: false,
                last_live_uid_hash: None,
                ocr_state: RecognitionState::Ready,
                auto_completed_count: 0,
                last_auto_completed: None,
                live_reward_count: 0,
                last_live_rewards: Vec::new(),
                last_live_strip_hits: 0,
                last_live_raw_lines: Vec::new(),
            },
        };

        let fp0 = diagnostics_structural_fingerprint(&base).unwrap();

        // Advancing heartbeat timestamps ONLY -> identical structural fingerprint (0 disk writes!)
        let mut later = base.clone();
        later.timestamp_ms += 60_000;
        later.engine.last_live_tick_ms += 60_000;
        assert_eq!(diagnostics_structural_fingerprint(&later).unwrap(), fp0);

        // Changing any structural field -> distinct fingerprint
        let mut mode_changed = later.clone();
        mode_changed.desktop_mode = DesktopMode::Overlay;
        assert_ne!(
            diagnostics_structural_fingerprint(&mode_changed).unwrap(),
            fp0
        );

        let mut cap_changed = later;
        cap_changed.engine.capture_ok_count = 1;
        assert_ne!(
            diagnostics_structural_fingerprint(&cap_changed).unwrap(),
            fp0
        );
    }

    #[test]
    fn desktop_mode_u8_encoding_covers_all_variants_uniquely() {
        assert_eq!(desktop_mode_to_u8(DesktopMode::SnapDock), DESKTOP_MODE_SNAP_DOCK);
        assert_eq!(
            desktop_mode_to_u8(DesktopMode::Standalone),
            DESKTOP_MODE_STANDALONE
        );
        assert_eq!(desktop_mode_to_u8(DesktopMode::Overlay), DESKTOP_MODE_OVERLAY);
        assert_ne!(DESKTOP_MODE_SNAP_DOCK, DESKTOP_MODE_STANDALONE);
        assert_ne!(DESKTOP_MODE_STANDALONE, DESKTOP_MODE_OVERLAY);
        assert_ne!(DESKTOP_MODE_SNAP_DOCK, DESKTOP_MODE_OVERLAY);
    }

    #[test]
    fn prepare_overlay_payload_on_enter_clears_stale_or_empty_map_and_keeps_matching_map() {
        let sample_shiny = ShinySightingEvent {
            id: "shiny-42".into(),
            active: true,
            is_new_alert: false,
            channel: starbond_domain::ShinyAlertChannel::Both,
            confidence: 0.91,
            map_id: Some("tc-101000".into()),
            world_x: Some(1234.0),
            world_y: Some(2345.0),
            minimap_dx: Some(12.0),
            minimap_dy: Some(-18.0),
            compass_dir: Some("东北".into()),
            distance_meters: Some(24),
            world_screen_x: Some(0.6),
            world_screen_y: Some(0.4),
            detected_at_ms: 1000,
            last_seen_ms: 1500,
        };

        // 1. Empty map_id (never synced yet): resets cleanly, preserves zoom/hotkeys/shiny flags, does NOT push to overlay
        let mut initial = OverlayHudPayload {
            map_id: String::new(),
            zoom: 0.75,
            interactive: false,
            hotkey_label: "F6".into(),
            toggle_hotkey_label: "Ctrl+M".into(),
            shiny_radar_enabled: true,
            shiny_sound_enabled: true,
            ..Default::default()
        };
        let (snap_empty, push_empty) =
            prepare_overlay_payload_on_enter(&mut initial, "tc-101000", Some(sample_shiny.clone()));
        assert!(!push_empty);
        assert_eq!(snap_empty.map_id, "");
        assert!((snap_empty.zoom - 0.75).abs() < 1e-9);
        assert!(snap_empty.interactive);
        assert_eq!(snap_empty.hotkey_label, "F6");
        assert_eq!(snap_empty.toggle_hotkey_label, "Ctrl+M");
        assert!(snap_empty.shiny_radar_enabled);
        assert!(snap_empty.shiny_sound_enabled);
        assert_eq!(snap_empty.active_shiny.as_ref().map(|s| s.id.as_str()), Some("shiny-42"));

        // 2. Stale map_id (user switched maps while outside Overlay): clears old map & markers, preserves zoom & interactive=true, does NOT push stale map to overlay
        let mut stale = OverlayHudPayload {
            map_id: "tc-100000".into(),
            map_name: "新芽山谷".into(),
            map_width: 8192,
            map_height: 8192,
            zoom: 0.62,
            interactive: false,
            hotkey_label: "F7".into(),
            toggle_hotkey_label: "Alt+M".into(),
            shiny_radar_enabled: false,
            shiny_sound_enabled: true,
            markers: vec![OverlayMapMarker {
                id: "m1".into(),
                x: 100.0,
                y: 200.0,
                color: "#fff".into(),
                kind: "Umi".into(),
                is_target: true,
                is_conditional: false,
                is_aerial: false,
            }],
            ..Default::default()
        };
        let (snap_stale, push_stale) =
            prepare_overlay_payload_on_enter(&mut stale, "tc-101000", None);
        assert!(!push_stale);
        assert_eq!(snap_stale.map_id, "");
        assert_eq!(snap_stale.map_name, "");
        assert_eq!(snap_stale.map_width, 0);
        assert!(snap_stale.markers.is_empty());
        assert!((snap_stale.zoom - 0.62).abs() < 1e-9);
        assert!(snap_stale.interactive);
        assert_eq!(snap_stale.hotkey_label, "F7");
        assert_eq!(snap_stale.toggle_hotkey_label, "Alt+M");
        assert!(!snap_stale.shiny_radar_enabled);
        assert!(snap_stale.shiny_sound_enabled);
        assert!(snap_stale.active_shiny.is_none());

        // 3. Matching non-empty map_id: keeps payload intact, sets interactive=true, updates active_shiny, and DOES push to overlay
        let mut fresh = OverlayHudPayload {
            map_id: "tc-101000".into(),
            map_name: "夏露露村".into(),
            map_width: 8192,
            map_height: 8192,
            zoom: 0.80,
            interactive: false,
            ..Default::default()
        };
        let (snap_fresh, push_fresh) =
            prepare_overlay_payload_on_enter(&mut fresh, "tc-101000", Some(sample_shiny));
        assert!(push_fresh);
        assert_eq!(snap_fresh.map_id, "tc-101000");
        assert_eq!(snap_fresh.map_name, "夏露露村");
        assert_eq!(snap_fresh.map_width, 8192);
        assert!((snap_fresh.zoom - 0.80).abs() < 1e-9);
        assert!(snap_fresh.interactive);
        assert_eq!(
            snap_fresh.active_shiny.as_ref().map(|s| (s.id.as_str(), s.is_new_alert)),
            Some(("shiny-42", false))
        );
    }
}
