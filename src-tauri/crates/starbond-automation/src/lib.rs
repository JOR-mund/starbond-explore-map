pub mod shiny_guard;
pub use shiny_guard::{SHINY_WORLD3D_ALWAYS_PRECHECK, ShinyRadarGuard, ShinyWorldContext};

use anyhow::{Result, bail};
use base64::Engine as _;
use image::{ImageFormat, RgbImage};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use starbond_capture::{
    MinimapCropTracker, MinimapExtractDiagnostics, capture_client_rgb, capture_normalized_1080p,
    capture_window_rgb, is_loading_screen,
};
use starbond_domain::{
    CaptureMatchProfile, ChipoAreaRosterFile, ChipoCatalogFile, LOCAL_ACCOUNT_HASH, MapCatalogFile,
    MapDataset, MapDefinition, MapPoint, PointCompletionKind, PresetRouteDetail, ResolutionTier,
    RouteCatalogFile, ShinyRadarState, ShinySightingEvent, StarbondStatus, TeleportAnchor,
    TrackingTelemetry, WikiFeature,
};
use starbond_ocr::{
    AccountPage, RecognitionState, RewardNoticeGate, RewardStripSignature, check_chinese_ocr,
    compute_reward_strip_signature_in_rect, is_hud, is_own_home, is_profile, read_account_page,
    read_catalog_detail_reward, read_catalog_page, read_catalog_rail,
    read_field_reward_frame_in_rect, read_home_level, read_hud_uid, read_star_level,
    reward_strip_visually_unchanged, uid_edit_distance,
};
use starbond_storage::{AtlasStore, ScannedEntryRecord};
use starbond_vision::{
    ASTRAXIOM_DIRECT_ABSENT_INNER_RADIUS, ASTRAXIOM_DIRECT_ABSENT_RADIUS, ASTRAXIOM_RADIUS,
    AbsoluteMatch, CHALLENGE_CHECK_RADIUS, DIRECT_ABSENT_INNER_RADIUS, DIRECT_ABSENT_RADIUS,
    DirectAbsenceTracker, DisappearanceTracker, GrayRaster, INNER_VIEW_RADIUS, Landmark,
    MINI_CENTER, MINI_SIZE, MiniFrame, MinimapGlyph, OUTER_VIEW_RADIUS, Point2, Presence,
    Similarity, SpotClearStatus, blue_overlay_mask, check_minimap_spot_clear,
    detect_shiny_in_minimap, detect_shiny_in_world_3d_subrect, find_absolute_north_fast,
    find_absolute_rotated_with_hint, has_challenge_green_check, inside_map, inside_mini,
    match_frame_motion_locked, observe_icon_template_in_range, refine_local_anchor_with_rotation,
    register_icon_template, register_icon_template_in_range, try_fit_calibration,
};
use starbond_win32::{GameWindowHandle, HotkeySpec, Rect, find_game_window, get_foreground_hwnd};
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
    /// Pre-indexed encounter point indices per map so the 90ms tracker never scans all 12,800+ points.
    pub encounter_indices: HashMap<String, Vec<usize>>,
    /// Pre-indexed ExplorationChallenge indices per map for neighbor green-check disambiguation.
    pub challenge_indices: HashMap<String, Vec<usize>>,
    /// Encounter point IDs that sit within 36 world units (~16px) of a permanent minimap icon
    /// (teleport anchor / star node / exploration challenge) and therefore must skip Channel C.
    pub static_occluder_conflicts: HashMap<String, HashSet<String>>,
    pub chipo_catalog: ChipoCatalogFile,
    pub area_roster: ChipoAreaRosterFile,
    pub route_catalog: RouteCatalogFile,
    pub route_details: HashMap<String, PresetRouteDetail>,
    rasters: Mutex<HashMap<String, Arc<GrayRaster>>>,
    glyphs: Mutex<HashMap<WikiFeature, Arc<MinimapGlyph>>>,
}

fn is_permanent_minimap_occluder(p: &MapPoint) -> bool {
    matches!(
        p.icon,
        WikiFeature::StarNode
            | WikiFeature::SimpleNode
            | WikiFeature::TeleportPortal
            | WikiFeature::ExplorationChallenge
    ) || p.feature == WikiFeature::ExplorationChallenge
}

fn read_json(root: &std::path::Path, rel: &str) -> Result<String> {
    let p = root.join(rel);
    let raw = std::fs::read_to_string(&p)
        .map_err(|e| anyhow::anyhow!("无法读取资产文件 {}: {e}", p.display()))?;
    Ok(raw.trim_start_matches('\u{feff}').to_string())
}

impl AssetRepository {
    pub fn load(root: PathBuf) -> Result<Self> {
        let read_asset = |rel: &str| -> Result<String> { read_json(&root, rel) };
        let catalog: MapCatalogFile = serde_json::from_str(&read_asset("maps/catalog.json")?)?;
        let mut maps = HashMap::new();
        let mut anchors = HashMap::new();
        let mut encounter_indices = HashMap::new();
        let mut challenge_indices = HashMap::new();
        let mut static_occluder_conflicts = HashMap::new();
        for m in &catalog.maps {
            let ds: MapDataset =
                serde_json::from_str(&read_asset(&format!("maps/{}.json", m.id))?)?;
            let anc = TeleportAnchor::build(&ds.points);
            let enc_idx: Vec<usize> = ds
                .points
                .iter()
                .enumerate()
                .filter(|(_, p)| p.feature.is_encounter())
                .map(|(i, _)| i)
                .collect();
            let ch_idx: Vec<usize> = enc_idx
                .iter()
                .copied()
                .filter(|&i| ds.points[i].feature == WikiFeature::ExplorationChallenge)
                .collect();
            let occluders: Vec<(String, f64, f64)> = ds
                .points
                .iter()
                .filter(|p| is_permanent_minimap_occluder(p))
                .map(|p| (p.id.clone(), p.x, p.y))
                .collect();
            let mut conflicts = HashSet::new();
            for &idx in &enc_idx {
                let p = &ds.points[idx];
                if !supports_direct_absence(p.feature) {
                    continue;
                }
                let blocked = occluders.iter().any(|(oid, ox, oy)| {
                    oid != &p.id && (ox - p.x).hypot(oy - p.y) <= 18.0
                });
                if blocked {
                    conflicts.insert(p.id.clone());
                }
            }
            anchors.insert(m.id.clone(), anc);
            encounter_indices.insert(m.id.clone(), enc_idx);
            challenge_indices.insert(m.id.clone(), ch_idx);
            static_occluder_conflicts.insert(m.id.clone(), conflicts);
            maps.insert(m.id.clone(), ds);
        }
        let chipo_catalog: ChipoCatalogFile =
            serde_json::from_str(&read_asset("chipo/catalog.json")?)?;
        let area_roster: ChipoAreaRosterFile =
            serde_json::from_str(&read_asset("chipo/area-roster.json")?)?;
        let route_catalog_path = root.join("routes/catalog.json");
        let (route_catalog, route_details) = if route_catalog_path.exists() {
            match read_asset("routes/catalog.json").and_then(|text| {
                serde_json::from_str::<RouteCatalogFile>(&text).map_err(Into::into)
            }) {
                Ok(mut route_catalog) => {
                    let mut route_details = HashMap::with_capacity(route_catalog.routes.len());
                    let mut valid_routes = Vec::with_capacity(route_catalog.routes.len());
                    for summary in route_catalog.routes {
                        match read_asset(&summary.file).and_then(|text| {
                            serde_json::from_str::<PresetRouteDetail>(&text).map_err(Into::into)
                        }) {
                            Ok(detail) => {
                                route_details.insert(summary.id.clone(), detail);
                                valid_routes.push(summary);
                            }
                            Err(err) => {
                                eprintln!(
                                    "[starbond-automation] 跳过损坏或缺失的路线资产 {} ({}): {err}",
                                    summary.id, summary.file
                                );
                            }
                        }
                    }
                    route_catalog.routes = valid_routes;
                    (route_catalog, route_details)
                }
                Err(err) => {
                    eprintln!(
                        "[starbond-automation] 跳过损坏的路线目录 routes/catalog.json: {err}"
                    );
                    (RouteCatalogFile::default(), HashMap::new())
                }
            }
        } else {
            (RouteCatalogFile::default(), HashMap::new())
        };

        Ok(Self {
            root,
            catalog,
            maps,
            anchors,
            encounter_indices,
            challenge_indices,
            static_occluder_conflicts,
            chipo_catalog,
            area_roster,
            route_catalog,
            route_details,
            rasters: Mutex::new(HashMap::new()),
            glyphs: Mutex::new(HashMap::new()),
        })
    }

    pub fn get_raster(&self, map_id: &str) -> Result<Arc<GrayRaster>> {
        const MAX_GRID_TILES: u32 = 64;
        const MAX_MOSAIC_PX: u32 = 16_384;

        if let Some(cached) = self.rasters.lock().get(map_id).cloned() {
            return Ok(cached);
        }
        let ds = self
            .maps
            .get(map_id)
            .ok_or_else(|| anyhow::anyhow!("未知地图 {map_id}"))?;
        let raster = if let Some(ref ov) = ds.map.overview_image {
            let img = image::open(self.root.join(ov))?.to_rgb8();
            if img.width() < 2 || img.height() < 2 {
                bail!(
                    "地图 {map_id} 概览底图尺寸无效: {}×{}",
                    img.width(),
                    img.height()
                );
            }
            GrayRaster::from_rgb(img.width() as usize, img.height() as usize, 1.0, img.as_raw())
        } else if let Some(ref grid) = ds.map.tile_grid {
            if grid.right < grid.left || grid.bottom < grid.top {
                bail!(
                    "地图 {map_id} 瓦片网格范围无效: x=[{}..={}], y=[{}..={}]",
                    grid.left,
                    grid.right,
                    grid.top,
                    grid.bottom
                );
            }
            let cols_i64 = i64::from(grid.right)
                .checked_sub(i64::from(grid.left))
                .and_then(|d| d.checked_add(1))
                .ok_or_else(|| anyhow::anyhow!("地图 {map_id} 瓦片列数溢出"))?;
            let rows_i64 = i64::from(grid.bottom)
                .checked_sub(i64::from(grid.top))
                .and_then(|d| d.checked_add(1))
                .ok_or_else(|| anyhow::anyhow!("地图 {map_id} 瓦片行数溢出"))?;
            let cols = u32::try_from(cols_i64)
                .ok()
                .filter(|&c| (1..=MAX_GRID_TILES).contains(&c))
                .ok_or_else(|| anyhow::anyhow!("地图 {map_id} 瓦片列数超界: {cols_i64}"))?;
            let rows = u32::try_from(rows_i64)
                .ok()
                .filter(|&r| (1..=MAX_GRID_TILES).contains(&r))
                .ok_or_else(|| anyhow::anyhow!("地图 {map_id} 瓦片行数超界: {rows_i64}"))?;
            let mosaic_w = cols
                .checked_mul(256)
                .filter(|&w| (2..=MAX_MOSAIC_PX).contains(&w))
                .ok_or_else(|| anyhow::anyhow!("地图 {map_id} 拼接宽度超界"))?;
            let mosaic_h = rows
                .checked_mul(256)
                .filter(|&h| (2..=MAX_MOSAIC_PX).contains(&h))
                .ok_or_else(|| anyhow::anyhow!("地图 {map_id} 拼接高度超界"))?;
            let wpp = MapDefinition::units_per_tile(grid.zoom) / 256.0;
            if !wpp.is_finite() || wpp <= 0.0 {
                bail!("地图 {map_id} 瓦片像素比例无效: {wpp}");
            }
            let mut mosaic = RgbImage::from_pixel(mosaic_w, mosaic_h, image::Rgb([24, 30, 34]));
            for ty in grid.top..=grid.bottom {
                for tx in grid.left..=grid.right {
                    let tile_path = self.root.join(format!(
                        "maps/tiles/{}/{}/{}_{}.png",
                        map_id, grid.zoom, tx, ty
                    ));
                    if let Ok(tile) = image::open(&tile_path) {
                        let rgb = tile.to_rgb8();
                        let ox = ((i64::from(tx) - i64::from(grid.left)) as u32).saturating_mul(256);
                        let oy = ((i64::from(ty) - i64::from(grid.top)) as u32).saturating_mul(256);
                        image::imageops::overlay(&mut mosaic, &rgb, ox as i64, oy as i64);
                    }
                }
            }
            if mosaic.width() < 2 || mosaic.height() < 2 {
                bail!(
                    "地图 {map_id} 拼接底图尺寸无效: {}×{}",
                    mosaic.width(),
                    mosaic.height()
                );
            }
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
    #[serde(default)]
    pub last_client_size: Option<(i32, i32)>,
    #[serde(default)]
    pub last_resolution_tier: Option<ResolutionTier>,
    #[serde(default)]
    pub last_minimap_diagnostics: Option<MinimapExtractDiagnostics>,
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

#[derive(Debug, Clone)]
struct PendingAbsenceConfirm {
    point_id: String,
    point_name: String,
    feature: WikiFeature,
    world_pos: Point2,
    reason: String,
    is_direct: bool,
}

struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn meets_phase4_anchor_gate(tier: ResolutionTier, score: f64, margin: f64) -> bool {
    let p4_profile = CaptureMatchProfile::for_tier(tier);
    match p4_profile.tier {
        ResolutionTier::Compact720 => {
            (score >= 0.75 && margin >= 0.09) || (score >= 0.72 && margin >= 0.16)
        }
        ResolutionTier::Standard1080 | ResolutionTier::HighRes => {
            (score >= 0.80 && margin >= 0.09) || (score >= 0.76 && margin >= 0.16)
        }
    }
}

fn timer_elapsed_or_clock_jumped_back(now_ms: i64, last_ms: i64, interval_ms: i64) -> bool {
    now_ms < last_ms || now_ms.saturating_sub(last_ms) >= interval_ms
}

fn update_challenge_check_streak(
    prev: Option<(u32, i64, i64, u64)>,
    tick_ms: i64,
    image_hash: u64,
) -> (bool, (u32, i64, i64, u64)) {
    let next = match prev {
        Some((count, first_ms, last_ms, last_hash))
            if tick_ms > last_ms && tick_ms.saturating_sub(last_ms) <= 1000 =>
        {
            if image_hash != 0 && image_hash == last_hash {
                return (false, (count, first_ms, last_ms, last_hash));
            }
            (count.saturating_add(1), first_ms, tick_ms, image_hash)
        }
        _ => (1, tick_ms, tick_ms, image_hash),
    };
    let confirmed = next.0 >= 3 && tick_ms.saturating_sub(next.1) >= 250;
    (confirmed, next)
}

fn is_live_reward_foreground_active(
    fg_hwnd: isize,
    game_hwnd: isize,
    companion_hwnd: isize,
    overlay_hwnd: isize,
    game_minimized: Option<bool>,
) -> bool {
    ((game_hwnd != 0 && fg_hwnd == game_hwnd)
        || (companion_hwnd != 0 && fg_hwnd == companion_hwnd)
        || (overlay_hwnd != 0 && fg_hwnd == overlay_hwnd))
        && game_minimized != Some(true)
}

const LIVE_CAPTURE_REUSE_MAX_AGE_MS: i64 = 320;
const FULL_SEARCH_COOLDOWN_MS: i64 = 3500;
const UNIX_MS_FLOOR: i64 = 1_000_000_000_000;

#[derive(Clone)]
struct CachedWindowCapture {
    captured_ms: i64,
    hwnd_raw: isize,
    client: Rect,
    rgb: Arc<RgbImage>,
}

/// Compute the completion timestamp for a 360° fallback search in the same clock domain as
/// `frame_tick_ms`. Live ticks use Unix epoch ms, so wall-clock `now_ms()` captures full
/// capture + search duration; low synthetic timestamps in offline unit tests advance by elapsed.
fn full_search_finished_ms(frame_tick_ms: i64, started: Instant) -> i64 {
    if frame_tick_ms >= UNIX_MS_FLOOR {
        now_ms().max(frame_tick_ms)
    } else {
        frame_tick_ms.saturating_add(started.elapsed().as_millis() as i64)
    }
}

/// Validate and clamp a game client sub-rectangle safely inside a captured full-window
/// RGB frame without copying any pixel bytes. Returns `None` if the origin or dimensions
/// are invalid/outside the image so callers fall back to `capture_client_rgb`.
fn clamp_client_rect_in_window(full: &RgbImage, client: Rect) -> Option<Rect> {
    let fw = i32::try_from(full.width()).ok()?;
    let fh = i32::try_from(full.height()).ok()?;
    if fw <= 0
        || fh <= 0
        || client.x < 0
        || client.y < 0
        || client.width <= 0
        || client.height <= 0
        || client.x >= fw
        || client.y >= fh
    {
        return None;
    }
    let cw = client.width.min(fw - client.x);
    let ch = client.height.min(fh - client.y);
    if cw <= 0 || ch <= 0 {
        return None;
    }
    Some(Rect {
        x: client.x,
        y: client.y,
        width: cw,
        height: ch,
    })
}

struct CachedEncounterSets {
    account: String,
    map_id: String,
    epoch: u64,
    completed_keys: HashSet<String>,
    ignored_keys: HashSet<String>,
    aerial_keys: HashSet<String>,
}

pub struct TrackerEngine {
    pub assets: Arc<AssetRepository>,
    pub store: Arc<AtlasStore>,
    crop_tracker: MinimapCropTracker,
    ocr_state: RecognitionState,
    game: Mutex<Option<GameWindowHandle>>,
    latest_capture: Mutex<Option<CachedWindowCapture>>,
    telemetry: Mutex<TrackingTelemetry>,
    state: Mutex<TrackerInner>,
    shiny_radar: Mutex<ShinyRadarGuard>,
    search_cancel: Arc<AtomicBool>,
    encounter_auto_complete_suppressed: AtomicBool,
    pub automation_running: Arc<AtomicBool>,
    pub automation_cancel: Arc<AtomicBool>,
    stop_hotkey: Mutex<Option<HotkeySpec>>,
    stop_hotkey_label: Mutex<String>,
}

#[derive(Debug, Default, Clone)]
struct HudAccountGuard {
    active_uid: Option<String>,
    candidate_hash: Option<String>,
    candidate_samples: u32,
    candidate_first_seen_ms: i64,
}

impl HudAccountGuard {
    fn reset_candidate(&mut self) {
        self.candidate_hash = None;
        self.candidate_samples = 0;
        self.candidate_first_seen_ms = 0;
    }

    fn reset_all(&mut self) {
        self.active_uid = None;
        self.reset_candidate();
    }

    /// Evaluate a dual-scale HUD UID observation and decide whether `active_account` should switch.
    /// Returns `Some(new_hash)` ONLY when consensus is strong enough to switch accounts.
    fn observe(
        &mut self,
        active_account: &str,
        account_verified: bool,
        observed_hash: &str,
        observed_uid: Option<&str>,
        candidate_is_known: bool,
        now_ms: i64,
    ) -> Option<String> {
        if observed_hash == active_account {
            if let Some(uid) = observed_uid {
                self.active_uid = Some(uid.to_string());
            }
            self.reset_candidate();
            return None;
        }

        // Guard 1: If we already verified an account and learned its raw UID in RAM,
        // reject any 1-2 digit OCR confusion (e.g. `14141783984` vs `14141785984`)
        // immediately so noisy HUD frames can NEVER accumulate into a phantom account switch.
        if account_verified {
            if let (Some(cur_uid), Some(new_uid)) = (self.active_uid.as_deref(), observed_uid) {
                if uid_edit_distance(cur_uid, new_uid) <= 2 {
                    self.reset_candidate();
                    return None;
                }
            }
        }

        if self.candidate_hash.as_deref() == Some(observed_hash) {
            self.candidate_samples = self.candidate_samples.saturating_add(1);
        } else {
            self.candidate_hash = Some(observed_hash.to_string());
            self.candidate_samples = 1;
            self.candidate_first_seen_ms = now_ms;
        }

        let elapsed = now_ms.saturating_sub(self.candidate_first_seen_ms);
        let ready = if !account_verified {
            // Initial lock-on from unverified `local`: 3 dual-scale consistent reads.
            self.candidate_samples >= 3
        } else if candidate_is_known {
            // Switching away from an already-verified account to another previously scanned/profiled account.
            self.candidate_samples >= 6 && elapsed >= 15_000
        } else {
            // Switching away from an already-verified account to a brand-new unseen hash.
            self.candidate_samples >= 12 && elapsed >= 35_000
        };

        if ready {
            self.active_uid = observed_uid.map(str::to_string);
            self.reset_candidate();
            Some(observed_hash.to_string())
        } else {
            None
        }
    }
}

struct TrackerInner {
    enabled: bool,
    auto_region: bool,
    selected_map_id: String,
    active_account: String,
    account_verified: bool,
    hud_account: HudAccountGuard,
    latest_frame: Option<Arc<MiniFrame>>,
    cached_encounter_sets: Option<Arc<CachedEncounterSets>>,
    tracking: Option<Similarity>,
    rotating_minimap: bool,
    last_reliable_ms: i64,
    last_reanchor_ms: i64,
    last_reanchor_pos: Option<Point2>,
    last_verified_score: f64,
    reanchor_fail_streak: u32,
    last_known_scales: HashMap<String, f64>,
    last_failed_search_hash: Option<u64>,
    full_search_other_map_cursor: usize,
    full_search_hash_attempts: (u64, usize),
    last_encounter_scan_ms: i64,
    last_search_ms: i64,
    last_full_search_ms: i64,
    ring_missing_streak: u32,
    unusable_ring_streak: u32,
    north_reanchor_streak: u32,
    searching: bool,
    stable_frames: u32,
    scene_loading: bool,
    anchor_override: Option<Point2>,
    last_locations: HashMap<String, Point2>,
    sightings: HashMap<String, SightingState>,
    direct_absences: HashMap<String, DirectAbsenceTracker>,
    challenge_check_streaks: HashMap<String, (u32, i64, i64, u64)>,
    reward_gate: RewardNoticeGate,
    last_reward_strip_sig: RewardStripSignature,
    last_reward_ocr_ms: i64,
    last_reward_strip_active: bool,
    reward_clear_scans_remaining: u8,
    capture_ok_count: u64,
    capture_err_count: u64,
    last_capture_error: Option<String>,
    last_capture_size: Option<(u32, u32)>,
    last_client_size: Option<(i32, i32)>,
    last_resolution_tier: Option<ResolutionTier>,
    last_minimap_diagnostics: Option<MinimapExtractDiagnostics>,
    last_minimap_usable: bool,
    last_minimap_usable_ms: i64,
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

impl TrackerInner {
    fn clear_failed_search_cache(&mut self) {
        self.last_failed_search_hash = None;
        self.full_search_hash_attempts = (0, 0);
    }

    fn reset_reward_strip_gate(&mut self) {
        self.last_reward_strip_sig = RewardStripSignature::default();
        self.last_reward_ocr_ms = 0;
        self.last_reward_strip_active = false;
        self.reward_clear_scans_remaining = 2;
    }

    fn observe_reanchor_alignment(&mut self, angle: f64, score: f64) {
        if angle.abs() > 0.12 {
            self.rotating_minimap = true;
            self.north_reanchor_streak = 0;
        } else if self.rotating_minimap && score >= 0.72 {
            self.north_reanchor_streak = self.north_reanchor_streak.saturating_add(1);
            if self.north_reanchor_streak >= 8 {
                self.rotating_minimap = false;
                self.north_reanchor_streak = 0;
            }
        } else {
            self.north_reanchor_streak = 0;
        }
    }

    fn reset_tracking_runtime(&mut self) {
        self.tracking = None;
        self.rotating_minimap = false;
        self.north_reanchor_streak = 0;
        self.latest_frame = None;
        self.last_reanchor_ms = 0;
        self.last_reanchor_pos = None;
        self.last_verified_score = 0.0;
        self.reanchor_fail_streak = 0;
        self.clear_failed_search_cache();
        self.stable_frames = 0;
        self.ring_missing_streak = 0;
        self.unusable_ring_streak = 0;
        self.scene_loading = false;
        self.last_client_size = None;
        self.last_resolution_tier = None;
        self.last_minimap_diagnostics = None;
        self.last_minimap_usable = false;
        self.last_minimap_usable_ms = 0;
        self.last_uid_ocr_ms = 0;
        self.reset_reward_strip_gate();
        self.sightings.clear();
        self.direct_absences.clear();
        self.challenge_check_streaks.clear();
        self.hud_account.reset_all();
    }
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
            latest_capture: Mutex::new(None),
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
                hud_account: HudAccountGuard::default(),
                latest_frame: None,
                cached_encounter_sets: None,
                tracking: None,
                rotating_minimap: false,
                last_reliable_ms: 0,
                last_reanchor_ms: 0,
                last_reanchor_pos: None,
                last_verified_score: 0.0,
                reanchor_fail_streak: 0,
                last_known_scales: HashMap::new(),
                last_failed_search_hash: None,
                full_search_other_map_cursor: 0,
                full_search_hash_attempts: (0, 0),
                last_encounter_scan_ms: 0,
                last_search_ms: 0,
                last_full_search_ms: 0,
                ring_missing_streak: 0,
                unusable_ring_streak: 0,
                north_reanchor_streak: 0,
                searching: false,
                stable_frames: 0,
                scene_loading: false,
                anchor_override: None,
                last_locations: HashMap::new(),
                sightings: HashMap::new(),
                direct_absences: HashMap::new(),
                challenge_check_streaks: HashMap::new(),
                reward_gate: RewardNoticeGate::default(),
                last_reward_strip_sig: RewardStripSignature::default(),
                last_reward_ocr_ms: 0,
                last_reward_strip_active: false,
                reward_clear_scans_remaining: 2,
                capture_ok_count: 0,
                capture_err_count: 0,
                last_capture_error: None,
                last_capture_size: None,
                last_client_size: None,
                last_resolution_tier: None,
                last_minimap_diagnostics: None,
                last_minimap_usable: false,
                last_minimap_usable_ms: 0,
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
            shiny_radar: Mutex::new(ShinyRadarGuard::new(true)),
            search_cancel: Arc::new(AtomicBool::new(false)),
            encounter_auto_complete_suppressed: AtomicBool::new(false),
            automation_running: Arc::new(AtomicBool::new(false)),
            automation_cancel: Arc::new(AtomicBool::new(false)),
            stop_hotkey: Mutex::new(starbond_win32::parse_hotkey_spec("F8")),
            stop_hotkey_label: Mutex::new("F8".into()),
        }
    }

    pub fn set_shiny_radar_enabled(&self, enabled: bool) -> bool {
        self.shiny_radar
            .lock()
            .set_enabled_queued(enabled, now_ms());
        enabled
    }

    pub fn is_shiny_radar_enabled(&self) -> bool {
        self.shiny_radar.lock().is_enabled()
    }

    pub fn active_shiny_sighting(&self) -> Option<ShinySightingEvent> {
        self.shiny_radar.lock().active_sighting()
    }

    pub fn shiny_radar_state(&self) -> ShinyRadarState {
        self.shiny_radar.lock().radar_state()
    }

    pub fn drain_shiny_events(&self) -> Vec<ShinySightingEvent> {
        self.shiny_radar.lock().drain_events()
    }

    fn is_open_world_hud_active(s: &TrackerInner, tick: i64) -> bool {
        s.last_minimap_usable
            && !s.scene_loading
            && tick >= s.last_minimap_usable_ms
            && tick.saturating_sub(s.last_minimap_usable_ms) <= 800
    }

    fn process_shiny_world_3d_frame(
        &self,
        full_img: &RgbImage,
        rx: u32,
        ry: u32,
        rw: u32,
        rh: u32,
        tick: i64,
    ) {
        let (needs_3d, has_pending_or_active) = {
            let radar = self.shiny_radar.lock();
            if !radar.is_enabled() {
                return;
            }
            (radar.needs_world_3d_assist(), radar.has_pending_or_active())
        };
        if !needs_3d {
            if has_pending_or_active {
                self.tick_shiny_idle(tick);
            }
            return;
        }
        let (cur_map_id, player_pos, open_world_hud_active) = {
            let s = self.state.lock();
            let pos = s.tracking.map(|fit| {
                let p = fit.apply(MINI_CENTER);
                (p.x, p.y)
            });
            let hud_active = Self::is_open_world_hud_active(&s, tick);
            (s.selected_map_id.clone(), pos, hud_active)
        };
        if open_world_hud_active {
            let hit = detect_shiny_in_world_3d_subrect(
                full_img.as_raw(),
                full_img.width(),
                full_img.height(),
                rx,
                ry,
                rw,
                rh,
            );
            let mut radar = self.shiny_radar.lock();
            if let Some(hit) = hit {
                radar.observe_world_3d_queued(hit, Some(&cur_map_id), player_pos, tick);
            } else {
                radar.tick_idle_queued(tick, Some(&cur_map_id), player_pos);
            }
        } else {
            let mut radar = self.shiny_radar.lock();
            radar.clear_unconfirmed_world3d();
            radar.tick_idle_queued(tick, Some(&cur_map_id), player_pos);
        }
    }

    fn tick_shiny_idle(&self, tick: i64) {
        {
            let radar = self.shiny_radar.lock();
            if !radar.is_enabled() || !radar.has_pending_or_active() {
                return;
            }
        }
        let (map_id, player_pos) = {
            let s = self.state.lock();
            let pos = s.tracking.map(|fit| {
                let p = fit.apply(MINI_CENTER);
                (p.x, p.y)
            });
            (s.selected_map_id.clone(), pos)
        };
        let mut radar = self.shiny_radar.lock();
        radar.clear_unconfirmed_world3d();
        radar.tick_idle_queued(tick, Some(&map_id), player_pos);
    }

    pub fn set_encounter_auto_complete_suppressed(&self, suppressed: bool) {
        let prev = self
            .encounter_auto_complete_suppressed
            .swap(suppressed, Ordering::Relaxed);
        if suppressed && !prev {
            let mut s = self.state.lock();
            s.sightings.clear();
            s.direct_absences.clear();
            s.challenge_check_streaks.clear();
        }
    }

    pub fn is_encounter_auto_complete_suppressed(&self) -> bool {
        self.encounter_auto_complete_suppressed.load(Ordering::Relaxed)
    }

    pub fn active_account(&self) -> (String, bool) {
        let s = self.state.lock();
        (s.active_account.clone(), s.account_verified)
    }

    pub fn reset_runtime_progress_caches(&self, reload_account: bool) {
        let reloaded = if reload_account {
            let (acc, verified) = resolve_initial_account(&self.store);
            let _ = self.store.ensure_account(&acc);
            Some((acc, verified))
        } else {
            None
        };
        {
            let mut s = self.state.lock();
            s.sightings.clear();
            s.direct_absences.clear();
            s.challenge_check_streaks.clear();
            s.cached_encounter_sets = None;
            s.reward_gate.reset();
            s.reset_reward_strip_gate();
            s.auto_completed_count = 0;
            s.last_auto_completed = None;
            s.live_reward_count = 0;
            s.last_live_rewards.clear();
            if let Some((ref acc, verified)) = reloaded {
                s.active_account = acc.clone();
                s.account_verified = verified;
                s.hud_account.reset_all();
            }
        }
        if let Some((acc, verified)) = reloaded {
            let mut t = self.telemetry.lock();
            t.active_account_hash = if verified { Some(acc) } else { None };
            t.account_verified = verified;
        }
    }

    pub fn telemetry(&self) -> TrackingTelemetry {
        self.telemetry.lock().clone()
    }

    pub fn selected_map_id(&self) -> String {
        self.state.lock().selected_map_id.clone()
    }

    pub fn connect_game(&self) -> Result<TrackingTelemetry, String> {
        let handle = find_game_window("AzurPromilia")?;
        let (status, client_info) = match handle.read_bounds() {
            Ok((_, c)) => {
                let tier = ResolutionTier::from_client_size(c.width, c.height);
                (
                    format!(
                        "游戏已连接 · {}×{} ({})",
                        c.width,
                        c.height,
                        tier.short_label()
                    ),
                    Some((c.width, c.height, tier)),
                )
            }
            Err(_) => ("已连接最小化的游戏窗口".into(), None),
        };
        *self.game.lock() = Some(handle);
        self.crop_tracker.reset();
        {
            let mut s = self.state.lock();
            if let Some((w, h, tier)) = client_info {
                s.last_client_size = Some((w, h));
                s.last_resolution_tier = Some(tier);
            } else {
                s.last_client_size = None;
                s.last_resolution_tier = None;
            }
            s.last_minimap_diagnostics = None;
        }
        let mut t = self.telemetry.lock();
        t.connected = true;
        t.game_status = status;
        if let Some((w, h, tier)) = client_info {
            t.client_width = Some(w);
            t.client_height = Some(h);
            t.resolution_tier = Some(tier);
        } else {
            t.client_width = None;
            t.client_height = None;
            t.resolution_tier = None;
        }
        Ok(t.clone())
    }

    pub fn disconnect_game(&self) {
        self.search_cancel.store(true, Ordering::Relaxed);
        *self.latest_capture.lock() = None;
        let prev_game = self.game.lock().take();
        if let Some(mut g) = prev_game {
            g.restore();
        }
        {
            let mut s = self.state.lock();
            s.reset_tracking_runtime();
            let mut t = self.telemetry.lock();
            t.connected = false;
            t.is_fresh = false;
            t.client_width = None;
            t.client_height = None;
            t.resolution_tier = None;
            t.game_status = "未连接游戏".into();
            t.status_text = "等待连接游戏".into();
        }
        self.shiny_radar.lock().clear_active_queued(now_ms());
    }

    pub fn snap_dock_game(&self, min_companion_w: i32) -> Result<starbond_win32::SnapLayout, String> {
        let needs_connect = self.game.lock().is_none();
        if needs_connect {
            let _ = self.connect_game()?;
        }
        let mut g = self
            .game
            .lock()
            .clone()
            .ok_or_else(|| "尚未连接游戏窗口。".to_string())?;
        let layout = g.snap_dock(min_companion_w)?;
        if let Some(cur) = self.game.lock().as_mut() {
            if cur.id == g.id {
                cur.original_outer = g.original_outer;
                cur.docked_outer = g.docked_outer;
            }
        }
        Ok(layout)
    }

    pub fn dock_l_frame_game(
        &self,
        companion_outer: Option<Rect>,
        min_left_w: i32,
        min_top_h: i32,
    ) -> Result<starbond_win32::LFrameLayout, String> {
        let needs_connect = self.game.lock().is_none();
        if needs_connect {
            let _ = self.connect_game()?;
        }
        let mut g = self
            .game
            .lock()
            .clone()
            .ok_or_else(|| "尚未连接游戏窗口。".to_string())?;
        let layout = g.dock_l_frame(companion_outer, min_left_w, min_top_h)?;
        if let Some(cur) = self.game.lock().as_mut() {
            if cur.id == g.id {
                cur.original_outer = g.original_outer;
                cur.docked_outer = g.docked_outer;
            }
        }
        Ok(layout)
    }

    pub fn restore_game_window(&self) {
        let maybe_game = {
            let mut guard = self.game.lock();
            guard.as_mut().map(|cur| {
                let snapshot = cur.clone();
                cur.original_outer = None;
                cur.docked_outer = None;
                snapshot
            })
        };
        if let Some(mut g) = maybe_game {
            g.restore();
        }
    }

    pub fn move_companion_to_game_desktop(&self, companion_hwnd: isize) -> bool {
        let Some(g) = self.game.lock().clone() else {
            return false;
        };
        g.move_companion_to_game_desktop(companion_hwnd)
    }

    pub fn game_hwnd(&self) -> Option<isize> {
        let g = self.game.lock().clone()?;
        if g.owns_window() {
            Some(g.id.hwnd)
        } else {
            None
        }
    }

    pub fn game_pid(&self) -> Option<u32> {
        let g = self.game.lock().clone()?;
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
            last_client_size: s.last_client_size,
            last_resolution_tier: s.last_resolution_tier,
            last_minimap_diagnostics: s.last_minimap_diagnostics.clone(),
            last_reliable_ms: s.last_reliable_ms,
            candidate_samples: s.hud_account.candidate_samples,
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
        let g = self.game.lock().clone()?;
        g.is_minimized()
    }

    pub fn set_game_minimized(&self, minimized: bool) -> bool {
        let Some(g) = self.game.lock().clone() else {
            return false;
        };
        g.set_minimized(minimized)
    }

    pub fn ensure_game_docked_bounds(&self) -> bool {
        let Some(g) = self.game.lock().clone() else {
            return false;
        };
        g.ensure_docked_bounds()
    }

    pub fn is_tracking_enabled(&self) -> bool {
        self.state.lock().enabled
    }

    pub fn clear_stale_game_if_closed(&self) -> bool {
        let Some(handle) = self.game.lock().clone() else {
            return false;
        };
        if handle.owns_window() {
            return false;
        }
        {
            let mut guard = self.game.lock();
            if guard.as_ref().is_some_and(|g| g.id == handle.id) {
                *guard = None;
            } else {
                return false;
            }
        }
        *self.latest_capture.lock() = None;
        self.search_cancel.store(true, Ordering::Relaxed);
        let mut s = self.state.lock();
        s.reset_tracking_runtime();
        let mut t = self.telemetry.lock();
        t.connected = false;
        t.is_fresh = false;
        t.client_width = None;
        t.client_height = None;
        t.resolution_tier = None;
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
                s.reanchor_fail_streak = 0;
                s.sightings.clear();
                s.direct_absences.clear();
                s.challenge_check_streaks.clear();
                s.clear_failed_search_cache();
                self.search_cancel.store(true, Ordering::Relaxed);
                self.telemetry.lock().map_id = Some(mid);
            }
        }
        let mut t = self.telemetry.lock();
        t.tracking_active = enabled;
        if !enabled {
            s.challenge_check_streaks.clear();
            self.search_cancel.store(true, Ordering::Relaxed);
            t.is_fresh = false;
            t.status_text = "定位已暂停".into();
        } else if t.status_text.contains("暂停") || t.status_text.contains("未开启") {
            s.last_search_ms = 0;
            s.clear_failed_search_cache();
            t.status_text = "正在全图匹配小地图…".into();
        }
    }

    pub fn trigger_relocate(&self, anchor_point_id: Option<String>) {
        let mut s = self.state.lock();
        s.enabled = true;
        s.tracking = None;
        s.last_search_ms = 0;
        s.reanchor_fail_streak = 0;
        s.clear_failed_search_cache();
        s.sightings.clear();
        s.direct_absences.clear();
        s.challenge_check_streaks.clear();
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
        let f = self.state.lock().latest_frame.clone()?;
        let mut buf = Cursor::new(Vec::new());
        image::write_buffer_with_format(
            &mut buf,
            &f.rgb,
            MINI_SIZE as u32,
            MINI_SIZE as u32,
            image::ExtendedColorType::Rgb8,
            ImageFormat::Png,
        )
        .ok()?;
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
        let now = now_ms();
        self.search_cancel.store(false, Ordering::Relaxed);
        let mut s = self.state.lock();
        s.selected_map_id = map_id.to_string();
        s.tracking = Some(fit);
        if fit.angle().abs() >= 0.12 {
            s.rotating_minimap = true;
            s.north_reanchor_streak = 0;
        }
        s.last_reliable_ms = now;
        s.last_reanchor_ms = now;
        s.last_reanchor_pos = Some(center);
        s.last_verified_score = 0.95;
        s.reanchor_fail_streak = 0;
        s.last_known_scales.insert(map_id.to_string(), fit.scale());
        s.clear_failed_search_cache();
        s.last_locations.insert(map_id.to_string(), center);
        s.anchor_override = None;
        s.direct_absences.clear();
        s.challenge_check_streaks.clear();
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
        let completions = Vec::new();
        if self.automation_running.load(Ordering::Relaxed) {
            return (self.telemetry(), completions);
        }
        let enabled = self.state.lock().enabled;
        if !enabled {
            self.tick_shiny_idle(now_ms());
            return (self.telemetry(), completions);
        }
        let existing_game = self.game.lock().clone();
        let handle = match existing_game {
            Some(h) => h,
            None => {
                // Opportunistic auto-connect
                if let Ok(h) = find_game_window("AzurPromilia") {
                    self.crop_tracker.reset();
                    *self.game.lock() = Some(h.clone());
                    let mut t = self.telemetry.lock();
                    t.connected = true;
                    t.game_status = "游戏已自动连接".into();
                    h
                } else {
                    self.tick_shiny_idle(now_ms());
                    return (self.telemetry(), completions);
                }
            }
        };

        if handle.is_minimized().is_none() {
            self.disconnect_game();
            return (self.telemetry(), completions);
        }
        if handle.is_minimized() == Some(true) {
            *self.latest_capture.lock() = None;
            {
                let mut s = self.state.lock();
                s.last_minimap_usable = false;
                s.last_minimap_usable_ms = 0;
            }
            let tele = {
                let mut t = self.telemetry.lock();
                t.is_fresh = false;
                t.status_text = "游戏已最小化，定位暂停".into();
                t.clone()
            };
            self.tick_shiny_idle(now_ms());
            return (tele, completions);
        }
        {
            let mut t = self.telemetry.lock();
            if t.status_text == "游戏已最小化，定位暂停" {
                t.status_text = "恢复定位中…".into();
            }
        }

        let tick = now_ms();
        let (full, client) = match capture_window_rgb(&handle) {
            Ok(pair) => pair,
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

        let captured_ms = now_ms();
        let full_arc = Arc::new(full);
        *self.latest_capture.lock() = Some(CachedWindowCapture {
            captured_ms,
            hwnd_raw: handle.id.hwnd,
            client,
            rgb: Arc::clone(&full_arc),
        });

        self.process_captured_frame(&full_arc, client, tick)
    }

    fn try_reuse_cached_window_capture(
        &self,
        hwnd_raw: isize,
        now: i64,
    ) -> Option<(Arc<RgbImage>, Rect)> {
        let (full, client) = {
            let guard = self.latest_capture.lock();
            guard.as_ref().and_then(|c| {
                if c.hwnd_raw == hwnd_raw
                    && now >= c.captured_ms
                    && now.saturating_sub(c.captured_ms) <= LIVE_CAPTURE_REUSE_MAX_AGE_MS
                {
                    Some((Arc::clone(&c.rgb), c.client))
                } else {
                    None
                }
            })
        }?;
        let clamped = clamp_client_rect_in_window(&full, client)?;
        Some((full, clamped))
    }

    /// Process an already-captured RGB frame + game client rect through the exact production
    /// tracking, local re-anchoring, cross-region search, and 3-channel auto-completion pipeline.
    /// Used by live `tick_tracking` as well as offline video replay verification.
    pub fn process_captured_frame(
        &self,
        full: &RgbImage,
        client: Rect,
        tick: i64,
    ) -> (TrackingTelemetry, Vec<AutoCompletionEvent>) {
        let mut completions = Vec::new();
        let cap_size = (full.width(), full.height());
        let frame = Arc::new(self.crop_tracker.extract_minimap(full, client, tick));
        let extract_diag = self.crop_tracker.last_diagnostics();
        let profile = CaptureMatchProfile::for_tier(frame.resolution_tier);
        let size_changed = {
            let mut s = self.state.lock();
            let changed = s.last_client_size != Some((client.width, client.height));
            s.capture_ok_count = s.capture_ok_count.saturating_add(1);
            s.last_capture_error = None;
            s.last_capture_size = Some(cap_size);
            s.last_client_size = Some((client.width, client.height));
            s.last_resolution_tier = Some(frame.resolution_tier);
            s.last_minimap_diagnostics = Some(extract_diag);
            let minimap_open_world_usable =
                frame.usable && frame.ring_found && !frame.loading_screen;
            s.last_minimap_usable = minimap_open_world_usable;
            if minimap_open_world_usable {
                s.last_minimap_usable_ms = tick;
            }
            changed
        };
        {
            let mut t = self.telemetry.lock();
            t.client_width = Some(client.width);
            t.client_height = Some(client.height);
            t.resolution_tier = Some(frame.resolution_tier);
            if size_changed || t.game_status.contains("最小化") {
                t.game_status = format!(
                    "游戏已连接 · {}×{} ({})",
                    client.width,
                    client.height,
                    frame.resolution_tier.short_label()
                );
            }
            if t.status_text == "游戏已最小化，定位暂停" {
                t.status_text = "恢复定位中…".into();
            }
        }

        if frame.loading_screen {
            let tele = {
                let mut s = self.state.lock();
                s.scene_loading = true;
                s.last_minimap_usable = false;
                s.last_minimap_usable_ms = 0;
                s.tracking = None;
                s.ring_missing_streak = 0;
                s.unusable_ring_streak = 0;
                s.last_reanchor_ms = 0;
                s.last_reanchor_pos = None;
                s.last_verified_score = 0.0;
                s.reanchor_fail_streak = 0;
                s.clear_failed_search_cache();
                s.sightings.clear();
                s.direct_absences.clear();
                s.challenge_check_streaks.clear();
                let mut t = self.telemetry.lock();
                t.is_loading_screen = true;
                t.is_fresh = false;
                t.status_text = "识别到传送加载页，等待新小地图…".into();
                t.clone()
            };
            self.tick_shiny_idle(tick);
            return (tele, completions);
        }

        // Gate non-HUD screens (Adventure Map, ESC/inventory menus, cutscenes) where no minimap
        // circular border is detected. Prevents ~1s full-map stalls and false matches on big maps.
        if !frame.ring_found {
            let dropped_tele = {
                let mut s = self.state.lock();
                s.scene_loading = false;
                s.last_minimap_usable = false;
                s.last_minimap_usable_ms = 0;
                s.unusable_ring_streak = 0;
                s.clear_failed_search_cache();
                s.ring_missing_streak = s.ring_missing_streak.saturating_add(1);
                if s.tracking.is_none() || s.ring_missing_streak >= 3 {
                    s.tracking = None;
                    s.stable_frames = 0;
                    s.last_reanchor_ms = 0;
                    s.last_reanchor_pos = None;
                    s.reanchor_fail_streak = 0;
                    s.direct_absences.clear();
                    s.challenge_check_streaks.clear();
                    let mut t = self.telemetry.lock();
                    t.is_loading_screen = false;
                    t.is_fresh = false;
                    t.status_text = "未检测到小地图（菜单/大地图界面），等待恢复…".into();
                    Some(t.clone())
                } else {
                    None
                }
            };
            self.tick_shiny_idle(tick);
            if let Some(tele) = dropped_tele {
                return (tele, completions);
            }
            // Brief 1-2 frame ring flicker while already locked: pause encounter scans & searches
            // without immediately dropping tracking.
            return (self.telemetry(), completions);
        }

        // Phase 1: Frame-to-frame motion update + decide whether lightweight local re-anchor is due
        let mut need_absolute = false;
        let (map_id, reanchor_job) = {
            let mut s = self.state.lock();
            s.scene_loading = false;
            s.ring_missing_streak = 0;
            if frame.usable {
                s.unusable_ring_streak = 0;
            } else {
                s.unusable_ring_streak = s.unusable_ring_streak.saturating_add(1);
                if s.unusable_ring_streak >= 5 {
                    self.telemetry.lock().is_fresh = false;
                }
            }
            let prev = s.latest_frame.clone();
            let current_fit = s.tracking;
            let map_id = s.selected_map_id.clone();
            let mut is_static_frame = false;

            if let (Some(prev_f), Some(fit)) = (prev, current_fit) {
                if prev_f.capture_geometry != frame.capture_geometry {
                    // Minimap crop ring shifted or resized; drop old optical flow and fast re-anchor
                    s.tracking = None;
                    s.stable_frames = 0;
                    s.last_reanchor_ms = 0;
                    s.last_reanchor_pos = None;
                    s.reanchor_fail_streak = 0;
                    s.direct_absences.clear();
                    s.challenge_check_streaks.clear();
                    need_absolute = frame.usable;
                } else if prev_f.image_hash == frame.image_hash && frame.usable {
                    is_static_frame = true;
                    s.last_reliable_ms = tick;
                    s.stable_frames = s.stable_frames.saturating_add(1).min(5);
                    self.update_telemetry_from_fit(&map_id, fit, &frame, None);
                } else if frame.usable {
                    let allow_rotation = s.rotating_minimap || fit.angle().abs() >= 0.05;
                    let motion = match_frame_motion_locked(&prev_f, &frame, allow_rotation)
                        .or_else(|| {
                            if !allow_rotation {
                                let rot = match_frame_motion_locked(&prev_f, &frame, true)?;
                                if rot.angle().abs() >= 0.10 {
                                    s.rotating_minimap = true;
                                    s.north_reanchor_streak = 0;
                                }
                                Some(rot)
                            } else {
                                None
                            }
                        });
                    if let Some(motion) = motion {
                        let next_fit = fit.after(motion);
                        let pos = next_fit.apply(MINI_CENTER);
                        if let Some(ds) = self.assets.maps.get(&map_id) {
                            if inside_map(pos, ds.map.width, ds.map.height) {
                                s.tracking = Some(next_fit);
                                s.last_reliable_ms = tick;
                                s.last_locations.insert(map_id.clone(), pos);
                                s.stable_frames = s.stable_frames.saturating_add(1).min(5);
                                self.update_telemetry_from_fit(&map_id, next_fit, &frame, None);
                            } else {
                                s.tracking = None;
                                s.stable_frames = 0;
                                s.last_reanchor_ms = 0;
                                s.reanchor_fail_streak = 0;
                                s.direct_absences.clear();
                                s.challenge_check_streaks.clear();
                                need_absolute = true;
                            }
                        }
                    } else {
                        s.tracking = None;
                        s.stable_frames = 0;
                        s.last_reanchor_ms = 0;
                        s.reanchor_fail_streak = 0;
                        s.direct_absences.clear();
                        s.challenge_check_streaks.clear();
                        need_absolute = true;
                    }
                }
            } else if frame.usable {
                need_absolute = true;
            }

            let reanchor_job = if frame.usable && !s.searching {
                if let Some(fit) = s.tracking {
                    let pos = fit.apply(MINI_CENTER);
                    let moved_enough = s
                        .last_reanchor_pos
                        .is_none_or(|last_p| last_p.dist(pos) >= 18.0);
                    let due_moving = !is_static_frame
                        && (timer_elapsed_or_clock_jumped_back(tick, s.last_reanchor_ms, 850)
                            || moved_enough);
                    let stale_cadence_ms = if s.reanchor_fail_streak > 0 { 1000 } else { 2200 };
                    let due_stale = timer_elapsed_or_clock_jumped_back(
                        tick,
                        s.last_reanchor_ms,
                        stale_cadence_ms,
                    );
                    if due_moving || due_stale {
                        Some((fit, s.rotating_minimap))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            (map_id, reanchor_job)
        };

        // Phase 2: Periodic lightweight (~1-4ms) local map re-anchoring to eliminate optical-flow drift
        if let Some((est_fit, allow_rotation)) = reanchor_job {
            if let Ok(raster) = self.assets.get_raster(&map_id) {
                self.search_cancel.store(false, Ordering::Relaxed);
                let anchored = refine_local_anchor_with_rotation(
                    &frame,
                    &raster,
                    est_fit,
                    58.0,
                    allow_rotation,
                    &self.search_cancel,
                )
                .filter(|h| h.score >= profile.reanchor_accept_score);
                if let Some(anchored) = anchored {
                    let old_pos = est_fit.apply(MINI_CENTER);
                    let new_pos = anchored.transform.apply(MINI_CENTER);
                    let drift = old_pos.dist(new_pos);
                    let mut s = self.state.lock();
                    if s.selected_map_id == map_id && s.tracking.is_some() {
                        s.tracking = Some(anchored.transform);
                        s.observe_reanchor_alignment(anchored.transform.angle(), anchored.score);
                        s.last_reliable_ms = tick;
                        s.last_reanchor_ms = tick;
                        s.last_reanchor_pos = Some(new_pos);
                        s.last_verified_score = anchored.score;
                        s.reanchor_fail_streak = 0;
                        s.last_locations.insert(map_id.clone(), new_pos);
                        s.last_known_scales
                            .insert(map_id.clone(), anchored.transform.scale());
                        if drift > 12.0 {
                            s.direct_absences.clear();
                            s.challenge_check_streaks.clear();
                        }
                        self.update_telemetry_from_fit(
                            &map_id,
                            anchored.transform,
                            &frame,
                            None,
                        );
                    }
                } else if frame.usable
                    && frame.ring_found
                    && !self.search_cancel.load(Ordering::Relaxed)
                {
                    let mut s = self.state.lock();
                    if s.selected_map_id == map_id && s.tracking.is_some() {
                        s.north_reanchor_streak = 0;
                        s.reanchor_fail_streak = s.reanchor_fail_streak.saturating_add(1);
                        if s.reanchor_fail_streak >= 4
                            && tick.saturating_sub(s.last_reanchor_ms) >= 3000
                        {
                            // Optical flow drifted outside the 58-unit local reanchor window:
                            // drop tracking so the next tick cleanly runs full-map re-localization.
                            s.tracking = None;
                            s.stable_frames = 0;
                            s.last_reanchor_ms = 0;
                            s.last_reanchor_pos = None;
                            s.reanchor_fail_streak = 0;
                            s.direct_absences.clear();
                            s.challenge_check_streaks.clear();
                        }
                    }
                }
            }
        }

        // Phase 3: Encounter scanning + absolute search scheduling
        let suppress_auto_complete = self
            .encounter_auto_complete_suppressed
            .load(Ordering::Relaxed);
        let (pending_absences, verified_fit_opt, auto_region, anchor_override, search_plan) = {
            let mut s = self.state.lock();
            let mut pending = Vec::new();
            let mut scan_fit = None;
            let anchor_fresh = tick >= s.last_reanchor_ms
                && tick.saturating_sub(s.last_reanchor_ms) <= 2200
                && s.last_verified_score >= profile.reanchor_accept_score;
            if !suppress_auto_complete
                && frame.usable
                && anchor_fresh
                && s.stable_frames >= 3
                && timer_elapsed_or_clock_jumped_back(tick, s.last_encounter_scan_ms, 90)
            {
                if let Some(fit) = s.tracking {
                    s.last_encounter_scan_ms = tick;
                    scan_fit = Some(fit);
                    self.scan_encounters_locked(
                        &mut s,
                        LOCAL_ACCOUNT_HASH,
                        &map_id,
                        &frame,
                        fit,
                        &mut completions,
                        &mut pending,
                    );
                }
            }

            if frame.usable {
                s.latest_frame = Some(Arc::clone(&frame));
            }
            let same_failed_frame = s.last_failed_search_hash == Some(frame.mini_hash);
            let should_search = need_absolute
                && !s.searching
                && !same_failed_frame
                && timer_elapsed_or_clock_jumped_back(tick, s.last_search_ms, 450);
            let allow_full_360 = tick.saturating_sub(s.last_full_search_ms) >= FULL_SEARCH_COOLDOWN_MS
                || s.last_full_search_ms.saturating_sub(tick) >= FULL_SEARCH_COOLDOWN_MS;
            if should_search {
                s.searching = true;
                s.last_search_ms = tick;
            }
            let recent = if tick >= s.last_reliable_ms
                && tick.saturating_sub(s.last_reliable_ms) <= 12000
            {
                s.last_locations.get(&map_id).copied()
            } else {
                None
            };
            let known_scales = s.last_known_scales.clone();
            (
                pending,
                scan_fit,
                s.auto_region,
                s.anchor_override,
                if should_search {
                    Some((recent, known_scales, allow_full_360))
                } else {
                    None
                },
            )
        };

        // Phase 4: Zero-drift final map verification before committing any Channel B/C absence completion
        if !self
            .encounter_auto_complete_suppressed
            .load(Ordering::Relaxed)
            && !pending_absences.is_empty()
        {
            if let Some(fit) = verified_fit_opt {
                self.finalize_absence_confirmations(
                    LOCAL_ACCOUNT_HASH,
                    &map_id,
                    &frame,
                    fit,
                    pending_absences,
                    &mut completions,
                );
            }
        }

        // Phase 5: Fast multi-stage absolute localization when tracking is not locked
        if let Some((maybe_recent, known_scales, allow_full_360)) = search_plan {
            self.search_cancel.store(false, Ordering::Relaxed);
            self.run_absolute_search(
                &frame,
                &map_id,
                auto_region,
                anchor_override,
                maybe_recent,
                &known_scales,
                allow_full_360,
            );
            self.state.lock().searching = false;
        }

        // Phase 6: Shiny Chipo real-time radar (minimap channel, leaf-lock isolated)
        if self.shiny_radar.lock().is_enabled() {
            let hit = if frame.ring_found && frame.usable && !frame.loading_screen {
                detect_shiny_in_minimap(&frame)
            } else {
                None
            };
            let (cur_map_id, fit_opt) = {
                let s = self.state.lock();
                (s.selected_map_id.clone(), s.tracking)
            };
            let world_ctx = fit_opt.map(|fit| {
                let p = fit.apply(MINI_CENTER);
                ShinyWorldContext {
                    player_x: p.x,
                    player_y: p.y,
                    mini_scale: fit.scale(),
                    minimap_rotation_rad: fit.angle(),
                }
            });
            let player_pos = world_ctx.map(|c| (c.player_x, c.player_y));
            let mut radar = self.shiny_radar.lock();
            if let Some(hit) = hit {
                radar.observe_minimap_queued(hit, Some(&cur_map_id), world_ctx, tick);
            } else {
                radar.tick_idle_queued(tick, Some(&cur_map_id), player_pos);
            }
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
        } else if t.status_text.is_empty()
            || t.status_text.contains("等待")
            || t.status_text.contains("匹配")
            || t.status_text.contains("恢复定位")
            || t.status_text.contains("最小化")
        {
            t.status_text = "实时平滑追踪中".into();
        }
        t.active_anchor_name = anchor_name;
    }

    #[allow(clippy::too_many_arguments)]
    fn run_absolute_search(
        &self,
        frame: &MiniFrame,
        selected_map: &str,
        auto_region: bool,
        anchor_override: Option<Point2>,
        recent_loc: Option<Point2>,
        known_scales: &HashMap<String, f64>,
        allow_full_360: bool,
    ) {
        let cancel = &self.search_cancel;
        let profile = CaptureMatchProfile::for_tier(frame.resolution_tier);
        let try_map_fast = |mid: &str, seed: Option<Point2>, rad: f64| -> Option<AbsoluteMatch> {
            let raster = self.assets.get_raster(mid).ok()?;
            let scale_hint = known_scales.get(mid).copied();
            find_absolute_north_fast(frame, &raster, seed, rad, scale_hint, cancel)
        };
        let try_map_rotated = |mid: &str, seed: Option<Point2>, rad: f64| -> Option<AbsoluteMatch> {
            let raster = self.assets.get_raster(mid).ok()?;
            let scale_hint = known_scales.get(mid).copied();
            find_absolute_rotated_with_hint(frame, &raster, seed, rad, scale_hint, cancel)
        };

        // 1. Anchor or nearby fast path (~0.5ms)
        if let Some(seed) = anchor_override.or(recent_loc) {
            let rad = if anchor_override.is_some() { 340.0 } else { 220.0 };
            if let Some(hit) = try_map_fast(selected_map, Some(seed), rad) {
                self.accept_absolute_match(selected_map, frame, hit);
                return;
            }
        }

        // 2. Full current map Stage-1 north-up fast pass (~20-35ms)
        if let Some(hit) = try_map_fast(selected_map, None, 0.0) {
            self.accept_absolute_match(selected_map, frame, hit);
            return;
        }

        // 3. Cross-region Stage-1 north-up fast sweep (~20ms per map) before ever touching 360° fallback
        if auto_region {
            let mut best: Option<(String, AbsoluteMatch)> = None;
            for m in &self.assets.catalog.maps {
                if m.id == selected_map {
                    continue;
                }
                if let Some(hit) = try_map_fast(&m.id, None, 0.0) {
                    if hit.score >= profile.cross_region_fast_score && hit.margin >= 0.12 {
                        self.accept_absolute_match(&m.id, frame, hit);
                        return;
                    }
                    if hit.score >= profile.cross_region_min_score
                        && best.as_ref().is_none_or(|b| hit.score > b.1.score)
                    {
                        best = Some((m.id.clone(), hit));
                    }
                }
            }
            if let Some((mid, hit)) = best {
                self.accept_absolute_match(&mid, frame, hit);
                return;
            }
        }

        // 4. Wide-scale / rotating-minimap fallback (Stages 2 & 3 only — Stage 1 already ran above)
        //    throttled to >= 3.5s AFTER completion and searching at most 1 other map per cooldown
        //    cycle so unmapped indoor/dungeon screens can never cause multi-second back-to-back stalls.
        if allow_full_360 {
            let step4_started = Instant::now();
            let mut matched: Option<(String, AbsoluteMatch)> = None;
            if let Some(seed) = anchor_override.or(recent_loc) {
                let rad = if anchor_override.is_some() { 340.0 } else { 220.0 };
                if let Some(hit) = try_map_rotated(selected_map, Some(seed), rad) {
                    matched = Some((selected_map.to_string(), hit));
                }
            }
            if matched.is_none() {
                if let Some(hit) = try_map_rotated(selected_map, None, 0.0) {
                    matched = Some((selected_map.to_string(), hit));
                }
            }
            let mut other_maps_len = 0usize;
            if matched.is_none() && auto_region {
                let other_maps: Vec<&str> = self
                    .assets
                    .catalog
                    .maps
                    .iter()
                    .filter(|m| m.id != selected_map)
                    .map(|m| m.id.as_str())
                    .collect();
                other_maps_len = other_maps.len();
                if !other_maps.is_empty() {
                    let pick_idx = {
                        let mut s = self.state.lock();
                        let idx = s.full_search_other_map_cursor % other_maps.len();
                        s.full_search_other_map_cursor = (idx + 1) % other_maps.len();
                        idx
                    };
                    let other_mid = other_maps[pick_idx];
                    if let Some(hit) = try_map_rotated(other_mid, None, 0.0) {
                        if (hit.score >= profile.cross_region_fast_score && hit.margin >= 0.12)
                            || hit.score >= profile.cross_region_min_score
                        {
                            matched = Some((other_mid.to_string(), hit));
                        }
                    }
                }
            }

            let finished_ms = full_search_finished_ms(frame.tick_ms, step4_started);
            if let Some((mid, hit)) = matched {
                self.state.lock().last_full_search_ms = finished_ms;
                self.accept_absolute_match(&mid, frame, hit);
                return;
            }
            {
                let mut s = self.state.lock();
                if !cancel.load(Ordering::Relaxed) {
                    s.last_full_search_ms = finished_ms;
                    if !auto_region || other_maps_len <= 1 {
                        s.last_failed_search_hash = Some(frame.mini_hash);
                        s.full_search_hash_attempts = (0, 0);
                    } else {
                        let attempts = if s.full_search_hash_attempts.0 == frame.mini_hash {
                            s.full_search_hash_attempts.1.saturating_add(1)
                        } else {
                            1
                        };
                        s.full_search_hash_attempts = (frame.mini_hash, attempts);
                        if attempts >= other_maps_len {
                            s.last_failed_search_hash = Some(frame.mini_hash);
                        }
                    }
                }
            }
        }

        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let mut t = self.telemetry.lock();
        t.is_fresh = false;
        t.status_text = "暂未自动匹配到地形，可尝试传送锚点或手动校准".into();
    }

    fn accept_absolute_match(&self, map_id: &str, frame: &MiniFrame, hit: AbsoluteMatch) {
        let pos = hit.transform.apply(MINI_CENTER);
        let mut s = self.state.lock();
        if !s.enabled
            || self.search_cancel.load(Ordering::Relaxed)
            || (!s.auto_region && s.selected_map_id != map_id)
        {
            return;
        }
        if s.selected_map_id != map_id {
            s.sightings.clear();
            s.direct_absences.clear();
            s.challenge_check_streaks.clear();
        }
        s.selected_map_id = map_id.to_string();
        s.tracking = Some(hit.transform);
        if hit.transform.angle().abs() >= 0.12 {
            s.rotating_minimap = true;
            s.north_reanchor_streak = 0;
        }
        s.last_reliable_ms = frame.tick_ms;
        s.last_reanchor_ms = frame.tick_ms;
        s.last_reanchor_pos = Some(pos);
        s.last_verified_score = hit.score;
        s.reanchor_fail_streak = 0;
        s.clear_failed_search_cache();
        s.stable_frames = s.stable_frames.max(2);
        s.last_locations.insert(map_id.to_string(), pos);
        s.last_known_scales
            .insert(map_id.to_string(), hit.transform.scale());
        s.anchor_override = None;
        self.update_telemetry_from_fit(map_id, hit.transform, frame, Some(hit.score));
    }

    fn get_or_load_encounter_sets_locked(
        &self,
        s: &mut TrackerInner,
        account: &str,
        map_id: &str,
    ) -> Arc<CachedEncounterSets> {
        let epoch = self.store.point_progress_epoch();
        if let Some(cached) = s
            .cached_encounter_sets
            .as_ref()
            .filter(|c| c.epoch == epoch && c.account == account && c.map_id == map_id)
        {
            return Arc::clone(cached);
        }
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
        let aerial_keys: HashSet<String> = saved
            .iter()
            .filter(|r| r.is_aerial)
            .map(|r| r.point_key.clone())
            .collect();
        let built = Arc::new(CachedEncounterSets {
            account: account.to_string(),
            map_id: map_id.to_string(),
            epoch,
            completed_keys,
            ignored_keys,
            aerial_keys,
        });
        s.cached_encounter_sets = Some(Arc::clone(&built));
        built
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_encounters_locked(
        &self,
        s: &mut TrackerInner,
        account: &str,
        map_id: &str,
        frame: &MiniFrame,
        fit: Similarity,
        out_events: &mut Vec<AutoCompletionEvent>,
        pending_absences: &mut Vec<PendingAbsenceConfirm>,
    ) {
        let Some(ds) = self.assets.maps.get(map_id) else {
            return;
        };
        let Some(enc_indices) = self.assets.encounter_indices.get(map_id) else {
            return;
        };
        let challenge_indices = self
            .assets
            .challenge_indices
            .get(map_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let static_conflicts = self.assets.static_occluder_conflicts.get(map_id);

        let encounter_sets = self.get_or_load_encounter_sets_locked(s, account, map_id);
        let completed_keys = &encounter_sets.completed_keys;
        let ignored_keys = &encounter_sets.ignored_keys;
        let aerial_keys = &encounter_sets.aerial_keys;

        let is_done = |p: &MapPoint| {
            completed_keys.contains(&p.id) || p.keys.iter().any(|k| completed_keys.contains(k))
        };

        let player_pos = fit.apply(MINI_CENTER);
        let blue_mask = blue_overlay_mask(frame);
        let blue_mask_ref = blue_mask.as_deref();
        let mut next_challenge_streaks: HashMap<String, (u32, i64, i64, u64)> = HashMap::new();

        for &idx in enc_indices {
            let p = &ds.points[idx];
            if is_done(p) || ignored_keys.contains(&p.id) {
                s.sightings.remove(&p.id);
                s.direct_absences.remove(&p.id);
                continue;
            }
            let expected = fit.unapply(Point2::new(p.x, p.y));
            let track_radius = match p.feature {
                WikiFeature::Astraxiom => ASTRAXIOM_RADIUS,
                WikiFeature::ExplorationChallenge => CHALLENGE_CHECK_RADIUS,
                _ => OUTER_VIEW_RADIUS,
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

            // Channel A: ExplorationChallenge ONLY (retains icon with green check upon completion;
            // NEVER enters Channel B or Channel C disappearance paths).
            if p.feature == WikiFeature::ExplorationChallenge {
                if let Some(mark) = hit {
                    let dist_self = expected.dist(mark.center);
                    if dist_self <= 5.5 && has_challenge_green_check(frame, mark) {
                        // Guard against crosstalk from an adjacent completed challenge's green check
                        let ambiguous_neighbor = challenge_indices.iter().any(|&other_idx| {
                            if other_idx == idx {
                                return false;
                            }
                            let other = &ds.points[other_idx];
                            let other_exp = fit.unapply(Point2::new(other.x, other.y));
                            other_exp.dist(mark.center) <= dist_self + 3.0
                        });
                        if !ambiguous_neighbor {
                            let prev = s.challenge_check_streaks.get(&p.id).copied();
                            let (confirmed, next_streak) = update_challenge_check_streak(
                                prev,
                                frame.tick_ms,
                                frame.image_hash,
                            );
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
                                        reason: "识别到探索挑战完成绿勾".into(),
                                    });
                                    s.auto_completed_count = s.auto_completed_count.saturating_add(1);
                                    s.last_auto_completed = Some(format!("{} ({})", p.name, p.id));
                                }
                            } else {
                                next_challenge_streaks.insert(p.id.clone(), next_streak);
                            }
                        }
                    }
                }
                s.sightings.remove(&p.id);
                s.direct_absences.remove(&p.id);
                continue;
            }

            // Channel B: Icon presence (>= 3 sightings) -> sustained disappearance (>= 2s, >= 5 frames).
            // For Astraxiom (max game minimap render distance ~33.4px), sighting can happen up to 33px,
            // but disappearance confirmation is STRICTLY restricted to [14px..25px] so walking past
            // Astraxiom's render limit never falsely marks an uncollected Astraxiom as completed!
            let (b_inner, b_sight_outer, b_absent_outer) = if p.feature == WikiFeature::Astraxiom {
                (
                    ASTRAXIOM_DIRECT_ABSENT_INNER_RADIUS,
                    ASTRAXIOM_RADIUS,
                    ASTRAXIOM_DIRECT_ABSENT_RADIUS,
                )
            } else {
                (INNER_VIEW_RADIUS, OUTER_VIEW_RADIUS, OUTER_VIEW_RADIUS)
            };
            let in_sight_view =
                inside_mini(expected, b_sight_outer) && !inside_mini(expected, b_inner);
            let in_absent_view =
                inside_mini(expected, b_absent_outer) && !inside_mini(expected, b_inner);
            if hit.is_some() {
                s.direct_absences.remove(&p.id);
            }
            if let Some(mark) = hit {
                if in_sight_view && expected.dist(mark.center) <= 5.0 {
                    if let Some(tpl) =
                        register_icon_template_in_range(frame, mark.center, b_inner, b_sight_outer)
                    {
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
                if !in_absent_view {
                    watch.loss.observe(Presence::Occluded, frame.tick_ms);
                    if watch.loss.seen && inside_mini(expected, b_inner) {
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
                watch.expected = expected;
                let presence = if hit.is_some()
                    || glyph.has_weak_match(frame, expected)
                    || check_minimap_spot_clear(frame, expected, blue_mask_ref)
                        == SpotClearStatus::Occluded
                {
                    Presence::Occluded
                } else {
                    match observe_icon_template_in_range(
                        frame,
                        expected,
                        &watch.template,
                        fit.angle() - watch.fit.angle(),
                        b_inner,
                        b_absent_outer,
                    ) {
                        Presence::Absent => Presence::Absent,
                        _ => Presence::Occluded,
                    }
                };
                let vanished = watch.loss.observe(presence, frame.tick_ms);
                if vanished {
                    pending_absences.push(PendingAbsenceConfirm {
                        point_id: p.id.clone(),
                        point_name: p.name.clone(),
                        feature: p.feature,
                        world_pos: Point2::new(p.x, p.y),
                        reason: "小地图图标已消失确认".into(),
                        is_direct: false,
                    });
                }
                continue;
            }

            // Channel C: High-confidence pass-by verification for already-completed encounters
            // (ChipoPuzzle / Umi / Astraxiom only).
            if supports_direct_absence(p.feature)
                && hit.is_none()
                && !s.sightings.contains_key(&p.id)
                && p.story_condition.is_none()
                && !aerial_keys.contains(&p.id)
                && !static_conflicts.is_some_and(|set| set.contains(&p.id))
            {
                let (inner_r, outer_r) = if p.feature == WikiFeature::Astraxiom {
                    (ASTRAXIOM_DIRECT_ABSENT_INNER_RADIUS, ASTRAXIOM_DIRECT_ABSENT_RADIUS)
                } else {
                    (DIRECT_ABSENT_INNER_RADIUS, DIRECT_ABSENT_RADIUS)
                };
                if inside_mini(expected, inner_r) {
                    if let Some(tracker) = s.direct_absences.get_mut(&p.id) {
                        tracker.observe_with_motion(
                            Presence::Occluded,
                            frame.tick_ms,
                            frame.image_hash,
                            Some(player_pos),
                        );
                    }
                } else if inside_mini(expected, outer_r) {
                    // Rely on pixel-level `has_weak_match` and `check_minimap_spot_clear` instead
                    // of pairwise coordinate blocking so co-located completed points (e.g. ChipoPuzzle
                    // + Astraxiom stacked 2.5w apart) don't mutually deadlock when the minimap is clear.
                    if glyph.has_weak_match(frame, expected) {
                        if let Some(tracker) = s.direct_absences.get_mut(&p.id) {
                            tracker.observe_with_motion(
                                Presence::Present,
                                frame.tick_ms,
                                frame.image_hash,
                                Some(player_pos),
                            );
                        }
                        s.direct_absences.remove(&p.id);
                    } else if check_minimap_spot_clear(frame, expected, blue_mask_ref)
                        == SpotClearStatus::Occluded
                    {
                        if let Some(tracker) = s.direct_absences.get_mut(&p.id) {
                            tracker.observe_with_motion(
                                Presence::Occluded,
                                frame.tick_ms,
                                frame.image_hash,
                                Some(player_pos),
                            );
                        }
                    } else {
                        let confirmed = s
                            .direct_absences
                            .entry(p.id.clone())
                            .or_default()
                            .observe_with_motion(
                                Presence::Absent,
                                frame.tick_ms,
                                frame.image_hash,
                                Some(player_pos),
                            );
                        if confirmed {
                            pending_absences.push(PendingAbsenceConfirm {
                                point_id: p.id.clone(),
                                point_name: p.name.clone(),
                                feature: p.feature,
                                world_pos: Point2::new(p.x, p.y),
                                reason: "路过核销：小地图确认无图标".into(),
                                is_direct: true,
                            });
                        }
                    }
                } else {
                    s.direct_absences.remove(&p.id);
                }
            } else if hit.is_some() {
                s.direct_absences.remove(&p.id);
            }
        }
        s.challenge_check_streaks = next_challenge_streaks;
    }

    /// Final zero-drift verification gate executed right before persisting any Channel B/C
    /// automatic completion. Re-anchors the current frame directly against the reference map
    /// (~2ms) and re-checks spot cleanliness at the verified projection.
    fn finalize_absence_confirmations(
        &self,
        account: &str,
        map_id: &str,
        frame: &MiniFrame,
        est_fit: Similarity,
        pending: Vec<PendingAbsenceConfirm>,
        out_events: &mut Vec<AutoCompletionEvent>,
    ) {
        let Ok(raster) = self.assets.get_raster(map_id) else {
            return;
        };
        let allow_rotation = self.state.lock().rotating_minimap;
        self.search_cancel.store(false, Ordering::Relaxed);
        let verified = refine_local_anchor_with_rotation(
            frame,
            &raster,
            est_fit,
            52.0,
            allow_rotation,
            &self.search_cancel,
        );
        let Some(anchor_hit) = verified.filter(|h| {
            meets_phase4_anchor_gate(frame.resolution_tier, h.score, h.margin)
        }) else {
            // Current frame failed strict map verification (e.g. drift / overlay / menu): reject!
            let mut s = self.state.lock();
            for item in &pending {
                s.direct_absences.remove(&item.point_id);
            }
            return;
        };
        let vfit = anchor_hit.transform;
        let vpos = vfit.apply(MINI_CENTER);
        let blue_mask = blue_overlay_mask(frame);
        let blue_mask_ref = blue_mask.as_deref();

        let mut s = self.state.lock();
        if s.selected_map_id != map_id {
            return;
        }
        s.tracking = Some(vfit);
        s.observe_reanchor_alignment(vfit.angle(), anchor_hit.score);
        s.last_reanchor_ms = frame.tick_ms;
        s.last_reanchor_pos = Some(vpos);
        s.last_verified_score = anchor_hit.score;
        s.reanchor_fail_streak = 0;
        s.last_locations.insert(map_id.to_string(), vpos);
        s.last_known_scales.insert(map_id.to_string(), vfit.scale());

        for item in pending {
            let final_expected = vfit.unapply(item.world_pos);
            let in_bounds = if item.feature == WikiFeature::Astraxiom {
                !inside_mini(final_expected, ASTRAXIOM_DIRECT_ABSENT_INNER_RADIUS)
                    && inside_mini(final_expected, ASTRAXIOM_DIRECT_ABSENT_RADIUS)
            } else if item.is_direct {
                !inside_mini(final_expected, DIRECT_ABSENT_INNER_RADIUS)
                    && inside_mini(final_expected, DIRECT_ABSENT_RADIUS)
            } else {
                !inside_mini(final_expected, INNER_VIEW_RADIUS)
                    && inside_mini(final_expected, OUTER_VIEW_RADIUS)
            };
            if !in_bounds {
                s.direct_absences.remove(&item.point_id);
                continue;
            }
            let Some(glyph) = self.assets.get_glyph(item.feature) else {
                continue;
            };
            let still_clear = glyph.find_visible(frame, final_expected).is_none()
                && !glyph.has_weak_match(frame, final_expected)
                && check_minimap_spot_clear(frame, final_expected, blue_mask_ref)
                    == SpotClearStatus::Clear;
            if !still_clear {
                // Real icon or occlusion found at verified projection — abort completion!
                s.sightings.remove(&item.point_id);
                s.direct_absences.remove(&item.point_id);
                continue;
            }
            if self
                .store
                .set_point_status(
                    account,
                    map_id,
                    &item.point_id,
                    PointCompletionKind::Automatic,
                    &item.point_name,
                    true,
                )
                .is_ok()
            {
                out_events.push(AutoCompletionEvent {
                    map_id: map_id.to_string(),
                    point_key: item.point_id.clone(),
                    label: item.point_name.clone(),
                    reason: item.reason,
                });
                s.auto_completed_count = s.auto_completed_count.saturating_add(1);
                s.last_auto_completed = Some(format!("{} ({})", item.point_name, item.point_id));
            }
            s.sightings.remove(&item.point_id);
            s.direct_absences.remove(&item.point_id);
        }
    }

    /// Live field multi-card starbond reward watcher + throttled 3-frame UID detection.
    pub fn tick_live_rewards(
        &self,
        companion_hwnd: isize,
        overlay_hwnd: isize,
    ) -> Vec<LiveRewardEvent> {
        if self.automation_running.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let tick = now_ms();
        let existing_game = self.game.lock().clone();
        let Some(handle) = existing_game else {
            {
                let mut s = self.state.lock();
                s.last_live_tick_ms = tick;
                s.last_live_foreground = false;
                if s.last_reward_strip_sig.width != 0 || s.last_reward_strip_active {
                    s.reset_reward_strip_gate();
                }
            }
            self.tick_shiny_idle(tick);
            return Vec::new();
        };

        let fg = get_foreground_hwnd();
        let game_visible_active = is_live_reward_foreground_active(
            fg,
            handle.id.hwnd,
            companion_hwnd,
            overlay_hwnd,
            handle.is_minimized(),
        );

        if !game_visible_active {
            {
                let mut s = self.state.lock();
                s.last_live_tick_ms = tick;
                s.last_live_foreground = false;
                if s.last_live_inactive_since_ms == 0 || tick < s.last_live_inactive_since_ms {
                    s.last_live_inactive_since_ms = tick;
                }
                if tick.saturating_sub(s.last_live_inactive_since_ms) > 5000 {
                    s.reward_gate.reset();
                    s.reset_reward_strip_gate();
                } else {
                    s.reward_gate.clear_pending();
                }
            }
            self.tick_shiny_idle(tick);
            return Vec::new();
        }

        let need_uid = {
            let mut s = self.state.lock();
            s.last_live_inactive_since_ms = 0;
            let uid_interval = if s.account_verified { 3000 } else { 600 };
            let need = timer_elapsed_or_clock_jumped_back(tick, s.last_uid_ocr_ms, uid_interval);
            if need {
                s.last_uid_ocr_ms = tick;
            }
            need
        };

        let (full_img, client_rect) = match self
            .try_reuse_cached_window_capture(handle.id.hwnd, now_ms())
            .map(Ok)
            .unwrap_or_else(|| {
                capture_client_rgb(&handle).map(|img| {
                    let r = Rect {
                        x: 0,
                        y: 0,
                        width: img.width() as i32,
                        height: img.height() as i32,
                    };
                    (Arc::new(img), r)
                })
            }) {
            Ok(pair) => pair,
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
        let rx = client_rect.x.max(0) as u32;
        let ry = client_rect.y.max(0) as u32;
        let rw = client_rect.width.max(0) as u32;
        let rh = client_rect.height.max(0) as u32;
        if rw < 320 || rh < 180 {
            let mut s = self.state.lock();
            s.last_live_tick_ms = tick;
            s.last_live_foreground = true;
            if need_uid {
                s.last_live_uid_seen = false;
            }
            return Vec::new();
        }

        // Fast ~0.01ms 640-byte luma change detector over the left reward notification strip.
        // Skips WinRT OCR completely on static idle frames while guaranteeing immediate scans
        // whenever a card slides in, stays visible, or finishes clearing, plus a 1000ms fallback.
        let curr_sig = compute_reward_strip_signature_in_rect(&full_img, rx, ry, rw, rh);
        let scan_rewards = {
            let mut s = self.state.lock();
            let strip_changed =
                !reward_strip_visually_unchanged(&s.last_reward_strip_sig, &curr_sig);
            let scan = strip_changed
                || s.last_reward_strip_active
                || s.reward_clear_scans_remaining > 0
                || timer_elapsed_or_clock_jumped_back(tick, s.last_reward_ocr_ms, 1000);
            s.last_reward_strip_sig = curr_sig;
            if scan {
                s.last_reward_ocr_ms = tick;
            }
            scan
        };

        if !scan_rewards && !need_uid {
            {
                let mut s = self.state.lock();
                s.last_live_tick_ms = tick;
                s.last_live_foreground = true;
            }
            self.process_shiny_world_3d_frame(&full_img, rx, ry, rw, rh, now_ms());
            return Vec::new();
        }

        let frame = read_field_reward_frame_in_rect(
            &full_img,
            rx,
            ry,
            rw,
            rh,
            &self.assets.chipo_catalog.items,
            need_uid,
            scan_rewards,
        );

        let (confirmed_list, account, verified) = {
            let mut s = self.state.lock();
            s.last_live_tick_ms = tick;
            s.last_live_foreground = true;
            if need_uid {
                s.last_live_uid_seen = frame.account_hash.is_some();
            }
            if let Some(ref hash) = frame.account_hash {
                s.last_live_uid_hash = Some(hash.clone());
                let active_acc = s.active_account.clone();
                let is_verified = s.account_verified;
                let candidate_is_known = if hash != &active_acc {
                    self.store.account_has_saved_data(hash).unwrap_or(false)
                } else {
                    false
                };
                if let Some(new_account) = s.hud_account.observe(
                    &active_acc,
                    is_verified,
                    hash,
                    frame.account_uid.as_deref(),
                    candidate_is_known,
                    tick,
                ) {
                    s.active_account = new_account.clone();
                    s.account_verified = true;
                    let _ = self.store.ensure_account(&new_account);
                    if !is_verified {
                        let _ = self.store.migrate_local_chipo_if_empty(&new_account);
                    }
                    if let Ok(json) = serde_json::to_string(&new_account) {
                        let _ = self.store.set_setting("last_verified_account", &json);
                    }
                    let mut t = self.telemetry.lock();
                    t.active_account_hash = Some(new_account);
                    t.account_verified = true;
                }
            }

            let confirmed = if scan_rewards {
                s.last_live_strip_hits = frame.raw_card_hits.len();
                if frame.progress_text || !frame.raw_card_hits.is_empty() {
                    s.last_live_raw_lines = frame.raw_card_hits.clone();
                }
                let strip_active = !frame.notices.is_empty() || frame.progress_text;
                s.last_reward_strip_active = strip_active;
                s.reward_clear_scans_remaining = if strip_active {
                    2
                } else {
                    s.reward_clear_scans_remaining.saturating_sub(1)
                };
                s.reward_gate
                    .observe_many(&frame.notices, frame.progress_text)
            } else {
                Vec::new()
            };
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

        // Shiny Chipo 3D-world radar channel (zero-copy subrect over cached full_img; gated by ShinyRadarGuard mode)
        // Use a fresh timestamp after OCR so a concurrent 90ms tracking tick cannot make
        // `last_minimap_usable_ms` appear newer than pre-OCR `tick`.
        self.process_shiny_world_3d_frame(&full_img, rx, ry, rw, rh, now_ms());

        events
    }

    pub fn set_stop_hotkey(&self, spec: &str) {
        let canonical = starbond_win32::canonicalize_hotkey_spec(spec)
            .unwrap_or_else(|_| "disabled".into());
        let parsed = starbond_win32::parse_hotkey_spec(&canonical);
        *self.stop_hotkey.lock() = parsed;
        *self.stop_hotkey_label.lock() = canonical;
    }

    fn stop_hint_suffix(&self) -> String {
        let label = self.stop_hotkey_label.lock().clone();
        if label.is_empty() || label.eq_ignore_ascii_case("disabled") {
            "可手动点击停止".into()
        } else {
            format!("按住 {label} 可急停")
        }
    }

    pub fn stop_automation(&self) {
        self.automation_cancel.store(true, Ordering::Relaxed);
    }

    fn check_stop(&self) -> Result<()> {
        let stop_spec = *self.stop_hotkey.lock();
        if self.automation_cancel.load(Ordering::Relaxed)
            || stop_spec.is_some_and(starbond_win32::is_hotkey_pressed)
        {
            let label = self.stop_hotkey_label.lock().clone();
            if label.is_empty() || label.eq_ignore_ascii_case("disabled") {
                bail!("已手动停止操作。");
            }
            bail!("已按 {} 或手动停止操作。", label);
        }
        Ok(())
    }

    fn sleep_interruptible(&self, total_ms: u64) -> Result<()> {
        self.check_stop()?;
        let mut remaining = total_ms;
        while remaining > 0 {
            let chunk = remaining.min(25);
            std::thread::sleep(Duration::from_millis(chunk));
            remaining -= chunk;
            self.check_stop()?;
        }
        Ok(())
    }

    /// Synchronize a freshly resolved verified UID into engine state, HUD guard,
    /// persistent settings, and telemetry. Migrates `local` Chipo progress ONLY on
    /// initial transition from unverified `local` (never on verified Account A -> B switch).
    fn sync_verified_account(&self, uid_hash: &str, raw_uid: Option<&str>) {
        if uid_hash.is_empty() || uid_hash == LOCAL_ACCOUNT_HASH {
            return;
        }
        let was_verified = {
            let mut s = self.state.lock();
            let prev_verified = s.account_verified;
            let account_changed = s.active_account != uid_hash;
            s.active_account = uid_hash.to_string();
            s.account_verified = true;
            if let Some(uid) = raw_uid {
                s.hud_account.active_uid = Some(uid.to_string());
            } else if account_changed {
                s.hud_account.active_uid = None;
            }
            s.hud_account.reset_candidate();
            prev_verified
        };
        let _ = self.store.ensure_account(uid_hash);
        if !was_verified {
            let _ = self.store.migrate_local_chipo_if_empty(uid_hash);
        }
        if let Ok(json) = serde_json::to_string(uid_hash) {
            let _ = self.store.set_setting("last_verified_account", &json);
        }
        let mut t = self.telemetry.lock();
        t.active_account_hash = Some(uid_hash.to_string());
        t.account_verified = true;
    }

    /// Automated in-game account profile reader (Star Level, Home Level, Main Story).
    pub fn run_read_account_info<F>(&self, mut emit: F) -> Result<()>
    where
        F: FnMut(AutomationProgressEvent),
    {
        if self.automation_running.swap(true, Ordering::SeqCst) {
            bail!("已有自动化任务正在运行。");
        }
        let _running_guard = RunningGuard(&self.automation_running);
        self.automation_cancel.store(false, Ordering::Relaxed);
        let started = Instant::now();
        let res = self.read_account_inner(started, &mut emit);
        drop(_running_guard);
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

        self.check_stop()?;
        let needs_connect = self.game.lock().is_none();
        if needs_connect {
            self.connect_game().map_err(|e| anyhow::anyhow!(e))?;
        }
        let game = self
            .game
            .lock()
            .clone()
            .ok_or_else(|| anyhow::anyhow!("未连接游戏窗口"))?;
        self.check_stop()?;
        let client = game.activate()?;
        self.sleep_interruptible(250)?;

        report("正在识别当前游戏页面与账号…", 0, emit);
        let first = capture_normalized_1080p(&game)?;
        let (cur_active, cur_verified) = self.active_account();
        let account = if cur_verified && cur_active != LOCAL_ACCOUNT_HASH {
            cur_active
        } else if let Some(parsed) = read_hud_uid(&first) {
            self.sync_verified_account(&parsed.hash, Some(&parsed.uid));
            parsed.hash
        } else {
            cur_active
        };
        let mut star_level = None;
        let mut home_level = read_home_level(&first);

        self.check_stop()?;
        if !is_profile(&first) {
            report("正在打开个人菜单读取星识等级…", 1, emit);
            self.check_stop()?;
            game.send_key(client, 0x1B)?; // VK_ESCAPE
            self.sleep_interruptible(700)?;
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            self.check_stop()?;
            if let Ok(img) = capture_normalized_1080p(&game) {
                if let Some(lv) = read_star_level(&img) {
                    star_level = Some(lv);
                    break;
                }
            }
            self.sleep_interruptible(220)?;
        }

        // Save whatever we read immediately
        let _ = self
            .store
            .update_account_info(&account, star_level, home_level, None, None, None);

        self.check_stop()?;
        // Try reading Home level if not already read
        if home_level.is_none() {
            report("正在进入家园读取家园等级…", 2, emit);
            self.check_stop()?;
            let _ = game.click_ref(client, 775, 995, 65);
            self.sleep_interruptible(750)?;
            if let Ok(img) = capture_normalized_1080p(&game) {
                if read_account_page(&img) == Some(AccountPage::HomeEntry) {
                    self.check_stop()?;
                    let _ = game.click_ref(client, 1258, 662, 65);
                    let load_end = Instant::now() + Duration::from_secs(30);
                    while Instant::now() < load_end {
                        self.check_stop()?;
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
                        self.sleep_interruptible(350)?;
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
                        self.check_stop()?;
                        let _ = game.send_key(client, 0x48); // H
                        self.sleep_interruptible(700)?;
                        self.check_stop()?;
                        if let Ok(p) = capture_normalized_1080p(&game) {
                            if read_account_page(&p) == Some(AccountPage::HomeExit) {
                                self.check_stop()?;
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
        let _running_guard = RunningGuard(&self.automation_running);
        self.automation_cancel.store(false, Ordering::Relaxed);
        let started = Instant::now();
        let res = self.scan_catalog_inner(supplement_run_id, started, &mut emit);
        drop(_running_guard);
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
        let mut preloaded_ids: HashSet<String> = HashSet::new();
        let is_supplement = supplement_run_id.is_some();
        if let Some(ref prev_id) = supplement_run_id {
            if let Ok(prev) = self.store.get_scan_run_records(prev_id) {
                for r in prev {
                    preloaded_ids.insert(r.species_id.clone());
                    records.insert(r.species_id.clone(), r);
                }
            }
        }
        let initial_count = records.len();

        self.check_stop()?;
        let needs_connect = self.game.lock().is_none();
        if needs_connect {
            self.connect_game().map_err(|e| anyhow::anyhow!(e))?;
        }
        let game = self
            .game
            .lock()
            .clone()
            .ok_or_else(|| anyhow::anyhow!("未连接游戏窗口"))?;
        self.check_stop()?;
        let client = game.activate()?;
        self.sleep_interruptible(250)?;

        let first = capture_normalized_1080p(&game)?;
        let (cur_active, cur_verified) = self.active_account();
        let account_before = if cur_verified && cur_active != LOCAL_ACCOUNT_HASH {
            Some(cur_active)
        } else if is_hud(&first) {
            read_hud_uid(&first).map(|parsed| {
                self.sync_verified_account(&parsed.hash, Some(&parsed.uid));
                parsed.hash
            })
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
                self.check_stop()?;
                game.send_key(client, 0x1B)?;
                self.sleep_interruptible(700)?;
            }
            self.check_stop()?;
            game.click_ref(client, 1344, 995, 65)?;
            self.sleep_interruptible(900)?;
            self.check_stop()?;
            let img = capture_normalized_1080p(&game)?;
            page = read_catalog_page(&img);
        }

        if page.is_none() {
            bail!("未能进入星临图志界面，请先回到大世界或手动打开星临图志后再试。");
        }

        if page == Some(AccountPage::CatalogList) {
            // Enter first discovered card detail
            self.check_stop()?;
            game.click_ref(client, 225, 257, 65)?;
            self.sleep_interruptible(800)?;
        }

        let scroll_rail_notches = |total_notches: i32| -> Result<()> {
            let sign = total_notches.signum();
            let mut rem = total_notches.unsigned_abs();
            while rem > 0 {
                self.check_stop()?;
                let step = rem.min(6) as i32;
                let chunk = step.saturating_mul(sign);
                game.scroll_catalog(client, chunk)?;
                rem = rem.saturating_sub(step as u32);
                std::thread::sleep(Duration::from_millis(18));
            }
            self.sleep_interruptible(240)?;
            Ok(())
        };

        let mut newly_scanned_ids: HashSet<String> = HashSet::new();

        let read_single_card = |card: &starbond_ocr::CatalogRailCard,
                                records: &mut HashMap<String, ScannedEntryRecord>,
                                newly_scanned_ids: &mut HashSet<String>,
                                emit: &mut F|
         -> Result<()> {
            if records.contains_key(&card.species_id) {
                return Ok(());
            }
            let Some(sp) = catalog.get(card.index) else {
                return Ok(());
            };
            if card.undiscovered == Some(true) {
                records.insert(
                    sp.id.clone(),
                    ScannedEntryRecord {
                        species_id: sp.id.clone(),
                        status: StarbondStatus::Undiscovered,
                        remaining: None,
                    },
                );
                newly_scanned_ids.insert(sp.id.clone());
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
                newly_scanned_ids.insert(sp.id.clone());
                return Ok(());
            }
            emit(AutomationProgressEvent {
                task: "catalog_scan".into(),
                running: true,
                stage: format!("正在读取 {}…（{}）", sp.label(), self.stop_hint_suffix()),
                confirmed: records.len(),
                total: catalog.len(),
                elapsed_ms: started.elapsed().as_millis() as i64,
                error: None,
                run_id: None,
            });
            self.check_stop()?;
            game.click_ref(client, card.click_x, card.click_y, 45)?;
            for wait_ms in [160u64, 210, 260] {
                self.sleep_interruptible(wait_ms)?;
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
                        newly_scanned_ids.insert(sp.id.clone());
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
                    self.check_stop()?;
                    let img = capture_normalized_1080p(&game)?;
                    let cards = read_catalog_rail(&img, catalog, &indexes);
                    let Some(first_card) = cards.first() else {
                        break;
                    };
                    if first_card.index == 0 {
                        break;
                    }
                    let back = -(i32::try_from(first_card.index)
                        .unwrap_or(i32::MAX)
                        .saturating_mul(4)
                        .saturating_add(8)
                        .clamp(30, 240));
                    scroll_rail_notches(back)?;
                }

                let mut stalled = 0usize;
                let mut empty_cards = 0u32;
                let mut furthest = 0usize;
                for _step in 0..90 {
                    self.check_stop()?;
                    let img = capture_normalized_1080p(&game)?;
                    let cards = read_catalog_rail(&img, catalog, &indexes);
                    if cards.is_empty() {
                        empty_cards = empty_cards.saturating_add(1);
                        if empty_cards >= 4 {
                            bail!("星临图志列表连续 4 次未识别到条目，可能已离开图鉴界面。");
                        }
                        self.sleep_interruptible(250)?;
                        continue;
                    }
                    empty_cards = 0;
                    // Recover if a batch scroll overshot unread cards
                    if let Some(first_card) = cards.first() {
                        if furthest > 0 && first_card.index > furthest.saturating_add(1) {
                            let gap = i32::try_from(first_card.index.saturating_sub(furthest))
                                .unwrap_or(i32::MAX);
                            scroll_rail_notches(-(gap.saturating_mul(4).clamp(8, 30)))?;
                            continue;
                        }
                    }
                    for card in &cards {
                        self.check_stop()?;
                        read_single_card(card, &mut records, &mut newly_scanned_ids, emit)?;
                    }
                    let end_idx = cards.last().map(|c| c.index).unwrap_or(0);
                    if end_idx.saturating_add(1) >= catalog.len() {
                        break;
                    }
                    if end_idx > furthest {
                        furthest = end_idx;
                        stalled = 0;
                    } else {
                        stalled = stalled.saturating_add(1);
                        if stalled >= 3 {
                            break;
                        }
                    }
                    scroll_rail_notches(30)?;
                }
            }

            // Targeted retry & supplement pass: directly seek only missing indices (续扫 / 补扫漏项 + 尾项补读)
            let pending = pending_catalog_indices(catalog, &records);
            let mut consecutive_empty_cards = 0u32;
            for target_idx in pending {
                self.check_stop()?;
                let Some(sp_label) = catalog.get(target_idx).map(|sp| sp.label()) else {
                    continue;
                };
                emit(AutomationProgressEvent {
                    task: "catalog_scan".into(),
                    running: true,
                    stage: format!("正在回找待确认条目 {sp_label}…（{}）", self.stop_hint_suffix()),
                    confirmed: records.len(),
                    total: catalog.len(),
                    elapsed_ms: started.elapsed().as_millis() as i64,
                    error: None,
                    run_id: None,
                });
                let mut last_scroll = 0i32;
                let mut stationary = 0usize;
                for _attempt in 0..8 {
                    self.check_stop()?;
                    let img = capture_normalized_1080p(&game)?;
                    let cards = read_catalog_rail(&img, catalog, &indexes);
                    if cards.is_empty() {
                        consecutive_empty_cards = consecutive_empty_cards.saturating_add(1);
                        if consecutive_empty_cards >= 4 {
                            bail!("星临图志列表连续 4 次未识别到条目，已中止补扫。");
                        }
                        self.sleep_interruptible(200)?;
                        continue;
                    }
                    consecutive_empty_cards = 0;
                    if let Some(hit) = cards.iter().find(|c| c.index == target_idx) {
                        read_single_card(hit, &mut records, &mut newly_scanned_ids, emit)?;
                        if records.contains_key(&hit.species_id) {
                            break;
                        }
                    }
                    let (Some(first_card), Some(last_card)) = (cards.first(), cards.last()) else {
                        continue;
                    };
                    let first_i = i32::try_from(first_card.index).unwrap_or(i32::MAX);
                    let last_i = i32::try_from(last_card.index).unwrap_or(i32::MAX);
                    let next_scroll = if stationary == 1 {
                        last_scroll.signum().saturating_neg().saturating_mul(4)
                    } else {
                        catalog_retry_scroll_notches(
                            first_i,
                            last_i,
                            i32::try_from(target_idx).unwrap_or(i32::MAX),
                            last_scroll,
                        )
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
                        .is_some_and(|(a, b)| {
                            i32::try_from(a.index).unwrap_or(i32::MAX) != first_i
                                || i32::try_from(b.index).unwrap_or(i32::MAX) != last_i
                        });
                    stationary = if moved { 0 } else { stationary.saturating_add(1) };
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
        for key in records.keys() {
            if !preloaded_ids.contains(key) {
                newly_scanned_ids.insert(key.clone());
            }
        }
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
        let applied_ids = if is_supplement {
            Some(&newly_scanned_ids)
        } else {
            None
        };
        let summary = self.store.save_scan_run_with_applied_ids(
            target_acc,
            !list.is_empty(),
            is_supplement,
            is_complete,
            catalog.len() as i32,
            started.elapsed().as_millis() as i64,
            &list,
            applied_ids,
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
    let mid = (i64::from(first) + i64::from(last)) / 2;
    let offset = i64::from(target) - mid;
    if offset == 0 {
        return if previous_scroll < 0 { 4 } else { -4 };
    }
    let dir = if offset > 0 { 1i32 } else { -1i32 };
    let mut notches = offset.unsigned_abs().saturating_mul(4).clamp(4, 240) as i32;
    if previous_scroll != 0 && previous_scroll.signum() != dir {
        notches = (notches / 2).max(4);
    }
    dir.saturating_mul(notches)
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

    #[test]
    fn hud_account_guard_blocks_phantom_ocr_hijack_and_allows_real_alt_account() {
        let mut guard = HudAccountGuard::default();
        let real_uid = "14141783984";
        let real_hash = "575AF866358EE6B5EC39D54B39FCF33888A5F377AA8EDD0D16358854C98E7AFA";
        let phantom_uid = "14141785984"; // 1-digit OCR confusion (3 -> 5)
        let phantom_hash = "5C34B7A60381A58C23B46C7555EC70C41D232D93904E2F2A9008494D511977AE";
        let alt_uid = "99887766554";
        let alt_hash = "AAAA1111BBBB2222CCCC3333DDDD4444";

        // 1. Initial lock-on from unverified `local` takes 3 consistent reads
        assert_eq!(guard.observe(LOCAL_ACCOUNT_HASH, false, real_hash, Some(real_uid), false, 1000), None);
        assert_eq!(guard.observe(LOCAL_ACCOUNT_HASH, false, real_hash, Some(real_uid), false, 4000), None);
        assert_eq!(
            guard.observe(LOCAL_ACCOUNT_HASH, false, real_hash, Some(real_uid), false, 7000),
            Some(real_hash.to_string())
        );

        // 2. Once verified, even 50 consecutive 1-digit OCR misreads (14141785984) NEVER hijack!
        for i in 0..50 {
            let t = 10_000 + i * 3_000;
            assert_eq!(
                guard.observe(real_hash, true, phantom_hash, Some(phantom_uid), false, t),
                None
            );
            assert_eq!(guard.candidate_samples, 0);
        }

        // 3. Even right after restart (before active_uid is learned in RAM), 5 phantom frames NEVER hijack!
        let mut restarted = HudAccountGuard::default();
        for i in 0..5 {
            assert_eq!(
                restarted.observe(real_hash, true, phantom_hash, Some(phantom_uid), false, 1000 + i * 3000),
                None
            );
        }
        // One clean read of real_hash learns active_uid and clears candidate_samples
        assert_eq!(restarted.observe(real_hash, true, real_hash, Some(real_uid), false, 20_000), None);
        assert_eq!(restarted.candidate_samples, 0);
        assert_eq!(restarted.active_uid.as_deref(), Some(real_uid));

        // 4. Genuine switch to a previously-scanned known alt account succeeds after 6 reads & >=15s
        for i in 0..5 {
            assert_eq!(
                guard.observe(real_hash, true, alt_hash, Some(alt_uid), true, 200_000 + i * 3_000),
                None
            );
        }
        assert_eq!(
            guard.observe(real_hash, true, alt_hash, Some(alt_uid), true, 215_000),
            Some(alt_hash.to_string())
        );
    }

    fn load_real_map_mosaic(assets: &AssetRepository, map_id: &str) -> (RgbImage, f64) {
        let ds = assets
            .maps
            .get(map_id)
            .unwrap_or_else(|| panic!("missing map dataset {map_id}"));
        if let Some(ref ov) = ds.map.overview_image {
            let img = image::open(assets.root.join(ov)).unwrap().to_rgb8();
            (img, 1.0)
        } else if let Some(ref grid) = ds.map.tile_grid {
            let cols = (grid.right - grid.left + 1) as u32;
            let rows = (grid.bottom - grid.top + 1) as u32;
            let mut mosaic = RgbImage::from_pixel(cols * 256, rows * 256, image::Rgb([24, 30, 34]));
            for ty in grid.top..=grid.bottom {
                for tx in grid.left..=grid.right {
                    let tile_path = assets.root.join(format!(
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
            (mosaic, wpp)
        } else {
            panic!("map {map_id} has neither overview_image nor tile_grid");
        }
    }

    fn sample_rgb_bilinear(img: &RgbImage, x: f64, y: f64) -> [f64; 3] {
        let w = img.width() as i32;
        let h = img.height() as i32;
        let cx = x.clamp(0.0, (w - 1) as f64);
        let cy = y.clamp(0.0, (h - 1) as f64);
        let x0 = cx.floor() as i32;
        let y0 = cy.floor() as i32;
        let x1 = (x0 + 1).min(w - 1);
        let y1 = (y0 + 1).min(h - 1);
        let fx = cx - x0 as f64;
        let fy = cy - y0 as f64;
        let raw = img.as_raw();
        let idx = |px: i32, py: i32| ((py * w + px) as usize) * 3;
        let (i00, i10, i01, i11) = (idx(x0, y0), idx(x1, y0), idx(x0, y1), idx(x1, y1));
        let mut out = [0.0; 3];
        for c in 0..3 {
            let top = raw[i00 + c] as f64 * (1.0 - fx) + raw[i10 + c] as f64 * fx;
            let bot = raw[i01 + c] as f64 * (1.0 - fx) + raw[i11 + c] as f64 * fx;
            out[c] = top * (1.0 - fy) + bot * fy;
        }
        out
    }

    /// Render a high-resolution (1080p-native 224x224, R=93px) circular minimap directly from the
    /// real game map mosaic with a realistic translucent view cone, golden center player arrow,
    /// and thin anti-aliased bright outer bezel ring.
    fn render_highres_minimap_patch(
        mosaic: &RgbImage,
        wpp: f64,
        world_x: f64,
        world_y: f64,
        world_per_mini_px: f64,
        heading_rad: f64,
    ) -> RgbImage {
        const PATCH_SIZE: u32 = 224;
        const CENTER: f64 = 111.5;
        const RADIUS: f64 = 93.0;
        let mut patch = RgbImage::new(PATCH_SIZE, PATCH_SIZE);
        let cos_h = heading_rad.cos();
        let sin_h = heading_rad.sin();

        for py in 0..PATCH_SIZE {
            for px in 0..PATCH_SIZE {
                let dx = px as f64 - CENTER;
                let dy = py as f64 - CENTER;
                let dist = dx.hypot(dy);

                // Muted daylight 3D HUD backdrop outside the minimap circle (realistic contrast vs bezel)
                let mut rgb = [
                    (72.0 + 16.0 * (px as f64 * 0.04).sin()).clamp(0.0, 255.0),
                    (82.0 + 14.0 * (py as f64 * 0.05).cos()).clamp(0.0, 255.0),
                    (78.0 + 12.0 * ((px + py) as f64 * 0.03).sin()).clamp(0.0, 255.0),
                ];

                if dist <= RADIUS {
                    let wx = world_x + dx * world_per_mini_px;
                    let wy = world_y + dy * world_per_mini_px;
                    let mx = (wx + 0.5) / wpp - 0.5;
                    let my = (wy + 0.5) / wpp - 0.5;
                    rgb = sample_rgb_bilinear(mosaic, mx, my);

                    // Subtle translucent white camera view-cone sector
                    if (6.0..=56.0).contains(&dist) {
                        let ang = dy.atan2(dx);
                        let mut diff = ang - heading_rad;
                        while diff > std::f64::consts::PI {
                            diff -= 2.0 * std::f64::consts::PI;
                        }
                        while diff < -std::f64::consts::PI {
                            diff += 2.0 * std::f64::consts::PI;
                        }
                        if diff.abs() < 0.50 {
                            let radial_falloff = 1.0 - dist / 60.0;
                            let ang_falloff = 1.0 - (diff / 0.50).powi(2);
                            let alpha = (0.22 * radial_falloff * ang_falloff).clamp(0.0, 0.25);
                            rgb[0] = rgb[0] * (1.0 - alpha) + 245.0 * alpha;
                            rgb[1] = rgb[1] * (1.0 - alpha) + 248.0 * alpha;
                            rgb[2] = rgb[2] * (1.0 - alpha) + 255.0 * alpha;
                        }
                    }

                    // Golden player directional arrow at minimap center
                    let fwd = dx * cos_h + dy * sin_h;
                    let side = (-dx * sin_h + dy * cos_h).abs();
                    if (-5.0..=8.5).contains(&fwd) {
                        let max_side = (8.5 - fwd) * 0.44;
                        if side <= max_side {
                            rgb = [248.0, 212.0, 86.0];
                        }
                    }
                }

                // Thin 1080p anti-aliased silver-gold circular minimap bezel ring (~1px half-width)
                let ring_d = (dist - (RADIUS - 0.5)).abs();
                if ring_d <= 1.35 {
                    let alpha = ((1.35 - ring_d) / 1.1).clamp(0.0, 1.0);
                    let ang = dy.atan2(dx);
                    let rim = 162.0 + 14.0 * (ang * 2.0).cos();
                    rgb[0] = rgb[0] * (1.0 - alpha) + (rim + 4.0) * alpha;
                    rgb[1] = rgb[1] * (1.0 - alpha) + rim * alpha;
                    rgb[2] = rgb[2] * (1.0 - alpha) + (rim - 6.0) * alpha;
                }

                patch.put_pixel(
                    px,
                    py,
                    image::Rgb([
                        rgb[0].round().clamp(0.0, 255.0) as u8,
                        rgb[1].round().clamp(0.0, 255.0) as u8,
                        rgb[2].round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }
        patch
    }

    /// Composite a rendered high-resolution 1080p minimap patch into a full windowed game capture
    /// at the target client resolution using 2D separable Triangle downsampling so 720p/594p pixel
    /// blur, thin-ring attenuation, and u8 quantization are reproduced faithfully.
    fn render_replay_window_frame(
        client_w: i32,
        client_h: i32,
        border_x: i32,
        titlebar_h: i32,
        minimap: Option<(&RgbImage, f64, f64, f64)>, // (patch, rel_cx, rel_cy, target_radius)
    ) -> (RgbImage, Rect) {
        let full_w = (client_w + border_x * 2) as u32;
        let full_h = (client_h + titlebar_h + border_x) as u32;
        let client = Rect {
            x: border_x,
            y: titlebar_h,
            width: client_w,
            height: client_h,
        };
        let mut img = RgbImage::from_pixel(full_w, full_h, image::Rgb([46, 54, 58]));

        // Draw realistic Windows titlebar & outer frame border around client area
        for y in 0..full_h {
            let iy = y as i32;
            if iy < client.y {
                for x in 0..full_w {
                    img.put_pixel(x, y, image::Rgb([236, 239, 245]));
                }
            } else if iy >= client.bottom() {
                for x in 0..full_w {
                    img.put_pixel(x, y, image::Rgb([34, 38, 44]));
                }
            } else {
                for x in 0..border_x.max(0) as u32 {
                    img.put_pixel(x, y, image::Rgb([34, 38, 44]));
                    img.put_pixel(full_w - 1 - x, y, image::Rgb([34, 38, 44]));
                }
            }
        }

        if let Some((patch, rel_cx, rel_cy, target_r)) = minimap {
            let pw = patch.width() as i32;
            let ph = patch.height() as i32;
            let raw = patch.as_raw();
            let cx = client.x as f64 + rel_cx;
            let cy = client.y as f64 + rel_cy;
            let src_per_dst = 93.0 / target_r;
            let support = src_per_dst.max(1.0);
            let tap_rad = support.ceil() as i32;
            let bound = (target_r + 8.0).ceil() as i32;
            let x0 = ((cx as i32) - bound).max(client.x);
            let y0 = ((cy as i32) - bound).max(client.y);
            let x1 = ((cx as i32) + bound).min(client.right() - 1);
            let y1 = ((cy as i32) + bound).min(client.bottom() - 1);

            for iy in y0..=y1 {
                let sy = 111.5 + (iy as f64 + 0.5 - cy) * src_per_dst;
                let sy_base = sy.floor() as i32;
                for ix in x0..=x1 {
                    let sx = 111.5 + (ix as f64 + 0.5 - cx) * src_per_dst;
                    let sx_base = sx.floor() as i32;
                    let (mut r_sum, mut g_sum, mut b_sum, mut w_sum) = (0.0, 0.0, 0.0, 0.0);
                    for ky in (sy_base - tap_rad)..=(sy_base + tap_rad) {
                        let wy = (1.0 - (ky as f64 - sy).abs() / support).max(0.0);
                        if wy <= 0.0 {
                            continue;
                        }
                        let cy_clamped = ky.clamp(0, ph - 1);
                        for kx in (sx_base - tap_rad)..=(sx_base + tap_rad) {
                            let wx = (1.0 - (kx as f64 - sx).abs() / support).max(0.0);
                            if wx <= 0.0 {
                                continue;
                            }
                            let w = wx * wy;
                            let cx_clamped = kx.clamp(0, pw - 1);
                            let idx = ((cy_clamped * pw + cx_clamped) as usize) * 3;
                            r_sum += raw[idx] as f64 * w;
                            g_sum += raw[idx + 1] as f64 * w;
                            b_sum += raw[idx + 2] as f64 * w;
                            w_sum += w;
                        }
                    }
                    if w_sum > 0.0 {
                        img.put_pixel(
                            ix as u32,
                            iy as u32,
                            image::Rgb([
                                (r_sum / w_sum).round().clamp(0.0, 255.0) as u8,
                                (g_sum / w_sum).round().clamp(0.0, 255.0) as u8,
                                (b_sum / w_sum).round().clamp(0.0, 255.0) as u8,
                            ]),
                        );
                    }
                }
            }
        }

        (img, client)
    }

    #[test]
    fn offline_replay_720p_and_edge_resolutions_on_real_maps() {
        let assets_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/assets-3217420");
        if !assets_root.join("maps/catalog.json").is_file() {
            println!(
                "[offline-replay] skipped: assets not found at {}",
                assets_root.display()
            );
            return;
        }

        let assets = Arc::new(AssetRepository::load(assets_root).unwrap());
        let mosaics: HashMap<&str, (RgbImage, f64)> = ["tc-100000", "tc-101000"]
            .into_iter()
            .map(|id| (id, load_real_map_mosaic(&assets, id)))
            .collect();

        // 4 distinct real map locations across 新芽山谷 (tc-100000) & 弗利斯城邦 (tc-101000)
        const LOCATIONS: &[(&str, &str, f64, f64)] = &[
            ("tc-100000", "倚风林地", 5203.0, 5282.0),
            ("tc-100000", "雾叶密林", 2508.0, 4147.0),
            ("tc-101000", "弗利斯城", 2919.0, 3402.0),
            ("tc-101000", "融冬湖", 3542.0, 2062.0),
        ];
        const WORLD_PER_MINI_PX: f64 = 2.273;
        const HEADING: f64 = -0.65;

        let new_engine = |map_id: &str| {
            let store = Arc::new(AtlasStore::open_in_memory().unwrap());
            let eng = TrackerEngine::new(assets.clone(), store);
            eng.set_tracking_config(true, false, Some(map_id.to_string()));
            eng
        };

        let standard_circle = |client_h: i32| {
            let s = client_h as f64 / 1080.0;
            (147.0 * s, 124.0 * s, 93.0 * s)
        };

        let mut summary_rows: Vec<String> = Vec::new();
        summary_rows.push(format!(
            "{:<24} | {:<18} | {:<18} | {:>9} | {:>10} | {:>10}",
            "Case / Resolution", "Map / Spot", "Matched Prior", "RingScore", "MatchScore", "WorldErrPx"
        ));
        summary_rows.push("-".repeat(106));

        // Cases A-E across all 4 real map locations
        struct ResCase {
            label: &'static str,
            w: i32,
            h: i32,
            bx: i32,
            th: i32,
            expected_tier: ResolutionTier,
            max_err: f64,
        }
        const RES_CASES: &[ResCase] = &[
            ResCase {
                label: "A:1920x1080 base",
                w: 1920,
                h: 1080,
                bx: 0,
                th: 0,
                expected_tier: ResolutionTier::Standard1080,
                max_err: 12.0,
            },
            ResCase {
                label: "B:1280x720 win",
                w: 1280,
                h: 720,
                bx: 8,
                th: 31,
                expected_tier: ResolutionTier::Compact720,
                max_err: 15.0,
            },
            ResCase {
                label: "C:1056x594 dock",
                w: 1056,
                h: 594,
                bx: 8,
                th: 31,
                expected_tier: ResolutionTier::Compact720,
                max_err: 18.0,
            },
            ResCase {
                label: "D:1264x681 clamp",
                w: 1264,
                h: 681,
                bx: 8,
                th: 31,
                expected_tier: ResolutionTier::Compact720,
                max_err: 15.0,
            },
            ResCase {
                label: "E:1280x800 16:10",
                w: 1280,
                h: 800,
                bx: 0,
                th: 0,
                expected_tier: ResolutionTier::Compact720,
                max_err: 15.0,
            },
        ];

        for &(map_id, spot, wx, wy) in LOCATIONS {
            let (mosaic, wpp) = &mosaics[map_id];
            let patch = render_highres_minimap_patch(mosaic, *wpp, wx, wy, WORLD_PER_MINI_PX, HEADING);

            for rc in RES_CASES {
                let (rel_cx, rel_cy, r) = standard_circle(rc.h);
                let (full, client) = render_replay_window_frame(
                    rc.w,
                    rc.h,
                    rc.bx,
                    rc.th,
                    Some((&patch, rel_cx, rel_cy, r)),
                );
                if rc.label.starts_with("B:") {
                    assert_eq!((full.width(), full.height()), (1296, 759));
                    assert_eq!(
                        client,
                        Rect {
                            x: 8,
                            y: 31,
                            width: 1280,
                            height: 720
                        }
                    );
                }

                let eng = new_engine(map_id);
                let (tele, _) = eng.process_captured_frame(&full, client, 1000);
                let diag = eng.live_diagnostics();
                let mini = diag
                    .last_minimap_diagnostics
                    .as_ref()
                    .expect("minimap diagnostics must be populated");

                assert!(
                    mini.ring_found,
                    "{} @ {map_id}/{spot}: ring not found (score={:.2})",
                    rc.label, mini.ring_score
                );
                assert_eq!(tele.resolution_tier, Some(rc.expected_tier));
                if rc.label.starts_with("D:") {
                    assert_eq!(mini.aspect_class, Some(starbond_domain::AspectClass::Near16x9));
                } else if rc.label.starts_with("E:") {
                    assert_eq!(
                        mini.aspect_class,
                        Some(starbond_domain::AspectClass::NonStandard)
                    );
                }
                assert_eq!(tele.client_width, Some(rc.w));
                assert_eq!(tele.client_height, Some(rc.h));
                assert_eq!(diag.last_client_size, Some((rc.w, rc.h)));
                assert_eq!(diag.last_resolution_tier, Some(rc.expected_tier));
                assert!(
                    tele.is_fresh,
                    "{} @ {map_id}/{spot}: expected fresh lock, got status='{}'",
                    rc.label, tele.status_text
                );
                assert_eq!(tele.map_id.as_deref(), Some(map_id));
                let gx = tele.x.expect("x must be localized");
                let gy = tele.y.expect("y must be localized");
                let err = (gx - wx).hypot(gy - wy);
                assert!(
                    err < rc.max_err,
                    "{} @ {map_id}/{spot}: world error {err:.2}px >= {:.1}px (got ({gx:.1},{gy:.1}) vs ({wx:.1},{wy:.1}))",
                    rc.label, rc.max_err
                );

                summary_rows.push(format!(
                    "{:<24} | {:<18} | {:<18} | {:>9.2} | {:>10.3} | {:>8.2}px",
                    rc.label,
                    format!("{map_id}:{spot}"),
                    mini.matched_prior.as_deref().unwrap_or("-"),
                    mini.ring_score,
                    tele.match_score.unwrap_or(0.0),
                    err
                ));
            }
        }

        // Case F: 1280x720 with 1.12x larger & shifted non-proportional minimap HUD
        for &(map_id, spot, wx, wy) in &[LOCATIONS[0], LOCATIONS[2]] {
            let (mosaic, wpp) = &mosaics[map_id];
            let patch = render_highres_minimap_patch(mosaic, *wpp, wx, wy, WORLD_PER_MINI_PX, HEADING);
            let shifted_cx = 0.136 * 720.0 + 1.5;
            let shifted_cy = 0.115 * 720.0 + 1.5;
            let scaled_r = 0.0965 * 720.0;
            let (full, client) = render_replay_window_frame(
                1280,
                720,
                8,
                31,
                Some((&patch, shifted_cx, shifted_cy, scaled_r)),
            );

            let eng = new_engine(map_id);
            let _ = eng.process_captured_frame(&full, client, 1000);
            let _ = eng.process_captured_frame(&full, client, 1600);
            let (tele, _) = eng.process_captured_frame(&full, client, 2200);
            let diag = eng.live_diagnostics();
            let mini = diag.last_minimap_diagnostics.as_ref().unwrap();

            assert!(mini.ring_found, "Case F @ {map_id}/{spot}: ring not found");
            assert_eq!(
                mini.matched_prior.as_deref(),
                Some("compact_mid_scale"),
                "Case F @ {map_id}/{spot}: expected compact_mid_scale prior"
            );
            assert_eq!(tele.resolution_tier, Some(ResolutionTier::Compact720));
            assert!(
                tele.is_fresh,
                "Case F @ {map_id}/{spot}: expected fresh lock after 3 frames, got '{}'",
                tele.status_text
            );
            let err = (tele.x.unwrap() - wx).hypot(tele.y.unwrap() - wy);
            assert!(
                err < 18.0,
                "Case F @ {map_id}/{spot}: world error {err:.2}px >= 18.0px"
            );

            summary_rows.push(format!(
                "{:<24} | {:<18} | {:<18} | {:>9.2} | {:>10.3} | {:>8.2}px",
                "F:1280x720 1.12x+shift",
                format!("{map_id}:{spot}"),
                mini.matched_prior.as_deref().unwrap_or("-"),
                mini.ring_score,
                tele.match_score.unwrap_or(0.0),
                err
            ));
        }

        // Case G: Multi-frame walking sequence at 1280x720 (5 consecutive frames, 18 world units/step)
        for &(map_id, spot, start_x, start_y) in &[LOCATIONS[0], LOCATIONS[2]] {
            let (mosaic, wpp) = &mosaics[map_id];
            let eng = new_engine(map_id);
            let (rel_cx, rel_cy, r) = standard_circle(720);
            let mut max_walk_err = 0.0_f64;
            let mut last_ring = 0.0_f64;
            let mut last_match = 0.0_f64;
            let mut last_prior = String::new();

            for step in 0..5 {
                let wx = start_x + step as f64 * 14.4;
                let wy = start_y - step as f64 * 10.8; // hypot(14.4, 10.8) = 18.0 world units
                let patch =
                    render_highres_minimap_patch(mosaic, *wpp, wx, wy, WORLD_PER_MINI_PX, HEADING);
                let (full, client) = render_replay_window_frame(
                    1280,
                    720,
                    8,
                    31,
                    Some((&patch, rel_cx, rel_cy, r)),
                );
                let tick = 1000 + step as i64 * 300;
                let (tele, _) = eng.process_captured_frame(&full, client, tick);
                let diag = eng.live_diagnostics();
                let mini = diag.last_minimap_diagnostics.as_ref().unwrap();
                assert!(
                    mini.ring_found,
                    "Case G step {step} @ {map_id}/{spot}: ring not found"
                );
                assert!(
                    tele.is_fresh,
                    "Case G step {step} @ {map_id}/{spot}: expected continuous is_fresh, got '{}'",
                    tele.status_text
                );
                let err = (tele.x.unwrap() - wx).hypot(tele.y.unwrap() - wy);
                assert!(
                    err < 15.0,
                    "Case G step {step} @ {map_id}/{spot}: world error {err:.2}px >= 15.0px"
                );
                max_walk_err = max_walk_err.max(err);
                last_ring = mini.ring_score;
                last_match = tele.match_score.unwrap_or(0.0);
                last_prior = mini.matched_prior.clone().unwrap_or_else(|| "-".into());
            }
            let walk_diag = eng.live_diagnostics();
            assert!(
                walk_diag.stable_frames >= 3,
                "Case G @ {map_id}/{spot}: expected continuous optical-flow tracking (stable_frames={})",
                walk_diag.stable_frames
            );

            summary_rows.push(format!(
                "{:<24} | {:<18} | {:<18} | {:>9.2} | {:>10.3} | {:>8.2}px",
                "G:1280x720 walk(5x18w)",
                format!("{map_id}:{spot}"),
                last_prior,
                last_ring,
                last_match,
                max_walk_err
            ));
        }

        // Case H: Non-HUD menu screen at 1280x720 (rectangles/text bars, no circular minimap)
        {
            let (mut full, client) = render_replay_window_frame(1280, 720, 8, 31, None);
            for y in 40..240u32 {
                for x in 20..260u32 {
                    let border = y == 40 || y == 239 || x == 20 || x == 259;
                    let text_bar =
                        (y % 24 >= 8 && y % 24 <= 12) && x >= 44 && x <= 210 && (x / 18) % 2 == 0;
                    let px = if border {
                        image::Rgb([228, 232, 238])
                    } else if text_bar {
                        image::Rgb([205, 212, 224])
                    } else {
                        image::Rgb([48, 54, 66])
                    };
                    full.put_pixel(x, y, px);
                }
            }
            let eng = new_engine("tc-100000");
            let (tele, _) = eng.process_captured_frame(&full, client, 1000);
            let diag = eng.live_diagnostics();
            let mini = diag.last_minimap_diagnostics.as_ref().unwrap();
            assert!(!mini.ring_found, "Case H menu screen must NOT detect ring");
            assert!(!tele.is_fresh, "Case H menu screen must NOT lock fresh");
            assert!(
                tele.x.is_none() && tele.y.is_none(),
                "Case H menu screen must produce zero false localization"
            );

            summary_rows.push(format!(
                "{:<24} | {:<18} | {:<18} | {:>9.2} | {:>10} | {:>10}",
                "H:1280x720 menu(reject)",
                "tc-100000:menu",
                mini.matched_prior.as_deref().unwrap_or("none"),
                mini.ring_score,
                "-",
                "rejected"
            ));
        }

        println!("\n=== Starbond Atlas 720p & Edge-Resolution Real-Asset Replay Summary ===");
        for row in summary_rows {
            println!("{row}");
        }
        println!("=======================================================================\n");
    }

    /// Render a native high-resolution (2K/4K/L-dock) windowed game frame directly from the real
    /// map raster mosaic at full target pixel density (crisp thin bright outer minimap ring,
    /// translucent camera view cone, golden directional arrow, and realistic Windows chrome).
    fn render_native_highres_window_frame(
        client_w: i32,
        client_h: i32,
        border_x: i32,
        titlebar_h: i32,
        minimap: Option<(&RgbImage, f64, f64, f64, f64, f64)>, // (mosaic, wpp, wx, wy, world_per_mini_px, heading_rad)
    ) -> (RgbImage, Rect) {
        let full_w = (client_w + border_x * 2) as u32;
        let full_h = (client_h + titlebar_h + border_x) as u32;
        let client = Rect {
            x: border_x,
            y: titlebar_h,
            width: client_w,
            height: client_h,
        };
        let mut img = RgbImage::from_pixel(full_w, full_h, image::Rgb([46, 54, 58]));

        // Draw realistic Windows titlebar & outer frame borders
        if titlebar_h > 0 || border_x > 0 {
            let raw = img.as_mut();
            let row_bytes = full_w as usize * 3;
            for y in 0..client.y.max(0) as usize {
                let row = &mut raw[y * row_bytes..(y + 1) * row_bytes];
                for px in row.chunks_exact_mut(3) {
                    px[0] = 236;
                    px[1] = 239;
                    px[2] = 245;
                }
            }
            for y in (client.bottom().max(0) as usize)..(full_h as usize) {
                let row = &mut raw[y * row_bytes..(y + 1) * row_bytes];
                for px in row.chunks_exact_mut(3) {
                    px[0] = 34;
                    px[1] = 38;
                    px[2] = 44;
                }
            }
            let bx = border_x.max(0) as usize;
            if bx > 0 {
                for y in (client.y.max(0) as usize)..(client.bottom().min(full_h as i32) as usize) {
                    let row = &mut raw[y * row_bytes..(y + 1) * row_bytes];
                    for x in 0..bx {
                        let l = x * 3;
                        let r = (full_w as usize - 1 - x) * 3;
                        row[l] = 34;
                        row[l + 1] = 38;
                        row[l + 2] = 44;
                        row[r] = 34;
                        row[r + 1] = 38;
                        row[r + 2] = 44;
                    }
                }
            }
        }

        if let Some((mosaic, wpp, world_x, world_y, world_per_mini_px, heading_rad)) = minimap {
            let scale = client_h as f64 / 1080.0;
            let cx = client.x as f64 + 147.0 * scale;
            let cy = client.y as f64 + 124.0 * scale;
            let target_r = 93.0 * scale;
            let bound = (target_r + 22.0 * scale).ceil() as i32;
            let x0 = ((cx.floor() as i32) - bound).max(client.x);
            let y0 = ((cy.floor() as i32) - bound).max(client.y);
            let x1 = ((cx.ceil() as i32) + bound).min(client.right() - 1);
            let y1 = ((cy.ceil() as i32) + bound).min(client.bottom() - 1);

            let cos_h = heading_rad.cos();
            let sin_h = heading_rad.sin();

            for iy in y0..=y1 {
                let dy = (iy as f64 + 0.5 - cy) / scale;
                for ix in x0..=x1 {
                    let dx = (ix as f64 + 0.5 - cx) / scale;
                    let dist = dx.hypot(dy);

                    let mut rgb = [
                        (72.0 + 16.0 * ((dx + 112.0) * 0.04).sin()).clamp(0.0, 255.0),
                        (82.0 + 14.0 * ((dy + 112.0) * 0.05).cos()).clamp(0.0, 255.0),
                        (78.0 + 12.0 * ((dx + dy + 224.0) * 0.03).sin()).clamp(0.0, 255.0),
                    ];

                    if dist <= 93.0 {
                        let wx = world_x + dx * world_per_mini_px;
                        let wy = world_y + dy * world_per_mini_px;
                        let mx = (wx + 0.5) / wpp - 0.5;
                        let my = (wy + 0.5) / wpp - 0.5;
                        rgb = sample_rgb_bilinear(mosaic, mx, my);

                        // Translucent white camera view-cone sector
                        if (6.0..=56.0).contains(&dist) {
                            let ang = dy.atan2(dx);
                            let mut diff = ang - heading_rad;
                            while diff > std::f64::consts::PI {
                                diff -= 2.0 * std::f64::consts::PI;
                            }
                            while diff < -std::f64::consts::PI {
                                diff += 2.0 * std::f64::consts::PI;
                            }
                            if diff.abs() < 0.50 {
                                let radial_falloff = 1.0 - dist / 60.0;
                                let ang_falloff = 1.0 - (diff / 0.50).powi(2);
                                let alpha = (0.22 * radial_falloff * ang_falloff).clamp(0.0, 0.25);
                                rgb[0] = rgb[0] * (1.0 - alpha) + 245.0 * alpha;
                                rgb[1] = rgb[1] * (1.0 - alpha) + 248.0 * alpha;
                                rgb[2] = rgb[2] * (1.0 - alpha) + 255.0 * alpha;
                            }
                        }

                        // Golden directional player arrow at minimap center
                        let fwd = dx * cos_h + dy * sin_h;
                        let side = (-dx * sin_h + dy * cos_h).abs();
                        if (-5.0..=8.5).contains(&fwd) {
                            let max_side = (8.5 - fwd) * 0.44;
                            if side <= max_side {
                                rgb = [248.0, 212.0, 86.0];
                            }
                        }
                    }

                    // Crisp thin anti-aliased silver-gold outer bezel ring at canonical R=92.5
                    let ring_d = (dist - 92.5).abs();
                    if ring_d <= 1.35 {
                        let alpha = ((1.35 - ring_d) / 1.1).clamp(0.0, 1.0);
                        let ang = dy.atan2(dx);
                        let rim = 162.0 + 14.0 * (ang * 2.0).cos();
                        rgb[0] = rgb[0] * (1.0 - alpha) + (rim + 4.0) * alpha;
                        rgb[1] = rgb[1] * (1.0 - alpha) + rim * alpha;
                        rgb[2] = rgb[2] * (1.0 - alpha) + (rim - 6.0) * alpha;
                    }

                    img.put_pixel(
                        ix as u32,
                        iy as u32,
                        image::Rgb([
                            rgb[0].round().clamp(0.0, 255.0) as u8,
                            rgb[1].round().clamp(0.0, 255.0) as u8,
                            rgb[2].round().clamp(0.0, 255.0) as u8,
                        ]),
                    );
                }
            }
        }

        (img, client)
    }

    #[test]
    fn offline_replay_4k_and_2k_high_res_on_real_maps() {
        let assets_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/assets-3217420");
        if !assets_root.join("maps/catalog.json").is_file() {
            println!(
                "[offline-replay-4k] skipped: assets not found at {}",
                assets_root.display()
            );
            return;
        }

        let assets = Arc::new(AssetRepository::load(assets_root).unwrap());
        let mosaics: HashMap<&str, (RgbImage, f64)> = ["tc-100000", "tc-101000"]
            .into_iter()
            .map(|id| (id, load_real_map_mosaic(&assets, id)))
            .collect();

        // 4 distinct real map locations across 新芽山谷 (tc-100000) & 弗利斯城邦 (tc-101000)
        const LOCATIONS: &[(&str, &str, f64, f64)] = &[
            ("tc-100000", "倚风林地", 5203.0, 5282.0),
            ("tc-100000", "雾叶密林", 2508.0, 4147.0),
            ("tc-101000", "弗利斯城", 2919.0, 3402.0),
            ("tc-101000", "融冬湖", 3542.0, 2062.0),
        ];
        const WORLD_PER_MINI_PX: f64 = 2.273;
        const HEADING: f64 = -0.65;

        let new_engine = |map_id: &str| {
            let store = Arc::new(AtlasStore::open_in_memory().unwrap());
            let eng = TrackerEngine::new(assets.clone(), store);
            eng.set_tracking_config(true, false, Some(map_id.to_string()));
            eng
        };

        let mut summary_rows: Vec<String> = Vec::new();
        summary_rows.push(format!(
            "{:<26} | {:<18} | {:<16} | {:>6} | {:>9} | {:>10} | {:>10}",
            "Case / Resolution",
            "Map / Spot",
            "Matched Prior",
            "AreaDS",
            "RingScore",
            "MatchScore",
            "WorldErrPx"
        ));
        summary_rows.push("-".repeat(115));

        struct HighResCase {
            label: &'static str,
            w: i32,
            h: i32,
            bx: i32,
            th: i32,
        }
        const HIGH_RES_CASES: &[HighResCase] = &[
            HighResCase {
                label: "1:3840x2160 4K UHD",
                w: 3840,
                h: 2160,
                bx: 0,
                th: 0,
            },
            HighResCase {
                label: "2:2976x1674 4K@150% dock",
                w: 2976,
                h: 1674,
                bx: 8,
                th: 31,
            },
            HighResCase {
                label: "3:2688x1512 4K@200% dock",
                w: 2688,
                h: 1512,
                bx: 8,
                th: 31,
            },
            HighResCase {
                label: "4:2560x1440 2K QHD win",
                w: 2560,
                h: 1440,
                bx: 8,
                th: 31,
            },
        ];

        // Cases 1-4 across all 4 real map locations on both tc-100000 & tc-101000
        for &(map_id, spot, wx, wy) in LOCATIONS {
            let (mosaic, wpp) = &mosaics[map_id];
            for rc in HIGH_RES_CASES {
                let (full, client) = render_native_highres_window_frame(
                    rc.w,
                    rc.h,
                    rc.bx,
                    rc.th,
                    Some((mosaic, *wpp, wx, wy, WORLD_PER_MINI_PX, HEADING)),
                );
                let eng = new_engine(map_id);
                let (tele, _) = eng.process_captured_frame(&full, client, 1000);
                let diag = eng.live_diagnostics();
                let mini = diag
                    .last_minimap_diagnostics
                    .as_ref()
                    .expect("minimap diagnostics must be populated");

                assert!(
                    mini.ring_found,
                    "{} @ {map_id}/{spot}: ring not found (score={:.2})",
                    rc.label, mini.ring_score
                );
                assert!(
                    mini.used_area_downscale,
                    "{} @ {map_id}/{spot}: expected used_area_downscale == true",
                    rc.label
                );
                assert!(
                    !mini.used_catmull_rom,
                    "{} @ {map_id}/{spot}: expected used_catmull_rom == false",
                    rc.label
                );
                assert_eq!(tele.resolution_tier, Some(ResolutionTier::HighRes));
                assert_eq!(diag.last_resolution_tier, Some(ResolutionTier::HighRes));
                assert_eq!(tele.client_width, Some(rc.w));
                assert_eq!(tele.client_height, Some(rc.h));
                assert_eq!(diag.last_client_size, Some((rc.w, rc.h)));
                assert!(
                    tele.is_fresh,
                    "{} @ {map_id}/{spot}: expected fresh lock, got status='{}'",
                    rc.label, tele.status_text
                );
                assert_eq!(tele.map_id.as_deref(), Some(map_id));
                let gx = tele.x.expect("x must be localized");
                let gy = tele.y.expect("y must be localized");
                let err = (gx - wx).hypot(gy - wy);
                assert!(
                    err < 10.0,
                    "{} @ {map_id}/{spot}: world error {err:.2}px >= 10.0px (got ({gx:.1},{gy:.1}) vs ({wx:.1},{wy:.1}))",
                    rc.label
                );

                summary_rows.push(format!(
                    "{:<26} | {:<18} | {:<16} | {:>6} | {:>9.2} | {:>10.3} | {:>8.2}px",
                    rc.label,
                    format!("{map_id}:{spot}"),
                    mini.matched_prior.as_deref().unwrap_or("-"),
                    mini.used_area_downscale,
                    mini.ring_score,
                    tele.match_score.unwrap_or(0.0),
                    err
                ));
            }
        }

        // Case 5: 3840x2160 5-step continuous walking sequence (18 world units/step, optical flow + periodic re-anchor)
        for &(map_id, spot, start_x, start_y) in &[LOCATIONS[0], LOCATIONS[2]] {
            let (mosaic, wpp) = &mosaics[map_id];
            let eng = new_engine(map_id);
            let mut max_walk_err = 0.0_f64;
            let mut last_ring = 0.0_f64;
            let mut last_match = 0.0_f64;
            let mut last_prior = String::new();

            for step in 0..5 {
                let wx = start_x + step as f64 * 14.4;
                let wy = start_y - step as f64 * 10.8; // hypot(14.4, 10.8) = 18.0 world units
                let (full, client) = render_native_highres_window_frame(
                    3840,
                    2160,
                    0,
                    0,
                    Some((mosaic, *wpp, wx, wy, WORLD_PER_MINI_PX, HEADING)),
                );
                let tick = 1000 + step as i64 * 300; // step 3 at 1900ms triggers periodic re-anchor (>= 850ms)
                let (tele, _) = eng.process_captured_frame(&full, client, tick);
                let diag = eng.live_diagnostics();
                let mini = diag.last_minimap_diagnostics.as_ref().unwrap();
                assert!(
                    mini.ring_found,
                    "Case 5 step {step} @ {map_id}/{spot}: ring not found"
                );
                assert!(
                    mini.used_area_downscale,
                    "Case 5 step {step} @ {map_id}/{spot}: expected used_area_downscale == true"
                );
                assert_eq!(tele.resolution_tier, Some(ResolutionTier::HighRes));
                assert!(
                    tele.is_fresh,
                    "Case 5 step {step} @ {map_id}/{spot}: expected continuous is_fresh, got '{}'",
                    tele.status_text
                );
                let err = (tele.x.unwrap() - wx).hypot(tele.y.unwrap() - wy);
                assert!(
                    err < 10.0,
                    "Case 5 step {step} @ {map_id}/{spot}: world error {err:.2}px >= 10.0px"
                );
                max_walk_err = max_walk_err.max(err);
                last_ring = mini.ring_score;
                last_match = tele.match_score.unwrap_or(0.0);
                last_prior = mini.matched_prior.clone().unwrap_or_else(|| "-".into());
            }
            let walk_diag = eng.live_diagnostics();
            assert!(
                walk_diag.stable_frames >= 3,
                "Case 5 @ {map_id}/{spot}: expected continuous optical-flow tracking (stable_frames={})",
                walk_diag.stable_frames
            );

            summary_rows.push(format!(
                "{:<26} | {:<18} | {:<16} | {:>6} | {:>9.2} | {:>10.3} | {:>8.2}px",
                "5:3840x2160 walk(5x18w)",
                format!("{map_id}:{spot}"),
                last_prior,
                true,
                last_ring,
                last_match,
                max_walk_err
            ));
        }

        // Case 6: 3840x2160 non-HUD menu screen -> must reject with zero false localization
        {
            let (mut full, client) = render_native_highres_window_frame(3840, 2160, 0, 0, None);
            for y in 40..560u32 {
                for x in 40..620u32 {
                    let border = y <= 43 || y >= 556 || x <= 43 || x >= 616;
                    let text_bar =
                        (y % 48 >= 16 && y % 48 <= 24) && x >= 90 && x <= 520 && (x / 36) % 2 == 0;
                    let px = if border {
                        image::Rgb([228, 232, 238])
                    } else if text_bar {
                        image::Rgb([205, 212, 224])
                    } else {
                        image::Rgb([48, 54, 66])
                    };
                    full.put_pixel(x, y, px);
                }
            }
            let eng = new_engine("tc-100000");
            let (tele, _) = eng.process_captured_frame(&full, client, 1000);
            let diag = eng.live_diagnostics();
            let mini = diag.last_minimap_diagnostics.as_ref().unwrap();
            assert!(!mini.ring_found, "Case 6 4K menu screen must NOT detect ring");
            assert!(!tele.is_fresh, "Case 6 4K menu screen must NOT lock fresh");
            assert!(
                tele.x.is_none() && tele.y.is_none(),
                "Case 6 4K menu screen must produce zero false localization"
            );
            assert_eq!(tele.client_width, Some(3840));
            assert_eq!(tele.client_height, Some(2160));
            assert_eq!(tele.resolution_tier, Some(ResolutionTier::HighRes));

            summary_rows.push(format!(
                "{:<26} | {:<18} | {:<16} | {:>6} | {:>9.2} | {:>10} | {:>10}",
                "6:3840x2160 menu(reject)",
                "tc-100000:menu",
                mini.matched_prior.as_deref().unwrap_or("none"),
                mini.used_area_downscale,
                mini.ring_score,
                "-",
                "rejected"
            ));
        }

        println!("\n=== Starbond Atlas 4K & 2K High-Res Real-Asset Replay Summary ===");
        for row in summary_rows {
            println!("{row}");
        }
        println!("=================================================================\n");
    }

    fn make_synthetic_engine() -> (TrackerEngine, RgbImage) {
        // Synthesize a 512x512 textured map raster (wpp = 1.0) so tests run in-memory without disk assets
        let w = 512usize;
        let h = 512usize;
        let mut map_rgb = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let fx = x as f64;
                let fy = y as f64;
                let pat = 42.0 * (fx * 0.075 + (fy * 0.031).sin() * 2.4).sin()
                    + 36.0 * (fy * 0.083 + (fx * 0.027).cos() * 2.1).cos()
                    + 20.0 * ((fx * 0.19 - fy * 0.14).sin());
                let r = (105.0 + pat * 0.9).clamp(18.0, 210.0) as u8;
                let g = (115.0 + pat * 0.75 + 15.0 * (fx * 0.04).cos()).clamp(18.0, 210.0) as u8;
                let b = (82.0 + pat * 0.55 - 12.0 * (fy * 0.05).sin()).clamp(18.0, 200.0) as u8;
                let i = (y * w + x) * 3;
                map_rgb[i] = r;
                map_rgb[i + 1] = g;
                map_rgb[i + 2] = b;
            }
        }
        let raster = Arc::new(GrayRaster::from_rgb(w, h, 1.0, &map_rgb));
        let mosaic = RgbImage::from_raw(w as u32, h as u32, map_rgb).unwrap();

        let map_a = MapDefinition {
            id: "tc-100000".into(),
            name: "MapA".into(),
            width: w as i32,
            height: h as i32,
            min_zoom: 1,
            max_zoom: 4,
            tile_url: None,
            overview_image: None,
            tile_grid: None,
        };
        let map_b = MapDefinition {
            id: "tc-101000".into(),
            name: "MapB".into(),
            width: w as i32,
            height: h as i32,
            min_zoom: 1,
            max_zoom: 4,
            tile_url: None,
            overview_image: None,
            tile_grid: None,
        };
        let mut maps = HashMap::new();
        maps.insert(
            "tc-100000".into(),
            MapDataset {
                map: map_a.clone(),
                areas: Vec::new(),
                points: Vec::new(),
            },
        );
        maps.insert(
            "tc-101000".into(),
            MapDataset {
                map: map_b.clone(),
                areas: Vec::new(),
                points: Vec::new(),
            },
        );
        let mut rasters_map = HashMap::new();
        rasters_map.insert("tc-100000".into(), raster.clone());
        rasters_map.insert("tc-101000".into(), raster);

        let assets = Arc::new(AssetRepository {
            root: PathBuf::new(),
            catalog: MapCatalogFile {
                package_version: "test".into(),
                maps: vec![map_a, map_b],
            },
            maps,
            anchors: HashMap::new(),
            encounter_indices: HashMap::new(),
            challenge_indices: HashMap::new(),
            static_occluder_conflicts: HashMap::new(),
            chipo_catalog: ChipoCatalogFile {
                package_version: "test".into(),
                sprite_sheet: String::new(),
                cell_size: 64,
                columns: 1,
                items: Vec::new(),
            },
            area_roster: ChipoAreaRosterFile { areas: Vec::new() },
            route_catalog: RouteCatalogFile::default(),
            route_details: HashMap::new(),
            rasters: Mutex::new(rasters_map),
            glyphs: Mutex::new(HashMap::new()),
        });
        let store = Arc::new(AtlasStore::open_in_memory().unwrap());
        (TrackerEngine::new(assets, store), mosaic)
    }

    #[test]
    fn phase4_anchor_gate_scales_for_720p_and_preserves_1080p_strictness() {
        // 1080p & HighRes keep exact legacy gate: (score >= 0.80 && margin >= 0.09) || (score >= 0.76 && margin >= 0.16)
        for tier in [ResolutionTier::Standard1080, ResolutionTier::HighRes] {
            assert!(meets_phase4_anchor_gate(tier, 0.80, 0.09));
            assert!(!meets_phase4_anchor_gate(tier, 0.79, 0.09));
            assert!(!meets_phase4_anchor_gate(tier, 0.85, 0.089));
            assert!(meets_phase4_anchor_gate(tier, 0.76, 0.16));
            assert!(!meets_phase4_anchor_gate(tier, 0.75, 0.16));
        }

        // Compact720 conservative gate: (score >= 0.75 && margin >= 0.09) || (score >= 0.72 && margin >= 0.16)
        assert!(meets_phase4_anchor_gate(ResolutionTier::Compact720, 0.75, 0.09));
        assert!(!meets_phase4_anchor_gate(ResolutionTier::Compact720, 0.74, 0.09));
        assert!(!meets_phase4_anchor_gate(ResolutionTier::Compact720, 0.78, 0.089));
        assert!(meets_phase4_anchor_gate(ResolutionTier::Compact720, 0.72, 0.16));
        assert!(!meets_phase4_anchor_gate(ResolutionTier::Compact720, 0.71, 0.16));
    }

    #[test]
    fn challenge_check_streak_skips_duplicate_hashes_and_resets_after_gap() {
        // 1. Frame 1 initializes count = 1
        let (ok, s1) = update_challenge_check_streak(None, 1000, 0x1111);
        assert!(!ok);
        assert_eq!(s1, (1, 1000, 1000, 0x1111));

        // 2. Repeated identical image_hash MUST NOT increment count even after >= 250ms
        let (ok, s_dup1) = update_challenge_check_streak(Some(s1), 1150, 0x1111);
        assert!(!ok);
        assert_eq!(s_dup1.0, 1);
        let (ok, s_dup2) = update_challenge_check_streak(Some(s_dup1), 1350, 0x1111);
        assert!(!ok);
        assert_eq!(s_dup2.0, 1);

        // 3. Distinct frames within <= 1000ms accumulate and confirm on 3rd distinct frame with >= 250ms span
        let (ok, s2) = update_challenge_check_streak(Some(s_dup2), 1200, 0x2222);
        assert!(!ok);
        assert_eq!(s2, (2, 1000, 1200, 0x2222));
        let (ok, s3) = update_challenge_check_streak(Some(s2), 1300, 0x3333);
        assert!(ok);
        assert_eq!(s3, (3, 1000, 1300, 0x3333));

        // 4. Gap > 1000ms resets streak to 1
        let (ok, s_gap) = update_challenge_check_streak(Some(s2), 2201, 0x4444);
        assert!(!ok);
        assert_eq!(s_gap, (1, 2201, 2201, 0x4444));
    }

    #[test]
    fn running_guard_resets_atomic_flag_on_normal_drop_and_panic() {
        let flag = AtomicBool::new(true);
        {
            let _g = RunningGuard(&flag);
            assert!(flag.load(Ordering::SeqCst));
        }
        assert!(!flag.load(Ordering::SeqCst));

        flag.store(true, Ordering::SeqCst);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _g = RunningGuard(&flag);
            panic!("simulated automation panic");
        }));
        assert!(panicked.is_err());
        assert!(
            !flag.load(Ordering::SeqCst),
            "RunningGuard must clear automation_running on panic"
        );
    }

    #[test]
    fn sleep_interruptible_exits_promptly_when_cancelled() {
        let (eng, _) = make_synthetic_engine();
        let cancel_flag = eng.automation_cancel.clone();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(45));
            cancel_flag.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        let res = eng.sleep_interruptible(1500);
        t.join().unwrap();
        assert!(res.is_err(), "sleep_interruptible must bail when cancelled");
        assert!(
            started.elapsed() < Duration::from_millis(350),
            "sleep_interruptible took too long to abort: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn set_stop_hotkey_updates_spec_label_and_check_stop_message() {
        let (eng, _) = make_synthetic_engine();

        // Default is F8
        assert_eq!(*eng.stop_hotkey.lock(), starbond_win32::parse_hotkey_spec("F8"));
        assert_eq!(*eng.stop_hotkey_label.lock(), "F8");
        eng.stop_automation();
        let err_default = eng.check_stop().unwrap_err().to_string();
        assert!(err_default.contains("F8"), "unexpected default msg: {err_default}");

        // Custom mouse side button updates spec, label, and bail message
        eng.set_stop_hotkey("mouse4");
        assert_eq!(*eng.stop_hotkey.lock(), starbond_win32::parse_hotkey_spec("Mouse4"));
        assert_eq!(*eng.stop_hotkey_label.lock(), "Mouse4");
        let err_mouse = eng.check_stop().unwrap_err().to_string();
        assert!(err_mouse.contains("Mouse4"), "unexpected custom msg: {err_mouse}");
        assert!(eng.stop_hint_suffix().contains("Mouse4"));

        // Disabled clears spec and drops hardcoded hotkey reference from messages
        eng.set_stop_hotkey("disabled");
        assert_eq!(*eng.stop_hotkey.lock(), None);
        assert_eq!(*eng.stop_hotkey_label.lock(), "disabled");
        let err_disabled = eng.check_stop().unwrap_err().to_string();
        assert!(!err_disabled.contains("disabled"));
        assert!(err_disabled.contains("手动停止"));
        assert_eq!(eng.stop_hint_suffix(), "可手动点击停止");
    }

    #[test]
    fn accept_absolute_match_and_disconnect_enforce_cancel_and_region_guards() {
        let (eng, _) = make_synthetic_engine();
        eng.set_tracking_config(true, false, Some("tc-100000".into()));
        eng.search_cancel.store(false, Ordering::Relaxed);

        let frame = MiniFrame::from_rgb(vec![90u8; MINI_SIZE * MINI_SIZE * 3], 1000, false, 0);
        let hit = AbsoluteMatch {
            transform: Similarity::at(1.5, 0.25, MINI_CENTER, Point2::new(250.0, 250.0)),
            score: 0.92,
            margin: 0.20,
        };

        // 1. Wrong map when auto_region == false -> MUST reject
        eng.accept_absolute_match("tc-101000", &frame, hit);
        assert!(eng.state.lock().tracking.is_none());

        // 2. search_cancel == true -> MUST reject
        eng.search_cancel.store(true, Ordering::Relaxed);
        eng.accept_absolute_match("tc-100000", &frame, hit);
        assert!(eng.state.lock().tracking.is_none());

        // 3. Valid map & not cancelled -> accepts AND latches rotating_minimap (|0.25| >= 0.12)
        eng.search_cancel.store(false, Ordering::Relaxed);
        eng.accept_absolute_match("tc-100000", &frame, hit);
        assert!(eng.state.lock().tracking.is_some());
        assert!(eng.state.lock().rotating_minimap);

        // 4. trigger_relocate keeps rotating_minimap = true, resets reanchor_fail_streak
        eng.state.lock().reanchor_fail_streak = 4;
        eng.trigger_relocate(None);
        assert!(eng.state.lock().rotating_minimap);
        assert_eq!(eng.state.lock().reanchor_fail_streak, 0);

        // 5. set_tracking_config(false, ...) clears challenge_check_streaks & sets search_cancel = true
        eng.state
            .lock()
            .challenge_check_streaks
            .insert("ch-1".into(), (2, 1000, 1200, 0xAA));
        eng.search_cancel.store(false, Ordering::Relaxed);
        eng.set_tracking_config(false, false, None);
        assert!(eng.state.lock().challenge_check_streaks.is_empty());
        assert!(eng.search_cancel.load(Ordering::Relaxed));
        // When disabled, accept_absolute_match refuses to commit even if cancel is cleared
        eng.search_cancel.store(false, Ordering::Relaxed);
        eng.accept_absolute_match("tc-100000", &frame, hit);
        assert!(eng.state.lock().tracking.is_none());

        // 6. disconnect_game sets search_cancel = true and resets rotating_minimap via reset_tracking_runtime
        eng.search_cancel.store(false, Ordering::Relaxed);
        eng.disconnect_game();
        assert!(eng.search_cancel.load(Ordering::Relaxed));
        assert!(!eng.state.lock().rotating_minimap);
    }

    #[test]
    fn apply_manual_calibration_clears_stale_search_cancel_and_fail_streak() {
        let (eng, _) = make_synthetic_engine();
        eng.search_cancel.store(true, Ordering::Relaxed);
        eng.state.lock().reanchor_fail_streak = 5;

        let truth = Similarity::at(1.5, 0.20, MINI_CENTER, Point2::new(256.0, 256.0));
        let p1 = Point2::new(60.0, 60.0);
        let p2 = Point2::new(130.0, 125.0);
        let err = eng
            .apply_manual_calibration(
                "tc-100000",
                &[
                    Landmark {
                        from: p1,
                        to: truth.apply(p1),
                    },
                    Landmark {
                        from: p2,
                        to: truth.apply(p2),
                    },
                ],
            )
            .unwrap();
        assert!(err < 1e-4);
        assert!(!eng.search_cancel.load(Ordering::Relaxed));
        assert_eq!(eng.state.lock().reanchor_fail_streak, 0);
        assert!(eng.state.lock().rotating_minimap);
    }

    #[test]
    fn sync_verified_account_updates_state_telemetry_and_isolates_migration() {
        let (eng, _) = make_synthetic_engine();
        // Seed local Chipo progress before verification
        eng.store
            .record_live_chipo_reward(LOCAL_ACCOUNT_HASH, "100001", 3)
            .unwrap();

        // 1. Initial transition from unverified `local` -> Account A migrates local progress
        let acc_a = "AAAA1111AAAA1111AAAA1111AAAA1111";
        eng.sync_verified_account(acc_a, Some("14141783984"));
        assert_eq!(eng.active_account(), (acc_a.to_string(), true));
        assert_eq!(eng.state.lock().hud_account.active_uid.as_deref(), Some("14141783984"));
        let tele = eng.telemetry();
        assert_eq!(tele.active_account_hash.as_deref(), Some(acc_a));
        assert!(tele.account_verified);
        let saved_setting = eng.store.get_setting("last_verified_account").unwrap().unwrap();
        assert_eq!(serde_json::from_str::<String>(&saved_setting).unwrap(), acc_a);
        let prog_a = eng.store.list_chipo_progress(acc_a).unwrap();
        assert!(
            prog_a
                .get("100001")
                .is_some_and(|p| p.live_remaining == Some(3)),
            "unverified local -> Account A must migrate local chipo progress"
        );

        // 2. Verified Account A -> brand-new Account B MUST NOT migrate local progress into Account B!
        let acc_b = "BBBB2222BBBB2222BBBB2222BBBB2222";
        eng.sync_verified_account(acc_b, Some("99887766554"));
        assert_eq!(eng.active_account(), (acc_b.to_string(), true));
        assert_eq!(eng.state.lock().hud_account.active_uid.as_deref(), Some("99887766554"));
        assert_eq!(eng.telemetry().active_account_hash.as_deref(), Some(acc_b));
        let prog_b = eng.store.list_chipo_progress(acc_b).unwrap();
        assert!(
            prog_b.is_empty(),
            "verified Account A -> Account B MUST NOT inherit local chipo progress (got {:?})",
            prog_b
        );
    }

    #[test]
    fn reanchor_fail_streak_recovers_after_optical_flow_drifts_past_58_units() {
        let (eng, mosaic) = make_synthetic_engine();
        eng.set_tracking_config(true, false, Some("tc-100000".into()));

        // Render a valid 1080p windowed frame whose true world position is (256, 256), scale=1.5
        let patch = render_highres_minimap_patch(&mosaic, 1.0, 256.0, 256.0, 1.5, -0.5);
        let (full, client) = render_replay_window_frame(1920, 1080, 0, 0, Some((&patch, 147.0, 124.0, 93.0)));

        // Lock cleanly on frame 1 so latest_frame + geometry are initialized
        let (t0, _) = eng.process_captured_frame(&full, client, 1000);
        assert!(t0.is_fresh, "initial frame should lock cleanly");

        // Artificially inject a >58-unit optical-flow drift to (440, 440) (184*sqrt(2) ~ 260 units away)
        // with last_reanchor_ms = 1000. First stale retry fires at >= 2200ms (tick=3200), then subsequent
        // stationary retries fire at 1000ms cadence once reanchor_fail_streak > 0.
        {
            let mut s = eng.state.lock();
            s.tracking = Some(Similarity::at(1.5, 0.0, MINI_CENTER, Point2::new(440.0, 440.0)));
            s.last_reanchor_ms = 1000;
            s.last_reanchor_pos = Some(Point2::new(440.0, 440.0));
            s.reanchor_fail_streak = 0;
        }

        // Feed 3 failing reanchor ticks (spanning 3200 -> 3800ms): streak climbs to 3, still tracked
        for i in 1..=3 {
            let tick = 2900 + i * 300; // 3200, 3500, 3800 (all >= 2200ms after last_reanchor_ms=1000)
            let _ = eng.process_captured_frame(&full, client, tick);
            let s = eng.state.lock();
            assert!(s.tracking.is_some(), "should still be tracked on fail #{i}");
            assert_eq!(s.reanchor_fail_streak, i as u32);
        }

        // 4th failing reanchor tick (tick=4100, 4100 - 1000 = 3100 >= 3000ms): MUST drop tracking & reset streak
        let _ = eng.process_captured_frame(&full, client, 4100);
        {
            let s = eng.state.lock();
            assert!(
                s.tracking.is_none(),
                "tracking must be dropped on 4th consecutive reanchor failure >= 3s"
            );
            assert_eq!(s.reanchor_fail_streak, 0);
        }

        // Next tick (tick=4700 >= last_search_ms+450) cleanly re-localizes back to true (256, 256)!
        let (t_rec, _) = eng.process_captured_frame(&full, client, 4700);
        assert!(t_rec.is_fresh, "next tick must recover full-map lock");
        let err = (t_rec.x.unwrap() - 256.0).hypot(t_rec.y.unwrap() - 256.0);
        assert!(
            err < 8.0,
            "recovered position should snap back near (256,256), got err={err:.2}"
        );

        // Verify stationary 1000ms retry cadence when reanchor_fail_streak > 0 (< 2200ms after last_reanchor_ms)
        {
            let mut s = eng.state.lock();
            s.tracking = Some(Similarity::at(1.5, 0.0, MINI_CENTER, Point2::new(440.0, 440.0)));
            s.last_reanchor_ms = 5000;
            s.last_reanchor_pos = Some(Point2::new(440.0, 440.0));
            s.reanchor_fail_streak = 1;
        }
        let _ = eng.process_captured_frame(&full, client, 6100); // 1100ms elapsed (< 2200ms, >= 1000ms)
        assert_eq!(
            eng.state.lock().reanchor_fail_streak,
            2,
            "stationary retry with fail_streak > 0 must trigger at 1000ms cadence"
        );
    }

    #[test]
    fn tick_tracking_with_no_game_handle_does_not_deadlock() {
        let (eng, _) = make_synthetic_engine();
        eng.set_tracking_config(true, false, Some("tc-100000".into()));
        // Run tick_tracking on a background thread with a strict timeout so any self-deadlock fails fast
        let eng = Arc::new(eng);
        let eng_bg = eng.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = eng_bg.tick_tracking();
            let _ = tx.send(());
        });
        assert!(
            rx.recv_timeout(Duration::from_secs(3)).is_ok(),
            "tick_tracking must never deadlock when self.game is None"
        );
    }

    #[test]
    fn asset_repository_loads_all_nine_preset_routes_from_resources() {
        let assets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("resources")
            .join("assets-3217420");
        assert!(
            assets_dir.join("routes").join("catalog.json").exists(),
            "expected routes/catalog.json at {}",
            assets_dir.display()
        );
        let repo = AssetRepository::load(assets_dir).unwrap();
        assert_eq!(repo.route_catalog.routes.len(), 9);
        assert_eq!(repo.route_details.len(), 9);
        assert!(repo.route_catalog.map_scales.contains_key("tc-100000"));
        assert!(repo.route_catalog.map_scales.contains_key("tc-101000"));
        for summary in &repo.route_catalog.routes {
            let detail = repo
                .route_details
                .get(&summary.id)
                .unwrap_or_else(|| panic!("missing route detail for {}", summary.id));
            assert_eq!(detail.id, summary.id);
            assert_eq!(detail.map_id, summary.map_id);
            assert_eq!(detail.segments.len(), summary.segment_count);
            assert!(!detail.segments.is_empty());
        }
    }

    #[test]
    fn encounter_auto_complete_suppression_clears_streaks_and_blocks_phase3_scan() {
        let (eng, mosaic) = make_synthetic_engine();
        assert!(!eng.is_encounter_auto_complete_suppressed());

        eng.set_tracking_config(true, false, Some("tc-100000".into()));
        let patch = render_highres_minimap_patch(&mosaic, 1.0, 256.0, 256.0, 1.5, -0.5);
        let (full, client) =
            render_replay_window_frame(1920, 1080, 0, 0, Some((&patch, 147.0, 124.0, 93.0)));

        // Lock tracking cleanly on frame 1 & frame 2
        let (t0, _) = eng.process_captured_frame(&full, client, 1000);
        assert!(t0.is_fresh);
        {
            let mut s = eng.state.lock();
            s.stable_frames = 5;
            s.last_encounter_scan_ms = 0;
            s.challenge_check_streaks
                .insert("ch-in-flight".into(), (2, 900, 1000, 0xBEEF));
        }

        // Enabling suppression clears in-flight encounter streaks and blocks Phase 3 scanning
        eng.set_encounter_auto_complete_suppressed(true);
        assert!(eng.is_encounter_auto_complete_suppressed());
        assert!(eng.state.lock().challenge_check_streaks.is_empty());

        let (t1, completions_suppressed) = eng.process_captured_frame(&full, client, 1200);
        assert!(t1.is_fresh);
        assert!(completions_suppressed.is_empty());
        assert_eq!(
            eng.state.lock().last_encounter_scan_ms,
            0,
            "Phase 3 encounter scan must be completely skipped while suppressed"
        );

        // Disabling suppression restores normal Phase 3 encounter scanning
        eng.set_encounter_auto_complete_suppressed(false);
        assert!(!eng.is_encounter_auto_complete_suppressed());
        let (t2, _) = eng.process_captured_frame(&full, client, 1400);
        assert!(t2.is_fresh);
        assert_eq!(
            eng.state.lock().last_encounter_scan_ms,
            1400,
            "Phase 3 encounter scan must resume once suppression is lifted"
        );
    }

    #[test]
    fn zero_copy_cached_window_capture_reuses_arc_and_clamps_client_bounds() {
        let full_w = 24u32;
        let full_h = 18u32;
        let full_img = RgbImage::from_pixel(full_w, full_h, image::Rgb([40, 80, 120]));

        // 1. Valid in-bounds bordered client rect passes through unchanged
        let client = Rect {
            x: 4,
            y: 3,
            width: 16,
            height: 12,
        };
        assert_eq!(clamp_client_rect_in_window(&full_img, client), Some(client));

        // 2. Full-frame (borderless) rect passes through unchanged
        let full_rect = Rect {
            x: 0,
            y: 0,
            width: full_w as i32,
            height: full_h as i32,
        };
        assert_eq!(clamp_client_rect_in_window(&full_img, full_rect), Some(full_rect));

        // 3. Slightly overflowing right/bottom edge clamps safely inside image bounds
        assert_eq!(
            clamp_client_rect_in_window(&full_img, Rect { x: 20, y: 15, width: 10, height: 10 }),
            Some(Rect { x: 20, y: 15, width: 4, height: 3 })
        );

        // 4. Negative origins, empty dimensions, or origins outside full bounds safely return None
        assert!(clamp_client_rect_in_window(&full_img, Rect { x: -1, y: 0, width: 10, height: 10 }).is_none());
        assert!(clamp_client_rect_in_window(&full_img, Rect { x: 0, y: -1, width: 10, height: 10 }).is_none());
        assert!(clamp_client_rect_in_window(&full_img, Rect { x: 0, y: 0, width: 0, height: 10 }).is_none());
        assert!(clamp_client_rect_in_window(&full_img, Rect { x: 24, y: 0, width: 4, height: 4 }).is_none());
        assert!(clamp_client_rect_in_window(&full_img, Rect { x: 0, y: 18, width: 4, height: 4 }).is_none());

        // 5. Shared latest_capture cache honors hwnd match, 320ms TTL, and returns the exact same Arc (0-byte copy!)
        let (eng, _) = make_synthetic_engine();
        let orig_arc = Arc::new(full_img);
        *eng.latest_capture.lock() = Some(CachedWindowCapture {
            captured_ms: 10_000,
            hwnd_raw: 0x1234,
            client,
            rgb: Arc::clone(&orig_arc),
        });
        assert!(eng.try_reuse_cached_window_capture(0x9999, 10_100).is_none());
        assert!(eng.try_reuse_cached_window_capture(0x1234, 10_321).is_none());
        let (reused_arc, reused_rect) = eng
            .try_reuse_cached_window_capture(0x1234, 10_320)
            .expect("capture at <= 320ms with matching hwnd must reuse cached Arc");
        assert!(
            Arc::ptr_eq(&reused_arc, &orig_arc),
            "cached capture reuse must be zero-copy via Arc::clone"
        );
        assert_eq!(reused_rect, client);
    }

    #[test]
    fn tracking_state_machine_fixes_rotating_recovery_failed_hash_unusable_and_minimize_status() {
        let (eng, mosaic) = make_synthetic_engine();
        eng.set_tracking_config(true, false, Some("tc-100000".into()));

        // 1. rotating_minimap auto-recovers back to false after 8 consecutive north-aligned high-score reanchors
        {
            let mut s = eng.state.lock();
            s.rotating_minimap = true;
            s.north_reanchor_streak = 0;
            for _ in 0..7 {
                s.observe_reanchor_alignment(0.04, 0.80);
                assert!(s.rotating_minimap);
            }
            // Low-confidence reanchor resets streak
            s.observe_reanchor_alignment(0.04, 0.65);
            assert_eq!(s.north_reanchor_streak, 0);
            assert!(s.rotating_minimap);
            // 8 consecutive north-aligned (|angle| <= 0.12) high-confidence (score >= 0.72) clear rotating_minimap
            for _ in 0..7 {
                s.observe_reanchor_alignment(-0.12, 0.72);
                assert!(s.rotating_minimap);
            }
            s.observe_reanchor_alignment(0.0, 0.72);
            assert!(!s.rotating_minimap);
            assert_eq!(s.north_reanchor_streak, 0);
            // Rotated reanchor re-latches rotating_minimap = true
            s.observe_reanchor_alignment(0.18, 0.90);
            assert!(s.rotating_minimap);
        }

        // 2. Lock on a valid frame, then verify minimize status clears cleanly on resume
        let patch = render_highres_minimap_patch(&mosaic, 1.0, 256.0, 256.0, 1.5, -0.5);
        let (full, client) =
            render_replay_window_frame(1920, 1080, 0, 0, Some((&patch, 147.0, 124.0, 93.0)));
        let (t0, _) = eng.process_captured_frame(&full, client, 1000);
        assert!(t0.is_fresh);
        let locked_hash = eng.state.lock().latest_frame.as_ref().unwrap().image_hash;

        {
            let mut t = eng.telemetry.lock();
            t.is_fresh = false;
            t.status_text = "游戏已最小化，定位暂停".into();
        }
        let (t_resumed, _) = eng.process_captured_frame(&full, client, 1100);
        assert!(t_resumed.is_fresh);
        assert_eq!(
            t_resumed.status_text, "实时平滑追踪中",
            "minimize status must clear immediately on resumed tracking"
        );

        // 3. !ring_found clears last_failed_search_hash so closing menus always allows fresh search
        {
            let mut s = eng.state.lock();
            s.last_failed_search_hash = Some(0xDEAD_BEEF);
            s.full_search_hash_attempts = (0xDEAD_BEEF, 1);
        }
        let (blank, blank_client) = render_replay_window_frame(1920, 1080, 0, 0, None);
        let _ = eng.process_captured_frame(&blank, blank_client, 1200);
        {
            let s = eng.state.lock();
            assert_eq!(
                s.last_failed_search_hash, None,
                "!frame.ring_found must clear last_failed_search_hash"
            );
            assert_eq!(s.full_search_hash_attempts, (0, 0));
            // latest_frame was NOT overwritten by blank frame
            assert_eq!(s.latest_frame.as_ref().unwrap().image_hash, locked_hash);
        }
    }

    #[test]
    fn full_360_search_updates_cooldown_after_completion_and_round_robins_other_maps() {
        // Build a 3-map synthetic engine so there are 2 other maps to round-robin
        let (mut eng, mosaic) = make_synthetic_engine();
        let map_c = MapDefinition {
            id: "tc-102000".into(),
            name: "MapC".into(),
            width: 512,
            height: 512,
            min_zoom: 1,
            max_zoom: 4,
            tile_url: None,
            overview_image: None,
            tile_grid: None,
        };
        let raster_a = eng.assets.get_raster("tc-100000").unwrap();
        let mut maps = eng.assets.maps.clone();
        maps.insert(
            "tc-102000".into(),
            MapDataset {
                map: map_c.clone(),
                areas: Vec::new(),
                points: Vec::new(),
            },
        );
        let mut catalog_maps = eng.assets.catalog.maps.clone();
        catalog_maps.push(map_c);
        let mut rasters_map = HashMap::new();
        rasters_map.insert("tc-100000".into(), raster_a.clone());
        rasters_map.insert("tc-101000".into(), raster_a.clone());
        rasters_map.insert("tc-102000".into(), raster_a);
        let assets3 = Arc::new(AssetRepository {
            root: PathBuf::new(),
            catalog: MapCatalogFile {
                package_version: "test".into(),
                maps: catalog_maps,
            },
            maps,
            anchors: HashMap::new(),
            encounter_indices: HashMap::new(),
            challenge_indices: HashMap::new(),
            static_occluder_conflicts: HashMap::new(),
            chipo_catalog: eng.assets.chipo_catalog.clone(),
            area_roster: eng.assets.area_roster.clone(),
            route_catalog: RouteCatalogFile::default(),
            route_details: HashMap::new(),
            rasters: Mutex::new(rasters_map),
            glyphs: Mutex::new(HashMap::new()),
        });
        let store = Arc::new(AtlasStore::open_in_memory().unwrap());
        eng = TrackerEngine::new(assets3, store);
        eng.set_tracking_config(true, true, Some("tc-100000".into()));

        // Synthesize a high-texture unmapped minimap frame (checker-swirl terrain that does NOT match mosaic)
        let _ = mosaic;
        let mut unmapped_rgb = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let fx = x as f64;
                let fy = y as f64;
                let v = (110.0 + 48.0 * ((fx * 0.41).sin() * (fy * 0.37).cos())).clamp(20.0, 210.0) as u8;
                let i = (y * MINI_SIZE + x) * 3;
                unmapped_rgb[i] = v;
                unmapped_rgb[i + 1] = v.saturating_sub(25);
                unmapped_rgb[i + 2] = (230u8).saturating_sub(v);
            }
        }
        let fake_frame = MiniFrame::from_rgb(unmapped_rgb, 10_000, false, 0);
        assert!(fake_frame.usable);
        let empty_scales = HashMap::new();

        // Cycle 1: checks current map + 1 other map (cursor 0 -> 1); does NOT suppress hash yet (1 of 2 other maps)
        eng.run_absolute_search(&fake_frame, "tc-100000", true, None, None, &empty_scales, true);
        {
            let s = eng.state.lock();
            assert_eq!(s.full_search_other_map_cursor, 1);
            assert!(
                s.last_full_search_ms >= fake_frame.tick_ms,
                "last_full_search_ms must be recorded after search completes"
            );
            assert_eq!(
                s.last_failed_search_hash, None,
                "must not permanently suppress static frame before all other maps have been tried"
            );
            assert_eq!(s.full_search_hash_attempts, (fake_frame.mini_hash, 1));
        }

        // Cycle 2: checks current map + 2nd other map (cursor 1 -> 0); now ALL other maps tried -> suppresses hash!
        let mut fake_frame_2 = fake_frame.clone();
        fake_frame_2.tick_ms = 20_000;
        eng.run_absolute_search(&fake_frame_2, "tc-100000", true, None, None, &empty_scales, true);
        {
            let s = eng.state.lock();
            assert_eq!(s.full_search_other_map_cursor, 0);
            assert!(s.last_full_search_ms >= fake_frame_2.tick_ms);
            assert_eq!(s.last_failed_search_hash, Some(fake_frame.mini_hash));
        }
    }

    #[test]
    fn read_json_accepts_utf8_bom() {
        let dir = std::env::temp_dir().join(format!("starbond-bom-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let bom_payload = "\u{feff}{\"ok\":true,\"count\":42}";
        std::fs::write(dir.join("bom.json"), bom_payload.as_bytes()).unwrap();

        let text = read_json(&dir, "bom.json").unwrap();
        assert!(!text.starts_with('\u{feff}'));
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["count"], 42);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn asset_repository_skips_corrupt_optional_route_without_failing_startup() {
        let dir =
            std::env::temp_dir().join(format!("starbond-route-resilience-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("maps")).unwrap();
        std::fs::create_dir_all(dir.join("chipo")).unwrap();
        std::fs::create_dir_all(dir.join("routes")).unwrap();

        // Write UTF-8 BOM prefixed core JSON files to verify end-to-end BOM tolerance as well.
        std::fs::write(
            dir.join("maps/catalog.json"),
            "\u{feff}{\"packageVersion\":\"3217420\",\"maps\":[{\"id\":\"tc-test\",\"name\":\"测试图\",\"width\":1024,\"height\":1024,\"minZoom\":4,\"maxZoom\":8,\"tileUrl\":null,\"overviewImage\":null,\"tileGrid\":null}]}",
        )
        .unwrap();
        std::fs::write(
            dir.join("maps/tc-test.json"),
            "\u{feff}{\"map\":{\"id\":\"tc-test\",\"name\":\"测试图\",\"width\":1024,\"height\":1024,\"minZoom\":4,\"maxZoom\":8,\"tileUrl\":null,\"overviewImage\":null,\"tileGrid\":null},\"areas\":[],\"points\":[]}",
        )
        .unwrap();
        std::fs::write(
            dir.join("chipo/catalog.json"),
            "{\"packageVersion\":\"3217420\",\"spriteSheet\":\"chipo/portraits.png\",\"cellSize\":64,\"columns\":8,\"items\":[]}",
        )
        .unwrap();
        std::fs::write(dir.join("chipo/area-roster.json"), "{\"areas\":[]}").unwrap();

        std::fs::write(
            dir.join("routes/catalog.json"),
            r#"{
                "schemaVersion": "starbond-routes/1",
                "packageVersion": "3217420",
                "mapScales": {},
                "routes": [
                    {
                        "id": "route-good",
                        "mapId": "tc-test",
                        "category": "quick_sweep",
                        "completionMode": "sweep_polyline",
                        "name": "有效路线",
                        "shortDesc": "正常路线",
                        "segmentCount": 1,
                        "distanceMeters": 100,
                        "estimatedMinutes": 1.5,
                        "file": "routes/good.json"
                    },
                    {
                        "id": "route-corrupt",
                        "mapId": "tc-test",
                        "category": "quick_sweep",
                        "completionMode": "sweep_polyline",
                        "name": "损坏路线",
                        "shortDesc": "应被跳过",
                        "segmentCount": 1,
                        "distanceMeters": 100,
                        "estimatedMinutes": 1.5,
                        "file": "routes/corrupt.json"
                    },
                    {
                        "id": "route-missing",
                        "mapId": "tc-test",
                        "category": "quick_sweep",
                        "completionMode": "sweep_polyline",
                        "name": "缺失路线",
                        "shortDesc": "应被跳过",
                        "segmentCount": 1,
                        "distanceMeters": 100,
                        "estimatedMinutes": 1.5,
                        "file": "routes/missing.json"
                    }
                ]
            }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("routes/good.json"),
            r#"{
                "schemaVersion": "starbond-routes/1",
                "id": "route-good",
                "mapId": "tc-test",
                "category": "quick_sweep",
                "completionMode": "sweep_polyline",
                "name": "有效路线",
                "shortDesc": "正常路线",
                "unitsPerMeter": 1.0,
                "distanceMeters": 100,
                "estimatedMinutes": 1.5,
                "segments": []
            }"#,
        )
        .unwrap();
        std::fs::write(dir.join("routes/corrupt.json"), "{ not valid json !!!").unwrap();

        let repo = AssetRepository::load(dir.clone()).unwrap();
        assert_eq!(repo.route_catalog.routes.len(), 1);
        assert_eq!(repo.route_catalog.routes[0].id, "route-good");
        assert!(repo.route_details.contains_key("route-good"));
        assert!(!repo.route_details.contains_key("route-corrupt"));
        assert!(!repo.route_details.contains_key("route-missing"));

        // Corrupt routes/catalog.json itself must also be non-fatal
        std::fs::write(dir.join("routes/catalog.json"), "<<<corrupt>>>").unwrap();
        let repo_bad_catalog = AssetRepository::load(dir.clone()).unwrap();
        assert!(repo_bad_catalog.route_catalog.routes.is_empty());
        assert!(repo_bad_catalog.route_details.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn get_raster_rejects_invalid_tile_grid_and_tiny_overview() {
        let dir = std::env::temp_dir().join(format!("starbond-raster-guard-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("maps/overview")).unwrap();
        let tiny = RgbImage::from_pixel(1, 1, image::Rgb([0, 0, 0]));
        tiny.save(dir.join("maps/overview/tiny.png")).unwrap();

        let mk_map = |id: &str, ov: Option<&str>, grid: Option<starbond_domain::TileGridDef>| MapDefinition {
            id: id.into(),
            name: id.into(),
            width: 512,
            height: 512,
            min_zoom: 1,
            max_zoom: 4,
            tile_url: None,
            overview_image: ov.map(str::to_string),
            tile_grid: grid,
        };

        let m_inverted = mk_map(
            "m-inv",
            None,
            Some(starbond_domain::TileGridDef {
                zoom: 4,
                left: 5,
                right: 1,
                top: 0,
                bottom: 2,
            }),
        );
        let m_huge = mk_map(
            "m-huge",
            None,
            Some(starbond_domain::TileGridDef {
                zoom: 4,
                left: 0,
                right: 100,
                top: 0,
                bottom: 100,
            }),
        );
        let m_tiny_ov = mk_map("m-tiny", Some("maps/overview/tiny.png"), None);

        let mut maps = HashMap::new();
        for m in [&m_inverted, &m_huge, &m_tiny_ov] {
            maps.insert(
                m.id.clone(),
                MapDataset {
                    map: m.clone(),
                    areas: Vec::new(),
                    points: Vec::new(),
                },
            );
        }
        let repo = AssetRepository {
            root: dir.clone(),
            catalog: MapCatalogFile {
                package_version: "test".into(),
                maps: vec![m_inverted, m_huge, m_tiny_ov],
            },
            maps,
            anchors: HashMap::new(),
            encounter_indices: HashMap::new(),
            challenge_indices: HashMap::new(),
            static_occluder_conflicts: HashMap::new(),
            chipo_catalog: ChipoCatalogFile {
                package_version: "test".into(),
                sprite_sheet: String::new(),
                cell_size: 64,
                columns: 8,
                items: Vec::new(),
            },
            area_roster: ChipoAreaRosterFile { areas: Vec::new() },
            route_catalog: RouteCatalogFile::default(),
            route_details: HashMap::new(),
            rasters: Mutex::new(HashMap::new()),
            glyphs: Mutex::new(HashMap::new()),
        };

        assert!(repo.get_raster("m-inv").is_err());
        assert!(repo.get_raster("m-huge").is_err());
        assert!(repo.get_raster("m-tiny").is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn retry_scroll_notches_handles_extreme_i32_bounds_without_overflow() {
        let up = catalog_retry_scroll_notches(i32::MIN, i32::MIN, i32::MAX, 0);
        assert_eq!(up, 240);
        let down = catalog_retry_scroll_notches(i32::MAX, i32::MAX, i32::MIN, 10);
        assert_eq!(down, -120);
        assert!(timer_elapsed_or_clock_jumped_back(900, 1000, 450));
        assert!(!timer_elapsed_or_clock_jumped_back(1200, 1000, 450));
        assert!(timer_elapsed_or_clock_jumped_back(1450, 1000, 450));
    }

    #[test]
    fn shiny_world3d_open_world_hud_gate_tracks_minimap_freshness_and_clears_on_menus() {
        use starbond_domain::ShinyAlertChannel;
        use starbond_vision::ShinyVisualHit;

        let (eng, mosaic) = make_synthetic_engine();
        eng.set_tracking_config(true, false, Some("tc-100000".into()));
        // Exercise the on-demand 3D gating lifecycle deterministically regardless of compile feature
        eng.shiny_radar.lock().set_world3d_always_precheck(false);
        assert_eq!(eng.shiny_radar_state().world3d_precheck_mode, "on_demand");

        // Embed a canonical 960x540 client frame containing a real cool-violet 3D Shiny indicator
        // inside a bordered window (rx=8, ry=31) to exercise zero-copy subrect scanning too!
        let (rx, ry, rw, rh) = (8u32, 31u32, 960u32, 540u32);
        let mut shiny_3d_window = RgbImage::from_pixel(rw + 16, rh + 39, image::Rgb([55, 55, 55]));
        for y in 196..=202 {
            for x in 637..=643 {
                shiny_3d_window.put_pixel(rx + x, ry + y, image::Rgb([165, 118, 242]));
            }
        }
        for y in 203..=208 {
            for x in 637..=643 {
                shiny_3d_window.put_pixel(rx + x, ry + y, image::Rgb([242, 196, 68]));
            }
        }
        for &sx in &[634u32, 638, 642, 646] {
            for sy in 213..=219 {
                shiny_3d_window.put_pixel(rx + sx, ry + sy, image::Rgb([245, 245, 245]));
            }
        }

        let mm_hit = ShinyVisualHit {
            x: 112.5,
            y: 72.5,
            score: 52.0,
            confidence: 0.85,
        };
        let mm_ctx = Some(ShinyWorldContext {
            player_x: 256.0,
            player_y: 256.0,
            mini_scale: 1.5,
            minimap_rotation_rad: 0.0,
        });

        // 0. Before any usable minimap frame, open-world HUD gate is CLOSED
        {
            let s = eng.state.lock();
            assert!(!s.last_minimap_usable);
            assert_eq!(s.last_minimap_usable_ms, 0);
            assert!(!TrackerEngine::is_open_world_hud_active(&s, 1000));
        }

        // 1. Valid open-world minimap frame opens the gate and timestamps last_minimap_usable_ms
        let patch = render_highres_minimap_patch(&mosaic, 1.0, 256.0, 256.0, 1.5, 0.0);
        let (full, client) =
            render_replay_window_frame(1920, 1080, 0, 0, Some((&patch, 147.0, 124.0, 93.0)));
        let (t0, _) = eng.process_captured_frame(&full, client, 2000);
        assert!(t0.is_fresh);
        {
            let s = eng.state.lock();
            assert!(s.last_minimap_usable);
            assert_eq!(s.last_minimap_usable_ms, 2000);
            assert!(TrackerEngine::is_open_world_hud_active(&s, 2000));
            assert!(TrackerEngine::is_open_world_hud_active(&s, 2800));
            assert!(!TrackerEngine::is_open_world_hud_active(&s, 2801));
            assert!(!TrackerEngine::is_open_world_hud_active(&s, 1999));
        }

        // 2. While idle (no minimap hit yet), on-demand 3D assist is FALSE and skips 3D scan completely
        assert!(!eng.shiny_radar.lock().needs_world_3d_assist());
        eng.process_shiny_world_3d_frame(&shiny_3d_window, rx, ry, rw, rh, 2300);
        assert!(eng.drain_shiny_events().is_empty());
        assert!(eng.active_shiny_sighting().is_none());
        // Because idle 3D scan was skipped, a subsequent single minimap hit does NOT prematurely confirm
        let single_mm =
            eng.shiny_radar
                .lock()
                .observe_minimap(mm_hit, Some("tc-100000"), mm_ctx, 2350);
        assert!(single_mm.is_empty());
        assert!(eng.shiny_radar.lock().needs_world_3d_assist());

        // 3. Menu frame (!frame.ring_found) immediately closes the open-world gate;
        //    calling 3D while in menu MUST be skipped (must NOT confirm the pending minimap hit!)
        let (blank, blank_client) = render_replay_window_frame(1920, 1080, 0, 0, None);
        let _ = eng.process_captured_frame(&blank, blank_client, 2400);
        {
            let s = eng.state.lock();
            assert!(!s.last_minimap_usable);
            assert_eq!(s.last_minimap_usable_ms, 0);
            assert!(!TrackerEngine::is_open_world_hud_active(&s, 2400));
        }
        eng.process_shiny_world_3d_frame(&shiny_3d_window, rx, ry, rw, rh, 2450);
        assert!(eng.drain_shiny_events().is_empty());
        assert!(eng.active_shiny_sighting().is_none());
        eng.shiny_radar.lock().clear_active_queued(2500);
        let _ = eng.drain_shiny_events();

        // 4. Stale (>800ms) open-world gate also blocks 3D confirmation even with pending minimap hit
        let _ = eng.process_captured_frame(&full, client, 3000);
        let _ = eng
            .shiny_radar
            .lock()
            .observe_minimap(mm_hit, Some("tc-100000"), mm_ctx, 3100);
        assert!(eng.shiny_radar.lock().needs_world_3d_assist());
        // At t=3900 (> 3000 + 800), gate is stale -> 3D scan skipped!
        eng.process_shiny_world_3d_frame(&shiny_3d_window, rx, ry, rw, rh, 3900);
        assert!(eng.drain_shiny_events().is_empty());
        assert!(eng.active_shiny_sighting().is_none());
        eng.shiny_radar.lock().clear_active_queued(3950);
        let _ = eng.drain_shiny_events();

        // 5. Open-world minimap hit + on-demand 3D subrect scan immediately confirms as Both with coords!
        let _ = eng.process_captured_frame(&full, client, 4000);
        let first_mm =
            eng.shiny_radar
                .lock()
                .observe_minimap(mm_hit, Some("tc-100000"), mm_ctx, 4100);
        assert!(first_mm.is_empty());
        assert!(eng.shiny_radar.lock().needs_world_3d_assist());
        eng.process_shiny_world_3d_frame(&shiny_3d_window, rx, ry, rw, rh, 4200);
        let confirmed = eng.drain_shiny_events();
        assert_eq!(confirmed.len(), 1);
        assert!(confirmed[0].active && confirmed[0].is_new_alert);
        assert_eq!(confirmed[0].channel, ShinyAlertChannel::Both);
        assert!(confirmed[0].world_x.is_some() && confirmed[0].world_y.is_some());
        assert!(confirmed[0].world_screen_x.is_some() && confirmed[0].world_screen_y.is_some());
        assert!(eng.shiny_radar.lock().needs_world_3d_assist());

        // 6. disconnect_game resets last_minimap_usable & last_minimap_usable_ms via reset_tracking_runtime
        eng.disconnect_game();
        {
            let s = eng.state.lock();
            assert!(!s.last_minimap_usable);
            assert_eq!(s.last_minimap_usable_ms, 0);
        }
        assert!(!eng.shiny_radar.lock().needs_world_3d_assist());
    }

    #[test]
    fn shiny_world3d_always_precheck_supports_3d_first_instant_both_and_menu_gate() {
        use starbond_domain::ShinyAlertChannel;
        use starbond_vision::ShinyVisualHit;

        let (eng, mosaic) = make_synthetic_engine();
        // Verify compile-time default on TrackerEngine matches feature flag
        assert_eq!(
            eng.shiny_radar_state().world3d_precheck_mode,
            if SHINY_WORLD3D_ALWAYS_PRECHECK {
                "always_3d"
            } else {
                "on_demand"
            }
        );

        eng.set_tracking_config(true, false, Some("tc-100000".into()));
        eng.shiny_radar.lock().set_world3d_always_precheck(true);
        assert_eq!(eng.shiny_radar_state().world3d_precheck_mode, "always_3d");
        assert!(eng.shiny_radar.lock().needs_world_3d_assist());

        let (rx, ry, rw, rh) = (8u32, 31u32, 960u32, 540u32);
        let mut shiny_3d_window = RgbImage::from_pixel(rw + 16, rh + 39, image::Rgb([55, 55, 55]));
        for y in 196..=202 {
            for x in 637..=643 {
                shiny_3d_window.put_pixel(rx + x, ry + y, image::Rgb([165, 118, 242]));
            }
        }
        for y in 203..=208 {
            for x in 637..=643 {
                shiny_3d_window.put_pixel(rx + x, ry + y, image::Rgb([242, 196, 68]));
            }
        }
        for &sx in &[634u32, 638, 642, 646] {
            for sy in 213..=219 {
                shiny_3d_window.put_pixel(rx + sx, ry + sy, image::Rgb([245, 245, 245]));
            }
        }

        let mm_hit = ShinyVisualHit {
            x: 112.5,
            y: 72.5,
            score: 52.0,
            confidence: 0.85,
        };
        let mm_ctx = Some(ShinyWorldContext {
            player_x: 256.0,
            player_y: 256.0,
            mini_scale: 1.5,
            minimap_rotation_rad: 0.0,
        });

        let patch = render_highres_minimap_patch(&mosaic, 1.0, 256.0, 256.0, 1.5, 0.0);
        let (full, client) =
            render_replay_window_frame(1920, 1080, 0, 0, Some((&patch, 147.0, 124.0, 93.0)));
        let (t0, _) = eng.process_captured_frame(&full, client, 2000);
        assert!(t0.is_fresh);

        // 1. In always_3d mode, idle 3D pre-scan runs and arms pending without raising premature alert
        eng.process_shiny_world_3d_frame(&shiny_3d_window, rx, ry, rw, rh, 2160);
        assert!(eng.drain_shiny_events().is_empty());
        assert!(eng.active_shiny_sighting().is_none());
        assert!(eng.shiny_radar.lock().has_pending_or_active());

        // 2. First single minimap hit within 1200ms immediately promotes to `Both`!
        let confirmed =
            eng.shiny_radar
                .lock()
                .observe_minimap(mm_hit, Some("tc-100000"), mm_ctx, 2300);
        assert_eq!(confirmed.len(), 1);
        assert!(confirmed[0].active && confirmed[0].is_new_alert);
        assert_eq!(confirmed[0].channel, ShinyAlertChannel::Both);
        assert!(confirmed[0].world_x.is_some() && confirmed[0].world_y.is_some());
        assert!(confirmed[0].world_screen_x.is_some() && confirmed[0].world_screen_y.is_some());

        // 3. Menu frame closes open-world gate and prevents arming 3D pending in menus
        eng.shiny_radar.lock().clear_active_queued(2400);
        let _ = eng.drain_shiny_events();
        let (blank, blank_client) = render_replay_window_frame(1920, 1080, 0, 0, None);
        let _ = eng.process_captured_frame(&blank, blank_client, 2500);
        eng.process_shiny_world_3d_frame(&shiny_3d_window, rx, ry, rw, rh, 2600);
        assert!(!eng.shiny_radar.lock().has_pending_or_active());
    }

    #[test]
    fn live_reward_foreground_active_includes_overlay_window_and_rejects_zero_hwnd() {
        // Game, main companion, or overlay focused while game not minimized -> active
        assert!(is_live_reward_foreground_active(500, 500, 100, 200, Some(false)));
        assert!(is_live_reward_foreground_active(100, 500, 100, 200, Some(false)));
        assert!(is_live_reward_foreground_active(200, 500, 100, 200, Some(false)));
        assert!(is_live_reward_foreground_active(200, 500, 100, 200, None));

        // Game minimized -> always inactive even if main/overlay/game is foreground
        assert!(!is_live_reward_foreground_active(500, 500, 100, 200, Some(true)));
        assert!(!is_live_reward_foreground_active(100, 500, 100, 200, Some(true)));
        assert!(!is_live_reward_foreground_active(200, 500, 100, 200, Some(true)));

        // Unrelated app foreground -> inactive
        assert!(!is_live_reward_foreground_active(999, 500, 100, 200, Some(false)));
        assert!(!is_live_reward_foreground_active(999, 500, 100, 0, Some(false)));

        // Desktop/lock-screen fg=0 must NEVER falsely match uncreated overlay_hwnd=0 or companion_hwnd=0
        assert!(!is_live_reward_foreground_active(0, 500, 100, 0, Some(false)));
        assert!(!is_live_reward_foreground_active(0, 500, 0, 0, Some(false)));
        assert!(!is_live_reward_foreground_active(0, 0, 0, 0, Some(false)));
    }

    #[test]
    fn encounter_sets_cache_reuses_arc_on_unchanged_epoch_and_invalidates_on_mutations() {
        let (eng, _) = make_synthetic_engine();

        // 1. Seed initial completed & aerial point in SQLite
        eng.store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                "tc-100000",
                "pt-1",
                PointCompletionKind::Manual,
                "点1",
                true,
            )
            .unwrap();

        let sets_a = {
            let mut s = eng.state.lock();
            eng.get_or_load_encounter_sets_locked(&mut s, LOCAL_ACCOUNT_HASH, "tc-100000")
        };
        assert!(sets_a.completed_keys.contains("pt-1"));
        assert!(!sets_a.aerial_keys.contains("pt-2"));

        // 2. Unchanged epoch -> returns the exact same Arc with 0 SQLite queries & 0 clones
        let sets_b = {
            let mut s = eng.state.lock();
            eng.get_or_load_encounter_sets_locked(&mut s, LOCAL_ACCOUNT_HASH, "tc-100000")
        };
        assert!(Arc::ptr_eq(&sets_a, &sets_b));

        // 3. Point status mutation bumps epoch -> cache invalidates immediately
        eng.store
            .set_point_status(
                LOCAL_ACCOUNT_HASH,
                "tc-100000",
                "pt-2",
                PointCompletionKind::Automatic,
                "点2",
                true,
            )
            .unwrap();
        let sets_c = {
            let mut s = eng.state.lock();
            eng.get_or_load_encounter_sets_locked(&mut s, LOCAL_ACCOUNT_HASH, "tc-100000")
        };
        assert!(!Arc::ptr_eq(&sets_b, &sets_c));
        assert!(sets_c.completed_keys.contains("pt-1"));
        assert!(sets_c.completed_keys.contains("pt-2"));

        // 4. Aerial flag mutation bumps epoch -> cache invalidates immediately
        eng.store
            .toggle_aerial(LOCAL_ACCOUNT_HASH, "tc-100000", "pt-3")
            .unwrap();
        let sets_d = {
            let mut s = eng.state.lock();
            eng.get_or_load_encounter_sets_locked(&mut s, LOCAL_ACCOUNT_HASH, "tc-100000")
        };
        assert!(!Arc::ptr_eq(&sets_c, &sets_d));
        assert!(sets_d.aerial_keys.contains("pt-3"));

        // 5. Restoring automatic point sets ignore_auto_complete=true & bumps epoch -> cache invalidates
        eng.store
            .restore_automatic_point(LOCAL_ACCOUNT_HASH, "tc-100000", "pt-2")
            .unwrap();
        let sets_e = {
            let mut s = eng.state.lock();
            eng.get_or_load_encounter_sets_locked(&mut s, LOCAL_ACCOUNT_HASH, "tc-100000")
        };
        assert!(!Arc::ptr_eq(&sets_d, &sets_e));
        assert!(!sets_e.completed_keys.contains("pt-2"));
        assert!(sets_e.ignored_keys.contains("pt-2"));

        // 6. Switching map_id misses cache cleanly even at identical epoch
        let sets_other_map = {
            let mut s = eng.state.lock();
            eng.get_or_load_encounter_sets_locked(&mut s, LOCAL_ACCOUNT_HASH, "tc-101000")
        };
        assert!(!Arc::ptr_eq(&sets_e, &sets_other_map));
        assert!(sets_other_map.completed_keys.is_empty());
    }
}
