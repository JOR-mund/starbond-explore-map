use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use thiserror::Error;

pub mod resolution;
pub use resolution::*;
pub mod routes;
pub use routes::*;
pub mod shiny;
pub use shiny::*;

pub const PACKAGE_VERSION: &str = "3217420";
pub const REWARD_GOAL: i32 = 5;
pub const LANDING_PREFIX: &str = "world_borthpos.json:";
pub const LOCAL_ACCOUNT_HASH: &str = "local";

#[derive(Debug, Error)]
pub enum DomainError {
    #[error("无效的数据版本: {0}")]
    InvalidVersion(String),
    #[error("无效的参数: {0}")]
    InvalidInput(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WikiFeature {
    None,
    ChipoPuzzle,
    ExplorationChallenge,
    Umi,
    Astraxiom,
    StarNode,
    SimpleNode,
    TeleportPortal,
    Reading,
    FixedChest,
}

impl WikiFeature {
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::ChipoPuzzle => Some("奇波解谜"),
            Self::ExplorationChallenge => Some("探索挑战"),
            Self::Umi => Some("乌咪"),
            Self::Astraxiom => Some("星律"),
            Self::Reading => Some("书籍"),
            Self::FixedChest => Some("宝箱"),
            _ => None,
        }
    }

    pub fn is_encounter(self) -> bool {
        matches!(
            self,
            Self::ChipoPuzzle | Self::ExplorationChallenge | Self::Umi | Self::Astraxiom
        )
    }

    pub fn is_reference(self) -> bool {
        matches!(self, Self::Reading | Self::FixedChest)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TileGridDef {
    pub zoom: i32,
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDefinition {
    pub id: String,
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub min_zoom: i32,
    pub max_zoom: i32,
    pub tile_url: Option<String>,
    pub overview_image: Option<String>,
    pub tile_grid: Option<TileGridDef>,
}

impl MapDefinition {
    pub fn units_per_tile(zoom: i32) -> f64 {
        256.0 * 2.0_f64.powi(7i32.saturating_sub(zoom).clamp(-64, 64))
    }

    pub fn inside(&self, x: f64, y: f64) -> bool {
        x >= 0.0 && y >= 0.0 && x < self.width as f64 && y < self.height as f64
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplorationArea {
    pub id: i32,
    pub name: String,
    pub outline: Vec<[f64; 2]>,
}

impl ExplorationArea {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let n = self.outline.len();
        if n < 3 {
            return false;
        }
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let [ax, ay] = self.outline[i];
            let [bx, by] = self.outline[j];
            if (ay > y) != (by > y) && x < ax + (bx - ax) * (y - ay) / (by - ay) {
                inside = !inside;
            }
            j = i;
        }
        inside
    }

    pub fn at_position<'a>(
        areas: &'a [ExplorationArea],
        x: f64,
        y: f64,
        previous_id: Option<i32>,
    ) -> Option<&'a ExplorationArea> {
        if let Some(prev_id) = previous_id {
            if let Some(prev) = areas.iter().find(|a| a.id == prev_id && a.contains(x, y)) {
                return Some(prev);
            }
        }
        let mut matches = areas.iter().filter(|a| a.contains(x, y));
        let first = matches.next()?;
        if matches.next().is_some() {
            None
        } else {
            Some(first)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPoint {
    pub id: String,
    pub name: String,
    pub marker_type: String,
    pub keys: Vec<String>,
    pub x: f64,
    pub y: f64,
    pub feature: WikiFeature,
    pub icon: WikiFeature,
    pub region_counted: bool,
    pub area_id: i32,
    pub teleport_landing_id: Option<String>,
    pub chipo_ids: Vec<String>,
    pub conditional_chipos: Vec<String>,
    pub story_condition: Option<String>,
    pub scene_image: Option<String>,
    pub landmark: Option<String>,
}

impl MapPoint {
    pub fn is_anchor(&self) -> bool {
        self.marker_type == "teleport" || self.marker_type == "star_node"
    }

    pub fn is_teleport_landing(&self) -> bool {
        self.id.starts_with(LANDING_PREFIX)
    }

    pub fn has_anchor_name(&self) -> bool {
        self.name != self.id && self.name != "传送点" && !self.name.starts_with("落点 ")
    }

    pub fn encounter_kind(&self) -> WikiFeature {
        if self.icon.is_reference() {
            self.icon
        } else {
            self.feature
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDataset {
    pub map: MapDefinition,
    pub areas: Vec<ExplorationArea>,
    pub points: Vec<MapPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapCatalogFile {
    pub package_version: String,
    pub maps: Vec<MapDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeleportAnchor {
    pub point_id: Option<String>,
    pub name: Option<String>,
    pub icon: WikiFeature,
    pub x: f64,
    pub y: f64,
}

impl TeleportAnchor {
    pub fn build(points: &[MapPoint]) -> Vec<Self> {
        let arrivals: Vec<&MapPoint> = points.iter().filter(|p| p.is_teleport_landing()).collect();
        let facilities: Vec<&MapPoint> = points
            .iter()
            .filter(|p| p.is_anchor() && !p.is_teleport_landing())
            .collect();

        let mut links: HashMap<&str, Vec<&MapPoint>> = HashMap::new();
        for f in &facilities {
            if let Some(ref landing_id) = f.teleport_landing_id {
                links.entry(landing_id.as_str()).or_default().push(*f);
            }
        }
        let arrival_ids: HashSet<&str> = arrivals.iter().map(|p| p.id.as_str()).collect();
        let mut anchors = Vec::new();

        for landing in arrivals {
            let sources: Vec<&MapPoint> = links
                .get(landing.id.as_str())
                .map(|v| {
                    v.iter()
                        .copied()
                        .filter(|p| p.has_anchor_name())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let label = if !sources.is_empty() && sources.iter().all(|p| p.name == sources[0].name)
            {
                Some(sources[0])
            } else if sources.is_empty() && landing.has_anchor_name() {
                Some(landing)
            } else {
                None
            };
            anchors.push(Self {
                point_id: label.map(|p| p.id.clone()),
                name: label.map(|p| p.name.clone()),
                icon: label.map(|p| p.icon).unwrap_or(WikiFeature::TeleportPortal),
                x: landing.x,
                y: landing.y,
            });
        }

        for f in facilities {
            let linked_existing = f
                .teleport_landing_id
                .as_deref()
                .is_some_and(|id| arrival_ids.contains(id));
            if !linked_existing && f.has_anchor_name() {
                anchors.push(Self {
                    point_id: Some(f.id.clone()),
                    name: Some(f.name.clone()),
                    icon: f.icon,
                    x: f.x,
                    y: f.y,
                });
            }
        }
        anchors
    }

    pub fn find_near<'a>(
        candidates: &'a [TeleportAnchor],
        x: f64,
        y: f64,
        mini_scale: f64,
    ) -> Option<&'a TeleportAnchor> {
        let mut nearest: Option<&TeleportAnchor> = None;
        let mut first = f64::INFINITY;
        let mut second = f64::INFINITY;
        for c in candidates {
            let d = ((c.x - x).powi(2) + (c.y - y).powi(2)).sqrt();
            if d < first {
                second = first;
                first = d;
                nearest = Some(c);
            } else if d < second {
                second = d;
            }
        }
        let best = nearest?;
        if best.point_id.is_some()
            && first <= mini_scale * 29.0
            && second - first >= mini_scale * 6.0
        {
            Some(best)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortraitRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipoHabitat {
    pub map: String,
    pub anchor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipoSpecies {
    pub id: String,
    pub name: String,
    pub number: String,
    pub reward_goal: i32,
    pub regions: Vec<String>,
    pub spawn_regions: Vec<String>,
    pub habitats: Vec<ChipoHabitat>,
    pub portrait: Option<PortraitRect>,
}

impl ChipoSpecies {
    pub fn is_valid_id(id: &str) -> bool {
        id.len() == 6 && id.bytes().all(|b| b.is_ascii_digit())
    }

    pub fn label(&self) -> String {
        format!("No.{} {}", self.number, self.name)
    }

    pub fn in_region(&self, map_id: &str) -> bool {
        self.regions.iter().any(|r| r == map_id) || self.spawn_regions.iter().any(|r| r == map_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipoCatalogFile {
    pub package_version: String,
    pub sprite_sheet: String,
    pub cell_size: i32,
    pub columns: i32,
    pub items: Vec<ChipoSpecies>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipoAreaRosterEntry {
    pub id: i32,
    pub species: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChipoAreaRosterFile {
    pub areas: Vec<ChipoAreaRosterEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarbondStatus {
    Unknown,
    Undiscovered,
    Remaining,
    Completed,
    NoReward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressSource {
    None,
    StaticConfig,
    CatalogScan,
    ManualOverride,
    LiveReward,
    HistoricalArchive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredChipoProgress {
    pub species_id: String,
    pub scan_status: Option<StarbondStatus>,
    pub scan_remaining: Option<i32>,
    pub scan_updated_at: Option<i64>,
    pub live_remaining: Option<i32>,
    pub live_updated_at: Option<i64>,
    pub manual_caught: Option<i32>,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressBreakdownItem {
    pub source: ProgressSource,
    pub label: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveChipoProgress {
    pub species_id: String,
    pub status: StarbondStatus,
    pub remaining: Option<i32>,
    pub caught: Option<i32>,
    pub goal: i32,
    pub source: ProgressSource,
    pub is_favorite: bool,
    pub account_verified: bool,
    pub needs_starbonds: bool,
    pub breakdown: Vec<ProgressBreakdownItem>,
}

/// Pure single-source-of-truth arbitration for a Chipo's starbond progress.
/// Priority: LiveReward (if fresher than latest scan) > ManualOverride > CatalogScan > StaticConfig (NoReward) > Unknown.
pub fn resolve_effective_progress(
    species: &ChipoSpecies,
    stored: Option<&StoredChipoProgress>,
    account_verified: bool,
) -> EffectiveChipoProgress {
    let goal = species.reward_goal;
    let max_goal = goal.max(0);
    let is_favorite = stored.map(|s| s.is_favorite).unwrap_or(false);
    let mut breakdown = Vec::new();

    if let Some(s) = stored {
        if let Some(live_rem) = s.live_remaining {
            let caught = goal.saturating_sub(live_rem).clamp(0, max_goal);
            breakdown.push(ProgressBreakdownItem {
                source: ProgressSource::LiveReward,
                label: if account_verified {
                    "实时到账".into()
                } else {
                    "本会话到账 · 待核对".into()
                },
                description: format!("已计 {caught}/{goal} · 剩 {live_rem} 次"),
            });
        }
        if let Some(manual) = s.manual_caught {
            let rem = goal.saturating_sub(manual).clamp(0, max_goal);
            breakdown.push(ProgressBreakdownItem {
                source: ProgressSource::ManualOverride,
                label: "手动修正".into(),
                description: format!("已计 {manual}/{goal} · 剩 {rem} 次"),
            });
        }
        if let Some(scan_st) = s.scan_status {
            let desc = match (scan_st, s.scan_remaining) {
                (StarbondStatus::Undiscovered, _) => {
                    if goal == 0 {
                        "未发现 · 无星结奖励".into()
                    } else {
                        format!("未发现 · 配置 {goal} 次")
                    }
                }
                (StarbondStatus::NoReward, _) => "无星结奖励".into(),
                (StarbondStatus::Completed, _) => format!("已领完 · {goal}/{goal}"),
                (StarbondStatus::Remaining, Some(r)) => {
                    format!(
                        "已计 {}/{goal} · 剩 {r} 次",
                        goal.saturating_sub(r).clamp(0, max_goal)
                    )
                }
                _ => "进度未知".into(),
            };
            breakdown.push(ProgressBreakdownItem {
                source: ProgressSource::CatalogScan,
                label: "图鉴扫描".into(),
                description: desc,
            });
        }
    }

    let (status, remaining, source) = if let Some(s) = stored {
        let live_fresher_than_scan = match (s.live_remaining, s.live_updated_at, s.scan_updated_at)
        {
            (Some(_), Some(lt), Some(st)) => lt >= st,
            (Some(_), _, None) => true,
            _ => false,
        };
        if let Some(live_rem) = s
            .live_remaining
            .filter(|_| goal > 0 && live_fresher_than_scan)
        {
            let rem = live_rem.clamp(0, max_goal);
            let st = if rem == 0 {
                StarbondStatus::Completed
            } else {
                StarbondStatus::Remaining
            };
            (st, Some(rem), ProgressSource::LiveReward)
        } else if let Some(manual) = s.manual_caught.filter(|_| goal > 0) {
            let caught = manual.clamp(0, max_goal);
            let rem = goal.saturating_sub(caught);
            let st = if rem == 0 {
                StarbondStatus::Completed
            } else {
                StarbondStatus::Remaining
            };
            (st, Some(rem), ProgressSource::ManualOverride)
        } else if let Some(scan_st) = s.scan_status {
            (scan_st, s.scan_remaining, ProgressSource::CatalogScan)
        } else if goal == 0 {
            (StarbondStatus::NoReward, None, ProgressSource::StaticConfig)
        } else {
            (StarbondStatus::Unknown, None, ProgressSource::None)
        }
    } else if goal == 0 {
        (StarbondStatus::NoReward, None, ProgressSource::StaticConfig)
    } else {
        (StarbondStatus::Unknown, None, ProgressSource::None)
    };

    let caught = match (status, remaining) {
        (StarbondStatus::Completed, _) if goal > 0 => Some(goal),
        (StarbondStatus::Remaining, Some(r)) if goal > 0 => {
            Some(goal.saturating_sub(r).clamp(0, max_goal))
        }
        _ => None,
    };

    let needs_starbonds = goal > 0
        && matches!(
            status,
            StarbondStatus::Undiscovered | StarbondStatus::Remaining
        );

    EffectiveChipoProgress {
        species_id: species.id.clone(),
        status,
        remaining,
        caught,
        goal,
        source,
        is_favorite,
        account_verified,
        needs_starbonds,
        breakdown,
    }
}

pub fn describe_story_gate(
    species: &ChipoSpecies,
    point: Option<&MapPoint>,
    current_story_title: Option<&str>,
) -> Option<String> {
    if let Some(p) = point {
        if p.chipo_ids.iter().any(|id| id == &species.id) {
            if let Some(ref quest) = p.story_condition {
                return Some(if current_story_title == Some(quest.as_str()) {
                    format!("此点关联当前主线《{quest}》，开放步骤待核对")
                } else {
                    format!("此点关联主线《{quest}》，开放步骤待核对")
                });
            }
        }
    }
    match species.id.as_str() {
        "500537" => Some("丰饶谷地挑战需推进弗利斯主线，具体任务待核对".into()),
        "500364" => Some("融冬湖挑战需推进主线，具体任务待核对".into()),
        _ => None,
    }
}

pub fn is_valid_account_hash(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointCompletionKind {
    Uncompleted,
    Manual,
    Automatic,
    WikiImport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointProgressRecord {
    pub map_id: String,
    pub point_key: String,
    pub status: PointCompletionKind,
    pub ignore_auto_complete: bool,
    pub is_aerial: bool,
    pub custom_label: Option<String>,
    pub custom_x: Option<f64>,
    pub custom_y: Option<f64>,
    pub custom_angle: Option<f64>,
    pub custom_scale: Option<f64>,
    pub custom_template_b64: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub account_hash: String,
    pub alias: Option<String>,
    pub star_level: Option<i32>,
    pub home_level: Option<i32>,
    pub main_story_title: Option<String>,
    pub main_story_objective: Option<String>,
    pub has_story_image: bool,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanRunSummary {
    pub run_id: String,
    pub account_hash: Option<String>,
    pub is_supplement: bool,
    pub is_complete: bool,
    pub confirmed_count: i32,
    pub total_count: i32,
    pub elapsed_ms: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiProgressBackup {
    pub schema_version: String,
    pub source_package_version: String,
    pub maps: HashMap<String, Vec<String>>,
}

pub fn parse_wiki_backup(json_text: &str) -> Result<WikiProgressBackup, DomainError> {
    let trimmed = json_text.trim_start_matches('\u{feff}');
    let backup: WikiProgressBackup = serde_json::from_str(trimmed)
        .map_err(|e| DomainError::InvalidInput(format!("Wiki 进度 JSON 解析失败: {e}")))?;
    if backup.schema_version != "azpr-public-map-progress/1" {
        return Err(DomainError::InvalidVersion(backup.schema_version));
    }
    if backup.source_package_version != PACKAGE_VERSION {
        return Err(DomainError::InvalidVersion(backup.source_package_version));
    }
    Ok(backup)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesktopMode {
    Standalone,
    Overlay,
    SnapDock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackingTelemetry {
    pub connected: bool,
    pub game_status: String,
    pub tracking_active: bool,
    pub is_fresh: bool,
    pub is_loading_screen: bool,
    pub map_id: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub heading: Option<f64>,
    pub mini_scale: Option<f64>,
    pub match_score: Option<f64>,
    pub status_text: String,
    pub active_anchor_name: Option<String>,
    pub active_account_hash: Option<String>,
    pub account_verified: bool,
    #[serde(default)]
    pub client_width: Option<i32>,
    #[serde(default)]
    pub client_height: Option<i32>,
    #[serde(default)]
    pub resolution_tier: Option<ResolutionTier>,
}

impl Default for TrackingTelemetry {
    fn default() -> Self {
        Self {
            connected: false,
            game_status: "等待连接游戏".into(),
            tracking_active: false,
            is_fresh: false,
            is_loading_screen: false,
            map_id: None,
            x: None,
            y: None,
            heading: None,
            mini_scale: None,
            match_score: None,
            status_text: "未开启定位".into(),
            active_anchor_name: None,
            active_account_hash: None,
            account_verified: false,
            client_width: None,
            client_height: None,
            resolution_tier: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_species(goal: i32) -> ChipoSpecies {
        ChipoSpecies {
            id: "500023".into(),
            name: "苗鸡".into(),
            number: "12".into(),
            reward_goal: goal,
            regions: vec!["tc-100000".into()],
            spawn_regions: vec!["tc-100000".into()],
            habitats: vec![],
            portrait: None,
        }
    }

    #[test]
    fn polygon_contains_basic_square() {
        let area = ExplorationArea {
            id: 1,
            name: "测试区".into(),
            outline: vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
        };
        assert!(area.contains(50.0, 50.0));
        assert!(!area.contains(150.0, 50.0));
    }

    #[test]
    fn starbond_arbitration_priorities() {
        let sp = sample_species(5);
        // Live newer than scan wins
        let row = StoredChipoProgress {
            species_id: sp.id.clone(),
            scan_status: Some(StarbondStatus::Remaining),
            scan_remaining: Some(3),
            scan_updated_at: Some(100),
            live_remaining: Some(2),
            live_updated_at: Some(200),
            manual_caught: Some(1),
            is_favorite: true,
        };
        let eff = resolve_effective_progress(&sp, Some(&row), true);
        assert_eq!(eff.source, ProgressSource::LiveReward);
        assert_eq!(eff.remaining, Some(2));
        assert_eq!(eff.caught, Some(3));
        assert!(eff.needs_starbonds);

        // Scan newer than live falls back to manual override if present
        let row2 = StoredChipoProgress {
            scan_updated_at: Some(300),
            ..row.clone()
        };
        let eff2 = resolve_effective_progress(&sp, Some(&row2), true);
        assert_eq!(eff2.source, ProgressSource::ManualOverride);
        assert_eq!(eff2.caught, Some(1));
        assert_eq!(eff2.remaining, Some(4));

        // Without manual override, scan wins
        let row3 = StoredChipoProgress {
            manual_caught: None,
            ..row2
        };
        let eff3 = resolve_effective_progress(&sp, Some(&row3), true);
        assert_eq!(eff3.source, ProgressSource::CatalogScan);
        assert_eq!(eff3.remaining, Some(3));
    }

    #[test]
    fn no_reward_species_never_needs_starbonds() {
        let sp = sample_species(0);
        let eff = resolve_effective_progress(&sp, None, false);
        assert_eq!(eff.status, StarbondStatus::NoReward);
        assert!(!eff.needs_starbonds);
    }

    #[test]
    fn tracking_telemetry_defaults_and_serde_backward_compatibility() {
        let def = TrackingTelemetry::default();
        assert_eq!(def.client_width, None);
        assert_eq!(def.client_height, None);
        assert_eq!(def.resolution_tier, None);

        let legacy_json = r#"{
            "connected": true,
            "gameStatus": "已连接",
            "trackingActive": true,
            "isFresh": true,
            "isLoadingScreen": false,
            "mapId": "tc-100000",
            "x": 100.0,
            "y": 200.0,
            "heading": 45.0,
            "miniScale": 1.0,
            "matchScore": 0.9,
            "statusText": "定位中",
            "activeAnchorName": null,
            "activeAccountHash": null,
            "accountVerified": false
        }"#;
        let parsed: TrackingTelemetry = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.client_width, None);
        assert_eq!(parsed.client_height, None);
        assert_eq!(parsed.resolution_tier, None);

        let populated = TrackingTelemetry {
            client_width: Some(1280),
            client_height: Some(720),
            resolution_tier: Some(ResolutionTier::Compact720),
            ..parsed
        };
        let val = serde_json::to_value(&populated).unwrap();
        assert_eq!(val["clientWidth"], 1280);
        assert_eq!(val["clientHeight"], 720);
        assert_eq!(val["resolutionTier"], "compact720");
    }

    #[test]
    fn resolve_effective_progress_handles_negative_goal_and_extreme_values_without_panic() {
        let neg_sp = sample_species(-5);
        let extreme_row = StoredChipoProgress {
            species_id: neg_sp.id.clone(),
            scan_status: Some(StarbondStatus::Remaining),
            scan_remaining: Some(i32::MIN),
            scan_updated_at: Some(100),
            live_remaining: Some(i32::MIN),
            live_updated_at: Some(200),
            manual_caught: Some(i32::MIN),
            is_favorite: false,
        };
        let eff_neg = resolve_effective_progress(&neg_sp, Some(&extreme_row), true);
        assert_eq!(eff_neg.goal, -5);
        assert!(!eff_neg.needs_starbonds);
        assert_eq!(eff_neg.breakdown.len(), 3);

        let pos_sp = sample_species(5);
        let eff_pos_live = resolve_effective_progress(&pos_sp, Some(&extreme_row), true);
        assert_eq!(eff_pos_live.source, ProgressSource::LiveReward);
        assert_eq!(eff_pos_live.remaining, Some(0));
        assert_eq!(eff_pos_live.caught, Some(5));

        let scan_only = StoredChipoProgress {
            live_remaining: None,
            manual_caught: None,
            ..extreme_row
        };
        let eff_scan = resolve_effective_progress(&pos_sp, Some(&scan_only), true);
        assert_eq!(eff_scan.source, ProgressSource::CatalogScan);
        assert_eq!(eff_scan.caught, Some(5));
    }

    #[test]
    fn units_per_tile_is_finite_and_positive_at_extreme_zooms() {
        assert_eq!(MapDefinition::units_per_tile(7), 256.0);
        assert_eq!(MapDefinition::units_per_tile(4), 2048.0);

        let min_zoom = MapDefinition::units_per_tile(i32::MIN);
        let max_zoom = MapDefinition::units_per_tile(i32::MAX);
        assert!(min_zoom.is_finite() && min_zoom > 0.0);
        assert!(max_zoom.is_finite() && max_zoom > 0.0);
    }
}
