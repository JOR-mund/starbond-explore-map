use starbond_domain::{
    ShinyAlertChannel, ShinyRadarState, ShinySightingEvent, compass_direction_zh,
    estimate_shiny_world_location, map_units_per_meter,
};
use starbond_vision::{MINI_CENTER_X, MINI_CENTER_Y, ShinyVisualHit};

pub const SHINY_CONFIRM_WINDOW_MS: i64 = 1_200;
pub const SHINY_BOTH_CHANNEL_WINDOW_MS: i64 = 2_500;
pub const SHINY_REFRESH_THROTTLE_MS: i64 = 450;
pub const SHINY_UNSEEN_CLEAR_MS: i64 = 8_000;
pub const SHINY_DEPARTURE_CLEAR_METERS: f64 = 140.0;
pub const SHINY_NEW_JUMP_METERS: f64 = 110.0;
pub const SHINY_WORLD3D_ALWAYS_PRECHECK: bool = cfg!(feature = "shiny-world3d-always");

#[derive(Debug, Clone, Copy)]
pub struct ShinyWorldContext {
    pub player_x: f64,
    pub player_y: f64,
    pub mini_scale: f64,
    pub minimap_rotation_rad: f64,
}

#[derive(Debug, Clone)]
struct PendingShiny {
    hits: u32,
    first_seen_ms: i64,
    last_seen_ms: i64,
    map_id: Option<String>,
    last_minimap_ms: Option<i64>,
    last_world3d_ms: Option<i64>,
    minimap_dx: Option<f64>,
    minimap_dy: Option<f64>,
    world_x: Option<f64>,
    world_y: Option<f64>,
    compass_dir: Option<String>,
    distance_meters: Option<i32>,
    world_screen_x: Option<f64>,
    world_screen_y: Option<f64>,
    confidence: f64,
}

#[derive(Debug, Clone)]
struct ActiveShiny {
    event: ShinySightingEvent,
    last_minimap_seen_ms: Option<i64>,
    last_world3d_seen_ms: Option<i64>,
    last_emit_ms: i64,
}

fn compute_channel(
    last_minimap_ms: Option<i64>,
    last_world3d_ms: Option<i64>,
    now_ms: i64,
) -> ShinyAlertChannel {
    let mm_recent = last_minimap_ms
        .is_some_and(|t| now_ms >= t && now_ms.saturating_sub(t) <= SHINY_BOTH_CHANNEL_WINDOW_MS);
    let w3_recent = last_world3d_ms
        .is_some_and(|t| now_ms >= t && now_ms.saturating_sub(t) <= SHINY_BOTH_CHANNEL_WINDOW_MS);
    match (mm_recent, w3_recent) {
        (true, true) => ShinyAlertChannel::Both,
        (true, false) => ShinyAlertChannel::Minimap,
        (false, true) => ShinyAlertChannel::World3d,
        (false, false) => match (last_minimap_ms, last_world3d_ms) {
            (Some(tm), Some(tw)) if tm >= tw => ShinyAlertChannel::Minimap,
            (Some(_), None) => ShinyAlertChannel::Minimap,
            _ => ShinyAlertChannel::World3d,
        },
    }
}

/// Stateful temporal-confirmation, deduplication, and lifecycle manager for the
/// Shiny Chipo Radar (`星彩奇波实时雷达`). Designed to live behind its own leaf
/// `Mutex` on `TrackerEngine` (never nested with `state`, `game`, or `telemetry`).
#[derive(Debug, Clone)]
pub struct ShinyRadarGuard {
    enabled: bool,
    world3d_always_precheck: bool,
    next_seq: u64,
    pending: Option<PendingShiny>,
    active: Option<ActiveShiny>,
    queued_events: Vec<ShinySightingEvent>,
}

impl Default for ShinyRadarGuard {
    fn default() -> Self {
        Self::new(true)
    }
}

impl ShinyRadarGuard {
    pub fn new(enabled: bool) -> Self {
        Self::with_world3d_always_precheck(enabled, SHINY_WORLD3D_ALWAYS_PRECHECK)
    }

    pub fn with_world3d_always_precheck(enabled: bool, always: bool) -> Self {
        Self {
            enabled,
            world3d_always_precheck: always,
            next_seq: 1,
            pending: None,
            active: None,
            queued_events: Vec::new(),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn world3d_always_precheck(&self) -> bool {
        self.world3d_always_precheck
    }

    pub fn set_world3d_always_precheck(&mut self, always: bool) {
        self.world3d_always_precheck = always;
    }

    /// Returns whether the 3D world channel should run on the current tick:
    /// - `on_demand`（省电按需 3D，默认编译变体）：常态 3D 0ms/s、0% CPU、0 MB scratch；需小地图先命中再开启
    ///   3D 融合（比优化后全时 3D 再省 ~23.4ms/s ≈ 2.3% 单核 CPU + 2.5~6.7 MB 复用缓冲，比旧 v3.2.1 省
    ///   ~66.5ms/s ≈ 6.6% 单核 CPU + 42.4 MB/s 堆抖动）。
    /// - `always_3d`（全时 3D 预扫，`--features shiny-world3d-always`）：常态每 160ms 也跑优化后 3D 预扫，
    ///   完整保留「3D 先看到 → 1 帧小地图瞬时确认 `Both`」路径；依托 v3.2.2 零拷贝 ROI / 复用缓冲 / 早退，
    ///   常态约 23.4ms/s（~2.3% 单核 CPU，0 MB/s 堆抖动）。
    pub fn needs_world_3d_assist(&self) -> bool {
        if !self.enabled {
            return false;
        }
        if self.world3d_always_precheck {
            return true;
        }
        self.active.is_some()
            || self
                .pending
                .as_ref()
                .is_some_and(|p| p.last_minimap_ms.is_some())
    }

    pub fn has_pending_or_active(&self) -> bool {
        self.pending.is_some() || self.active.is_some()
    }

    pub fn active_sighting(&self) -> Option<ShinySightingEvent> {
        self.active.as_ref().map(|a| a.event.clone())
    }

    pub fn radar_state(&self) -> ShinyRadarState {
        ShinyRadarState {
            enabled: self.enabled,
            active_sighting: self.active_sighting(),
            world3d_precheck_mode: if self.world3d_always_precheck {
                "always_3d".into()
            } else {
                "on_demand".into()
            },
        }
    }

    pub fn drain_events(&mut self) -> Vec<ShinySightingEvent> {
        std::mem::take(&mut self.queued_events)
    }

    pub fn set_enabled(&mut self, enabled: bool, now_ms: i64) -> Vec<ShinySightingEvent> {
        self.enabled = enabled;
        if !enabled {
            self.pending = None;
            if let Some(active) = self.active.take() {
                let mut cleared = active.event;
                cleared.active = false;
                cleared.is_new_alert = false;
                cleared.last_seen_ms = cleared.last_seen_ms.max(now_ms);
                return vec![cleared];
            }
        }
        Vec::new()
    }

    pub fn set_enabled_queued(&mut self, enabled: bool, now_ms: i64) {
        let events = self.set_enabled(enabled, now_ms);
        self.queued_events.extend(events);
    }

    pub fn clear_active_queued(&mut self, now_ms: i64) {
        self.pending = None;
        if let Some(active) = self.active.take() {
            let mut cleared = active.event;
            cleared.active = false;
            cleared.is_new_alert = false;
            cleared.last_seen_ms = cleared.last_seen_ms.max(now_ms);
            self.queued_events.push(cleared);
        }
    }

    /// Immediately drop stale 3D-only unconfirmed pending state when leaving open-world HUD
    /// (opening menus/dialogs/map/catalog/loading screen), without disturbing an already-confirmed
    /// active sighting.
    pub fn clear_unconfirmed_world3d(&mut self) {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.last_minimap_ms.is_none())
        {
            self.pending = None;
        }
    }

    fn alloc_id(&mut self) -> String {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        format!("shiny-{seq}")
    }

    fn expire_pending_if_needed(&mut self, now_ms: i64, current_map_id: Option<&str>) {
        let expired = self.pending.as_ref().is_some_and(|p| {
            let clock_back = now_ms < p.first_seen_ms;
            let too_old = now_ms.saturating_sub(p.first_seen_ms) > SHINY_CONFIRM_WINDOW_MS;
            let map_changed = match (p.map_id.as_deref(), current_map_id) {
                (Some(pm), Some(cm)) => pm != cm,
                _ => false,
            };
            clock_back || too_old || map_changed
        });
        if expired {
            self.pending = None;
        }
    }

    fn check_clear_active(
        &mut self,
        now_ms: i64,
        current_map_id: Option<&str>,
        player_pos: Option<(f64, f64)>,
    ) -> Option<ShinySightingEvent> {
        let should_clear = {
            let active = self.active.as_ref()?;
            let map_changed = match (active.event.map_id.as_deref(), current_map_id) {
                (Some(am), Some(cm)) => am != cm,
                _ => false,
            };
            let unseen_timeout = (now_ms >= active.event.last_seen_ms
                && now_ms.saturating_sub(active.event.last_seen_ms) >= SHINY_UNSEEN_CLEAR_MS)
                || active.event.last_seen_ms.saturating_sub(now_ms) >= SHINY_UNSEEN_CLEAR_MS;
            let departed = if let (Some(wx), Some(wy), Some((px, py))) =
                (active.event.world_x, active.event.world_y, player_pos)
            {
                let upm =
                    map_units_per_meter(current_map_id.or(active.event.map_id.as_deref()));
                let dist_m = (wx - px).hypot(wy - py) / upm;
                dist_m.is_finite() && dist_m > SHINY_DEPARTURE_CLEAR_METERS
            } else {
                false
            };
            map_changed || unseen_timeout || departed
        };

        if should_clear {
            let active = self.active.take()?;
            let mut cleared = active.event;
            cleared.active = false;
            cleared.is_new_alert = false;
            Some(cleared)
        } else {
            None
        }
    }

    pub fn tick_idle(
        &mut self,
        now_ms: i64,
        current_map_id: Option<&str>,
        player_pos: Option<(f64, f64)>,
    ) -> Vec<ShinySightingEvent> {
        if !self.enabled {
            return Vec::new();
        }
        self.expire_pending_if_needed(now_ms, current_map_id);
        self.check_clear_active(now_ms, current_map_id, player_pos)
            .into_iter()
            .collect()
    }

    pub fn tick_idle_queued(
        &mut self,
        now_ms: i64,
        current_map_id: Option<&str>,
        player_pos: Option<(f64, f64)>,
    ) {
        let events = self.tick_idle(now_ms, current_map_id, player_pos);
        self.queued_events.extend(events);
    }

    pub fn observe_minimap(
        &mut self,
        hit: ShinyVisualHit,
        map_id: Option<&str>,
        world_ctx: Option<ShinyWorldContext>,
        now_ms: i64,
    ) -> Vec<ShinySightingEvent> {
        if !self.enabled {
            return Vec::new();
        }

        let minimap_dx = hit.x - MINI_CENTER_X;
        let minimap_dy = hit.y - MINI_CENTER_Y;
        let player_pos = world_ctx.map(|c| (c.player_x, c.player_y));
        let est = world_ctx.and_then(|ctx| {
            estimate_shiny_world_location(
                ctx.player_x,
                ctx.player_y,
                ctx.mini_scale,
                ctx.minimap_rotation_rad,
                minimap_dx,
                minimap_dy,
                map_id,
            )
        });
        let (world_x, world_y, distance_meters, compass_dir) = match est {
            Some((wx, wy, dm, dir)) => (Some(wx), Some(wy), Some(dm), Some(dir.to_string())),
            None => (
                None,
                None,
                None,
                Some(compass_direction_zh(minimap_dx, minimap_dy).to_string()),
            ),
        };

        let mut out = Vec::new();
        if let Some(cleared) = self.check_clear_active(now_ms, map_id, player_pos) {
            out.push(cleared);
        }

        // Check for a far jump (> 110m) to a different shiny while an old sighting is active
        let far_jump = self.active.as_ref().is_some_and(|active| {
            if let (Some(awx), Some(awy), Some(nwx), Some(nwy)) =
                (active.event.world_x, active.event.world_y, world_x, world_y)
            {
                let upm = map_units_per_meter(map_id.or(active.event.map_id.as_deref()));
                let dist_m = (nwx - awx).hypot(nwy - awy) / upm;
                dist_m.is_finite() && dist_m > SHINY_NEW_JUMP_METERS
            } else {
                false
            }
        });

        if far_jump {
            if let Some(old) = self.active.take() {
                let mut cleared = old.event;
                cleared.active = false;
                cleared.is_new_alert = false;
                out.push(cleared);
            }
            self.pending = None;
            let id = self.alloc_id();
            let ev = ShinySightingEvent {
                id,
                active: true,
                is_new_alert: true,
                channel: ShinyAlertChannel::Minimap,
                confidence: hit.confidence,
                map_id: map_id.map(str::to_string),
                world_x,
                world_y,
                minimap_dx: Some(minimap_dx),
                minimap_dy: Some(minimap_dy),
                compass_dir,
                distance_meters,
                world_screen_x: None,
                world_screen_y: None,
                detected_at_ms: now_ms,
                last_seen_ms: now_ms,
            };
            let mut stored = ev.clone();
            stored.is_new_alert = false;
            self.active = Some(ActiveShiny {
                event: stored,
                last_minimap_seen_ms: Some(now_ms),
                last_world3d_seen_ms: None,
                last_emit_ms: now_ms,
            });
            out.push(ev);
            return out;
        }

        if let Some(active) = self.active.as_mut() {
            let gained_world = active.event.world_x.is_none() && world_x.is_some();
            let prev_channel = active.event.channel;
            active.last_minimap_seen_ms = Some(now_ms);
            active.event.channel =
                compute_channel(active.last_minimap_seen_ms, active.last_world3d_seen_ms, now_ms);
            active.event.confidence = hit.confidence;
            if let Some(mid) = map_id {
                active.event.map_id = Some(mid.to_string());
            }
            active.event.minimap_dx = Some(minimap_dx);
            active.event.minimap_dy = Some(minimap_dy);
            if world_x.is_some() {
                active.event.world_x = world_x;
                active.event.world_y = world_y;
                active.event.distance_meters = distance_meters;
                active.event.compass_dir = compass_dir;
            } else if active.event.compass_dir.is_none() {
                active.event.compass_dir = compass_dir;
            }
            active.event.last_seen_ms = now_ms;

            let upgraded_to_both = prev_channel != ShinyAlertChannel::Both
                && active.event.channel == ShinyAlertChannel::Both;
            let throttle_due = now_ms < active.last_emit_ms
                || now_ms.saturating_sub(active.last_emit_ms) >= SHINY_REFRESH_THROTTLE_MS;
            if gained_world || upgraded_to_both || throttle_due {
                active.last_emit_ms = now_ms;
                let mut update = active.event.clone();
                update.active = true;
                update.is_new_alert = false;
                out.push(update);
            }
            return out;
        }

        // Accumulate temporal confirmation inside pending window
        self.expire_pending_if_needed(now_ms, map_id);
        let p = self.pending.get_or_insert_with(|| PendingShiny {
            hits: 0,
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            map_id: map_id.map(str::to_string),
            last_minimap_ms: None,
            last_world3d_ms: None,
            minimap_dx: None,
            minimap_dy: None,
            world_x: None,
            world_y: None,
            compass_dir: None,
            distance_meters: None,
            world_screen_x: None,
            world_screen_y: None,
            confidence: 0.0,
        });
        p.hits = p.hits.saturating_add(1);
        p.last_seen_ms = now_ms;
        p.last_minimap_ms = Some(now_ms);
        if let Some(mid) = map_id {
            p.map_id = Some(mid.to_string());
        }
        p.minimap_dx = Some(minimap_dx);
        p.minimap_dy = Some(minimap_dy);
        if world_x.is_some() {
            p.world_x = world_x;
            p.world_y = world_y;
            p.distance_meters = distance_meters;
            p.compass_dir = compass_dir;
        } else if p.compass_dir.is_none() {
            p.compass_dir = compass_dir;
        }
        p.confidence = p.confidence.max(hit.confidence);

        if p.hits >= 2 {
            let confirmed = self.pending.take().unwrap();
            let id = self.alloc_id();
            let channel =
                compute_channel(confirmed.last_minimap_ms, confirmed.last_world3d_ms, now_ms);
            let ev = ShinySightingEvent {
                id,
                active: true,
                is_new_alert: true,
                channel,
                confidence: confirmed.confidence,
                map_id: confirmed.map_id,
                world_x: confirmed.world_x,
                world_y: confirmed.world_y,
                minimap_dx: confirmed.minimap_dx,
                minimap_dy: confirmed.minimap_dy,
                compass_dir: confirmed.compass_dir,
                distance_meters: confirmed.distance_meters,
                world_screen_x: confirmed.world_screen_x,
                world_screen_y: confirmed.world_screen_y,
                detected_at_ms: confirmed.first_seen_ms,
                last_seen_ms: confirmed.last_seen_ms,
            };
            let mut stored = ev.clone();
            stored.is_new_alert = false;
            self.active = Some(ActiveShiny {
                event: stored,
                last_minimap_seen_ms: confirmed.last_minimap_ms,
                last_world3d_seen_ms: confirmed.last_world3d_ms,
                last_emit_ms: now_ms,
            });
            out.push(ev);
        }

        out
    }

    pub fn observe_minimap_queued(
        &mut self,
        hit: ShinyVisualHit,
        map_id: Option<&str>,
        world_ctx: Option<ShinyWorldContext>,
        now_ms: i64,
    ) {
        let events = self.observe_minimap(hit, map_id, world_ctx, now_ms);
        self.queued_events.extend(events);
    }

    pub fn observe_world_3d(
        &mut self,
        hit: ShinyVisualHit,
        map_id: Option<&str>,
        player_pos: Option<(f64, f64)>,
        now_ms: i64,
    ) -> Vec<ShinySightingEvent> {
        if !self.enabled {
            return Vec::new();
        }

        let mut out = Vec::new();
        if let Some(cleared) = self.check_clear_active(now_ms, map_id, player_pos) {
            out.push(cleared);
        }

        if let Some(active) = self.active.as_mut() {
            let prev_channel = active.event.channel;
            active.last_world3d_seen_ms = Some(now_ms);
            active.event.channel =
                compute_channel(active.last_minimap_seen_ms, active.last_world3d_seen_ms, now_ms);
            active.event.world_screen_x = Some(hit.x);
            active.event.world_screen_y = Some(hit.y);
            let mm_recent = active.last_minimap_seen_ms.is_some_and(|t| {
                now_ms >= t && now_ms.saturating_sub(t) <= SHINY_BOTH_CHANNEL_WINDOW_MS
            });
            active.event.confidence = if mm_recent {
                active.event.confidence.max(hit.confidence)
            } else {
                hit.confidence
            };
            if active.event.map_id.is_none() {
                active.event.map_id = map_id.map(str::to_string);
            }
            if let (Some(wx), Some(wy), Some((px, py))) =
                (active.event.world_x, active.event.world_y, player_pos)
            {
                let dx = wx - px;
                let dy = wy - py;
                let upm = map_units_per_meter(map_id.or(active.event.map_id.as_deref()));
                active.event.distance_meters =
                    Some((dx.hypot(dy) / upm).round().clamp(0.0, i32::MAX as f64) as i32);
                active.event.compass_dir = Some(compass_direction_zh(dx, dy).to_string());
            }
            active.event.last_seen_ms = now_ms;

            let upgraded_to_both = prev_channel != ShinyAlertChannel::Both
                && active.event.channel == ShinyAlertChannel::Both;
            let throttle_due = now_ms < active.last_emit_ms
                || now_ms.saturating_sub(active.last_emit_ms) >= SHINY_REFRESH_THROTTLE_MS;
            if upgraded_to_both || throttle_due {
                active.last_emit_ms = now_ms;
                let mut update = active.event.clone();
                update.active = true;
                update.is_new_alert = false;
                out.push(update);
            }
            return out;
        }

        // Accumulate temporal confirmation inside pending window.
        // Standalone 3D hits never promote to an uncorroborated `无坐标` alert on their own:
        // they either corroborate a recent minimap hit (immediately confirming as `Both`)
        // or maintain a sliding 1-hit pre-trigger waiting for a minimap hit within 1200ms.
        self.expire_pending_if_needed(now_ms, map_id);
        let p = self.pending.get_or_insert_with(|| PendingShiny {
            hits: 0,
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            map_id: map_id.map(str::to_string),
            last_minimap_ms: None,
            last_world3d_ms: None,
            minimap_dx: None,
            minimap_dy: None,
            world_x: None,
            world_y: None,
            compass_dir: None,
            distance_meters: None,
            world_screen_x: None,
            world_screen_y: None,
            confidence: 0.0,
        });
        if p.last_minimap_ms.is_none() {
            p.hits = 1;
            p.first_seen_ms = now_ms;
            p.last_seen_ms = now_ms;
            p.last_world3d_ms = Some(now_ms);
            if let Some(mid) = map_id {
                p.map_id = Some(mid.to_string());
            }
            p.world_screen_x = Some(hit.x);
            p.world_screen_y = Some(hit.y);
            p.confidence = hit.confidence;
            return out;
        }

        p.hits = p.hits.saturating_add(1);
        p.last_seen_ms = now_ms;
        p.last_world3d_ms = Some(now_ms);
        if p.map_id.is_none() {
            p.map_id = map_id.map(str::to_string);
        }
        p.world_screen_x = Some(hit.x);
        p.world_screen_y = Some(hit.y);
        p.confidence = p.confidence.max(hit.confidence);

        if p.hits >= 2 {
            let confirmed = self.pending.take().unwrap();
            let id = self.alloc_id();
            let channel =
                compute_channel(confirmed.last_minimap_ms, confirmed.last_world3d_ms, now_ms);
            let ev = ShinySightingEvent {
                id,
                active: true,
                is_new_alert: true,
                channel,
                confidence: confirmed.confidence,
                map_id: confirmed.map_id,
                world_x: confirmed.world_x,
                world_y: confirmed.world_y,
                minimap_dx: confirmed.minimap_dx,
                minimap_dy: confirmed.minimap_dy,
                compass_dir: confirmed.compass_dir,
                distance_meters: confirmed.distance_meters,
                world_screen_x: confirmed.world_screen_x,
                world_screen_y: confirmed.world_screen_y,
                detected_at_ms: confirmed.first_seen_ms,
                last_seen_ms: confirmed.last_seen_ms,
            };
            let mut stored = ev.clone();
            stored.is_new_alert = false;
            self.active = Some(ActiveShiny {
                event: stored,
                last_minimap_seen_ms: confirmed.last_minimap_ms,
                last_world3d_seen_ms: confirmed.last_world3d_ms,
                last_emit_ms: now_ms,
            });
            out.push(ev);
        }

        out
    }

    pub fn observe_world_3d_queued(
        &mut self,
        hit: ShinyVisualHit,
        map_id: Option<&str>,
        player_pos: Option<(f64, f64)>,
        now_ms: i64,
    ) {
        let events = self.observe_world_3d(hit, map_id, player_pos, now_ms);
        self.queued_events.extend(events);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mm_hit(x: f64, y: f64, conf: f64) -> ShinyVisualHit {
        ShinyVisualHit {
            x,
            y,
            score: 50.0,
            confidence: conf,
        }
    }

    fn w3_hit(x: f64, y: f64, conf: f64) -> ShinyVisualHit {
        ShinyVisualHit {
            x,
            y,
            score: 48.0,
            confidence: conf,
        }
    }

    fn ctx(px: f64, py: f64) -> ShinyWorldContext {
        ShinyWorldContext {
            player_x: px,
            player_y: py,
            mini_scale: 2.0,
            minimap_rotation_rad: 0.0,
        }
    }

    #[test]
    fn single_hit_glitch_is_rejected_and_expires_after_confirm_window() {
        let mut guard = ShinyRadarGuard::new(true);
        let ev1 = guard.observe_minimap(
            mm_hit(122.5, 62.5, 0.8),
            Some("tc-100000"),
            Some(ctx(4000.0, 5000.0)),
            1000,
        );
        assert!(ev1.is_empty());
        assert!(guard.active_sighting().is_none());

        // Second isolated glitch 1500ms later (> 1200ms confirm window) must NOT confirm!
        let ev2 = guard.observe_minimap(
            mm_hit(122.5, 62.5, 0.8),
            Some("tc-100000"),
            Some(ctx(4000.0, 5000.0)),
            2500,
        );
        assert!(ev2.is_empty());
        assert!(guard.active_sighting().is_none());
    }

    #[test]
    fn two_hit_confirmation_emits_new_alert_once_and_throttles_updates() {
        let mut guard = ShinyRadarGuard::new(true);
        let c = Some(ctx(4000.0, 5000.0));

        assert!(guard
            .observe_minimap(mm_hit(122.5, 62.5, 0.78), Some("tc-100000"), c, 1000)
            .is_empty());

        // Hit 2 within 1200ms -> confirms and emits is_new_alert = true ONCE
        let evs = guard.observe_minimap(mm_hit(122.5, 62.5, 0.85), Some("tc-100000"), c, 1090);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].id, "shiny-1");
        assert!(evs[0].active);
        assert!(evs[0].is_new_alert);
        assert_eq!(evs[0].channel, ShinyAlertChannel::Minimap);
        assert_eq!(evs[0].compass_dir.as_deref(), Some("东北"));
        assert!((evs[0].world_x.unwrap() - 4060.0).abs() < 1e-6);
        assert!((evs[0].world_y.unwrap() - 4940.0).abs() < 1e-6);

        // Sustained hits within 450ms throttle window do NOT spam IPC
        assert!(guard
            .observe_minimap(mm_hit(121.5, 63.5, 0.86), Some("tc-100000"), c, 1180)
            .is_empty());
        assert!(guard
            .observe_minimap(mm_hit(121.5, 63.5, 0.86), Some("tc-100000"), c, 1450)
            .is_empty());

        // After >= 450ms -> emits position refresh with is_new_alert = false
        let refresh =
            guard.observe_minimap(mm_hit(120.5, 64.5, 0.87), Some("tc-100000"), c, 1550);
        assert_eq!(refresh.len(), 1);
        assert_eq!(refresh[0].id, "shiny-1");
        assert!(refresh[0].active);
        assert!(!refresh[0].is_new_alert);
    }

    #[test]
    fn merges_minimap_and_world3d_into_both_channel() {
        let mut guard = ShinyRadarGuard::new(true);
        let c = Some(ctx(4000.0, 5000.0));

        // Cross-channel confirmation: 1 minimap hit + 1 3D hit within 1200ms -> confirmed as Both!
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.82), Some("tc-100000"), c, 1000)
            .is_empty());
        let evs = guard.observe_world_3d(
            w3_hit(0.71, 0.36, 0.90),
            Some("tc-100000"),
            Some((4000.0, 5000.0)),
            1160,
        );
        assert_eq!(evs.len(), 1);
        assert!(evs[0].active && evs[0].is_new_alert);
        assert_eq!(evs[0].channel, ShinyAlertChannel::Both);
        assert!(evs[0].world_x.is_some());
        assert_eq!(evs[0].world_screen_x, Some(0.71));
        assert_eq!(evs[0].world_screen_y, Some(0.36));
    }

    #[test]
    fn eight_second_absence_clears_and_rearms_for_next_shiny() {
        let mut guard = ShinyRadarGuard::new(true);
        let c = Some(ctx(4000.0, 5000.0));

        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 1000);
        let confirmed =
            guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 1090);
        assert_eq!(confirmed[0].id, "shiny-1");

        // At 7999ms unseen -> still active
        assert!(guard
            .tick_idle(9089, Some("tc-100000"), Some((4000.0, 5000.0)))
            .is_empty());
        assert!(guard.active_sighting().is_some());

        // At 8000ms unseen -> cleared!
        let cleared = guard.tick_idle(9090, Some("tc-100000"), Some((4000.0, 5000.0)));
        assert_eq!(cleared.len(), 1);
        assert_eq!(cleared[0].id, "shiny-1");
        assert!(!cleared[0].active);
        assert!(!cleared[0].is_new_alert);
        assert!(guard.active_sighting().is_none());

        // Re-armed for next shiny -> gets new id "shiny-2" with is_new_alert = true
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 10_000)
            .is_empty());
        let next = guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 10_090);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].id, "shiny-2");
        assert!(next[0].active && next[0].is_new_alert);
    }

    #[test]
    fn map_switch_departure_far_jump_and_disable_clear_cleanly() {
        // 1. Map switch clears active sighting
        let mut guard = ShinyRadarGuard::new(true);
        let c = Some(ctx(4000.0, 5000.0));
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 1000);
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 1090);
        let switched = guard.tick_idle(1500, Some("tc-101000"), Some((4000.0, 5000.0)));
        assert_eq!(switched.len(), 1);
        assert!(!switched[0].active);
        assert!(guard.active_sighting().is_none());

        // 2. Player moving > 140m clears active sighting (tc-100000: 140m * 3.900952 = 546.1 units)
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 2000);
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 2090);
        // Active shiny at (4040, 4960). Move player 600 units away (~154m > 140m)
        let departed = guard.tick_idle(2500, Some("tc-100000"), Some((4640.0, 4960.0)));
        assert_eq!(departed.len(), 1);
        assert!(!departed[0].active);
        assert!(guard.active_sighting().is_none());

        // 3. Teleport jump > 110m (but <= 140m player departure) closes old & immediately alerts new
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 3000);
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.8), Some("tc-100000"), c, 3090);
        // Old shiny at (4040, 4960). Player teleports 125m east (488 units -> x=4488, <= 140m),
        // sees another shiny further east at minimap_dx=+20 (+40 units -> x=4528, 488 units = 125m > 110m!)
        let jumped = guard.observe_minimap(
            mm_hit(112.5, 72.5, 0.85),
            Some("tc-100000"),
            Some(ctx(4488.0, 5000.0)),
            3200,
        );
        assert_eq!(jumped.len(), 2);
        assert!(!jumped[0].active);
        assert!(jumped[1].active && jumped[1].is_new_alert);
        assert_ne!(jumped[0].id, jumped[1].id);

        // 4. Disabling immediately clears active sighting and suppresses subsequent hits
        let disabled = guard.set_enabled(false, 3500);
        assert_eq!(disabled.len(), 1);
        assert!(!disabled[0].active);
        assert!(guard.active_sighting().is_none());
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.9), Some("tc-100000"), c, 3600)
            .is_empty());
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.9), Some("tc-100000"), c, 3690)
            .is_empty());
    }

    #[test]
    fn standalone_world3d_hits_never_fire_without_minimap_but_immediately_confirm_when_minimap_arrives()
    {
        let mut guard = ShinyRadarGuard::new(true);
        let c = Some(ctx(4000.0, 5000.0));

        // 5 consecutive standalone 3D hits (even spanning 1600ms > 1200ms) MUST NEVER emit a `无坐标` alert!
        for i in 0..5 {
            let t = 1000 + i * 400;
            let evs = guard.observe_world_3d(
                w3_hit(0.62, 0.41, 0.88),
                Some("tc-100000"),
                Some((4000.0, 5000.0)),
                t,
            );
            assert!(
                evs.is_empty(),
                "standalone 3D hit #{i} must never create an uncorroborated alert"
            );
            assert!(guard.active_sighting().is_none());
        }

        // First minimap hit within 1200ms of the latest sliding 3D hit (t=2600 -> 2850) immediately
        // promotes to `Both` with exact world coordinates and screen position!
        let confirmed =
            guard.observe_minimap(mm_hit(122.5, 62.5, 0.84), Some("tc-100000"), c, 2850);
        assert_eq!(confirmed.len(), 1);
        assert!(confirmed[0].active && confirmed[0].is_new_alert);
        assert_eq!(confirmed[0].channel, ShinyAlertChannel::Both);
        assert!((confirmed[0].world_x.unwrap() - 4060.0).abs() < 1e-6);
        assert!((confirmed[0].world_y.unwrap() - 4940.0).abs() < 1e-6);
        assert_eq!(confirmed[0].world_screen_x, Some(0.62));
        assert_eq!(confirmed[0].world_screen_y, Some(0.41));
        assert_eq!(confirmed[0].compass_dir.as_deref(), Some("东北"));
    }

    #[test]
    fn clear_unconfirmed_world3d_and_active_world3d_upgrade_keepalive() {
        let mut guard = ShinyRadarGuard::new(true);
        let c = Some(ctx(4000.0, 5000.0));

        // 1. Stale 3D pending is immediately dropped when leaving open-world HUD
        assert!(guard
            .observe_world_3d(
                w3_hit(0.55, 0.42, 0.85),
                Some("tc-100000"),
                Some((4000.0, 5000.0)),
                1000,
            )
            .is_empty());
        guard.clear_unconfirmed_world3d();
        // A single minimap hit right after clearing must NOT promote immediately (hits=1)
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.82), Some("tc-100000"), c, 1100)
            .is_empty());
        // Second minimap hit confirms as Minimap
        let evs = guard.observe_minimap(mm_hit(112.5, 72.5, 0.84), Some("tc-100000"), c, 1190);
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].channel, ShinyAlertChannel::Minimap);

        // 2. clear_unconfirmed_world3d does NOT disturb an already-active sighting
        guard.clear_unconfirmed_world3d();
        assert!(guard.active_sighting().is_some());

        // 3. Subsequent 3D hit upgrades active sighting to Both and keeps it alive past 8s minimap silence
        let up = guard.observe_world_3d(
            w3_hit(0.68, 0.38, 0.91),
            Some("tc-100000"),
            Some((4000.0, 5000.0)),
            1300,
        );
        assert_eq!(up.len(), 1);
        assert!(up[0].active && !up[0].is_new_alert);
        assert_eq!(up[0].channel, ShinyAlertChannel::Both);
        assert_eq!(up[0].world_screen_x, Some(0.68));
        assert_eq!(up[0].world_screen_y, Some(0.38));

        // Bridge a golden flash pulse with 3D keepalive at t=5500 and t=10000 (>8s after minimap t=1190)
        let keep1 = guard.observe_world_3d(
            w3_hit(0.66, 0.39, 0.89),
            Some("tc-100000"),
            Some((4010.0, 4990.0)),
            5500,
        );
        assert_eq!(keep1.len(), 1);
        assert!(keep1[0].active);
        assert!(keep1[0].world_x.is_some());
        assert!(guard
            .tick_idle(9999, Some("tc-100000"), Some((4010.0, 4990.0)))
            .is_empty());
        assert!(guard.active_sighting().is_some());
    }

    #[test]
    fn needs_world_3d_assist_gates_on_minimap_pending_and_active_lifecycle() {
        let mut guard = ShinyRadarGuard::with_world3d_always_precheck(true, false);
        let c = Some(ctx(4000.0, 5000.0));
        assert!(!guard.world3d_always_precheck());
        assert_eq!(guard.radar_state().world3d_precheck_mode, "on_demand");

        // 1. Idle: false
        assert!(!guard.needs_world_3d_assist());
        assert!(!guard.has_pending_or_active());

        // 2. Disabled: always false even if minimap hits arrive (in both on_demand and always_3d)
        let mut disabled = ShinyRadarGuard::with_world3d_always_precheck(false, false);
        assert!(!disabled.needs_world_3d_assist());
        assert!(disabled
            .observe_minimap(mm_hit(112.5, 72.5, 0.85), Some("tc-100000"), c, 1000)
            .is_empty());
        assert!(!disabled.needs_world_3d_assist());
        let disabled_always = ShinyRadarGuard::with_world3d_always_precheck(false, true);
        assert!(!disabled_always.needs_world_3d_assist());
        assert_eq!(
            disabled_always.radar_state().world3d_precheck_mode,
            "always_3d"
        );

        // 3. Standalone 3D pending (without minimap hit): still false
        assert!(guard
            .observe_world_3d(
                w3_hit(0.60, 0.40, 0.88),
                Some("tc-100000"),
                Some((4000.0, 5000.0)),
                1000,
            )
            .is_empty());
        assert!(!guard.needs_world_3d_assist());
        guard.clear_unconfirmed_world3d();
        assert!(!guard.has_pending_or_active());

        // 4. After 1 minimap hit (pending): true!
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.82), Some("tc-100000"), c, 2000)
            .is_empty());
        assert!(guard.needs_world_3d_assist());

        // 5. Pending expires after SHINY_CONFIRM_WINDOW_MS (1200ms): returns to false!
        assert!(guard
            .tick_idle(3201, Some("tc-100000"), Some((4000.0, 5000.0)))
            .is_empty());
        assert!(!guard.needs_world_3d_assist());

        // 6. Minimap pending -> 3D hit confirms active (Both): stays true while active!
        assert!(guard
            .observe_minimap(mm_hit(112.5, 72.5, 0.82), Some("tc-100000"), c, 4000)
            .is_empty());
        assert!(guard.needs_world_3d_assist());
        let confirmed = guard.observe_world_3d(
            w3_hit(0.70, 0.35, 0.90),
            Some("tc-100000"),
            Some((4000.0, 5000.0)),
            4160,
        );
        assert_eq!(confirmed.len(), 1);
        assert_eq!(confirmed[0].channel, ShinyAlertChannel::Both);
        assert!(guard.needs_world_3d_assist());

        // 7. Clears on 8s unseen timeout -> returns to false!
        let cleared = guard.tick_idle(12_160, Some("tc-100000"), Some((4000.0, 5000.0)));
        assert_eq!(cleared.len(), 1);
        assert!(!cleared[0].active);
        assert!(!guard.needs_world_3d_assist());

        // 8. Active sighting cleared via disable -> returns to false!
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.82), Some("tc-100000"), c, 13_000);
        guard.observe_minimap(mm_hit(112.5, 72.5, 0.85), Some("tc-100000"), c, 13_090);
        assert!(guard.needs_world_3d_assist());
        let _ = guard.set_enabled(false, 13_200);
        assert!(!guard.needs_world_3d_assist());
    }

    #[test]
    fn always_3d_precheck_mode_supports_3d_first_instant_both_and_compile_default_matches_feature() {
        // Compile-time default from `ShinyRadarGuard::new(true)` must match feature flag
        let default_guard = ShinyRadarGuard::new(true);
        assert_eq!(
            default_guard.world3d_always_precheck(),
            SHINY_WORLD3D_ALWAYS_PRECHECK
        );
        assert_eq!(
            default_guard.radar_state().world3d_precheck_mode,
            if SHINY_WORLD3D_ALWAYS_PRECHECK {
                "always_3d"
            } else {
                "on_demand"
            }
        );

        // Explicit always_3d mode: idle needs_world_3d_assist is true
        let mut guard = ShinyRadarGuard::with_world3d_always_precheck(true, true);
        let c = Some(ctx(4000.0, 5000.0));
        assert!(guard.world3d_always_precheck());
        assert_eq!(guard.radar_state().world3d_precheck_mode, "always_3d");
        assert!(guard.needs_world_3d_assist());

        // 3D sees shiny first -> arms sliding pending (no premature uncorroborated alert)
        assert!(guard
            .observe_world_3d(
                w3_hit(0.66, 0.39, 0.89),
                Some("tc-100000"),
                Some((4000.0, 5000.0)),
                1000,
            )
            .is_empty());
        assert!(guard.active_sighting().is_none());
        assert!(guard.needs_world_3d_assist());

        // First minimap hit within 1200ms immediately confirms as `Both` in 1 frame!
        let confirmed =
            guard.observe_minimap(mm_hit(122.5, 62.5, 0.84), Some("tc-100000"), c, 1180);
        assert_eq!(confirmed.len(), 1);
        assert!(confirmed[0].active && confirmed[0].is_new_alert);
        assert_eq!(confirmed[0].channel, ShinyAlertChannel::Both);
        assert!((confirmed[0].world_x.unwrap() - 4060.0).abs() < 1e-6);
        assert!((confirmed[0].world_y.unwrap() - 4940.0).abs() < 1e-6);
        assert_eq!(confirmed[0].world_screen_x, Some(0.66));
        assert_eq!(confirmed[0].world_screen_y, Some(0.39));

        // Disabling stops 3D assist even in always_3d mode; re-enabling resumes it
        let _ = guard.set_enabled(false, 1300);
        assert!(!guard.needs_world_3d_assist());
        let _ = guard.set_enabled(true, 1400);
        assert!(guard.needs_world_3d_assist());

        // Switching mode dynamically to on_demand disables idle 3D assist
        guard.set_world3d_always_precheck(false);
        assert!(!guard.world3d_always_precheck());
        assert_eq!(guard.radar_state().world3d_precheck_mode, "on_demand");
        assert!(!guard.needs_world_3d_assist());
    }
}
