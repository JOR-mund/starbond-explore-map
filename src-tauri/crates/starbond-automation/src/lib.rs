use anyhow::{Result, bail};
use base64::Engine as _;
use image::{ImageFormat, RgbImage};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use starbond_capture::{MinimapCropTracker, capture_normalized_1080p, capture_window_rgb, is_loading_screen};
use starbond_domain::{
    ChipoAreaRosterFile, ChipoCatalogFile, LOCAL_ACCOUNT_HASH, MapCatalogFile,
    MapDataset, MapDefinition, MapPoint, PointCompletionKind, StarbondStatus, TeleportAnchor,
    TrackingTelemetry, WikiFeature,
};
use starbond_ocr::{
    AccountPage, RecognitionState, RewardNoticeGate, check_chinese_ocr, is_hud, is_own_home,
    is_profile, read_account_page, read_catalog_detail_reward, read_catalog_page,
    read_catalog_rail, read_field_reward_frame_opts, read_home_level, read_hud_uid_hash,
    read_star_level,
};
use starbond_storage::{AtlasStore, ScannedEntryRecord};
use starbond_vision::{
    ASTRAXIOM_RADIUS, AbsoluteMatch, DIRECT_ABSENT_INNER_RADIUS, DIRECT_ABSENT_RADIUS,
    DirectAbsenceTracker, DisappearanceTracker, GrayRaster, INNER_VIEW_RADIUS, Landmark,
    MINI_CENTER, MINI_SIZE, MiniFrame, MinimapGlyph, OUTER_VIEW_RADIUS, Point2, Presence,
    Similarity, find_absolute, has_challenge_green_check, inside_map, inside_mini,
    match_frame_motion, register_icon_template, try_fit_calibration,
};
use starbond_win32::{GameWindowHandle, Rect, find_game_window, get_foreground_hwnd, is_f8_pressed};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub struct AssetRepository {
    pub root: PathBuf,
    pub catalog: MapCatalogFile,
    pub maps: HashMap<String, MapDataset>,
    pub anchors: HashMap<String, Vec<TeleportAnchor>>,
    pub chipo_catalog: ChipoCatalogFile,
    pub area_roster: ChipoAreaRosterFile,
    rasters: Mutex<HashMap<String, Arc<GrayRaster>>>,
    glyphs: Mutex<HashMap<WikiFeature, Arc<MinimapGlyph>>>,
}

impl AssetRepository {
    pub fn load(root: PathBuf) -> Result<Self> {
        let read_json = |rel: &str| -> Result<String> {
            let p = root.join(rel);
            std::fs::read_to_string(&p)
                .map_err(|e| anyhow::anyhow!("无法读取资产文件 {}: {e}", p.display()))
        };
        let catalog: MapCatalogFile = serde_json::from_str(&read_json("maps/catalog.json")?)?;
        let mut maps = HashMap::new();
        let mut anchors = HashMap::new();
        for m in &catalog.maps {
            let ds: MapDataset = serde_json::from_str(&read_json(&format!("maps/{}.json", m.id))?)?;
            let anc = TeleportAnchor::build(&ds.points);
            anchors.insert(m.id.clone(), anc);
            maps.insert(m.id.clone(), ds);
        }
        let chipo_catalog: ChipoCatalogFile = serde_json::from_str(&read_json("chipo/catalog.json")?)?;
        let area_roster: ChipoAreaRosterFile = serde_json::from_str(&read_json("chipo/area-roster.json")?)?;

        Ok(Self {
            root,
            catalog,
            maps,
            anchors,
            chipo_catalog,
            area_roster,
            rasters: Mutex::new(HashMap::new()),
            glyphs: Mutex::new(HashMap::new()),
        })
    }

    pub fn get_raster(&self, map_id: &str) -> Result<Arc<GrayRaster>> {
        if let Some(cached) = self.rasters.lock().get(map_id).cloned() {
            return Ok(cached);
        }
        let ds = self
            .maps
            .get(map_id)
            .ok_or_else(|| anyhow::anyhow!("未知地图 {map_id}"))?;
        let raster = if let Some(ref ov) = ds.map.overview_image {
            let img = image::open(self.root.join(ov))?.to_rgb8();
            GrayRaster::from_rgb(img.width() as usize, img.height() as usize, 1.0, img.as_raw())
        } else if let Some(ref grid) = ds.map.tile_grid {
            let cols = (grid.right - grid.left + 1) as u32;
            let rows = (grid.bottom - grid.top + 1) as u32;
            let mut mosaic = RgbImage::from_pixel(cols * 256, rows * 256, image::Rgb([24, 30, 34]));
            for ty in grid.top..=grid.bottom {
                for tx in grid.left..=grid.right {
                    let tile_path = self.root.join(format!(
                        "maps/tiles/{}/{}/{}_{}.png",
                        map_id, grid.zoom, tx, ty
                    ));
                    if let Ok(tile) = image::open(&tile_path) {
                        let rgb = tile.to_rgb8();
                        let ox = (tx - grid.left) as u32 * 256;
                        let oy = (ty - grid.top) as u32 * 256;
                        image::imageops::overlay(&mut mosaic, &rgb, ox as i64, oy as i64);
                    }
                }
            }
            let wpp = MapDefinition::units_per_tile(grid.zoom) / 256.0;
            GrayRaster::from_rgb(
                mosaic.width() as usize,
                mosaic.height() as usize,
                wpp,
                mosaic.as_raw(),
            )
        } else {
            bail!("地图 {map_id} 缺少底图或概览瓦片");
        };
        let arc = Arc::new(raster);
        self.rasters.lock().insert(map_id.to_string(), arc.clone());
        Ok(arc)
    }

    pub fn get_glyph(&self, feature: WikiFeature) -> Option<Arc<MinimapGlyph>> {
        if let Some(g) = self.glyphs.lock().get(&feature).cloned() {
            return Some(g);
        }
        let icon_name = match feature {
            WikiFeature::ChipoPuzzle => "kibo-puzzle.png",
            WikiFeature::ExplorationChallenge => "challenge.png",
            WikiFeature::Umi => "wumi.png",
            WikiFeature::Astraxiom => "astraxiom.png",
            _ => return None,
        };
        let img = image::open(self.root.join("icons").join(icon_name))
            .ok()?
            .to_rgba8();
        let glyph = Arc::new(MinimapGlyph::from_rgba(&img, feature));
        self.glyphs.lock().insert(feature, glyph.clone());
        Some(glyph)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCompletionEvent {
    pub map_id: String,
    pub point_key: String,
    pub label: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveRewardEvent {
    pub account_hash: String,
    pub account_verified: bool,
    pub species_id: String,
    pub species_name: String,
    pub remaining: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationProgressEvent {
    pub task: String,
    pub running: bool,
    pub stage: String,
    pub confirmed: usize,
    pub total: usize,
    pub elapsed_ms: i64,
    pub error: Option<String>,
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineLiveDiagnostics {
    pub telemetry: TrackingTelemetry,
    pub tracking_enabled: bool,
    pub auto_region: bool,
    pub selected_map_id: String,
    pub stable_frames: u32,
    pub searching: bool,
    pub automation_running: bool,
    pub has_latest_minimap_frame: bool,
    pub last_minimap_usable: bool,
    pub capture_ok_count: u64,
    pub capture_err_count: u64,
    pub last_capture_error: Option<String>,
    pub last_capture_size: Option<(u32, u32)>,
    pub last_reliable_ms: i64,
    pub candidate_samples: u32,
    pub last_live_tick_ms: i64,
    pub last_live_foreground: bool,
    pub last_live_uid_seen: bool,
    pub last_live_uid_hash: Option<String>,
    pub ocr_state: RecognitionState,
    pub auto_completed_count: u64,
    pub last_auto_completed: Option<String>,
    pub live_reward_count: u64,
    pub last_live_rewards: Vec<String>,
    pub last_live_strip_hits: usize,
    pub last_live_raw_lines: Vec<String>,
}

fn supports_direct_absence(feature: WikiFeature) -> bool {
    matches!(
        feature,
        WikiFeature::ChipoPuzzle | WikiFeature::Umi | WikiFeature::Astraxiom
    )
}

fn resolve_initial_account(store: &AtlasStore) -> (String, bool) {
    if let Some(acc) = store
        .get_setting("last_verified_account")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str::<String>(&s).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != LOCAL_ACCOUNT_HASH)
    {
        return (acc, true);
    }
    if let Some(acc) = store
        .latest_verified_account()
        .ok()
        .flatten()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != LOCAL_ACCOUNT_HASH)
    {
        if let Ok(json) = serde_json::to_string(&acc) {
            let _ = store.set_setting("last_verified_account", &json);
        }
        return (acc, true);
    }
    (LOCAL_ACCOUNT_HASH.into(), false)
}

struct SightingState {
    loss: DisappearanceTracker,
    template: Vec<u8>,
    fit: Similarity,
    expected: Point2,
    passed_player: bool,
}

pub struct TrackerEngine {
    pub assets: Arc<AssetRepository>,
    pub store: Arc<AtlasStore>,
    crop_tracker: MinimapCropTracker,
    ocr_state: RecognitionState,
    game: Mutex<Option<GameWindowHandle>>,
    telemetry: Mutex<TrackingTelemetry>,
    state: Mutex<TrackerInner>,
    search_cancel: Arc<AtomicBool>,
    pub automation_running: Arc<AtomicBool>,
    pub automation_cancel: Arc<AtomicBool>,
}

struct TrackerInner {
    enabled: bool,
    auto_region: bool,
    selected_map_id: String,
    active_account: String,
    account_verified: bool,
    candidate_account: Option<String>,
    candidate_samples: u32,
    latest_frame: Option<MiniFrame>,
    tracking: Option<Similarity>,
    last_reliable_ms: i64,
    last_encounter_scan_ms: i64,
    last_search_ms: i64,
    searching: bool,
    stable_frames: u32,
    scene_loading: bool,
    anchor_override: Option<Point2>,
    last_locations: HashMap<String, Point2>,
    sightings: HashMap<String, SightingState>,
    direct_absences: HashMap<String, DirectAbsenceTracker>,
    prev_challenge_checks: HashSet<String>,
    reward_gate: RewardNoticeGate,
    capture_ok_count: u64,
    capture_err_count: u64,
    last_capture_error: Option<String>,
    last_capture_size: Option<(u32, u32)>,
    last_minimap_usable: bool,
    last_live_tick_ms: i64,
    last_live_foreground: bool,
    last_live_uid_seen: bool,
    last_live_uid_hash: Option<String>,
    last_uid_ocr_ms: i64,
    last_live_inactive_since_ms: i64,
    live_reward_count: u64,
    last_live_rewards: Vec<String>,
    last_live_strip_hits: usize,
    last_live_raw_lines: Vec<String>,
    auto_completed_count: u64,
    last_auto_completed: Option<String>,
}

impl TrackerEngine {
    pub fn new(assets: Arc<AssetRepository>, store: Arc<AtlasStore>) -> Self {
        let default_map = assets
            .catalog
            .maps
            .iter()
            .find(|m| m.id == "tc-100000")
            .or_else(|| assets.catalog.maps.first())
            .map(|m| m.id.clone())
            .unwrap_or_else(|| "tc-100000".into());
        // Restore last verified UID account immediately on startup so scanned Chipo progress
        // never flickers or disappears while waiting for 3 HUD UID frames.
        let (initial_account, initial_verified) = resolve_initial_account(&store);
        let _ = store.ensure_account(&initial_account);
        let ocr_state = check_chinese_ocr();
        Self {
            assets,
            store,
            crop_tracker: MinimapCropTracker::default(),
            ocr_state,
            game: Mutex::new(None),
            telemetry: Mutex::new(TrackingTelemetry {
                map_id: Some(default_map.clone()),
                active_account_hash: if initial_verified {
                    Some(initial_account.clone())
                } else {
                    None
                },
                account_verified: initial_verified,
                ..Default::default()
            }),
            state: Mutex::new(TrackerInner {
                enabled: false,
                auto_region: true,
                selected_map_id: default_map,
                active_account: initial_account,
                account_verified: initial_verified,
                candidate_account: None,
                candidate_samples: 0,
                latest_frame: None,
                tracking: None,
                last_reliable_ms: 0,
                last_encounter_scan_ms: 0,
                last_search_ms: 0,
                searching: false,
                stable_frames: 0,
                scene_loading: false,
                anchor_override: None,
                last_locations: HashMap::new(),
                sightings: HashMap::new(),
                direct_absences: HashMap::new(),
                prev_challenge_checks: HashSet::new(),
                reward_gate: RewardNoticeGate::default(),
                capture_ok_count: 0,
                capture_err_count: 0,
                last_capture_error: None,
                last_capture_size: None,
                last_minimap_usable: false,
                last_live_tick_ms: 0,
                last_live_foreground: false,
                last_live_uid_seen: false,
                last_live_uid_hash: None,
                last_uid_ocr_ms: 0,
                last_live_inactive_since_ms: 0,
                live_reward_count: 0,
                last_live_rewards: Vec::new(),
                last_live_strip_hits: 0,
                last_live_raw_lines: Vec::new(),
                auto_completed_count: 0,
                last_auto_completed: None,
            }),
            search_cancel: Arc::new(AtomicBool::new(false)),
            automation_running: Arc::new(AtomicBool::new(false)),
            automation_cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn active_account(&self) -> (String, bool) {
        let s = self.state.lock();
        (s.active_account.clone(), s.account_verified)
    }

    pub fn telemetry(&self) -> TrackingTelemetry {
        self.telemetry.lock().clone()
    }

    pub fn connect_game(&self) -> Result<TrackingTelemetry, String> {
        let handle = find_game_window("AzurPromilia")?;
        let status = match handle.read_bounds() {
            Ok((_, c)) => format!("游戏已连接 · {}×{}", c.width, c.height),
            Err(_) => "已连接最小化的游戏窗口".into(),
        };
        *self.game.lock() = Some(handle);
        self.crop_tracker.reset();
        let mut t = self.telemetry.lock();
        t.connected = true;
        t.game_status = status;
        Ok(t.clone())
    }

    pub fn disconnect_game(&self) {
        if let Some(mut g) = self.game.lock().take() {
            g.restore();
        }
        let mut s = self.state.lock();
        s.tracking = None;
        s.latest_frame = None;
        s.sightings.clear();
        s.direct_absences.clear();
        let mut t = self.telemetry.lock();
        t.connected = false;
        t.is_fresh = false;
        t.game_status = "未连接游戏".into();
        t.status_text = "等待连接游戏".into();
    }

    pub fn snap_dock_game(&self, min_companion_w: i32) -> Result<starbond_win32::SnapLayout, String> {
        if self.game.lock().is_none() {
            let _ = self.connect_game()?;
        }
        let mut guard = self.game.lock();
        let g = guard
            .as_mut()
            .ok_or_else(|| "尚未连接游戏窗口。".to_string())?;
        g.snap_dock(min_companion_w)
    }

    pub fn dock_l_frame_game(
        &self,
        companion_outer: Option<Rect>,
        min_left_w: i32,
        min_top_h: i32,
    ) -> Result<starbond_win32::LFrameLayout, String> {
        if self.game.lock().is_none() {
            let _ = self.connect_game()?;
        }
        let mut guard = self.game.lock();
        let g = guard
            .as_mut()
            .ok_or_else(|| "尚未连接游戏窗口。".to_string())?;
        g.dock_l_frame(companion_outer, min_left_w, min_top_h)
    }

    pub fn restore_game_window(&self) {
        if let Some(g) = self.game.lock().as_mut() {
            g.restore();
        }
    }

    pub fn move_companion_to_game_desktop(&self, companion_hwnd: isize) -> bool {
        self.game
            .lock()
            .as_ref()
            .is_some_and(|g| g.move_companion_to_game_desktop(companion_hwnd))
    }

    pub fn game_hwnd(&self) -> Option<isize> {
        let guard = self.game.lock();
        let g = guard.as_ref()?;
        if g.owns_window() {
            Some(g.id.hwnd)
        } else {
            None
        }
    }

    pub fn game_pid(&self) -> Option<u32> {
        let guard = self.game.lock();
        let g = guard.as_ref()?;
        if g.owns_window() {
            Some(g.id.pid)
        } else {
            None
        }
    }

    pub fn live_diagnostics(&self) -> EngineLiveDiagnostics {
        let telemetry = self.telemetry.lock().clone();
        let automation_running = self.automation_running.load(Ordering::Relaxed);
        let s = self.state.lock();
        EngineLiveDiagnostics {
            telemetry,
            tracking_enabled: s.enabled,
            auto_region: s.auto_region,
            selected_map_id: s.selected_map_id.clone(),
            stable_frames: s.stable_frames,
            searching: s.searching,
            automation_running,
            has_latest_minimap_frame: s.latest_frame.is_some(),
            last_minimap_usable: s.last_minimap_usable,
            capture_ok_count: s.capture_ok_count,
            capture_err_count: s.capture_err_count,
            last_capture_error: s.last_capture_error.clone(),
            last_capture_size: s.last_capture_size,
            last_reliable_ms: s.last_reliable_ms,
            candidate_samples: s.candidate_samples,
            last_live_tick_ms: s.last_live_tick_ms,
            last_live_foreground: s.last_live_foreground,
            last_live_uid_seen: s.last_live_uid_seen,
            last_live_uid_hash: s.last_live_uid_hash.clone(),
            ocr_state: self.ocr_state,
            auto_completed_count: s.auto_completed_count,
            last_auto_completed: s.last_auto_completed.clone(),
            live_reward_count: s.live_reward_count,
            last_live_rewards: s.last_live_rewards.clone(),
            last_live_strip_hits: s.last_live_strip_hits,
            last_live_raw_lines: s.last_live_raw_lines.clone(),
        }
    }

    pub fn game_is_minimized(&self) -> Option<bool> {
        self.game.lock().as_ref().and_then(|g| g.is_minimized())
    }

    pub fn set_game_minimized(&self, minimized: bool) -> bool {
        self.game
            .lock()
            .as_ref()
            .is_some_and(|g| g.set_minimized(minimized))
    }

    pub fn ensure_game_docked_bounds(&self) -> bool {
        self.game
            .lock()
            .as_ref()
            .is_some_and(|g| g.ensure_docked_bounds())
    }

    pub fn is_tracking_enabled(&self) -> bool {
        self.state.lock().enabled
    }

    pub fn clear_stale_game_if_closed(&self) -> bool {
        let closed = self
            .game
            .lock()
            .as_ref()
            .is_some_and(|g| !g.owns_window());
        if !closed {
            return false;
        }
        *self.game.lock() = None;
        let mut s = self.state.lock();
        s.tracking = None;
        s.latest_frame = None;
        s.sightings.clear();
        s.direct_absences.clear();
        let mut t = self.telemetry.lock();
        t.connected = false;
        t.is_fresh = false;
        t.game_status = "游戏窗口已关闭，等待重新启动".into();
        t.status_text = "等待游戏启动后自动嵌套".into();
        true
    }

    pub fn set_tracking_config(&self, enabled: bool, auto_region: bool, map_id: Option<String>) {
        let mut s = self.state.lock();
        s.enabled = enabled;
        s.auto_region = auto_region;
        if let Some(mid) = map_id {
            if s.selected_map_id != mid {
                s.selected_map_id = mid.clone();
                s.tracking = None;
                s.sightings.clear();
                s.direct_absences.clear();
                s.prev_challenge_checks.clear();
                self.search_cancel.store(true, Ordering::Relaxed);
                self.telemetry.lock().map_id = Some(mid);
            }
        }
        let mut t = self.telemetry.lock();
        t.tracking_active = enabled;
        if !enabled {
            t.is_fresh = false;
            t.status_text = "定位已暂停".into();
        } else if t.status_text.contains("暂停") || t.status_text.contains("未开启") {
            s.last_search_ms = 0;
            t.status_text = "正在全图匹配小地图…".into();
        }
    }

    pub fn trigger_relocate(&self, anchor_point_id: Option<String>) {
        let mut s = self.state.lock();
        s.enabled = true;
        s.tracking = None;
        s.last_search_ms = 0;
        s.sightings.clear();
        s.direct_absences.clear();
        self.search_cancel.store(true, Ordering::Relaxed);
        s.anchor_override = anchor_point_id.and_then(|pid| {
            self.assets
                .maps
                .get(&s.selected_map_id)
                .and_then(|ds| ds.points.iter().find(|p| p.id == pid))
                .map(|p| Point2::new(p.x, p.y))
        });
        let mut t = self.telemetry.lock();
        t.tracking_active = true;
        t.is_fresh = false;
        t.status_text = if s.anchor_override.is_some() {
            "正在传送锚点附近重定位…".into()
        } else {
            "正在全图匹配小地图…".into()
        };
    }

    pub fn minimap_preview_png_b64(&self) -> Option<String> {
        let s = self.state.lock();
        let f = s.latest_frame.as_ref()?;
        let img = RgbImage::from_raw(MINI_SIZE as u32, MINI_SIZE as u32, f.rgb.clone())?;
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).ok()?;
        Some(base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
    }

    pub fn apply_manual_calibration(
        &self,
        map_id: &str,
        pairs: &[Landmark],
    ) -> Result<f64, String> {
        let ds = self
            .assets
            .maps
            .get(map_id)
            .ok_or_else(|| "未知地图".to_string())?;
        let (fit, err) = try_fit_calibration(pairs, ds.map.width, ds.map.height)?;
        let center = fit.apply(MINI_CENTER);
        let mut s = self.state.lock();
        s.selected_map_id = map_id.to_string();
        s.tracking = Some(fit);
        s.last_reliable_ms = now_ms();
        s.last_locations.insert(map_id.to_string(), center);
        s.anchor_override = None;
        s.direct_absences.clear();
        let mut t = self.telemetry.lock();
        t.map_id = Some(map_id.to_string());
        t.x = Some(center.x);
        t.y = Some(center.y);
        t.mini_scale = Some(fit.scale());
        t.is_fresh = true;
        t.status_text = format!("手动校准已应用（误差 {err:.2}px）");
        Ok(err)
    }

    pub fn register_custom_encounter_from_minimap(
        &self,
        map_id: &str,
        mini_x: f64,
        mini_y: f64,
        label: Option<String>,
    ) -> Result<String, String> {
        let s = self.state.lock();
        let frame = s
            .latest_frame
            .as_ref()
            .ok_or_else(|| "暂无可用小地图画面。".to_string())?;
        let fit = s
            .tracking
            .ok_or_else(|| "请等待定位稳定后再登记奇遇。".to_string())?;
        let pt = Point2::new(mini_x, mini_y);
        let tpl = register_icon_template(frame, pt)
            .ok_or_else(|| "请选择远离中心和外圈、清晰可见的图标。".to_string())?;
        let world = fit.apply(pt);
        let key = format!("local-{}", uuid::Uuid::new_v4().simple());
        let name = label.unwrap_or_else(|| format!("奇遇 ({:.0}, {:.0})", world.x, world.y));
        self.store
            .register_custom_point(
                LOCAL_ACCOUNT_HASH,
                map_id,
                &key,
                &name,
                world.x,
                world.y,
                fit.angle(),
                fit.scale(),
                &tpl,
            )
            .map_err(|e| e.to_string())?;
        Ok(key)
    }

    /// Single 90ms tracking step called by background runtime task.
    pub fn tick_tracking(&self) -> (TrackingTelemetry, Vec<AutoCompletionEvent>) {
        let mut completions = Vec::new();
        if self.automation_running.load(Ordering::Relaxed) {
            return (self.telemetry(), completions);
        }
        let enabled = self.state.lock().enabled;
        if !enabled {
            return (self.telemetry(), completions);
        }
        let handle = match self.game.lock().clone() {
            Some(h) => h,
            None => {
                // Opportunistic auto-connect
                if let Ok(h) = find_game_window("AzurPromilia") {
                    *self.game.lock() = Some(h.clone());
                    let mut t = self.telemetry.lock();
                    t.connected = true;
                    t.game_status = "游戏已自动连接".into();
                    h
                } else {
                    return (self.telemetry(), completions);
                }
            }
        };

        if handle.is_minimized().is_none() {
            self.disconnect_game();
            return (self.telemetry(), completions);
        }
        if handle.is_minimized() == Some(true) {
            let mut t = self.telemetry.lock();
            t.is_fresh = false;
            t.status_text = "游戏已最小化，定位暂停".into();
            return (t.clone(), completions);
        }

        let tick = now_ms();
        let frame = match capture_window_rgb(&handle) {
            Ok((full, client)) => {
                let cap_size = (full.width(), full.height());
                let frame = self.crop_tracker.extract_minimap(&full, client, tick);
                {
                    let mut s = self.state.lock();
                    s.capture_ok_count = s.capture_ok_count.saturating_add(1);
                    s.last_capture_error = None;
                    s.last_capture_size = Some(cap_size);
                    s.last_minimap_usable = frame.usable;
                }
                frame
            }
            Err(e) => {
                let err_msg = e.to_string();
                {
                    let mut s = self.state.lock();
                    s.capture_err_count = s.capture_err_count.saturating_add(1);
                    s.last_capture_error = Some(err_msg.clone());
                }
                let mut t = self.telemetry.lock();
                t.is_fresh = false;
                t.status_text = format!("等待画面: {err_msg}");
                return (t.clone(), completions);
            }
        };

        if frame.loading_screen {
            let mut s = self.state.lock();
            s.scene_loading = true;
            s.tracking = None;
            s.sightings.clear();
            s.direct_absences.clear();
            let mut t = self.telemetry.lock();
            t.is_loading_screen = true;
            t.is_fresh = false;
            t.status_text = "识别到传送加载页，等待新小地图…".into();
            return (t.clone(), completions);
        }

        let mut need_absolute = false;
        let (map_id, auto_region, anchor_override, recent_loc) = {
            let mut s = self.state.lock();
            s.scene_loading = false;
            let prev = s.latest_frame.clone();
            let current_fit = s.tracking;
            let map_id = s.selected_map_id.clone();

            if let (Some(prev_f), Some(fit)) = (prev, current_fit) {
                if prev_f.image_hash == frame.image_hash && frame.usable {
                    s.last_reliable_ms = tick;
                    s.stable_frames = (s.stable_frames + 1).min(5);
                    self.update_telemetry_from_fit(&map_id, fit, &frame, None);
                } else if frame.usable {
                    if let Some(motion) = match_frame_motion(&prev_f, &frame) {
                        let next_fit = fit.after(motion);
                        let pos = next_fit.apply(MINI_CENTER);
                        if let Some(ds) = self.assets.maps.get(&map_id) {
                            if inside_map(pos, ds.map.width, ds.map.height) {
                                s.tracking = Some(next_fit);
                                s.last_reliable_ms = tick;
                                s.last_locations.insert(map_id.clone(), pos);
                                s.stable_frames = (s.stable_frames + 1).min(5);
                                self.update_telemetry_from_fit(&map_id, next_fit, &frame, None);
                            } else {
                                s.tracking = None;
                                s.stable_frames = 0;
                                s.direct_absences.clear();
                                need_absolute = true;
                            }
                        }
                    } else {
                        s.tracking = None;
                        s.stable_frames = 0;
                        s.direct_absences.clear();
                        need_absolute = true;
                    }
                }
            } else if frame.usable {
                need_absolute = true;
            }

            if frame.usable && s.tracking.is_some() && s.stable_frames >= 2 && tick - s.last_encounter_scan_ms >= 90 {
                s.last_encounter_scan_ms = tick;
                let fit = s.tracking.unwrap();
                self.scan_encounters_locked(&mut s, LOCAL_ACCOUNT_HASH, &map_id, &frame, fit, &mut completions);
            }

            s.latest_frame = Some(frame.clone());
            let should_search = need_absolute && !s.searching && tick - s.last_search_ms >= 850;
            if should_search {
                s.searching = true;
                s.last_search_ms = tick;
            }
            let recent = if tick - s.last_reliable_ms <= 12000 {
                s.last_locations.get(&map_id).copied()
            } else {
                None
            };
            (
                map_id,
                s.auto_region,
                s.anchor_override,
                if should_search { Some(recent) } else { None },
            )
        };

        if let Some(maybe_recent) = recent_loc {
            self.search_cancel.store(false, Ordering::Relaxed);
            self.run_absolute_search(&frame, &map_id, auto_region, anchor_override, maybe_recent);
            self.state.lock().searching = false;
        }

        (self.telemetry(), completions)
    }

    fn update_telemetry_from_fit(
        &self,
        map_id: &str,
        fit: Similarity,
        frame: &MiniFrame,
        score: Option<f64>,
    ) {
        let pos = fit.apply(MINI_CENTER);
        let heading = fit.map_heading(frame.player_heading);
        let anchor_name = self
            .assets
            .anchors
            .get(map_id)
            .and_then(|a| TeleportAnchor::find_near(a, pos.x, pos.y, fit.scale()))
            .and_then(|a| a.name.clone());
        let mut t = self.telemetry.lock();
        t.is_fresh = true;
        t.is_loading_screen = false;
        t.map_id = Some(map_id.to_string());
        t.x = Some(pos.x);
        t.y = Some(pos.y);
        t.heading = heading;
        t.mini_scale = Some(fit.scale());
        if let Some(sc) = score {
            t.match_score = Some(sc);
            t.status_text = format!("自动定位 · 匹配度 {:.0}%", sc * 100.0);
        } else if t.status_text.is_empty() || t.status_text.contains("等待") || t.status_text.contains("匹配") {
            t.status_text = "实时平滑追踪中".into();
        }
        t.active_anchor_name = anchor_name;
    }

    fn run_absolute_search(
        &self,
        frame: &MiniFrame,
        selected_map: &str,
        auto_region: bool,
        anchor_override: Option<Point2>,
        recent_loc: Option<Point2>,
    ) {
        let cancel = &self.search_cancel;
        let try_map = |mid: &str, seed: Option<Point2>, rad: f64| -> Option<AbsoluteMatch> {
            let raster = self.assets.get_raster(mid).ok()?;
            find_absolute(frame, &raster, seed, rad, cancel)
        };

        // 1. Anchor or nearby fast path
        if let Some(seed) = anchor_override.or(recent_loc) {
            let rad = if anchor_override.is_some() { 340.0 } else { 220.0 };
            if let Some(hit) = try_map(selected_map, Some(seed), rad) {
                self.accept_absolute_match(selected_map, frame, hit);
                return;
            }
        }

        // 2. Full current map search
        if let Some(hit) = try_map(selected_map, None, 0.0) {
            self.accept_absolute_match(selected_map, frame, hit);
            return;
        }

        // 3. Cross-region automatic map switch
        if auto_region {
            let mut best: Option<(String, AbsoluteMatch)> = None;
            for m in &self.assets.catalog.maps {
                if m.id == selected_map {
                    continue;
                }
                if let Some(hit) = try_map(&m.id, None, 0.0) {
                    if hit.score >= 0.78 && best.as_ref().is_none_or(|b| hit.score > b.1.score) {
                        best = Some((m.id.clone(), hit));
                    }
                }
            }
            if let Some((mid, hit)) = best {
                self.accept_absolute_match(&mid, frame, hit);
                return;
            }
        }

        let mut t = self.telemetry.lock();
        t.is_fresh = false;
        t.status_text = "暂未自动匹配到地形，可尝试传送锚点或手动校准".into();
    }

    fn accept_absolute_match(&self, map_id: &str, frame: &MiniFrame, hit: AbsoluteMatch) {
        let pos = hit.transform.apply(MINI_CENTER);
        let mut s = self.state.lock();
        if s.selected_map_id != map_id {
            s.sightings.clear();
            s.direct_absences.clear();
            s.prev_challenge_checks.clear();
        }
        s.selected_map_id = map_id.to_string();
        s.tracking = Some(hit.transform);
        s.last_reliable_ms = frame.tick_ms;
        s.stable_frames = s.stable_frames.max(2);
        s.last_locations.insert(map_id.to_string(), pos);
        s.anchor_override = None;
        self.update_telemetry_from_fit(map_id, hit.transform, frame, Some(hit.score));
    }

    fn scan_encounters_locked(
        &self,
        s: &mut TrackerInner,
        account: &str,
        map_id: &str,
        frame: &MiniFrame,
        fit: Similarity,
        out_events: &mut Vec<AutoCompletionEvent>,
    ) {
        let Some(ds) = self.assets.maps.get(map_id) else {
            return;
        };
        let saved = self
            .store
            .list_point_progress(account, map_id)
            .unwrap_or_default();
        let completed_keys: HashSet<String> = saved
            .iter()
            .filter(|r| r.status != PointCompletionKind::Uncompleted)
            .map(|r| r.point_key.clone())
            .collect();
        let ignored_keys: HashSet<String> = saved
            .iter()
            .filter(|r| r.ignore_auto_complete)
            .map(|r| r.point_key.clone())
            .collect();

        let is_done = |p: &MapPoint| {
            completed_keys.contains(&p.id) || p.keys.iter().any(|k| completed_keys.contains(k))
        };

        let mut next_checks = HashSet::new();

        for p in &ds.points {
            if !p.feature.is_encounter() || is_done(p) || ignored_keys.contains(&p.id) {
                s.sightings.remove(&p.id);
                s.direct_absences.remove(&p.id);
                continue;
            }
            let expected = fit.unapply(Point2::new(p.x, p.y));
            let track_radius = if p.feature == WikiFeature::Astraxiom {
                ASTRAXIOM_RADIUS
            } else {
                DIRECT_ABSENT_RADIUS
            };
            if !inside_mini(expected, track_radius) {
                s.sightings.remove(&p.id);
                s.direct_absences.remove(&p.id);
                continue;
            }
            let Some(glyph) = self.assets.get_glyph(p.feature) else {
                continue;
            };
            let hit = glyph.find_visible(frame, expected);

            // Channel A: Exploration challenge 2-frame green check confirmation
            if p.feature == WikiFeature::ExplorationChallenge {
                if let Some(mark) = hit {
                    if expected.dist(mark.center) <= 6.0 && has_challenge_green_check(frame, mark) {
                        next_checks.insert(p.id.clone());
                        if s.prev_challenge_checks.contains(&p.id) {
                            if self
                                .store
                                .set_point_status(
                                    account,
                                    map_id,
                                    &p.id,
                                    PointCompletionKind::Automatic,
                                    &p.name,
                                    true,
                                )
                                .is_ok()
                            {
                                out_events.push(AutoCompletionEvent {
                                    map_id: map_id.to_string(),
                                    point_key: p.id.clone(),
                                    label: p.name.clone(),
                                    reason: "识别到探索挑战完成绿勾".into(),
                                });
                                s.auto_completed_count = s.auto_completed_count.saturating_add(1);
                                s.last_auto_completed = Some(format!("{} ({})", p.name, p.id));
                                s.sightings.remove(&p.id);
                                s.direct_absences.remove(&p.id);
                                continue;
                            }
                        }
                    }
                }
            }

            // Channel B: Icon presence -> sustained disappearance (>= 2s, >= 5 frames)
            let in_view = inside_mini(expected, OUTER_VIEW_RADIUS) && !inside_mini(expected, INNER_VIEW_RADIUS);
            if hit.is_some() {
                s.direct_absences.remove(&p.id);
            }
            if let Some(mark) = hit {
                if in_view && expected.dist(mark.center) <= 5.0 {
                    if let Some(tpl) = register_icon_template(frame, mark.center) {
                        let entry = s.sightings.entry(p.id.clone()).or_insert_with(|| SightingState {
                            loss: DisappearanceTracker::default(),
                            template: tpl.clone(),
                            fit,
                            expected,
                            passed_player: false,
                        });
                        entry.template = tpl;
                        entry.fit = fit;
                        entry.expected = expected;
                        entry.passed_player = false;
                        entry.loss.observe(Presence::Present, frame.tick_ms);
                        continue;
                    }
                }
            }
            if let Some(watch) = s.sightings.get_mut(&p.id) {
                if !in_view {
                    watch.loss.observe(Presence::Occluded, frame.tick_ms);
                    if watch.loss.seen && inside_mini(expected, INNER_VIEW_RADIUS) {
                        watch.passed_player = true;
                    }
                    continue;
                }
                if watch.passed_player {
                    watch.expected = expected;
                    watch.passed_player = false;
                }
                if (fit.scale() / watch.fit.scale() - 1.0).abs() > 0.12 {
                    s.sightings.remove(&p.id);
                    continue;
                }
                // Update expected minimap pixel as player moves away after completing encounter
                watch.expected = expected;
                let presence = if hit.is_some() {
                    Presence::Occluded
                } else {
                    match starbond_vision::observe_icon_template(
                        frame,
                        expected,
                        &watch.template,
                        fit.angle() - watch.fit.angle(),
                    ) {
                        Presence::Absent => Presence::Absent,
                        _ => Presence::Occluded,
                    }
                };
                let vanished = watch.loss.observe(presence, frame.tick_ms);
                if vanished {
                    if self
                        .store
                        .set_point_status(
                            account,
                            map_id,
                            &p.id,
                            PointCompletionKind::Automatic,
                            &p.name,
                            true,
                        )
                        .is_ok()
                    {
                        out_events.push(AutoCompletionEvent {
                            map_id: map_id.to_string(),
                            point_key: p.id.clone(),
                            label: p.name.clone(),
                            reason: "小地图图标已消失确认".into(),
                        });
                        s.auto_completed_count = s.auto_completed_count.saturating_add(1);
                        s.last_auto_completed = Some(format!("{} ({})", p.name, p.id));
                    }
                    s.sightings.remove(&p.id);
                    s.direct_absences.remove(&p.id);
                }
                continue;
            }

            // Channel C: Direct pass-by absence confirmation (ChipoPuzzle / Umi / Astraxiom only)
            if supports_direct_absence(p.feature)
                && hit.is_none()
                && !s.sightings.contains_key(&p.id)
                && s.stable_frames >= 2
                && frame.usable
                && !frame.loading_screen
            {
                let absent_radius = if p.feature == WikiFeature::Astraxiom {
                    ASTRAXIOM_RADIUS
                } else {
                    DIRECT_ABSENT_RADIUS
                };
                if inside_mini(expected, DIRECT_ABSENT_INNER_RADIUS) {
                    if let Some(tracker) = s.direct_absences.get_mut(&p.id) {
                        tracker.observe(Presence::Occluded, frame.tick_ms);
                    }
                } else if inside_mini(expected, absent_radius) {
                    if glyph.has_weak_match(frame, expected) {
                        if let Some(tracker) = s.direct_absences.get_mut(&p.id) {
                            tracker.observe(Presence::Present, frame.tick_ms);
                        }
                        s.direct_absences.remove(&p.id);
                    } else {
                        let confirmed = s
                            .direct_absences
                            .entry(p.id.clone())
                            .or_default()
                            .observe(Presence::Absent, frame.tick_ms);
                        if confirmed {
                            if self
                                .store
                                .set_point_status(
                                    account,
                                    map_id,
                                    &p.id,
                                    PointCompletionKind::Automatic,
                                    &p.name,
                                    true,
                                )
                                .is_ok()
                            {
                                out_events.push(AutoCompletionEvent {
                                    map_id: map_id.to_string(),
                                    point_key: p.id.clone(),
                                    label: p.name.clone(),
                                    reason: "路过确认小地图无图标（已完成）".into(),
                                });
                                s.auto_completed_count = s.auto_completed_count.saturating_add(1);
                                s.last_auto_completed = Some(format!("{} ({})", p.name, p.id));
                            }
                            s.direct_absences.remove(&p.id);
                        }
                    }
                } else {
                    s.direct_absences.remove(&p.id);
                }
            } else if hit.is_some() {
                s.direct_absences.remove(&p.id);
            }
        }
        s.prev_challenge_checks = next_checks;
    }

    /// 110ms live field multi-card starbond reward watcher + throttled 3-frame UID detection.
    pub fn tick_live_rewards(&self, companion_hwnd: isize) -> Vec<LiveRewardEvent> {
        if self.automation_running.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let tick = now_ms();
        let Some(handle) = self.game.lock().clone() else {
            let mut s = self.state.lock();
            s.last_live_tick_ms = tick;
            s.last_live_foreground = false;
            return Vec::new();
        };

        let fg = get_foreground_hwnd();
        let game_visible_active = (fg == handle.id.hwnd
            || (companion_hwnd != 0 && fg == companion_hwnd))
            && handle.is_minimized() != Some(true);

        if !game_visible_active {
            let mut s = self.state.lock();
            s.last_live_tick_ms = tick;
            s.last_live_foreground = false;
            if s.last_live_inactive_since_ms == 0 {
                s.last_live_inactive_since_ms = tick;
            }
            if tick - s.last_live_inactive_since_ms > 5000 {
                s.reward_gate.reset();
            } else {
                s.reward_gate.clear_pending();
            }
            return Vec::new();
        }

        let need_uid = {
            let mut s = self.state.lock();
            s.last_live_inactive_since_ms = 0;
            let need = !s.account_verified || tick - s.last_uid_ocr_ms >= 3000;
            if need {
                s.last_uid_ocr_ms = tick;
            }
            need
        };

        let img = match capture_normalized_1080p(&handle) {
            Ok(img) => img,
            Err(_) => {
                let mut s = self.state.lock();
                s.last_live_tick_ms = tick;
                s.last_live_foreground = true;
                if need_uid {
                    s.last_live_uid_seen = false;
                }
                return Vec::new();
            }
        };
        let frame = read_field_reward_frame_opts(&img, &self.assets.chipo_catalog.items, need_uid);

        let (confirmed_list, account, verified) = {
            let mut s = self.state.lock();
            s.last_live_tick_ms = tick;
            s.last_live_foreground = true;
            if need_uid {
                s.last_live_uid_seen = frame.account_hash.is_some();
            }
            if let Some(ref hash) = frame.account_hash {
                s.last_live_uid_hash = Some(hash.clone());
            }
            if let Some(hash) = frame.account_hash {
                if hash != s.active_account {
                    if s.candidate_account.as_deref() == Some(hash.as_str()) {
                        s.candidate_samples += 1;
                    } else {
                        s.candidate_account = Some(hash.clone());
                        s.candidate_samples = 1;
                    }
                    if s.candidate_samples >= 3 {
                        s.active_account = hash.clone();
                        s.account_verified = true;
                        let _ = self.store.ensure_account(&hash);
                        let _ = self.store.migrate_local_chipo_if_empty(&hash);
                        if let Ok(json) = serde_json::to_string(&hash) {
                            let _ = self.store.set_setting("last_verified_account", &json);
                        }
                        let mut t = self.telemetry.lock();
                        t.active_account_hash = Some(hash);
                        t.account_verified = true;
                    }
                } else {
                    s.candidate_account = None;
                    s.candidate_samples = 0;
                }
            }

            s.last_live_strip_hits = frame.raw_card_hits.len();
            if frame.progress_text || !frame.raw_card_hits.is_empty() {
                s.last_live_raw_lines = frame.raw_card_hits.clone();
            }

            let confirmed = s
                .reward_gate
                .observe_many(&frame.notices, frame.progress_text);
            let account = s.active_account.clone();
            let verified = s.account_verified;
            (confirmed, account, verified)
        };

        let mut events = Vec::new();
        for confirmed in confirmed_list {
            if self
                .store
                .record_live_chipo_reward(&account, &confirmed.species_id, confirmed.remaining)
                .unwrap_or(false)
            {
                let summary = format!(
                    "{}({}) rem={}",
                    confirmed.species_name, confirmed.species_id, confirmed.remaining
                );
                {
                    let mut s = self.state.lock();
                    s.live_reward_count = s.live_reward_count.saturating_add(1);
                    s.last_live_rewards.push(summary);
                    if s.last_live_rewards.len() > 6 {
                        let excess = s.last_live_rewards.len() - 6;
                        s.last_live_rewards.drain(0..excess);
                    }
                }
                events.push(LiveRewardEvent {
                    account_hash: account.clone(),
                    account_verified: verified,
                    species_id: confirmed.species_id,
                    species_name: confirmed.species_name,
                    remaining: confirmed.remaining,
                });
            }
        }
        events
    }

    pub fn stop_automation(&self) {
        self.automation_cancel.store(true, Ordering::Relaxed);
    }

    /// Automated in-game account profile reader (Star Level, Home Level, Main Story).
    pub fn run_read_account_info<F>(&self, mut emit: F) -> Result<()>
    where
        F: FnMut(AutomationProgressEvent),
    {
        if self.automation_running.swap(true, Ordering::SeqCst) {
            bail!("已有自动化任务正在运行。");
        }
        self.automation_cancel.store(false, Ordering::Relaxed);
        let started = Instant::now();
        let res = self.read_account_inner(started, &mut emit);
        self.automation_running.store(false, Ordering::SeqCst);
        if let Err(ref e) = res {
            emit(AutomationProgressEvent {
                task: "read_account".into(),
                running: false,
                stage: format!("读取已中止：{e}"),
                confirmed: 0,
                total: 3,
                elapsed_ms: started.elapsed().as_millis() as i64,
                error: Some(e.to_string()),
                run_id: None,
            });
        }
        res
    }

    fn read_account_inner<F>(&self, started: Instant, emit: &mut F) -> Result<()>
    where
        F: FnMut(AutomationProgressEvent),
    {
        let report = |stage: &str, done: usize, emit: &mut F| {
            emit(AutomationProgressEvent {
                task: "read_account".into(),
                running: true,
                stage: stage.into(),
                confirmed: done,
                total: 3,
                elapsed_ms: started.elapsed().as_millis() as i64,
                error: None,
                run_id: None,
            });
        };

        if self.game.lock().is_none() {
            self.connect_game().map_err(|e| anyhow::anyhow!(e))?;
        }
        let game = self
            .game
            .lock()
            .clone()
            .ok_or_else(|| anyhow::anyhow!("未连接游戏窗口"))?;
        let client = game.activate()?;
        std::thread::sleep(Duration::from_millis(250));

        let check_stop = || -> Result<()> {
            if self.automation_cancel.load(Ordering::Relaxed) || is_f8_pressed() {
                bail!("用户主动结束操作。");
            }
            Ok(())
        };

        report("正在识别当前游戏页面与账号…", 0, emit);
        let first = capture_normalized_1080p(&game)?;
        let account = read_hud_uid_hash(&first)
            .unwrap_or_else(|| self.state.lock().active_account.clone());
        let mut star_level = None;
        let mut home_level = read_home_level(&first);

        check_stop()?;
        if !is_profile(&first) {
            report("正在打开个人菜单读取星识等级…", 1, emit);
            game.send_key(client, 0x1B)?; // VK_ESCAPE
            std::thread::sleep(Duration::from_millis(700));
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            check_stop()?;
            if let Ok(img) = capture_normalized_1080p(&game) {
                if let Some(lv) = read_star_level(&img) {
                    star_level = Some(lv);
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(220));
        }

        // Save whatever we read immediately
        let _ = self
            .store
            .update_account_info(&account, star_level, home_level, None, None, None);

        check_stop()?;
        // Try reading Home level if not already read
        if home_level.is_none() {
            report("正在进入家园读取家园等级…", 2, emit);
            let _ = game.click_ref(client, 775, 995, 65);
            std::thread::sleep(Duration::from_millis(750));
            if let Ok(img) = capture_normalized_1080p(&game) {
                if read_account_page(&img) == Some(AccountPage::HomeEntry) {
                    let _ = game.click_ref(client, 1258, 662, 65);
                    let load_end = Instant::now() + Duration::from_secs(30);
                    while Instant::now() < load_end {
                        check_stop()?;
                        if let Ok(frame) = capture_normalized_1080p(&game) {
                            if !is_loading_screen(
                                &frame,
                                Rect {
                                    x: 0,
                                    y: 0,
                                    width: 1920,
                                    height: 1080,
                                },
                            ) && is_own_home(&frame)
                            {
                                home_level = read_home_level(&frame);
                                if home_level.is_some() {
                                    break;
                                }
                            }
                        }
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    if home_level.is_some() {
                        let _ = self.store.update_account_info(
                            &account,
                            star_level,
                            home_level,
                            None,
                            None,
                            None,
                        );
                        // Leave home back to world
                        let _ = game.send_key(client, 0x48); // H
                        std::thread::sleep(Duration::from_millis(700));
                        if let Ok(p) = capture_normalized_1080p(&game) {
                            if read_account_page(&p) == Some(AccountPage::HomeExit) {
                                let _ = game.click_ref(client, 1258, 662, 65);
                            }
                        }
                    }
                }
            }
        }

        emit(AutomationProgressEvent {
            task: "read_account".into(),
            running: false,
            stage: format!(
                "账号读取完成 · 星识 {} · 家园 {}",
                star_level.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                home_level.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
            ),
            confirmed: 3,
            total: 3,
            elapsed_ms: started.elapsed().as_millis() as i64,
            error: None,
            run_id: None,
        });
        Ok(())
    }

    /// Automated Starbond Catalog (星临图志) scanner & supplement runner.
    pub fn run_catalog_scan<F>(&self, supplement_run_id: Option<String>, mut emit: F) -> Result<()>
    where
        F: FnMut(AutomationProgressEvent),
    {
        if self.automation_running.swap(true, Ordering::SeqCst) {
            bail!("已有自动化任务正在运行。");
        }
        self.automation_cancel.store(false, Ordering::Relaxed);
        let started = Instant::now();
        let res = self.scan_catalog_inner(supplement_run_id, started, &mut emit);
        self.automation_running.store(false, Ordering::SeqCst);
        if let Err(ref e) = res {
            emit(AutomationProgressEvent {
                task: "catalog_scan".into(),
                running: false,
                stage: format!("图鉴扫描中止：{e}"),
                confirmed: 0,
                total: self.assets.chipo_catalog.items.len(),
                elapsed_ms: started.elapsed().as_millis() as i64,
                error: Some(e.to_string()),
                run_id: None,
            });
        }
        res
    }

    fn scan_catalog_inner<F>(
        &self,
        supplement_run_id: Option<String>,
        started: Instant,
        emit: &mut F,
    ) -> Result<()>
    where
        F: FnMut(AutomationProgressEvent),
    {
        let catalog = &self.assets.chipo_catalog.items;
        let indexes: HashMap<String, usize> = catalog
            .iter()
            .enumerate()
            .map(|(i, s)| (s.number.clone(), i))
            .collect();

        let mut records: HashMap<String, ScannedEntryRecord> = HashMap::new();
        let is_supplement = supplement_run_id.is_some();
        if let Some(ref prev_id) = supplement_run_id {
            if let Ok(prev) = self.store.get_scan_run_records(prev_id) {
                for r in prev {
                    records.insert(r.species_id.clone(), r);
                }
            }
        }
        let initial_count = records.len();

        if self.game.lock().is_none() {
            self.connect_game().map_err(|e| anyhow::anyhow!(e))?;
        }
        let game = self
            .game
            .lock()
            .clone()
            .ok_or_else(|| anyhow::anyhow!("未连接游戏窗口"))?;
        let client = game.activate()?;
        std::thread::sleep(Duration::from_millis(250));

        let check_stop = || -> Result<()> {
            if self.automation_cancel.load(Ordering::Relaxed) || is_f8_pressed() {
                bail!("已按 F8 或手动停止扫描");
            }
            Ok(())
        };

        let first = capture_normalized_1080p(&game)?;
        let account_before = if is_hud(&first) {
            read_hud_uid_hash(&first)
        } else {
            None
        };

        // Ensure we are inside CatalogDetail
        let mut page = read_catalog_page(&first);
        if page.is_none() {
            emit(AutomationProgressEvent {
                task: "catalog_scan".into(),
                running: true,
                stage: if is_supplement {
                    "正在打开星临图志准备补扫漏项…".into()
                } else {
                    "正在打开星临图志…".into()
                },
                confirmed: records.len(),
                total: catalog.len(),
                elapsed_ms: started.elapsed().as_millis() as i64,
                error: None,
                run_id: None,
            });
            if !is_profile(&first) {
                game.send_key(client, 0x1B)?;
                std::thread::sleep(Duration::from_millis(700));
            }
            game.click_ref(client, 1344, 995, 65)?;
            std::thread::sleep(Duration::from_millis(900));
            let img = capture_normalized_1080p(&game)?;
            page = read_catalog_page(&img);
        }

        if page == Some(AccountPage::CatalogList) {
            // Enter first discovered card detail
            game.click_ref(client, 225, 257, 65)?;
            std::thread::sleep(Duration::from_millis(800));
        }

        let scroll_rail_notches = |total_notches: i32| -> Result<()> {
            let sign = total_notches.signum();
            let mut rem = total_notches.abs();
            while rem > 0 {
                let chunk = rem.min(6) * sign;
                game.scroll_catalog(client, chunk)?;
                rem -= chunk.abs();
                std::thread::sleep(Duration::from_millis(18));
            }
            std::thread::sleep(Duration::from_millis(240));
            Ok(())
        };

        let read_single_card = |card: &starbond_ocr::CatalogRailCard,
                                records: &mut HashMap<String, ScannedEntryRecord>,
                                emit: &mut F|
         -> Result<()> {
            if records.contains_key(&card.species_id) {
                return Ok(());
            }
            let sp = &catalog[card.index];
            if card.undiscovered == Some(true) {
                records.insert(
                    sp.id.clone(),
                    ScannedEntryRecord {
                        species_id: sp.id.clone(),
                        status: StarbondStatus::Undiscovered,
                        remaining: None,
                    },
                );
                return Ok(());
            }
            if sp.reward_goal == 0 {
                records.insert(
                    sp.id.clone(),
                    ScannedEntryRecord {
                        species_id: sp.id.clone(),
                        status: StarbondStatus::NoReward,
                        remaining: None,
                    },
                );
                return Ok(());
            }
            emit(AutomationProgressEvent {
                task: "catalog_scan".into(),
                running: true,
                stage: format!("正在读取 {}…（按住 F8 可急停）", sp.label()),
                confirmed: records.len(),
                total: catalog.len(),
                elapsed_ms: started.elapsed().as_millis() as i64,
                error: None,
                run_id: None,
            });
            game.click_ref(client, card.click_x, card.click_y, 45)?;
            for wait_ms in [160u64, 210, 260] {
                check_stop()?;
                std::thread::sleep(Duration::from_millis(wait_ms));
                if let Ok(detail) = capture_normalized_1080p(&game) {
                    if let Some((st, rem)) = read_catalog_detail_reward(&detail, sp) {
                        records.insert(
                            sp.id.clone(),
                            ScannedEntryRecord {
                                species_id: sp.id.clone(),
                                status: st,
                                remaining: rem,
                            },
                        );
                        break;
                    }
                }
            }
            Ok(())
        };

        // Helper closure for main scan + targeted supplement/retry so early stop still archives resumable partial progress
        let scan_result: Result<()> = (|| {
            if !is_supplement {
                // Rewind rail to index 0 before full scan
                for _ in 0..16 {
                    check_stop()?;
                    let img = capture_normalized_1080p(&game)?;
                    let cards = read_catalog_rail(&img, catalog, &indexes);
                    let Some(first_card) = cards.first() else {
                        break;
                    };
                    if first_card.index == 0 {
                        break;
                    }
                    let back = -((first_card.index as i32 * 4 + 8).clamp(30, 240));
                    scroll_rail_notches(back)?;
                }

                let mut stalled = 0usize;
                let mut furthest = 0usize;
                for _step in 0..90 {
                    check_stop()?;
                    let img = capture_normalized_1080p(&game)?;
                    let cards = read_catalog_rail(&img, catalog, &indexes);
                    if cards.is_empty() {
                        stalled += 1;
                        if stalled >= 4 {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    // Recover if a batch scroll overshot unread cards
                    if furthest > 0 && cards[0].index > furthest + 1 {
                        let gap = (cards[0].index - furthest) as i32;
                        scroll_rail_notches(-(gap * 4).clamp(8, 30))?;
                        continue;
                    }
                    for card in &cards {
                        check_stop()?;
                        read_single_card(card, &mut records, emit)?;
                    }
                    let end_idx = cards.last().map(|c| c.index).unwrap_or(0);
                    if end_idx + 1 >= catalog.len() {
                        break;
                    }
                    if end_idx > furthest {
                        furthest = end_idx;
                        stalled = 0;
                    } else {
                        stalled += 1;
                        if stalled >= 3 {
                            break;
                        }
                    }
                    scroll_rail_notches(30)?;
                }
            }

            // Targeted retry & supplement pass: directly seek only missing indices (续扫 / 补扫漏项 + 尾项补读)
            let pending = pending_catalog_indices(catalog, &records);
            for target_idx in pending {
                check_stop()?;
                let sp_label = catalog[target_idx].label();
                emit(AutomationProgressEvent {
                    task: "catalog_scan".into(),
                    running: true,
                    stage: format!("正在回找待确认条目 {sp_label}…（按住 F8 可急停）"),
                    confirmed: records.len(),
                    total: catalog.len(),
                    elapsed_ms: started.elapsed().as_millis() as i64,
                    error: None,
                    run_id: None,
                });
                let mut last_scroll = 0i32;
                let mut stationary = 0usize;
                for _attempt in 0..8 {
                    check_stop()?;
                    let img = capture_normalized_1080p(&game)?;
                    let cards = read_catalog_rail(&img, catalog, &indexes);
                    if cards.is_empty() {
                        std::thread::sleep(Duration::from_millis(200));
                        continue;
                    }
                    if let Some(hit) = cards.iter().find(|c| c.index == target_idx) {
                        read_single_card(hit, &mut records, emit)?;
                        if records.contains_key(&hit.species_id) {
                            break;
                        }
                    }
                    let first_i = cards[0].index as i32;
                    let last_i = cards[cards.len() - 1].index as i32;
                    let next_scroll = if stationary == 1 {
                        -last_scroll.signum() * 4
                    } else {
                        catalog_retry_scroll_notches(first_i, last_i, target_idx as i32, last_scroll)
                    };
                    if next_scroll == 0 {
                        break;
                    }
                    scroll_rail_notches(next_scroll)?;
                    let after = capture_normalized_1080p(&game)
                        .ok()
                        .map(|im| read_catalog_rail(&im, catalog, &indexes))
                        .unwrap_or_default();
                    let moved = after
                        .first()
                        .zip(after.last())
                        .is_some_and(|(a, b)| a.index as i32 != first_i || b.index as i32 != last_i);
                    stationary = if moved { 0 } else { stationary + 1 };
                    last_scroll = next_scroll;
                    if stationary >= 2 {
                        break;
                    }
                }
            }
            Ok(())
        })();

        let active_acc = self.state.lock().active_account.clone();
        let target_acc_owned = account_before.unwrap_or(active_acc);
        if target_acc_owned != LOCAL_ACCOUNT_HASH {
            if let Ok(json) = serde_json::to_string(&target_acc_owned) {
                let _ = self.store.set_setting("last_verified_account", &json);
            }
        }
        let target_acc = Some(target_acc_owned.as_str());
        let newly_confirmed = records.len().saturating_sub(initial_count);
        let list: Vec<ScannedEntryRecord> = records.values().cloned().collect();

        if let Err(err) = scan_result {
            // Preserve partial scan progress as a resumable archive without overwriting previous active catalog!
            if newly_confirmed > 0 {
                let _ = self.store.save_scan_run(
                    target_acc,
                    false,
                    is_supplement,
                    false,
                    catalog.len() as i32,
                    started.elapsed().as_millis() as i64,
                    &list,
                );
                bail!(
                    "{err}（已保存 {}/{} 种半程进度，下次可直接点击「补扫漏项」续扫）",
                    list.len(),
                    catalog.len()
                );
            }
            return Err(err);
        }

        let is_complete = list.len() >= catalog.len();
        let summary = self.store.save_scan_run(
            target_acc,
            !list.is_empty(),
            is_supplement,
            is_complete,
            catalog.len() as i32,
            started.elapsed().as_millis() as i64,
            &list,
        )?;

        let remaining_labels: Vec<String> = catalog
            .iter()
            .filter(|s| !records.contains_key(&s.id))
            .take(5)
            .map(|s| s.label())
            .collect();
        let missing_count = catalog.len().saturating_sub(list.len());
        let suffix = if missing_count == 0 {
            String::new()
        } else {
            let more = if missing_count > remaining_labels.len() { " 等" } else { "" };
            format!(
                " · 尚缺 {missing_count} 种（{}{more}，可点「补扫漏项」续扫）",
                remaining_labels.join("、")
            )
        };

        emit(AutomationProgressEvent {
            task: "catalog_scan".into(),
            running: false,
            stage: format!(
                "{} · 确认 {}/{} 种 · 用时 {:.1}s{suffix}",
                if is_supplement { "补扫完成" } else { "扫描完成" },
                summary.confirmed_count,
                summary.total_count,
                summary.elapsed_ms as f64 / 1000.0
            ),
            confirmed: summary.confirmed_count as usize,
            total: summary.total_count as usize,
            elapsed_ms: summary.elapsed_ms,
            error: None,
            run_id: Some(summary.run_id),
        });
        Ok(())
    }
}

pub fn pending_catalog_indices(
    catalog: &[starbond_domain::ChipoSpecies],
    recorded: &HashMap<String, ScannedEntryRecord>,
) -> Vec<usize> {
    (0..catalog.len())
        .rev()
        .filter(|&i| !recorded.contains_key(&catalog[i].id))
        .collect()
}

pub fn catalog_retry_scroll_notches(
    first: i32,
    last: i32,
    target: i32,
    previous_scroll: i32,
) -> i32 {
    let offset = target - (first + last) / 2;
    if offset == 0 {
        return if previous_scroll < 0 { 4 } else { -4 };
    }
    let dir = offset.signum();
    let mut notches = (offset.abs() * 4).clamp(4, 240);
    if previous_scroll != 0 && previous_scroll.signum() != dir {
        notches = (notches / 2).max(4);
    }
    dir * notches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_scroll_narrows_step_when_reversing_direction() {
        assert_eq!(catalog_retry_scroll_notches(10, 16, 23, 0), 40);
        assert_eq!(catalog_retry_scroll_notches(20, 26, 18, 40), -10);
        assert_eq!(catalog_retry_scroll_notches(10, 16, 13, 12), -4);
    }

    #[test]
    fn resolve_initial_account_recovers_and_backfills_missing_setting() {
        let store = AtlasStore::open_in_memory().unwrap();
        // Fresh store with only `local` -> falls back to unverified `local`
        assert_eq!(
            resolve_initial_account(&store),
            (LOCAL_ACCOUNT_HASH.to_string(), false)
        );
        assert_eq!(store.get_setting("last_verified_account").unwrap(), None);

        // Simulate legacy DB upgrade: verified account row exists in `accounts`, but `settings` has no key
        let verified_uid = "575AF866358EE6B5EC39D54B39FCF33888A5F377AA8EDD0D16358854C98E7AFA";
        store.ensure_account(verified_uid).unwrap();
        assert_eq!(store.get_setting("last_verified_account").unwrap(), None);

        let (resolved, is_verified) = resolve_initial_account(&store);
        assert_eq!(resolved, verified_uid);
        assert!(is_verified);

        // Must immediately backfill `settings["last_verified_account"]`
        let saved = store.get_setting("last_verified_account").unwrap().unwrap();
        let parsed: String = serde_json::from_str(&saved).unwrap();
        assert_eq!(parsed, verified_uid);

        // Once setting is present, explicit setting takes priority over another verified account
        let explicit_uid = "11112222333344445555666677778888";
        store
            .set_setting(
                "last_verified_account",
                &serde_json::to_string(explicit_uid).unwrap(),
            )
            .unwrap();
        assert_eq!(
            resolve_initial_account(&store),
            (explicit_uid.to_string(), true)
        );
    }

    #[test]
    fn direct_absence_only_allows_chipo_puzzle_umi_and_astraxiom() {
        assert!(supports_direct_absence(WikiFeature::ChipoPuzzle));
        assert!(supports_direct_absence(WikiFeature::Umi));
        assert!(supports_direct_absence(WikiFeature::Astraxiom));

        // ExplorationChallenge retains its icon with a green check upon completion -> MUST be excluded
        assert!(!supports_direct_absence(WikiFeature::ExplorationChallenge));
        assert!(!supports_direct_absence(WikiFeature::FixedChest));
        assert!(!supports_direct_absence(WikiFeature::Reading));
        assert!(!supports_direct_absence(WikiFeature::None));
        assert!(!supports_direct_absence(WikiFeature::StarNode));
        assert!(!supports_direct_absence(WikiFeature::SimpleNode));
        assert!(!supports_direct_absence(WikiFeature::TeleportPortal));
    }
}
