use image::{DynamicImage, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use starbond_domain::{CaptureMatchProfile, ResolutionTier, WikiFeature};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod shiny_radar;
pub use shiny_radar::*;

pub const MINI_SIZE: usize = 186;
pub const MINI_CENTER_X: f64 = 92.5;
pub const MINI_CENTER_Y: f64 = 92.5;
pub const INNER_VIEW_RADIUS: f64 = 28.0;
pub const OUTER_VIEW_RADIUS: f64 = 63.0;
pub const DIRECT_ABSENT_INNER_RADIUS: f64 = 18.0;
pub const DIRECT_ABSENT_RADIUS: f64 = 50.0;
pub const ASTRAXIOM_DIRECT_ABSENT_INNER_RADIUS: f64 = 13.0;
pub const ASTRAXIOM_DIRECT_ABSENT_RADIUS: f64 = 26.0;
pub const ASTRAXIOM_RADIUS: f64 = 33.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

impl Point2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn dist(self, other: Self) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

pub const MINI_CENTER: Point2 = Point2::new(MINI_CENTER_X, MINI_CENTER_Y);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Landmark {
    pub from: Point2,
    pub to: Point2,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Similarity {
    pub a: f64,
    pub b: f64,
    pub x: f64,
    pub y: f64,
}

impl Similarity {
    pub const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        x: 0.0,
        y: 0.0,
    };

    pub fn scale(self) -> f64 {
        (self.a * self.a + self.b * self.b).sqrt()
    }

    pub fn angle(self) -> f64 {
        self.b.atan2(self.a)
    }

    pub fn map_heading(self, heading: Option<f64>) -> Option<f64> {
        heading.map(|h| wrap_pi(h + self.angle()))
    }

    pub fn apply(self, p: Point2) -> Point2 {
        Point2::new(
            self.a * p.x - self.b * p.y + self.x,
            self.b * p.x + self.a * p.y + self.y,
        )
    }

    pub fn unapply(self, p: Point2) -> Point2 {
        let dx = p.x - self.x;
        let dy = p.y - self.y;
        let denom = self.a * self.a + self.b * self.b;
        if !(denom > 1e-12 && denom.is_finite()) {
            return Point2::new(f64::NAN, f64::NAN);
        }
        Point2::new(
            (self.a * dx + self.b * dy) / denom,
            (self.a * dy - self.b * dx) / denom,
        )
    }

    pub fn after(self, inner: Self) -> Self {
        Self {
            a: self.a * inner.a - self.b * inner.b,
            b: self.b * inner.a + self.a * inner.b,
            x: self.a * inner.x - self.b * inner.y + self.x,
            y: self.b * inner.x + self.a * inner.y + self.y,
        }
    }

    pub fn at(scale: f64, angle: f64, source: Point2, target: Point2) -> Self {
        let a = scale * angle.cos();
        let b = scale * angle.sin();
        Self {
            a,
            b,
            x: target.x - a * source.x + b * source.y,
            y: target.y - b * source.x - a * source.y,
        }
    }

    pub fn fit(pairs: &[Landmark]) -> Option<Self> {
        if pairs.is_empty() {
            return None;
        }
        let n = pairs.len() as f64;
        let sx = pairs.iter().map(|p| p.from.x).sum::<f64>() / n;
        let sy = pairs.iter().map(|p| p.from.y).sum::<f64>() / n;
        let tx = pairs.iter().map(|p| p.to.x).sum::<f64>() / n;
        let ty = pairs.iter().map(|p| p.to.y).sum::<f64>() / n;

        let mut along = 0.0;
        let mut across = 0.0;
        let mut norm = 0.0;
        for pair in pairs {
            let dx = pair.from.x - sx;
            let dy = pair.from.y - sy;
            let ex = pair.to.x - tx;
            let ey = pair.to.y - ty;
            along += dx * ex + dy * ey;
            across += dx * ey - dy * ex;
            norm += dx * dx + dy * dy;
        }
        if !(norm > 0.0 && norm.is_finite()) {
            return None;
        }
        let a = along / norm;
        let b = across / norm;
        let x = tx - a * sx + b * sy;
        let y = ty - b * sx - a * sy;
        if !a.is_finite() || !b.is_finite() || !x.is_finite() || !y.is_finite() {
            return None;
        }
        Some(Self { a, b, x, y })
    }
}

pub fn wrap_pi(angle: f64) -> f64 {
    if !angle.is_finite() {
        return f64::NAN;
    }
    let mut a = (angle + PI) % (2.0 * PI);
    if a < 0.0 {
        a += 2.0 * PI;
    }
    a - PI
}

pub fn inside_mini(p: Point2, radius: f64) -> bool {
    p.dist(MINI_CENTER) < radius
}

pub fn inside_map(p: Point2, width: i32, height: i32) -> bool {
    p.x >= 0.0 && p.y >= 0.0 && p.x < width as f64 && p.y < height as f64
}

pub fn try_fit_calibration(
    pairs: &[Landmark],
    map_width: i32,
    map_height: i32,
) -> Result<(Similarity, f64), String> {
    if pairs.len() < 2 {
        return Err("请先标记至少两对共同的固定地标。".into());
    }
    if pairs
        .iter()
        .any(|p| !inside_mini(p.from, 78.0) || !inside_map(p.to, map_width, map_height))
    {
        return Err("地标需位于小地图内圈和地图范围内。".into());
    }
    for i in 0..pairs.len() {
        for j in 0..i {
            if pairs[i].from.dist(pairs[j].from) < 23.0 || pairs[i].to.dist(pairs[j].to) < 12.0 {
                return Err("地标间距不足，请选相距更远的两个固定地标。".into());
            }
        }
    }
    let candidate = Similarity::fit(pairs).ok_or_else(|| "地标重合，无法计算变换。".to_string())?;
    let scale = candidate.scale();
    if !(0.25..=18.0).contains(&scale)
        || !inside_map(candidate.apply(MINI_CENTER), map_width, map_height)
    {
        return Err("地标不一致，请核对地图、地标顺序和位置。".into());
    }
    let mut max_err = 0.0_f64;
    for p in pairs {
        let err = candidate.apply(p.from).dist(p.to) / scale;
        if err > 5.0 {
            return Err("地标误差过大，请核对位置是否对应同一地标。".into());
        }
        max_err = max_err.max(err);
    }
    Ok((candidate, max_err))
}

#[inline]
pub fn fnv_hash(hash: u64, value: u32) -> u64 {
    (hash ^ (value as u64)).wrapping_mul(1099511628211)
}

#[inline]
pub fn correlation(n: usize, sum_x: f64, sum_y: f64, sq_x: f64, sq_y: f64, dot: f64) -> f64 {
    if n < 2 {
        return -1.0;
    }
    let nf = n as f64;
    let px = sq_x - sum_x * sum_x / nf;
    let py = sq_y - sum_y * sum_y / nf;
    if !(px >= nf * 12.0 && py >= nf * 12.0) {
        return -1.0;
    }
    let corr = (dot - sum_x * sum_y / nf) / (px * py).sqrt();
    if corr.is_finite() { corr } else { -1.0 }
}

pub fn rgb_to_gray(rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgb.len() / 3);
    for px in rgb.chunks_exact(3) {
        let r = px[0] as u32;
        let g = px[1] as u32;
        let b = px[2] as u32;
        out.push(((77 * r + 150 * g + 29 * b + 128) >> 8) as u8);
    }
    out
}

pub fn rgb_to_terrain_contrast(rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgb.len() / 3);
    for px in rgb.chunks_exact(3) {
        let r = px[0] as i32;
        let b = px[2] as i32;
        out.push((128 + 2 * (r - b)).clamp(0, 255) as u8);
    }
    out
}

pub fn has_terrain(gray: &[u8], size: usize) -> (bool, u64) {
    has_terrain_with_profile(
        gray,
        size,
        CaptureMatchProfile::for_tier(ResolutionTier::Standard1080),
    )
}

pub fn has_terrain_with_profile(
    gray: &[u8],
    size: usize,
    profile: CaptureMatchProfile,
) -> (bool, u64) {
    let mut count = 0usize;
    let mut sum = 0u64;
    let mut square = 0u64;
    let mut gradients = 0u64;
    let mut hash = 14695981039346656037u64;
    if size < MINI_SIZE || size.checked_mul(size).is_none_or(|n| gray.len() < n) {
        return (false, hash);
    }
    let border = (size - MINI_SIZE) / 2 + 24;
    let center = (size as f64 - 1.0) / 2.0;

    let mut y = border;
    while y < size - border {
        let mut x = border;
        while x < size - border {
            let dx = x as f64 - center;
            let dy = y as f64 - center;
            let r2 = dx * dx + dy * dy;
            if (18.0 * 18.0..=69.0 * 69.0).contains(&r2) {
                let idx = y * size + x;
                let v = gray[idx] as i32;
                hash = fnv_hash(
                    hash,
                    (gray[idx] as u32)
                        | ((gray[idx + 1] as u32) << 8)
                        | ((gray[idx + size] as u32) << 16),
                );
                count += 1;
                sum += v as u64;
                square += (v * v) as u64;
                gradients += (v - gray[idx + 2] as i32).unsigned_abs() as u64
                    + (v - gray[idx + size * 2] as i32).unsigned_abs() as u64;
            }
            x += 2;
        }
        y += 2;
    }
    if count == 0 {
        return (false, hash);
    }
    let mean = sum as f64 / count as f64;
    let variance = square as f64 / count as f64 - mean * mean;
    let usable = mean > 9.0
        && mean < 247.0
        && variance > profile.terrain_variance_floor
        && gradients > (count as u64) * profile.terrain_gradient_mult;
    (usable, hash)
}

#[derive(Clone)]
pub struct MiniFrame {
    /// RGB24 bytes, 186 * 186 * 3
    pub rgb: Vec<u8>,
    pub gray: Vec<u8>,
    pub terrain_contrast: Vec<u8>,
    pub icon_brightness: Vec<u8>,
    pub tick_ms: i64,
    pub capture_geometry: i32,
    pub image_hash: u64,
    pub mini_hash: u64,
    pub usable: bool,
    pub ring_found: bool,
    pub loading_screen: bool,
    pub player_heading: Option<f64>,
    pub resolution_tier: ResolutionTier,
}

impl MiniFrame {
    pub fn from_rgb(rgb: Vec<u8>, tick_ms: i64, loading_screen: bool, capture_geometry: i32) -> Self {
        Self::from_rgb_with_profile(
            rgb,
            tick_ms,
            loading_screen,
            capture_geometry,
            true,
            ResolutionTier::Standard1080,
        )
    }

    pub fn from_rgb_with_ring(
        rgb: Vec<u8>,
        tick_ms: i64,
        loading_screen: bool,
        capture_geometry: i32,
        ring_found: bool,
    ) -> Self {
        Self::from_rgb_with_profile(
            rgb,
            tick_ms,
            loading_screen,
            capture_geometry,
            ring_found,
            ResolutionTier::Standard1080,
        )
    }

    pub fn from_rgb_with_profile(
        rgb: Vec<u8>,
        tick_ms: i64,
        loading_screen: bool,
        capture_geometry: i32,
        ring_found: bool,
        resolution_tier: ResolutionTier,
    ) -> Self {
        if rgb.len() != MINI_SIZE * MINI_SIZE * 3 {
            return Self {
                rgb: Vec::new(),
                gray: Vec::new(),
                terrain_contrast: Vec::new(),
                icon_brightness: Vec::new(),
                tick_ms,
                capture_geometry,
                image_hash: 14695981039346656037u64,
                mini_hash: 14695981039346656037u64,
                usable: false,
                ring_found: false,
                loading_screen,
                player_heading: None,
                resolution_tier,
            };
        }
        let gray = rgb_to_gray(&rgb);
        let terrain_contrast = rgb_to_terrain_contrast(&rgb);
        let mut icon_brightness = Vec::with_capacity(MINI_SIZE * MINI_SIZE);
        let mut image_hash = 14695981039346656037u64;
        for px in rgb.chunks_exact(3) {
            let (r, g, b) = (px[0], px[1], px[2]);
            icon_brightness.push(r.min(g).min(b));
            image_hash = fnv_hash(
                image_hash,
                (b as u32) | ((g as u32) << 8) | ((r as u32) << 16),
            );
        }
        let profile = CaptureMatchProfile::for_tier(resolution_tier);
        let (terrain_ok, mini_hash) = has_terrain_with_profile(&gray, MINI_SIZE, profile);
        let usable = terrain_ok && !loading_screen;
        let player_heading = if usable && ring_found {
            measure_player_heading(&rgb)
        } else {
            None
        };
        Self {
            rgb,
            gray,
            terrain_contrast,
            icon_brightness,
            tick_ms,
            capture_geometry,
            image_hash,
            mini_hash,
            usable,
            ring_found,
            loading_screen,
            player_heading,
            resolution_tier,
        }
    }
}

/// Measure golden player triangle arrow heading in radians (0 = right, PI/2 = down).
pub fn measure_player_heading(rgb: &[u8]) -> Option<f64> {
    if rgb.len() < MINI_SIZE * MINI_SIZE * 3 {
        return None;
    }
    const RADIUS: i32 = 14;
    const SIDE: usize = (2 * RADIUS + 1) as usize;
    let left = MINI_CENTER_X as i32 - RADIUS;
    let top = MINI_CENTER_Y as i32 - RADIUS;
    let cx = MINI_CENTER_X - left as f64;
    let cy = MINI_CENTER_Y - top as f64;

    let mut gold = vec![false; SIDE * SIDE];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let dx = x as f64 - cx;
            let dy = y as f64 - cy;
            if dx * dx + dy * dy > (RADIUS * RADIUS) as f64 {
                continue;
            }
            let idx = ((top + y as i32) as usize * MINI_SIZE + (left + x as i32) as usize) * 3;
            let (r, g, b) = (rgb[idx] as i32, rgb[idx + 1] as i32, rgb[idx + 2] as i32);
            gold[y * SIDE + x] = r >= 185 && g >= 125 && r - g >= 7 && g - b >= 31 && r - b >= 50;
        }
    }

    let mut queue = Vec::with_capacity(SIDE * SIDE);
    let mut best_count = 0usize;
    let mut result = None;

    for seed in 0..gold.len() {
        if !gold[seed] {
            continue;
        }
        gold[seed] = false;
        queue.clear();
        queue.push(seed);
        let mut min_x = SIDE;
        let mut max_x = 0usize;
        let mut min_y = SIDE;
        let mut max_y = 0usize;
        let mut nearest = f64::INFINITY;
        let mut sum_x = 0.0;
        let mut sum_y = 0.0;

        let mut scan = 0;
        while scan < queue.len() {
            let cur = queue[scan];
            scan += 1;
            let x = cur % SIDE;
            let y = cur / SIDE;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            let dx = x as f64 - cx;
            let dy = y as f64 - cy;
            sum_x += dx;
            sum_y += dy;
            nearest = nearest.min(dx * dx + dy * dy);

            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(SIDE - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(SIDE - 1);
            for ny in y0..=y1 {
                for nx in x0..=x1 {
                    let nb = ny * SIDE + nx;
                    if gold[nb] {
                        gold[nb] = false;
                        queue.push(nb);
                    }
                }
            }
        }

        let count = queue.len();
        let w = max_x - min_x + 1;
        let h = max_y - min_y + 1;
        if count <= best_count
            || !(25..=115).contains(&count)
            || nearest > 10.0
            || w.min(h) < 5
            || w.max(h) > 22
        {
            continue;
        }

        let mean_x = sum_x / count as f64;
        let mean_y = sum_y / count as f64;
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for &p in &queue {
            let dx = (p % SIDE) as f64 - cx - mean_x;
            let dy = (p / SIDE) as f64 - cy - mean_y;
            xx += dx * dx;
            xy += dx * dy;
            yy += dy * dy;
        }
        let spread = ((xx - yy).powi(2) + 4.0 * xy * xy).sqrt();
        if xx + yy + spread < 1.22 * (xx + yy - spread) {
            continue;
        }
        let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
        let axis_x = angle.cos();
        let axis_y = angle.sin();
        let (mut front, mut back, mut left_e, mut right_e) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for &p in &queue {
            let dx = (p % SIDE) as f64 - cx - mean_x;
            let dy = (p / SIDE) as f64 - cy - mean_y;
            let proj = dx * axis_x + dy * axis_y;
            front = front.max(proj);
            back = back.max(-proj);
            let lat = dy * axis_x - dx * axis_y;
            left_e = left_e.min(lat);
            right_e = right_e.max(lat);
        }
        if (front - back).abs() < 0.75 || front.max(back) < 5.0 {
            continue;
        }
        if count as f64 > 0.80 * (front + back + 1.0) * (right_e - left_e + 1.0) {
            continue;
        }
        let side_of_tip = if front >= back { 1.0 } else { -1.0 };
        let tip_threshold = front.max(back) - 1.05;
        let (mut tip_x, mut tip_y) = (0.0, 0.0);
        for &p in &queue {
            let dx = (p % SIDE) as f64 - cx;
            let dy = (p / SIDE) as f64 - cy;
            if side_of_tip * ((dx - mean_x) * axis_x + (dy - mean_y) * axis_y) >= tip_threshold {
                tip_x += dx;
                tip_y += dy;
            }
        }
        best_count = count;
        result = Some(tip_y.atan2(tip_x));
    }
    result
}

// ---------- Frame-to-frame motion tracker ----------

pub fn match_frame_motion(previous: &MiniFrame, next: &MiniFrame) -> Option<Similarity> {
    match_frame_motion_locked(previous, next, true)
}

/// Frame-to-frame minimap motion estimator.
/// Prefers terrain-contrast channel (immune to the translucent white view-cone sweep)
/// with subpixel parabolic refinement, and optionally locks translation-only when
/// the minimap is north-up to prevent cumulative angular drift.
pub fn match_frame_motion_locked(
    previous: &MiniFrame,
    next: &MiniFrame,
    allow_rotation: bool,
) -> Option<Similarity> {
    let min_px = MINI_SIZE * MINI_SIZE;
    if !previous.usable
        || !next.usable
        || previous.terrain_contrast.len() < min_px
        || next.terrain_contrast.len() < min_px
        || previous.gray.len() < min_px
        || next.gray.len() < min_px
        || previous.icon_brightness.len() < min_px
    {
        return None;
    }
    if previous.mini_hash == next.mini_hash {
        return Some(Similarity::IDENTITY);
    }
    let min_patch_var = CaptureMatchProfile::for_tier(previous.resolution_tier).flow_patch_variance;
    match_frame_channel(
        &previous.terrain_contrast,
        &next.terrain_contrast,
        previous,
        17,
        allow_rotation,
        min_patch_var,
    )
    .or_else(|| {
        match_frame_channel(
            &previous.terrain_contrast,
            &next.terrain_contrast,
            previous,
            13,
            allow_rotation,
            min_patch_var,
        )
    })
    .or_else(|| {
        match_frame_channel(
            &previous.gray,
            &next.gray,
            previous,
            17,
            allow_rotation,
            min_patch_var,
        )
    })
    .or_else(|| {
        match_frame_channel(
            &previous.gray,
            &next.gray,
            previous,
            13,
            allow_rotation,
            min_patch_var,
        )
    })
}

fn patch_offsets() -> [isize; 49] {
    let mut offsets = [0isize; 49];
    let coords = [-6isize, -4, -2, 0, 2, 4, 6];
    let mut i = 0;
    for &dy in &coords {
        for &dx in &coords {
            offsets[i] = dy * (MINI_SIZE as isize) + dx;
            i += 1;
        }
    }
    offsets
}

fn match_frame_channel(
    prev_ch: &[u8],
    next_ch: &[u8],
    previous: &MiniFrame,
    step: usize,
    allow_rotation: bool,
    min_patch_var: f64,
) -> Option<Similarity> {
    let offsets = patch_offsets();
    let mut matches = Vec::new();
    let mut y = 31usize;
    while y < 160 {
        let mut x = 31usize;
        while x < 160 {
            let pt = Point2::new(x as f64, y as f64);
            if inside_mini(pt, 65.0) && !inside_mini(pt, 23.0) {
                if let Some(at) = find_block(
                    prev_ch,
                    next_ch,
                    &previous.icon_brightness,
                    x,
                    y,
                    &offsets,
                    min_patch_var,
                ) {
                    matches.push(Landmark { from: at, to: pt });
                }
            }
            x += step;
        }
        y += step;
    }
    consensus_motion(&matches, allow_rotation)
}

fn find_block(
    earlier: &[u8],
    current: &[u8],
    earlier_brightness: &[u8],
    origin_x: usize,
    origin_y: usize,
    offsets: &[isize; 49],
    min_patch_var: f64,
) -> Option<Point2> {
    const SEARCH: isize = 24;
    const PATCH_R: usize = 6;
    let start = (origin_y * MINI_SIZE + origin_x) as isize;
    let mut patch = [0u8; 49];
    let mut sum = 0i32;
    let mut sq = 0i32;
    let mut bright = 0usize;
    for i in 0..49 {
        let idx = (start + offsets[i]) as usize;
        if earlier_brightness[idx] >= 185 {
            bright += 1;
        }
        let v = earlier[idx];
        patch[i] = v;
        let vi = v as i32;
        sum += vi;
        sq += vi * vi;
    }
    // Reject patches dominated by white overlay icons or low-texture terrain
    if bright > 5 || (sq as f64) - (sum as f64).powi(2) / 49.0 < 49.0 * min_patch_var {
        return None;
    }

    let mut best_x = origin_x as isize;
    let mut best_y = origin_y as isize;
    let mut best = -0.99_f64;
    let mut rival = -0.99_f64;

    let mut y = origin_y as isize - SEARCH;
    while y <= origin_y as isize + SEARCH {
        let mut x = origin_x as isize - SEARCH;
        while x <= origin_x as isize + SEARCH {
            let cand = Point2::new(x as f64, y as f64);
            if inside_mini(cand, 72.0) && !inside_mini(cand, 21.0) {
                let score = compare_patch(&patch, sum, sq, current, y * MINI_SIZE as isize + x, offsets);
                if score > best {
                    if (x - best_x).abs() + (y - best_y).abs() >= 7 {
                        rival = best;
                    }
                    best = score;
                    best_x = x;
                    best_y = y;
                } else if (x - best_x).abs() + (y - best_y).abs() >= 7 && score > rival {
                    rival = score;
                }
            }
            x += 2;
        }
        y += 2;
    }

    let (cx, cy) = (best_x, best_y);
    for ry in (cy - 1)..=(cy + 1) {
        for rx in (cx - 1)..=(cx + 1) {
            if rx < PATCH_R as isize
                || ry < PATCH_R as isize
                || rx >= (MINI_SIZE - PATCH_R) as isize
                || ry >= (MINI_SIZE - PATCH_R) as isize
            {
                continue;
            }
            if !inside_mini(Point2::new(rx as f64, ry as f64), 73.0) {
                continue;
            }
            let score = compare_patch(&patch, sum, sq, current, ry * MINI_SIZE as isize + rx, offsets);
            if score > best {
                best = score;
                best_x = rx;
                best_y = ry;
            }
        }
    }
    if best >= 0.84 && best - rival >= 0.044 {
        // Parabolic subpixel refinement along X and Y to eliminate +/-0.5px per-frame quantization drift
        let mut sx = best_x as f64;
        let mut sy = best_y as f64;
        let in_bounds = |px: isize, py: isize| {
            px >= PATCH_R as isize
                && py >= PATCH_R as isize
                && px < (MINI_SIZE - PATCH_R) as isize
                && py < (MINI_SIZE - PATCH_R) as isize
        };
        if in_bounds(best_x - 1, best_y) && in_bounds(best_x + 1, best_y) {
            let sl = compare_patch(&patch, sum, sq, current, best_y * MINI_SIZE as isize + (best_x - 1), offsets);
            let sr = compare_patch(&patch, sum, sq, current, best_y * MINI_SIZE as isize + (best_x + 1), offsets);
            let denom = sl - 2.0 * best + sr;
            if denom < -1e-6 {
                sx += (0.5 * (sl - sr) / denom).clamp(-0.5, 0.5);
            }
        }
        if in_bounds(best_x, best_y - 1) && in_bounds(best_x, best_y + 1) {
            let su = compare_patch(&patch, sum, sq, current, (best_y - 1) * MINI_SIZE as isize + best_x, offsets);
            let sd = compare_patch(&patch, sum, sq, current, (best_y + 1) * MINI_SIZE as isize + best_x, offsets);
            let denom = su - 2.0 * best + sd;
            if denom < -1e-6 {
                sy += (0.5 * (su - sd) / denom).clamp(-0.5, 0.5);
            }
        }
        Some(Point2::new(sx, sy))
    } else {
        None
    }
}

#[inline]
fn compare_patch(
    patch: &[u8; 49],
    sum: i32,
    sq: i32,
    target: &[u8],
    start: isize,
    offsets: &[isize; 49],
) -> f64 {
    let (mut sy, mut sqy, mut dot) = (0i32, 0i32, 0i32);
    for i in 0..49 {
        let v = target[(start + offsets[i]) as usize] as i32;
        sy += v;
        sqy += v * v;
        dot += (patch[i] as i32) * v;
    }
    correlation(49, sum as f64, sy as f64, sq as f64, sqy as f64, dot as f64)
}

fn consensus_motion(matches: &[Landmark], allow_rotation: bool) -> Option<Similarity> {
    if matches.len() < 8 {
        return None;
    }
    if !allow_rotation {
        // Pure-translation RANSAC for north-up minimaps: immune to rotational random-walk drift
        let mut max_count = 0usize;
        let mut best_dx = 0.0_f64;
        let mut best_dy = 0.0_f64;
        for m in matches {
            let dx = m.to.x - m.from.x;
            let dy = m.to.y - m.from.y;
            if dx.hypot(dy) > 26.0 {
                continue;
            }
            let cnt = matches
                .iter()
                .filter(|p| ((p.from.x + dx) - p.to.x).hypot((p.from.y + dy) - p.to.y) <= 1.65)
                .count();
            if cnt > max_count {
                max_count = cnt;
                best_dx = dx;
                best_dy = dy;
            }
        }
        if (max_count as f64) < (8.0_f64).max(matches.len() as f64 * 0.66) {
            return None;
        }
        let inliers: Vec<Landmark> = matches
            .iter()
            .copied()
            .filter(|p| ((p.from.x + best_dx) - p.to.x).hypot((p.from.y + best_dy) - p.to.y) <= 1.65)
            .collect();
        let min_x = inliers.iter().map(|p| p.from.x).fold(f64::INFINITY, f64::min);
        let max_x = inliers.iter().map(|p| p.from.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = inliers.iter().map(|p| p.from.y).fold(f64::INFINITY, f64::min);
        let max_y = inliers.iter().map(|p| p.from.y).fold(f64::NEG_INFINITY, f64::max);
        if max_x - min_x < 48.0 || max_y - min_y < 48.0 {
            return None;
        }
        let n = inliers.len() as f64;
        let mean_dx = inliers.iter().map(|p| p.to.x - p.from.x).sum::<f64>() / n;
        let mean_dy = inliers.iter().map(|p| p.to.y - p.from.y).sum::<f64>() / n;
        if mean_dx.hypot(mean_dy) > 26.0 {
            return None;
        }
        return Some(Similarity::at(
            1.0,
            0.0,
            MINI_CENTER,
            Point2::new(MINI_CENTER.x + mean_dx, MINI_CENTER.y + mean_dy),
        ));
    }

    let mut max_count = 0usize;
    let mut best = Similarity::IDENTITY;
    for i in 0..matches.len() {
        for j in 0..i {
            if matches[i].from.dist(matches[j].from) < 25.0 {
                continue;
            }
            let Some(model) = Similarity::fit(&[matches[i], matches[j]]) else {
                continue;
            };
            let s = model.scale();
            if !(0.95..=1.05).contains(&s) || model.angle().abs() > 0.24 {
                continue;
            }
            let cnt = matches
                .iter()
                .filter(|p| model.apply(p.from).dist(p.to) <= 1.7)
                .count();
            if cnt > max_count {
                max_count = cnt;
                best = model;
            }
        }
    }
    if (max_count as f64) < (8.0_f64).max(matches.len() as f64 * 0.66) {
        return None;
    }
    let inliers: Vec<Landmark> = matches
        .iter()
        .copied()
        .filter(|p| best.apply(p.from).dist(p.to) <= 1.7)
        .collect();
    let min_x = inliers.iter().map(|p| p.from.x).fold(f64::INFINITY, f64::min);
    let max_x = inliers.iter().map(|p| p.from.x).fold(f64::NEG_INFINITY, f64::max);
    let min_y = inliers.iter().map(|p| p.from.y).fold(f64::INFINITY, f64::min);
    let max_y = inliers.iter().map(|p| p.from.y).fold(f64::NEG_INFINITY, f64::max);
    if max_x - min_x < 48.0 || max_y - min_y < 48.0 {
        return None;
    }
    let fit = Similarity::fit(&inliers)?;
    let center = fit.apply(MINI_CENTER);
    let s = fit.scale();
    if !(0.972..=1.028).contains(&s) || center.dist(MINI_CENTER) > 26.0 {
        return None;
    }
    Some(Similarity::at(1.0, fit.angle(), MINI_CENTER, center))
}

// ---------- Pyramid Raster & Multi-threaded Absolute Matcher ----------

#[derive(Clone)]
pub struct GrayRaster {
    pub width: usize,
    pub height: usize,
    pub world_per_pixel: f64,
    pub gray: Vec<u8>,
    pub terrain: Option<Box<GrayRaster>>,
    fine: Option<Box<GrayRaster>>,
    coarse: Option<Box<GrayRaster>>,
}

impl GrayRaster {
    fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            world_per_pixel: 0.0,
            gray: Vec::new(),
            terrain: None,
            fine: None,
            coarse: None,
        }
    }

    pub fn from_rgb(width: usize, height: usize, world_per_pixel: f64, rgb: &[u8]) -> Self {
        let Some(expected) = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(3))
            .filter(|&n| rgb.len() >= n)
        else {
            return Self::empty();
        };
        if width < 2 || height < 2 || !world_per_pixel.is_finite() || world_per_pixel <= 0.0 {
            return Self::empty();
        }
        let rgb = &rgb[..expected];

        let mut terrain = Self {
            width,
            height,
            world_per_pixel,
            gray: rgb_to_terrain_contrast(rgb),
            terrain: None,
            fine: None,
            coarse: None,
        };
        terrain.populate_pyramid();

        let mut base = Self {
            width,
            height,
            world_per_pixel,
            gray: rgb_to_gray(rgb),
            terrain: Some(Box::new(terrain)),
            fine: None,
            coarse: None,
        };
        base.populate_pyramid();
        base
    }

    fn populate_pyramid(&mut self) {
        if self.width < 2
            || self.height < 2
            || self
                .width
                .checked_mul(self.height)
                .is_none_or(|n| self.gray.len() < n)
        {
            return;
        }
        let fine_factor = (self.width / 1080).max(1);
        if fine_factor > 1 && self.width / fine_factor >= 2 && self.height / fine_factor >= 2 {
            self.fine = Some(Box::new(self.reduce(fine_factor)));
        }
        let coarse_factor = (self.width / 480).max(1);
        if coarse_factor > 1 && self.width / coarse_factor >= 2 && self.height / coarse_factor >= 2
        {
            self.coarse = Some(Box::new(self.reduce(coarse_factor)));
        }
    }

    #[inline]
    pub fn fine_view(&self) -> &GrayRaster {
        self.fine.as_deref().unwrap_or(self)
    }

    #[inline]
    pub fn coarse_view(&self) -> &GrayRaster {
        self.coarse.as_deref().unwrap_or(self)
    }

    pub fn reduce(&self, factor: usize) -> Self {
        if factor <= 1 {
            return Self {
                width: self.width,
                height: self.height,
                world_per_pixel: self.world_per_pixel,
                gray: self.gray.clone(),
                terrain: None,
                fine: None,
                coarse: None,
            };
        }
        if self
            .width
            .checked_mul(self.height)
            .is_none_or(|n| self.gray.len() < n)
        {
            return Self::empty();
        }
        let w = self.width / factor;
        let h = self.height / factor;
        if w == 0 || h == 0 {
            return Self::empty();
        }
        let mut out = vec![0u8; w * h];
        let area = (factor as u64) * (factor as u64);
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0u64;
                for dy in 0..factor {
                    let row = (y * factor + dy) * self.width + x * factor;
                    for dx in 0..factor {
                        sum += self.gray[row + dx] as u64;
                    }
                }
                out[y * w + x] = (sum / area) as u8;
            }
        }
        Self {
            width: w,
            height: h,
            world_per_pixel: self.world_per_pixel * factor as f64,
            gray: out,
            terrain: None,
            fine: None,
            coarse: None,
        }
    }

    #[inline]
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        if self.width < 2
            || self.height < 2
            || self
                .width
                .checked_mul(self.height)
                .is_none_or(|n| self.gray.len() < n)
            || !x.is_finite()
            || !y.is_finite()
            || x < 0.0
            || y < 0.0
        {
            return 0.0;
        }
        let left = x as usize;
        let top = y as usize;
        if left + 1 >= self.width || top + 1 >= self.height {
            return 0.0;
        }
        let fx = x - left as f64;
        let fy = y - top as f64;
        let i = top * self.width + left;
        let top_v = self.gray[i] as f64 * (1.0 - fx) + self.gray[i + 1] as f64 * fx;
        let bot_v =
            self.gray[i + self.width] as f64 * (1.0 - fx) + self.gray[i + self.width + 1] as f64 * fx;
        top_v * (1.0 - fy) + bot_v * fy
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AbsoluteMatch {
    pub transform: Similarity,
    pub score: f64,
    pub margin: f64,
}

#[derive(Clone, Copy)]
struct SamplePt {
    x: f64,
    y: f64,
    gray: f64,
    quadrant: usize,
}

#[derive(Clone, Copy, Default)]
struct Candidate {
    x: f64,
    y: f64,
    scale: f64,
    angle: f64,
    score: f64,
}

const CROSS_CHANNEL_FLOOR: f64 = 0.50;
const NORTH_ONLY: &[f64] = &[0.0];
const NEAR_NORTH: &[f64] = &[-0.20, 0.0, 0.20];
const SCALES: &[f64] = &[1.31, 1.58, 1.90, 2.273, 2.72, 3.26, 3.91, 4.69];
/// Open-world 8192×8192 maps (`wpp >= 4.0`) never render at 1.31×; excluding noise tiny scales
/// prevents false coarse peaks from evicting true matches and cuts full-map scan time by >10x.
const LARGE_MAP_FAST_SCALES: &[f64] = &[1.90, 2.273, 2.72, 3.26];

fn full_circle_angles() -> Vec<f64> {
    (0..24).map(|i| i as f64 * PI / 12.0).collect()
}

fn fast_scales_for(reference: &GrayRaster, preferred_scale: Option<f64>) -> Vec<f64> {
    if let Some(pref) = preferred_scale.filter(|s| (0.8..=6.0).contains(s)) {
        let mut list = vec![pref];
        // Also add nearest standard scales around preferred to accommodate zoom changes
        let mut sorted: Vec<f64> = SCALES.to_vec();
        sorted.sort_by(|a, b| (a - pref).abs().total_cmp(&(b - pref).abs()));
        for s in sorted.into_iter().take(2) {
            if (s / pref - 1.0).abs() > 0.06 {
                list.push(s);
            }
        }
        return list;
    }
    if reference.world_per_pixel >= 4.0 {
        LARGE_MAP_FAST_SCALES.to_vec()
    } else {
        SCALES.to_vec()
    }
}

pub fn find_absolute(
    frame: &MiniFrame,
    reference: &GrayRaster,
    anchor: Option<Point2>,
    radius: f64,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    find_absolute_with_hint(frame, reference, anchor, radius, None, cancel)
}

/// Stage-1 north-up (`angle = 0`) fast absolute matcher (~10-35ms full-map, ~0.5ms local).
/// Allows cross-region auto-switching to sweep all maps north-up first before falling back
/// to 360° rotating-minimap stages.
pub fn find_absolute_north_fast(
    frame: &MiniFrame,
    reference: &GrayRaster,
    anchor: Option<Point2>,
    radius: f64,
    preferred_scale: Option<f64>,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    if !frame.usable || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let overlay = blue_overlay_mask(frame);
    let overlay_ref = overlay.as_deref();
    let fast_scales = fast_scales_for(reference, preferred_scale);
    let contrast = &frame.terrain_contrast;

    if let Some(ref terrain_ref) = reference.terrain {
        if let Some(hit) = find_channel_pass(
            frame,
            terrain_ref,
            contrast,
            Some(reference),
            anchor,
            radius,
            NORTH_ONLY,
            &fast_scales,
            true,
            cancel,
            overlay_ref,
        ) {
            return Some(hit);
        }
    }
    if let Some(hit) = find_channel_pass(
        frame,
        reference,
        &frame.gray,
        None,
        anchor,
        radius,
        NORTH_ONLY,
        &fast_scales,
        true,
        cancel,
        overlay_ref,
    ) {
        if let Some(ref terrain_ref) = reference.terrain {
            if hit.score >= 0.86 || terrain_supports(frame, terrain_ref, contrast, overlay_ref, hit.transform) {
                return Some(hit);
            }
        } else {
            return Some(hit);
        }
    }
    None
}

/// Multi-stage fast absolute minimap matcher.
/// Stage 1: North-up (`angle = 0`) terrain-contrast (immune to white view cone, with blue overlay
///          mask when present) over prioritized scales -> typically completes in 10-35ms full-map.
/// Stage 2: Near-north wide-scale fallback.
/// Stage 3: Full 360° rotation fallback for players using rotating minimap mode.
pub fn find_absolute_with_hint(
    frame: &MiniFrame,
    reference: &GrayRaster,
    anchor: Option<Point2>,
    radius: f64,
    preferred_scale: Option<f64>,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    if !frame.usable || cancel.load(Ordering::Relaxed) {
        return None;
    }
    if let Some(hit) = find_absolute_north_fast(frame, reference, anchor, radius, preferred_scale, cancel) {
        return Some(hit);
    }
    find_absolute_rotated_with_hint(frame, reference, anchor, radius, preferred_scale, cancel)
}

/// Stages 2 & 3 wide-scale / rotating-minimap absolute matcher.
/// Skips Stage-1 north-up fast scan (`find_absolute_north_fast`) so callers that already ran
/// Stage 1 on the same map never repeat the already-failed north-up pass.
pub fn find_absolute_rotated_with_hint(
    frame: &MiniFrame,
    reference: &GrayRaster,
    anchor: Option<Point2>,
    radius: f64,
    _preferred_scale: Option<f64>,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    if !frame.usable || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let overlay = blue_overlay_mask(frame);
    let overlay_ref = overlay.as_deref();
    let contrast = &frame.terrain_contrast;
    const LARGE_MAP_WIDE_SCALES: &[f64] = &[1.70, 1.95, 2.273, 2.65, 3.10, 3.65];
    let wide_scales: &[f64] = if reference.world_per_pixel >= 4.0 {
        LARGE_MAP_WIDE_SCALES
    } else {
        SCALES
    };

    // ---- Stage 2: Near-north wide-scale fallback ----
    if let Some(ref terrain_ref) = reference.terrain {
        if let Some(hit) = find_channel_pass(
            frame,
            terrain_ref,
            contrast,
            Some(reference),
            anchor,
            radius,
            NEAR_NORTH,
            wide_scales,
            false,
            cancel,
            overlay_ref,
        ) {
            return Some(hit);
        }
    }
    let near_gray = find_channel_pass(
        frame,
        reference,
        &frame.gray,
        None,
        anchor,
        radius,
        NEAR_NORTH,
        wide_scales,
        false,
        cancel,
        overlay_ref,
    );
    if let Some(hit) = near_gray {
        if let Some(ref terrain_ref) = reference.terrain {
            if hit.score >= 0.86 || terrain_supports(frame, terrain_ref, contrast, overlay_ref, hit.transform) {
                return Some(hit);
            }
        } else {
            return Some(hit);
        }
    }

    if cancel.load(Ordering::Relaxed) {
        return None;
    }

    // ---- Stage 3: Full-circle rotation fallback (only if player enabled rotating minimap) ----
    let full = full_circle_angles();
    if let Some(ref terrain_ref) = reference.terrain {
        if let Some(hit) = find_channel_pass(
            frame,
            terrain_ref,
            contrast,
            Some(reference),
            anchor,
            radius,
            &full,
            wide_scales,
            false,
            cancel,
            overlay_ref,
        ) {
            return Some(hit);
        }
    }
    if let Some(hit) = find_channel_pass(
        frame,
        reference,
        &frame.gray,
        None,
        anchor,
        radius,
        &full,
        wide_scales,
        false,
        cancel,
        overlay_ref,
    ) {
        if let Some(ref terrain_ref) = reference.terrain {
            if hit.score >= 0.86 || terrain_supports(frame, terrain_ref, contrast, overlay_ref, hit.transform) {
                return Some(hit);
            }
        } else {
            return Some(hit);
        }
    }
    None
}

/// Ultra-fast (~1-4ms) local map re-anchor around an active tracking estimate.
/// Used periodically to zero-out optical-flow drift and on-demand before confirming
/// any automatic encounter completion.
pub fn refine_local_anchor(
    frame: &MiniFrame,
    reference: &GrayRaster,
    current_fit: Similarity,
    search_radius_world: f64,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    refine_local_anchor_with_rotation(frame, reference, current_fit, search_radius_world, false, cancel)
}

/// Local map re-anchor with explicit rotation mode control.
/// When `allow_rotation` is true (rotating minimap mode), never snaps small near-north angles
/// back to 0.0 and keeps angle refinement unlocked so passing through north never causes north-lock.
pub fn refine_local_anchor_with_rotation(
    frame: &MiniFrame,
    reference: &GrayRaster,
    current_fit: Similarity,
    search_radius_world: f64,
    allow_rotation: bool,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    if !frame.usable || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let center = current_fit.apply(MINI_CENTER);
    let scale = current_fit.scale();
    if !(0.5..=8.0).contains(&scale) {
        return None;
    }
    let lock_north = !allow_rotation && current_fit.angle().abs() < 0.06;
    let angle = if lock_north { 0.0 } else { current_fit.angle() };
    let angles = [angle];
    let scales = [scale];
    let overlay = blue_overlay_mask(frame);
    let overlay_ref = overlay.as_deref();

    if let Some(ref terrain_ref) = reference.terrain {
        if let Some(hit) = find_channel_pass(
            frame,
            terrain_ref,
            &frame.terrain_contrast,
            Some(reference),
            Some(center),
            search_radius_world,
            &angles,
            &scales,
            lock_north,
            cancel,
            overlay_ref,
        ) {
            return Some(hit);
        }
    }
    if let Some(hit) = find_channel_pass(
        frame,
        reference,
        &frame.gray,
        None,
        Some(center),
        search_radius_world,
        &angles,
        &scales,
        lock_north,
        cancel,
        overlay_ref,
    ) {
        if let Some(ref terrain_ref) = reference.terrain {
            if hit.score >= 0.86
                || terrain_supports(frame, terrain_ref, &frame.terrain_contrast, overlay_ref, hit.transform)
            {
                return Some(hit);
            }
        } else {
            return Some(hit);
        }
    }
    None
}

fn terrain_supports(
    frame: &MiniFrame,
    terrain: &GrayRaster,
    contrast: &[u8],
    overlay: Option<&[bool]>,
    fit: Similarity,
) -> bool {
    let fine = terrain.fine_view();
    let samples = dense_samples(frame, contrast, fine.world_per_pixel, overlay);
    if samples.len() < 60 {
        return false;
    }
    let c = fit.apply(MINI_CENTER);
    let cand = Candidate {
        x: c.x,
        y: c.y,
        scale: fit.scale(),
        angle: fit.angle(),
        score: 0.0,
    };
    if evaluate(fine, &samples, cand, None) < CROSS_CHANNEL_FLOOR {
        return false;
    }
    verify_regions(fine, &samples, cand, CROSS_CHANNEL_FLOOR, 3)
        || verify_regions(fine, &samples, cand, 0.84, 2)
}

#[allow(clippy::too_many_arguments)]
fn find_channel_pass(
    frame: &MiniFrame,
    reference: &GrayRaster,
    channel: &[u8],
    luminance: Option<&GrayRaster>,
    anchor: Option<Point2>,
    radius: f64,
    angles: &[f64],
    scales: &[f64],
    lock_angle: bool,
    cancel: &AtomicBool,
    overlay: Option<&[bool]>,
) -> Option<AbsoluteMatch> {
    let fine = reference.fine_view();
    let use_fine = anchor.is_some() && radius <= fine.world_per_pixel * 24.0;
    let coarse = if use_fine { fine } else { reference.coarse_view() };
    let sparse = collect_samples(frame, channel, 15, 4, overlay);
    let dense = dense_samples(frame, channel, fine.world_per_pixel, overlay);
    if sparse.len() < 28 || dense.len() < 55 {
        return None;
    }
    let lum_samples = if luminance.is_some() {
        let ls = collect_samples(frame, &frame.gray, 8, 2, overlay);
        if ls.len() < 55 {
            return None;
        }
        Some(ls)
    } else {
        None
    };
    let profile = CaptureMatchProfile::for_tier(frame.resolution_tier);
    search_angles(
        coarse,
        fine,
        &sparse,
        &dense,
        anchor,
        radius,
        angles,
        scales,
        lock_angle,
        cancel,
        luminance.map(|l| l.fine_view()),
        lum_samples.as_deref(),
        profile,
    )
}

fn vision_thread_pool() -> Option<&'static rayon::ThreadPool> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .clamp(1, 8);
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("starbond-vision-{i}"))
            .build()
            .ok()
    })
    .as_ref()
}

#[allow(clippy::too_many_arguments)]
fn search_angles(
    coarse: &GrayRaster,
    fine: &GrayRaster,
    sparse: &[SamplePt],
    dense: &[SamplePt],
    anchor: Option<Point2>,
    radius: f64,
    angles: &[f64],
    scales: &[f64],
    lock_angle: bool,
    cancel: &AtomicBool,
    other_raster: Option<&GrayRaster>,
    luminance_samples: Option<&[SamplePt]>,
    profile: CaptureMatchProfile,
) -> Option<AbsoluteMatch> {
    let candidates = scan_parallel(coarse, sparse, anchor, radius, angles, scales, cancel);
    if candidates.is_empty() || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let refine_seed = |seed: Candidate| {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        refine(
            fine,
            dense,
            seed,
            coarse.world_per_pixel,
            anchor,
            radius,
            lock_angle,
            cancel,
        )
    };
    let mut ranked: Vec<Candidate> = if candidates.len() <= 1 {
        candidates.into_iter().filter_map(refine_seed).collect()
    } else {
        match vision_thread_pool() {
            Some(pool) => {
                pool.install(|| candidates.into_par_iter().filter_map(refine_seed).collect())
            }
            None => candidates.into_iter().filter_map(refine_seed).collect(),
        }
    };
    ranked.retain(|c| c.score.is_finite());
    if ranked.is_empty() || cancel.load(Ordering::Relaxed) {
        return None;
    }
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    let best = ranked[0];
    let separate = if anchor.is_some() && radius <= 120.0 {
        24.0_f64.max(best.scale * 10.0)
    } else {
        44.0_f64.max(best.scale * 18.0)
    };
    let rival = ranked
        .iter()
        .filter(|c| Point2::new(c.x, c.y).dist(Point2::new(best.x, best.y)) > separate)
        .map(|c| c.score)
        .fold(0.50_f64, f64::max);
    let margin = best.score - rival;

    let terrain_mode = luminance_samples.is_some();
    let is_local = anchor.is_some();
    let min_score = if terrain_mode {
        if is_local {
            profile.terrain_local_score
        } else {
            profile.terrain_global_score
        }
    } else {
        profile.gray_score_floor
    };
    let min_margin = if terrain_mode { 0.085 } else { 0.075 };
    let region_floor = if terrain_mode {
        profile.terrain_region_floor
    } else {
        profile.gray_region_floor
    };

    if best.score < min_score
        || margin < min_margin
        || !verify_regions(fine, dense, best, region_floor, 3)
    {
        return None;
    }
    if let (true, Some(lum), Some(ls)) = (terrain_mode, other_raster, luminance_samples) {
        let lum_score = evaluate(lum, ls, best, None);
        // Strong terrain match with all quadrants supporting tolerates stronger white view-cone glare on gray
        let strong_terrain =
            best.score >= 0.88 && margin >= 0.14 && verify_regions(fine, dense, best, 0.65, 3);
        let floor = if strong_terrain { 0.42 } else { CROSS_CHANNEL_FLOOR };
        if lum_score < floor {
            return None;
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    Some(AbsoluteMatch {
        transform: Similarity::at(best.scale, best.angle, MINI_CENTER, Point2::new(best.x, best.y)),
        score: best.score,
        margin,
    })
}

fn scan_parallel(
    raster: &GrayRaster,
    samples: &[SamplePt],
    anchor: Option<Point2>,
    radius: f64,
    angles: &[f64],
    scales: &[f64],
    cancel: &AtomicBool,
) -> Vec<Candidate> {
    const BIN: usize = 14;
    let world = raster.world_per_pixel;
    if samples.is_empty()
        || raster.width < 2
        || raster.height < 2
        || raster.width > i32::MAX as usize
        || raster.height > i32::MAX as usize
        || raster
            .width
            .checked_mul(raster.height)
            .is_none_or(|n| raster.gray.len() < n)
        || !world.is_finite()
        || world <= 0.0
    {
        return Vec::new();
    }
    if let Some(anc) = anchor {
        if !anc.x.is_finite() || !anc.y.is_finite() || !radius.is_finite() || radius < 0.0 {
            return Vec::new();
        }
    }
    let cols = raster.width.div_ceil(BIN);
    let rows = raster.height.div_ceil(BIN);
    let Some(cell_count) = cols.checked_mul(rows) else {
        return Vec::new();
    };
    let origin = (world - 1.0) * 0.5;
    let gray: Vec<f64> = samples.iter().map(|s| s.gray).collect();
    let sum_x: f64 = gray.iter().sum();
    let sq_x: f64 = gray.iter().map(|g| g * g).sum();
    // On 8192×8192 coarse rasters (wpp=16), stride=2 jumps 32 world units (~14.3 minimap px) and can
    // skip narrow terrain peaks completely. Single-angle Stage 1 has only 3-4 jobs, so stride=1
    // finishes in ~15ms while achieving near-100% full-map recall.
    let stride = if anchor.is_some() || (angles.len() == 1 && world >= 12.0) {
        1usize
    } else {
        2usize
    };

    let jobs: Vec<(f64, f64)> = scales
        .iter()
        .flat_map(|&s| angles.iter().map(move |&a| (s, a)))
        .collect();
    if jobs.is_empty() {
        return Vec::new();
    }

    let rw_i = raster.width as i32;
    let rh_i = raster.height as i32;
    let scan_job = |mut cells: Vec<Candidate>, &(scale, angle): &(f64, f64)| -> Vec<Candidate> {
        if cancel.load(Ordering::Relaxed)
            || !scale.is_finite()
            || scale <= 0.0
            || !angle.is_finite()
        {
            return cells;
        }
        let a = scale / world * angle.cos();
        let b = scale / world * angle.sin();
        if !a.is_finite() || !b.is_finite() {
            return cells;
        }
        let mut offsets = Vec::with_capacity(samples.len());
        let (mut min_xo, mut max_xo, mut min_yo, mut max_yo) =
            (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
        for s in samples {
            let xf = a * s.x - b * s.y;
            let yf = b * s.x + a * s.y;
            if !xf.is_finite() || !yf.is_finite() {
                return cells;
            }
            let xo_f = xf.round();
            let yo_f = yf.round();
            if xo_f.abs() >= rw_i as f64 || yo_f.abs() >= rh_i as f64 {
                return cells;
            }
            let xo = xo_f as i32;
            let yo = yo_f as i32;
            min_xo = min_xo.min(xo);
            max_xo = max_xo.max(xo);
            min_yo = min_yo.min(yo);
            max_yo = max_yo.max(yo);
            offsets.push(xo as isize + yo as isize * raster.width as isize);
        }

        let mut left = min_xo.saturating_neg().max(0);
        let mut top = min_yo.saturating_neg().max(0);
        let mut right = rw_i.saturating_sub(max_xo).min(rw_i);
        let mut bottom = rh_i.saturating_sub(max_yo).min(rh_i);

        if let Some(anc) = anchor {
            let ax0 = ((anc.x - radius - origin) / world).ceil();
            let ay0 = ((anc.y - radius - origin) / world).ceil();
            let ax1 = ((anc.x + radius - origin) / world).floor();
            let ay1 = ((anc.y + radius - origin) / world).floor();
            if !ax0.is_finite() || !ay0.is_finite() || !ax1.is_finite() || !ay1.is_finite() {
                return cells;
            }
            left = left.max(ax0.clamp(i32::MIN as f64, i32::MAX as f64) as i32);
            top = top.max(ay0.clamp(i32::MIN as f64, i32::MAX as f64) as i32);
            right = right.min((ax1.clamp(i32::MIN as f64, i32::MAX as f64) as i32).saturating_add(1));
            bottom = bottom.min((ay1.clamp(i32::MIN as f64, i32::MAX as f64) as i32).saturating_add(1));
        }
        if left < 0 || top < 0 || left >= right || top >= bottom || right > rw_i || bottom > rh_i {
            return cells;
        }

        let mut y = top as usize;
        while y < bottom as usize {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let wy = y as f64 * world + origin;
            let mut x = left as usize;
            while x < right as usize {
                let wx = x as f64 * world + origin;
                if in_anchor(wx, wy, anchor, radius) {
                    let idx = (y * raster.width + x) as isize;
                    let (mut sy, mut sqy, mut dot) = (0i32, 0i32, 0.0_f64);
                    for i in 0..offsets.len() {
                        let v = raster.gray[(idx + offsets[i]) as usize] as i32;
                        sy += v;
                        sqy += v * v;
                        dot += gray[i] * v as f64;
                    }
                    let score = correlation(offsets.len(), sum_x, sy as f64, sq_x, sqy as f64, dot);
                    let cell = (y / BIN) * cols + x / BIN;
                    if score.is_finite() && score > cells[cell].score {
                        cells[cell] = Candidate {
                            x: wx,
                            y: wy,
                            scale,
                            angle,
                            score,
                        };
                    }
                }
                x += stride;
            }
            y += stride;
        }
        cells
    };

    let merged = if jobs.len() <= 1 {
        jobs.iter()
            .fold(vec![Candidate::default(); cell_count], scan_job)
    } else {
        match vision_thread_pool() {
            Some(pool) => pool.install(|| {
                jobs.par_iter()
                    .fold(|| vec![Candidate::default(); cell_count], scan_job)
                    .reduce(
                        || vec![Candidate::default(); cell_count],
                        |mut acc, part| {
                            for (a, b) in acc.iter_mut().zip(part.into_iter()) {
                                if b.score.is_finite() && b.score > a.score {
                                    *a = b;
                                }
                            }
                            acc
                        },
                    )
            }),
            None => jobs
                .iter()
                .fold(vec![Candidate::default(); cell_count], scan_job),
        }
    };

    let mut top: Vec<Candidate> = merged
        .into_iter()
        .filter(|c| c.score.is_finite() && c.score > 0.28)
        .collect();
    top.sort_by(|a, b| b.score.total_cmp(&a.score));
    top.truncate(28);
    top
}

#[inline]
fn in_anchor(x: f64, y: f64, anchor: Option<Point2>, radius: f64) -> bool {
    match anchor {
        None => true,
        Some(a) => (x - a.x).powi(2) + (y - a.y).powi(2) <= radius * radius,
    }
}

#[allow(clippy::too_many_arguments)]
fn refine(
    raster: &GrayRaster,
    dense: &[SamplePt],
    seed: Candidate,
    coarse_step: f64,
    anchor: Option<Point2>,
    radius: f64,
    lock_angle: bool,
    cancel: &AtomicBool,
) -> Option<Candidate> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut best = seed;
    best.score = evaluate(raster, dense, best, None);
    let mut step = (raster.world_per_pixel * 0.5).max(coarse_step * 0.5);
    for pass in 0..4 {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let center = best;
        let span = if pass == 0 { 2 } else { 1 };
        for dy in -span..=span {
            for dx in -span..=span {
                let mut check = center;
                check.x += dx as f64 * step;
                check.y += dy as f64 * step;
                if in_anchor(check.x, check.y, anchor, radius) {
                    check.score = evaluate(raster, dense, check, None);
                    if check.score > best.score {
                        best = check;
                    }
                }
            }
        }
        let center = best;
        let div = (1 << pass) as f64;
        let angle_range = if lock_angle { 0..=0 } else { -1..=1 };
        for da in angle_range {
            for ds in -1..=1 {
                let mut check = center;
                check.angle += da as f64 * 0.095 / div;
                check.scale += ds as f64 * center.scale * 0.102 / div;
                check.score = evaluate(raster, dense, check, None);
                if check.score > best.score {
                    best = check;
                }
            }
        }
        step *= 0.5;
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    Some(best)
}

fn verify_regions(
    raster: &GrayRaster,
    dense: &[SamplePt],
    cand: Candidate,
    threshold: f64,
    min_regions: usize,
) -> bool {
    (0..4)
        .filter(|&q| evaluate(raster, dense, cand, Some(q)) > threshold)
        .count()
        >= min_regions
}

fn evaluate(
    raster: &GrayRaster,
    samples: &[SamplePt],
    cand: Candidate,
    quadrant: Option<usize>,
) -> f64 {
    if raster.width < 2
        || raster.height < 2
        || raster
            .width
            .checked_mul(raster.height)
            .is_none_or(|n| raster.gray.len() < n)
        || !raster.world_per_pixel.is_finite()
        || raster.world_per_pixel <= 0.0
        || !cand.x.is_finite()
        || !cand.y.is_finite()
        || !cand.scale.is_finite()
        || !cand.angle.is_finite()
    {
        return -1.0;
    }
    let unit = raster.world_per_pixel;
    let a = cand.scale / unit * cand.angle.cos();
    let b = cand.scale / unit * cand.angle.sin();
    let x0 = (cand.x + 0.5) / unit - 0.5;
    let y0 = (cand.y + 0.5) / unit - 0.5;
    let (mut sx, mut sy, mut qx, mut qy, mut dot) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut n = 0usize;
    let max_x = (raster.width - 1) as f64;
    let max_y = (raster.height - 1) as f64;
    for s in samples {
        if let Some(q) = quadrant {
            if s.quadrant != q {
                continue;
            }
        }
        let x = x0 + a * s.x - b * s.y;
        let y = y0 + b * s.x + a * s.y;
        if !(x >= 0.0 && y >= 0.0 && x < max_x && y < max_y) {
            return -1.0;
        }
        let v = raster.sample(x, y);
        sx += s.gray;
        sy += v;
        qx += s.gray * s.gray;
        qy += v * v;
        dot += s.gray * v;
        n += 1;
    }
    correlation(n, sx, sy, qx, qy, dot)
}

fn dense_samples(
    frame: &MiniFrame,
    channel: &[u8],
    world_per_pixel: f64,
    overlay: Option<&[bool]>,
) -> Vec<SamplePt> {
    let smoothing = if overlay.is_none() {
        2
    } else {
        ((world_per_pixel / 2.273) as usize).clamp(1, 4)
    };
    let step = if overlay.is_none() {
        8
    } else {
        (2 * smoothing).max(6)
    };
    collect_samples(frame, channel, step, smoothing, overlay)
}

fn collect_samples(
    frame: &MiniFrame,
    channel: &[u8],
    step: usize,
    smoothing: usize,
    overlay: Option<&[bool]>,
) -> Vec<SamplePt> {
    let mut out = Vec::new();
    let min_px = MINI_SIZE * MINI_SIZE;
    if step == 0
        || smoothing > 26
        || channel.len() < min_px
        || frame.gray.len() < min_px
        || frame.icon_brightness.len() < min_px
    {
        return out;
    }
    let terrain = !std::ptr::eq(channel.as_ptr(), frame.gray.as_ptr());
    let sm = smoothing as isize;
    let area = (2 * smoothing + 1) * (2 * smoothing + 1);
    let mut y = 26usize;
    while y <= 159 {
        let mut x = 26usize;
        while x <= 159 {
            let at = Point2::new(x as f64, y as f64);
            if inside_mini(at, 71.0) && !inside_mini(at, 17.0) {
                let mut sum = 0u32;
                let mut bright = 0usize;
                for dy in -sm..=sm {
                    for dx in -sm..=sm {
                        let idx = ((y as isize + dy) as usize) * MINI_SIZE + (x as isize + dx) as usize;
                        sum += channel[idx] as u32;
                        if frame.gray[idx] >= 211
                            || (terrain && frame.icon_brightness[idx] >= 180)
                            || overlay.is_some_and(|m| m.get(idx).copied().unwrap_or(false))
                        {
                            bright += 1;
                        }
                    }
                }
                if (bright as f64) <= (area as f64) * 0.06 {
                    out.push(SamplePt {
                        x: x as f64 - MINI_CENTER_X,
                        y: y as f64 - MINI_CENTER_Y,
                        gray: sum as f64 / area as f64,
                        quadrant: (if x as f64 > MINI_CENTER_X { 1 } else { 0 })
                            + (if y as f64 > MINI_CENTER_Y { 2 } else { 0 }),
                    });
                }
            }
            x += step;
        }
        y += step;
    }
    out
}

pub fn blue_overlay_mask(frame: &MiniFrame) -> Option<Vec<bool>> {
    if frame.rgb.len() < MINI_SIZE * MINI_SIZE * 3 {
        return None;
    }
    const PADDING: isize = 4;
    const MAX_ICON: usize = 36;
    let mut unvisited = vec![false; MINI_SIZE * MINI_SIZE];
    for y in 0..MINI_SIZE {
        for x in 0..MINI_SIZE {
            let px = y * MINI_SIZE + x;
            let i = px * 3;
            let (r, g, b) = (frame.rgb[i] as i32, frame.rgb[i + 1] as i32, frame.rgb[i + 2] as i32);
            unvisited[px] = b >= 130
                && b - r >= 34
                && g - r >= 13
                && inside_mini(Point2::new(x as f64, y as f64), 83.0);
        }
    }
    let mut mask: Option<Vec<bool>> = None;
    let mut comp = Vec::new();
    for seed in 0..unvisited.len() {
        if !unvisited[seed] {
            continue;
        }
        comp.clear();
        comp.push(seed);
        unvisited[seed] = false;
        let (mut left, mut right, mut top, mut bottom) = (MINI_SIZE, 0, MINI_SIZE, 0);
        let mut i = 0;
        while i < comp.len() {
            let cur = comp[i];
            i += 1;
            let x = cur % MINI_SIZE;
            let y = cur / MINI_SIZE;
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
            for dy in -1isize..=1 {
                let ny = y as isize + dy;
                if ny < 0 || ny >= MINI_SIZE as isize {
                    continue;
                }
                for dx in -1isize..=1 {
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= MINI_SIZE as isize {
                        continue;
                    }
                    let nb = ny as usize * MINI_SIZE + nx as usize;
                    if unvisited[nb] {
                        unvisited[nb] = false;
                        comp.push(nb);
                    }
                }
            }
        }
        if comp.len() < 3 || right - left >= MAX_ICON || bottom - top >= MAX_ICON {
            continue;
        }
        // Distinguish electric-blue UI overlays (StarNode / TeleportPortal / `?` / `VS`, which
        // always contain bright blue pixels with B >= 165 and B - G >= 10) from natural cyan-teal
        // ponds and water streams (where G >= B and max B <= 155).
        let pure_blue = comp
            .iter()
            .filter(|&&px| {
                let idx = px * 3;
                let g = frame.rgb[idx + 1] as i32;
                let b = frame.rgb[idx + 2] as i32;
                b >= 165 && b - g >= 10
            })
            .count();
        if pure_blue < 8 {
            continue;
        }
        let m = mask.get_or_insert_with(|| vec![false; MINI_SIZE * MINI_SIZE]);
        for &item in &comp {
            let x = (item % MINI_SIZE) as isize;
            let y = (item / MINI_SIZE) as isize;
            for row in (y - PADDING)..=(y + PADDING) {
                for col in (x - PADDING)..=(x + PADDING) {
                    if row >= 0 && col >= 0 && (row as usize) < MINI_SIZE && (col as usize) < MINI_SIZE {
                        m[row as usize * MINI_SIZE + col as usize] = true;
                    }
                }
            }
        }
    }
    mask
}

// ---------- Encounter Disappearance, Glyph & Challenge Green Check ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Unknown,
    Occluded,
    Present,
    Absent,
}

#[derive(Debug, Default, Clone)]
pub struct DisappearanceTracker {
    sightings: u32,
    missing: u32,
    first_missing: i64,
    last_frame: i64,
    pub seen: bool,
}

impl DisappearanceTracker {
    pub fn observe(&mut self, presence: Presence, tick_ms: i64) -> bool {
        if self.last_frame != 0 && (tick_ms <= self.last_frame || tick_ms - self.last_frame > 1000) {
            self.seen = false;
            self.sightings = 0;
            self.missing = 0;
        }
        self.last_frame = tick_ms;
        if presence == Presence::Present {
            self.sightings += 1;
            if self.sightings >= 3 {
                self.seen = true;
            }
            self.missing = 0;
            return false;
        }
        self.sightings = 0;
        if presence != Presence::Absent {
            self.missing = 0;
            return false;
        }
        if !self.seen {
            return false;
        }
        if self.missing == 0 {
            self.first_missing = tick_ms;
        }
        self.missing += 1;
        self.missing >= 5 && tick_ms - self.first_missing >= 2000
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotClearStatus {
    /// Area around expected position shows pure terrain (no white icon cluster, no blue overlay,
    /// no golden arrow/quest mark, and not an overly bright terrain patch where white glyphs vanish).
    Clear,
    /// Area contains visual marks, overlapping icons, blue overlays, or bright background that
    /// could conceal an uncompleted encounter icon.
    Occluded,
}

/// Inspect a circular neighborhood around `expected` on the minimap to verify whether the spot
/// is genuinely clear of any white/colored icon, height arrow (`^`/`v`), overlay, or bright terrain.
/// Distinguishes neutral-white UI icons and vivid-gold quest/player marks from warm cream/beige
/// village dirt roads so completed encounters along bright roads still pass-by clear reliably.
pub fn check_minimap_spot_clear(
    frame: &MiniFrame,
    expected: Point2,
    blue_mask: Option<&[bool]>,
) -> SpotClearStatus {
    const CHECK_R: i32 = 10;
    const CHECK_R2: i32 = CHECK_R * CHECK_R;
    if !frame.usable
        || frame.icon_brightness.len() < MINI_SIZE * MINI_SIZE
        || frame.rgb.len() < MINI_SIZE * MINI_SIZE * 3
        || !inside_mini(expected, OUTER_VIEW_RADIUS)
    {
        return SpotClearStatus::Occluded;
    }
    let cx = expected.x.round() as i32;
    let cy = expected.y.round() as i32;
    let mut count = 0usize;
    let mut sum_bright = 0u64;
    let mut white_strong = 0usize;
    let mut white_mid = 0usize;
    let mut blue_hits = 0usize;

    for dy in -CHECK_R..=CHECK_R {
        let y = cy + dy;
        if y < 0 || y >= MINI_SIZE as i32 {
            continue;
        }
        for dx in -CHECK_R..=CHECK_R {
            let r2 = dx * dx + dy * dy;
            if r2 > CHECK_R2 {
                continue;
            }
            let x = cx + dx;
            if x < 0 || x >= MINI_SIZE as i32 {
                continue;
            }
            let px = y as usize * MINI_SIZE + x as usize;
            if blue_mask.is_some_and(|m| m.get(px).copied().unwrap_or(false)) {
                blue_hits += 1;
                if blue_hits >= 4 {
                    return SpotClearStatus::Occluded;
                }
            }
            let rgb_i = px * 3;
            let (r, g, bl) = (
                frame.rgb[rgb_i] as i32,
                frame.rgb[rgb_i + 1] as i32,
                frame.rgb[rgb_i + 2] as i32,
            );
            let min_c = r.min(g).min(bl);
            let max_c = r.max(g).max(bl);
            let chroma = max_c - min_c;
            sum_bright += min_c as u64;
            count += 1;

            // Real minimap encounter icons, `^`/`v` arrows, white egg/quest star cores, and tent
            // badges all carry neutral-white pixels (high min_c, low chroma), whereas bright
            // cream village roads and golden autumn forest biomes carry strong yellow chroma
            // (low B, high max-min) and MUST NOT be mistaken for UI occlusion.
            if (min_c >= 200 && chroma <= 36) || min_c >= 218 {
                white_strong += 1;
            }
            if min_c >= 188 && chroma <= 26 {
                white_mid += 1;
            }
        }
    }

    if count < 40 || white_strong >= 6 || white_mid >= 16 {
        return SpotClearStatus::Occluded;
    }
    let mean_bright = sum_bright as f64 / count as f64;
    if mean_bright >= 185.0 {
        return SpotClearStatus::Occluded;
    }
    SpotClearStatus::Clear
}

#[derive(Debug, Default, Clone)]
pub struct DirectAbsenceTracker {
    absent_frames: u32,
    first_absent_ms: i64,
    last_frame_ms: i64,
    last_absent_hash: u64,
    occluded_streak: u32,
    first_world_pos: Option<Point2>,
    max_travel_world: f64,
}

impl DirectAbsenceTracker {
    pub fn reset(&mut self) {
        self.absent_frames = 0;
        self.first_absent_ms = 0;
        self.last_absent_hash = 0;
        self.occluded_streak = 0;
        self.first_world_pos = None;
        self.max_travel_world = 0.0;
    }

    pub fn observe(&mut self, presence: Presence, tick_ms: i64) -> bool {
        if self.last_frame_ms != 0
            && (tick_ms <= self.last_frame_ms || tick_ms - self.last_frame_ms > 1200)
        {
            self.reset();
        }
        self.last_frame_ms = tick_ms;
        match presence {
            Presence::Present => {
                self.reset();
                false
            }
            Presence::Occluded | Presence::Unknown => false,
            Presence::Absent => {
                if self.absent_frames == 0 {
                    self.first_absent_ms = tick_ms;
                }
                self.absent_frames += 1;
                self.absent_frames >= 3 && tick_ms - self.first_absent_ms >= 400
            }
        }
    }

    /// Hardened pass-by absence confirmation used in live tracking:
    /// - Identical static `image_hash` frames do not accumulate (blocks frozen/paused screens).
    /// - Moving path: `>= 5` distinct frames, `>= 750ms`, and `>= 2.0` world units movement
    ///   (fast enough for mount flight across Astraxiom's 13..26px safe ring).
    /// - Live-standing path: `>= 10` distinct live frames and `>= 1800ms` (so stopping next to an
    ///   already-completed point in live gameplay still clears cleanly).
    /// - Resets if occluded for more than 8 consecutive frames or frame gap > 1500ms.
    pub fn observe_with_motion(
        &mut self,
        presence: Presence,
        tick_ms: i64,
        image_hash: u64,
        world_pos: Option<Point2>,
    ) -> bool {
        if self.last_frame_ms != 0
            && (tick_ms <= self.last_frame_ms || tick_ms - self.last_frame_ms > 1500)
        {
            self.reset();
        }
        self.last_frame_ms = tick_ms;
        match presence {
            Presence::Present => {
                self.reset();
                false
            }
            Presence::Occluded | Presence::Unknown => {
                self.occluded_streak += 1;
                if self.occluded_streak > 8 {
                    self.reset();
                }
                false
            }
            Presence::Absent => {
                self.occluded_streak = 0;
                if let Some(pos) = world_pos {
                    let origin = *self.first_world_pos.get_or_insert(pos);
                    self.max_travel_world = self.max_travel_world.max(pos.dist(origin));
                }
                if self.absent_frames == 0 {
                    self.first_absent_ms = tick_ms;
                    self.last_absent_hash = image_hash;
                    self.absent_frames = 1;
                    return false;
                }
                // Static repeated frame must not rack up confirmation count
                if image_hash != 0 && image_hash == self.last_absent_hash {
                    return false;
                }
                self.last_absent_hash = image_hash;
                self.absent_frames += 1;
                let elapsed = tick_ms - self.first_absent_ms;
                let moving_ok = self.absent_frames >= 5
                    && elapsed >= 750
                    && self.max_travel_world >= 2.0;
                let standing_live_ok = self.absent_frames >= 10 && elapsed >= 1800;
                moving_ok || standing_live_ok
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MinimapMark {
    pub center: Point2,
    pub size: usize,
}

struct GlyphShape {
    size: usize,
    min_dx: i32,
    max_dx: i32,
    min_dy: i32,
    max_dy: i32,
    pixels: Vec<(isize, i32)>,
    inside: Vec<isize>,
    outside: Vec<isize>,
    alpha_sum: i32,
    alpha_sq: i32,
}

impl GlyphShape {
    #[inline]
    fn fits_in_frame(&self, x: i32, y: i32) -> bool {
        x + self.min_dx >= 0
            && x + self.max_dx < MINI_SIZE as i32
            && y + self.min_dy >= 0
            && y + self.max_dy < MINI_SIZE as i32
    }
}

pub struct MinimapGlyph {
    shapes: Vec<GlyphShape>,
    is_astraxiom: bool,
}

impl MinimapGlyph {
    pub const VISIBLE_RADIUS: f64 = (MINI_SIZE as f64) / 2.0 - 15.0;

    pub fn from_rgba(icon: &RgbaImage, feature: WikiFeature) -> Self {
        let (iw, ih) = icon.dimensions();
        if iw == 0 || ih == 0 {
            return Self {
                shapes: Vec::new(),
                is_astraxiom: feature == WikiFeature::Astraxiom,
            };
        }
        let dyn_img = DynamicImage::ImageRgba8(icon.clone());
        let mut shapes = Vec::new();
        // Start at 14px (dropping 11px removes false positives on player arrow & quest icon cores)
        for &size in &[14usize, 17, 20, 22, 24, 26, 28] {
            let scale = size as f64 / iw.max(ih) as f64;
            let w = ((iw as f64 * scale).round() as u32).max(1);
            let h = ((ih as f64 * scale).round() as u32).max(1);
            let resized = dyn_img
                .resize_exact(w, h, image::imageops::FilterType::Triangle)
                .to_rgba8();
            let pad = 2i32;
            let sw = w as i32 + pad * 2;
            let sh = h as i32 + pad * 2;
            let min_dx = -(sw / 2);
            let max_dx = sw - 1 - sw / 2;
            let min_dy = -(sh / 2);
            let max_dy = sh - 1 - sh / 2;
            let mut pixels = Vec::new();
            let mut inside = Vec::new();
            let mut outside = Vec::new();
            let mut alpha_sum = 0i32;
            let mut alpha_sq = 0i32;
            for y in 0..sh {
                for x in 0..sw {
                    let alpha = if x >= pad && x < pad + w as i32 && y >= pad && y < pad + h as i32 {
                        resized.get_pixel((x - pad) as u32, (y - pad) as u32)[3] as i32
                    } else {
                        0
                    };
                    let offset = (y - sh / 2) as isize * MINI_SIZE as isize + (x - sw / 2) as isize;
                    pixels.push((offset, alpha));
                    alpha_sum += alpha;
                    alpha_sq += alpha * alpha;
                    if alpha >= 153 {
                        inside.push(offset);
                    }
                    if alpha <= 18 {
                        outside.push(offset);
                    }
                }
            }
            if inside.len() >= 14 && outside.len() >= 14 {
                shapes.push(GlyphShape {
                    size,
                    min_dx,
                    max_dx,
                    min_dy,
                    max_dy,
                    pixels,
                    inside,
                    outside,
                    alpha_sum,
                    alpha_sq,
                });
            }
        }
        Self {
            shapes,
            is_astraxiom: feature == WikiFeature::Astraxiom,
        }
    }

    pub fn find_visible(&self, frame: &MiniFrame, expected: Point2) -> Option<MinimapMark> {
        self.find_inner(frame, expected, 8, 0.0, Self::VISIBLE_RADIUS, false)
    }

    /// Relaxed low-contrast / slight-offset / elevation-arrow tolerant glyph guard used before
    /// confirming direct pass-by absence.
    pub fn has_weak_match(&self, frame: &MiniFrame, expected: Point2) -> bool {
        if !frame.usable
            || frame.icon_brightness.len() < MINI_SIZE * MINI_SIZE
            || !inside_mini(expected, Self::VISIBLE_RADIUS)
        {
            return false;
        }
        const WEAK_RADIUS: i32 = 10;
        let cx = expected.x.round() as i32;
        let cy = expected.y.round() as i32;
        for y in (cy - WEAK_RADIUS)..=(cy + WEAK_RADIUS) {
            if y < 0 || y >= MINI_SIZE as i32 {
                continue;
            }
            for x in (cx - WEAK_RADIUS)..=(cx + WEAK_RADIUS) {
                if x < 0 || x >= MINI_SIZE as i32 {
                    continue;
                }
                let at = Point2::new(x as f64, y as f64);
                if at.dist(expected) > WEAK_RADIUS as f64 || !inside_mini(at, Self::VISIBLE_RADIUS) {
                    continue;
                }
                let index = (y as usize * MINI_SIZE + x as usize) as isize;
                for shape in &self.shapes {
                    if !shape.fits_in_frame(x, y) {
                        continue;
                    }
                    if let Some((_, m)) =
                        Self::score_raw(&frame.icon_brightness, index, shape, 165, 28.0, true)
                    {
                        if m >= 0.54 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    fn find_inner(
        &self,
        frame: &MiniFrame,
        expected: Point2,
        radius: i32,
        inner: f64,
        outer: f64,
        for_progress: bool,
    ) -> Option<MinimapMark> {
        if !frame.usable
            || frame.icon_brightness.len() < MINI_SIZE * MINI_SIZE
            || !inside_mini(expected, outer)
            || inside_mini(expected, inner)
        {
            return None;
        }
        let cx = expected.x.round() as i32;
        let cy = expected.y.round() as i32;
        let mut best_score = 0.0_f64;
        let mut found = None;
        for y in (cy - radius)..=(cy + radius) {
            if y < 0 || y >= MINI_SIZE as i32 {
                continue;
            }
            for x in (cx - radius)..=(cx + radius) {
                if x < 0 || x >= MINI_SIZE as i32 {
                    continue;
                }
                let at = Point2::new(x as f64, y as f64);
                let dist = at.dist(expected);
                if dist > radius as f64 || !inside_mini(at, outer) || inside_mini(at, inner) {
                    continue;
                }
                let index = (y as usize * MINI_SIZE + x as usize) as isize;
                for shape in &self.shapes {
                    if !shape.fits_in_frame(x, y) {
                        continue;
                    }
                    let s = self.score(&frame.icon_brightness, index, shape, for_progress) - dist * 0.006;
                    if s > best_score {
                        best_score = s;
                        found = Some(MinimapMark {
                            center: at,
                            size: shape.size,
                        });
                    }
                }
            }
        }
        found
    }

    fn score_raw(
        brightness: &[u8],
        index: isize,
        shape: &GlyphShape,
        min_inside_avg: i32,
        min_contrast: f64,
        trim_outside_highlights: bool,
    ) -> Option<(i32, f64)> {
        let sum_in: i32 = shape
            .inside
            .iter()
            .map(|&off| brightness[(index + off) as usize] as i32)
            .sum();
        if sum_in < shape.inside.len() as i32 * min_inside_avg {
            return None;
        }
        let out_avg = if trim_outside_highlights {
            // Trim top 20% brightest outside pixels so `^`/`v` elevation arrows next to the glyph
            // don't inflate background brightness and defeat contrast detection.
            let mut vals: Vec<u8> = shape
                .outside
                .iter()
                .map(|&off| brightness[(index + off) as usize])
                .collect();
            let keep = ((vals.len() * 4) / 5).max(1);
            vals.select_nth_unstable(keep - 1);
            vals[..keep].iter().map(|&v| v as f64).sum::<f64>() / keep as f64
        } else {
            let sum_out: i32 = shape
                .outside
                .iter()
                .map(|&off| brightness[(index + off) as usize] as i32)
                .sum();
            sum_out as f64 / shape.outside.len() as f64
        };
        let contrast = sum_in as f64 / shape.inside.len() as f64 - out_avg;
        if contrast < min_contrast {
            return None;
        }
        let (mut sum, mut sq, mut dot) = (0i32, 0i32, 0i32);
        for &(off, alpha) in &shape.pixels {
            let w = brightness[(index + off) as usize] as i32;
            sum += w;
            sq += w * w;
            dot += w * alpha;
        }
        let m = correlation(
            shape.pixels.len(),
            shape.alpha_sum as f64,
            sum as f64,
            shape.alpha_sq as f64,
            sq as f64,
            dot as f64,
        );
        Some((sum_in, m))
    }

    fn score(&self, brightness: &[u8], index: isize, shape: &GlyphShape, for_progress: bool) -> f64 {
        const BRIGHT_GLYPH: i32 = 184;
        let min_avg = if for_progress { BRIGHT_GLYPH } else { 135 };
        let Some((sum_in, m)) = Self::score_raw(brightness, index, shape, min_avg, 33.0, false) else {
            return 0.0;
        };
        let mut floor = if for_progress { 0.68 } else { 0.59 };
        if !for_progress && self.is_astraxiom && sum_in < shape.inside.len() as i32 * BRIGHT_GLYPH {
            floor = 0.66;
        }
        if m >= floor { m } else { 0.0 }
    }
}

pub const CHALLENGE_CHECK_INNER_RADIUS: f64 = 16.0;
pub const CHALLENGE_CHECK_RADIUS: f64 = 66.0;

pub fn has_challenge_green_check(frame: &MiniFrame, mark: MinimapMark) -> bool {
    if frame.rgb.len() < MINI_SIZE * MINI_SIZE * 3
        || mark.size < 18
        || !inside_mini(mark.center, CHALLENGE_CHECK_RADIUS)
        || inside_mini(mark.center, CHALLENGE_CHECK_INNER_RADIUS)
    {
        return false;
    }
    let cx = (mark.center.x + mark.size as f64 * 0.28).round() as i32;
    let cy = (mark.center.y + mark.size as f64 * 0.38).round() as i32;
    if cx < 3 || cy < 4 || cx > MINI_SIZE as i32 - 7 || cy > MINI_SIZE as i32 - 5 {
        return false;
    }

    // Measure ambient green tint of the white challenge icon body itself so green-tinted white
    // tent rims on forest backgrounds are never mistaken for the completion green checkmark.
    let mcx = mark.center.x.round() as i32;
    let mcy = mark.center.y.round() as i32;
    let mut white_lead_sum = 0i32;
    let mut white_cnt = 0i32;
    for dy in -6..=5 {
        let py = mcy + dy;
        if py < 0 || py >= MINI_SIZE as i32 {
            continue;
        }
        for dx in -6..=2 {
            let px = mcx + dx;
            if px < 0 || px >= MINI_SIZE as i32 {
                continue;
            }
            let i = (py as usize * MINI_SIZE + px as usize) * 3;
            let (r, g, b) = (
                frame.rgb[i] as i32,
                frame.rgb[i + 1] as i32,
                frame.rgb[i + 2] as i32,
            );
            if r >= 155 && g >= 155 && b >= 145 {
                white_lead_sum += g - r.max(b);
                white_cnt += 1;
            }
        }
    }
    let tent_white_lead = if white_cnt >= 6 {
        white_lead_sum as f64 / white_cnt as f64
    } else {
        0.0
    };

    let stroke = |x: i32, y: i32| -> Option<(i32, i32)> {
        let i = (y as usize * MINI_SIZE + x as usize) * 3;
        let (r, g, b) = (frame.rgb[i] as i32, frame.rgb[i + 1] as i32, frame.rgb[i + 2] as i32);
        let lead = g - r.max(b);
        // Require genuine green chroma purity (>= 13% of G, lead >= 22) to reject white icon edges
        if g < 128 || lead < 22 || lead * 100 < g * 13 {
            return None;
        }
        let blue_tinted = g >= 160 && lead >= 35 && b >= r && b - r <= lead;
        if (r - b).abs() <= 14 || blue_tinted {
            Some((g, lead))
        } else {
            None
        }
    };
    let green = |x: i32, y: i32| -> i32 {
        frame.rgb[(y as usize * MINI_SIZE + x as usize) * 3 + 1] as i32
    };
    for y in (cy - 2)..=(cy + 2) {
        for x in (cx - 2)..=(cx + 2) {
            let (Some((first, f_l)), Some((elbow, e_l)), Some((middle, m_l)), Some((last, l_l))) = (
                stroke(x - 1, y - 1),
                stroke(x, y),
                stroke(x + 1, y - 1),
                stroke(x + 2, y - 2),
            ) else {
                continue;
            };
            let avg_lead = (f_l + e_l + m_l + l_l) as f64 / 4.0;
            if avg_lead < 24.0 || avg_lead < tent_white_lead + 7.0 {
                continue;
            }
            let gap = green(x, y - 2);
            if first.min(last) - gap < 24 {
                continue;
            }
            let surr = gap
                + green(x + 1, y - 2)
                + green(x, y + 2)
                + green(x + 1, y + 2)
                + green(x + 2, y + 1)
                + green(x + 3, y)
                + green(x + 4, y - 1)
                + green(x - 1, y + 1);
            if 2 * (first + elbow + middle + last) - surr >= 240 {
                return true;
            }
        }
    }
    false
}

pub const TEMPLATE_RADIUS: i32 = 6;
pub const TEMPLATE_SIDE: usize = (2 * TEMPLATE_RADIUS + 1) as usize;
pub const TEMPLATE_BYTES: usize = TEMPLATE_SIDE * TEMPLATE_SIDE * 3;

pub fn register_icon_template(frame: &MiniFrame, point: Point2) -> Option<Vec<u8>> {
    register_icon_template_in_range(frame, point, INNER_VIEW_RADIUS, OUTER_VIEW_RADIUS)
}

pub fn register_icon_template_in_range(
    frame: &MiniFrame,
    point: Point2,
    inner_radius: f64,
    outer_radius: f64,
) -> Option<Vec<u8>> {
    if !frame.usable
        || frame.rgb.len() < MINI_SIZE * MINI_SIZE * 3
        || !inside_mini(point, outer_radius)
        || inside_mini(point, inner_radius)
    {
        return None;
    }
    let cx = point.x.round() as i32;
    let cy = point.y.round() as i32;
    if cx < TEMPLATE_RADIUS
        || cy < TEMPLATE_RADIUS
        || cx + TEMPLATE_RADIUS >= MINI_SIZE as i32
        || cy + TEMPLATE_RADIUS >= MINI_SIZE as i32
    {
        return None;
    }
    let mut snap = Vec::with_capacity(TEMPLATE_BYTES);
    for row in (cy - TEMPLATE_RADIUS)..=(cy + TEMPLATE_RADIUS) {
        let start = (row as usize * MINI_SIZE + (cx - TEMPLATE_RADIUS) as usize) * 3;
        snap.extend_from_slice(&frame.rgb[start..start + TEMPLATE_SIDE * 3]);
    }
    let (mut sum, mut sq, mut cnt) = (0.0, 0.0, 0.0);
    for dy in -TEMPLATE_RADIUS..=TEMPLATE_RADIUS {
        for dx in -TEMPLATE_RADIUS..=TEMPLATE_RADIUS {
            if dx * dx + dy * dy > TEMPLATE_RADIUS * TEMPLATE_RADIUS {
                continue;
            }
            let idx = ((dy + TEMPLATE_RADIUS) as usize * TEMPLATE_SIDE + (dx + TEMPLATE_RADIUS) as usize) * 3;
            let l = (77.0 * snap[idx] as f64 + 150.0 * snap[idx + 1] as f64 + 29.0 * snap[idx + 2] as f64) / 256.0;
            sum += l;
            sq += l * l;
            cnt += 1.0;
        }
    }
    let var = (sq - sum * sum / cnt) / cnt;
    if var >= 100.0 { Some(snap) } else { None }
}

pub fn observe_icon_template(
    frame: &MiniFrame,
    expected: Point2,
    template: &[u8],
    angle_change: f64,
) -> Presence {
    observe_icon_template_in_range(
        frame,
        expected,
        template,
        angle_change,
        INNER_VIEW_RADIUS,
        OUTER_VIEW_RADIUS,
    )
}

pub fn observe_icon_template_in_range(
    frame: &MiniFrame,
    expected: Point2,
    template: &[u8],
    angle_change: f64,
    inner_radius: f64,
    outer_radius: f64,
) -> Presence {
    if template.len() != TEMPLATE_BYTES
        || !frame.usable
        || frame.rgb.len() < MINI_SIZE * MINI_SIZE * 3
        || !inside_mini(expected, outer_radius)
        || inside_mini(expected, inner_radius)
        || !(wrap_pi(angle_change).abs() <= 0.16)
    {
        return Presence::Unknown;
    }
    let cx = expected.x.round() as i32;
    let cy = expected.y.round() as i32;
    const SEARCH_PAD: i32 = TEMPLATE_RADIUS + 5;
    let max_coord = MINI_SIZE as i32 - 1 - SEARCH_PAD;
    if cx < SEARCH_PAD || cy < SEARCH_PAD || cx > max_coord || cy > max_coord {
        return Presence::Unknown;
    }
    let compare = |x: i32, y: i32| -> f64 {
        let (mut sa, mut sb, mut aa, mut bb, mut dot, mut color) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let mut n = 0usize;
        for dy in -TEMPLATE_RADIUS..=TEMPLATE_RADIUS {
            for dx in -TEMPLATE_RADIUS..=TEMPLATE_RADIUS {
                if dx * dx + dy * dy > TEMPLATE_RADIUS * TEMPLATE_RADIUS {
                    continue;
                }
                let f = ((y + dy) as usize * MINI_SIZE + (x + dx) as usize) * 3;
                let t = ((dy + TEMPLATE_RADIUS) as usize * TEMPLATE_SIDE + (dx + TEMPLATE_RADIUS) as usize) * 3;
                let a = (77.0 * frame.rgb[f] as f64 + 150.0 * frame.rgb[f + 1] as f64 + 29.0 * frame.rgb[f + 2] as f64) / 256.0;
                let b = (77.0 * template[t] as f64 + 150.0 * template[t + 1] as f64 + 29.0 * template[t + 2] as f64) / 256.0;
                sa += a;
                sb += b;
                aa += a * a;
                bb += b * b;
                dot += a * b;
                color += (frame.rgb[f] as i32 - template[t] as i32).abs() as f64
                    + (frame.rgb[f + 1] as i32 - template[t + 1] as i32).abs() as f64
                    + (frame.rgb[f + 2] as i32 - template[t + 2] as i32).abs() as f64;
                n += 1;
            }
        }
        let corr = correlation(n, sa, sb, aa, bb, dot);
        0.74 * corr + 0.26 * (1.0 - color / (n as f64 * 3.0 * 175.0))
    };

    let mut best = compare(cx, cy);
    if best >= 0.83 {
        return Presence::Present;
    }
    for dy in -5..=5 {
        for dx in -5..=5 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let s = compare(cx + dx, cy + dy);
            if s >= 0.83 {
                return Presence::Present;
            }
            best = best.max(s);
        }
    }
    if best < 0.59 {
        Presence::Absent
    } else {
        Presence::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_fit_recovers_exact_transform() {
        let truth = Similarity::at(2.5, 0.35, MINI_CENTER, Point2::new(2400.0, 3100.0));
        let p1 = Point2::new(60.0, 60.0);
        let p2 = Point2::new(130.0, 125.0);
        let pairs = vec![
            Landmark {
                from: p1,
                to: truth.apply(p1),
            },
            Landmark {
                from: p2,
                to: truth.apply(p2),
            },
        ];
        let (fit, err) = try_fit_calibration(&pairs, 8192, 8192).unwrap();
        assert!(err < 1e-6);
        assert!(fit.apply(MINI_CENTER).dist(Point2::new(2400.0, 3100.0)) < 1e-4);
        assert!((fit.scale() - 2.5).abs() < 1e-4);
    }

    #[test]
    fn disappearance_requires_3_sightings_and_2_seconds_missing() {
        let mut t = DisappearanceTracker::default();
        assert!(!t.observe(Presence::Present, 100));
        assert!(!t.observe(Presence::Present, 300));
        assert!(!t.observe(Presence::Present, 500));
        assert!(t.seen);
        assert!(!t.observe(Presence::Absent, 700));
        assert!(!t.observe(Presence::Absent, 1200));
        assert!(!t.observe(Presence::Absent, 1700));
        assert!(!t.observe(Presence::Absent, 2200));
        assert!(t.observe(Presence::Absent, 2750));
    }

    #[test]
    fn player_heading_detects_pointing_right_arrow() {
        let mut rgb = vec![60u8; MINI_SIZE * MINI_SIZE * 3];
        // Draw a sleek golden arrowhead pointing right (+X) centered at MINI_CENTER
        for y in 85..=100 {
            for x in 86..=102 {
                let dx = x as f64 - MINI_CENTER_X;
                let dy = (y as f64 - MINI_CENTER_Y).abs();
                if dx >= -4.5 && dx <= 8.5 && dy <= (8.5 - dx) * 0.40 && !(dx < -1.5 && dy < 1.8) {
                    let i = (y * MINI_SIZE + x) * 3;
                    rgb[i] = 248;
                    rgb[i + 1] = 195;
                    rgb[i + 2] = 68;
                }
            }
        }
        let heading = measure_player_heading(&rgb).expect("should detect golden arrow");
        assert!(heading.abs() < 0.25, "expected ~0 rad, got {heading}");
    }

    #[test]
    fn direct_absence_confirms_after_3_frames_and_400ms() {
        let mut t = DirectAbsenceTracker::default();
        // 2 frames spanning >= 400ms is not enough
        assert!(!t.observe(Presence::Absent, 1000));
        assert!(!t.observe(Presence::Absent, 1450));
        // 3rd frame with >= 400ms elapsed confirms
        assert!(t.observe(Presence::Absent, 1600));

        // 3 frames within < 400ms must wait until duration >= 400ms
        let mut fast = DirectAbsenceTracker::default();
        assert!(!fast.observe(Presence::Absent, 1000));
        assert!(!fast.observe(Presence::Absent, 1120));
        assert!(!fast.observe(Presence::Absent, 1240)); // 3 frames, only 240ms
        assert!(!fast.observe(Presence::Absent, 1399)); // 4 frames, 399ms
        assert!(fast.observe(Presence::Absent, 1400)); // 5 frames, 400ms
    }

    #[test]
    fn direct_absence_holds_across_brief_center_occlusion_and_resets_on_present_or_timeout() {
        // Holds count across brief center-arrow occlusion and Unknown without incrementing or resetting
        let mut t = DirectAbsenceTracker::default();
        assert!(!t.observe(Presence::Absent, 1000)); // 1st absent frame
        assert!(!t.observe(Presence::Occluded, 1150));
        assert!(!t.observe(Presence::Unknown, 1300));
        assert!(!t.observe(Presence::Absent, 1450)); // 2nd absent frame
        assert!(t.observe(Presence::Absent, 1600)); // 3rd absent frame, 600ms >= 400ms

        // Present resets accumulated progress
        let mut r = DirectAbsenceTracker::default();
        assert!(!r.observe(Presence::Absent, 1000));
        assert!(!r.observe(Presence::Absent, 1200));
        assert!(!r.observe(Presence::Present, 1350));
        assert!(!r.observe(Presence::Absent, 1500));
        assert!(!r.observe(Presence::Absent, 1750)); // only 2 frames after reset
        assert!(r.observe(Presence::Absent, 1950)); // 3rd frame, 450ms >= 400ms

        // Frame gap > 1200ms resets accumulated progress
        let mut g = DirectAbsenceTracker::default();
        assert!(!g.observe(Presence::Absent, 1000));
        assert!(!g.observe(Presence::Absent, 1250));
        // Gap of 1201ms resets; this counts as frame 1
        assert!(!g.observe(Presence::Absent, 2451));
        assert!(!g.observe(Presence::Absent, 2700)); // 2nd frame
        assert!(g.observe(Presence::Absent, 2900)); // 3rd frame, 449ms >= 400ms
    }

    #[test]
    fn direct_absence_with_motion_rejects_static_frames_and_requires_movement_and_duration() {
        let mut t = DirectAbsenceTracker::default();
        let origin = Point2::new(1000.0, 1000.0);
        // Repeated static frames (same image_hash) must never confirm even after > 3s
        for i in 0..15 {
            assert!(!t.observe_with_motion(Presence::Absent, 1000 + i * 250, 0xABCD, Some(origin)));
        }

        // Distinct live frames while stationary require sustained >= 10 frames & >= 1800ms
        let mut stationary = DirectAbsenceTracker::default();
        for i in 0..9 {
            assert!(!stationary.observe_with_motion(
                Presence::Absent,
                1000 + i * 200,
                100 + i as u64,
                Some(origin),
            ));
        }
        assert!(stationary.observe_with_motion(
            Presence::Absent,
            2800,
            109,
            Some(origin),
        ));

        // Distinct frames with real player movement (>= 2 world units), >= 5 frames, >= 750ms confirms
        let mut moving = DirectAbsenceTracker::default();
        for i in 0..4 {
            assert!(!moving.observe_with_motion(
                Presence::Absent,
                1000 + i * 200,
                200 + i as u64,
                Some(Point2::new(1000.0 + (i as f64) * 1.0, 1000.0)),
            ));
        }
        assert!(moving.observe_with_motion(
            Presence::Absent,
            1800,
            204,
            Some(Point2::new(1004.0, 1000.0)),
        ));
    }

    #[test]
    fn spot_clear_guard_blocks_white_icons_blue_overlays_and_bright_terrain() {
        // Textured dark-green grass minimap (passes has_terrain variance & gradient thresholds)
        let mut grass = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let i = (y * MINI_SIZE + x) * 3;
                let ridge = if ((x / 4) + (y / 4)) % 2 == 0 { 22u8 } else { 0u8 };
                let wave = ((x * 7 + y * 11) % 24) as u8;
                grass[i] = 38u8.saturating_add(ridge).saturating_add(wave);
                grass[i + 1] = 88u8.saturating_add(ridge).saturating_add(wave);
                grass[i + 2] = 42u8.saturating_add(ridge).saturating_add(wave);
            }
        }
        let target = Point2::new(115.0, 75.0);
        let clear_frame = MiniFrame::from_rgb(grass.clone(), 1000, false, 0);
        assert!(clear_frame.usable);
        assert_eq!(check_minimap_spot_clear(&clear_frame, target, None), SpotClearStatus::Clear);

        // Paint a small white icon (5x5) near target -> must be flagged Occluded
        let mut with_icon = grass.clone();
        for y in 73..=77 {
            for x in 113..=117 {
                let i = (y * MINI_SIZE + x) * 3;
                with_icon[i] = 240;
                with_icon[i + 1] = 242;
                with_icon[i + 2] = 240;
            }
        }
        let icon_frame = MiniFrame::from_rgb(with_icon, 1100, false, 0);
        assert_eq!(check_minimap_spot_clear(&icon_frame, target, None), SpotClearStatus::Occluded);

        // Blue overlay mask covering a 2x2 patch in neighborhood -> Occluded
        let mut blue_mask = vec![false; MINI_SIZE * MINI_SIZE];
        for dy in 0..2 {
            for dx in 0..2 {
                blue_mask[(75 + dy) * MINI_SIZE + (118 + dx)] = true;
            }
        }
        assert_eq!(
            check_minimap_spot_clear(&clear_frame, target, Some(&blue_mask)),
            SpotClearStatus::Occluded
        );

        // Natural cyan-teal pond (B<=153, G>=B) must NOT trigger blue_overlay_mask,
        // while an electric-blue StarNode UI icon (B>=210, B-G>=25) MUST trigger it.
        let mut pond_and_icon = grass.clone();
        for y in 70..=78 {
            for x in 110..=118 {
                let i = (y * MINI_SIZE + x) * 3;
                pond_and_icon[i] = 55;
                pond_and_icon[i + 1] = 158;
                pond_and_icon[i + 2] = 150;
            }
        }
        let pond_frame = MiniFrame::from_rgb(pond_and_icon.clone(), 1150, false, 0);
        assert!(blue_overlay_mask(&pond_frame).is_none());

        for y in 40..=52 {
            for x in 40..=52 {
                let i = (y * MINI_SIZE + x) * 3;
                pond_and_icon[i] = 90;
                pond_and_icon[i + 1] = 185;
                pond_and_icon[i + 2] = 235;
            }
        }
        let icon_blue_frame = MiniFrame::from_rgb(pond_and_icon, 1160, false, 0);
        let mask = blue_overlay_mask(&icon_blue_frame).expect("real blue UI icon must be masked");
        assert!(mask[46 * MINI_SIZE + 46]);
        assert!(!mask[74 * MINI_SIZE + 114]);

        // Warm cream/beige village dirt road (RGB ~236, 228, 182) with no white icon must remain Clear
        let mut with_cream_road = grass;
        for y in 68..=82 {
            for x in 108..=122 {
                let i = (y * MINI_SIZE + x) * 3;
                with_cream_road[i] = 236;
                with_cream_road[i + 1] = 228;
                with_cream_road[i + 2] = 182;
            }
        }
        let road_frame = MiniFrame::from_rgb(with_cream_road, 1200, false, 0);
        assert_eq!(check_minimap_spot_clear(&road_frame, target, None), SpotClearStatus::Clear);
    }

    #[test]
    fn green_check_rejects_green_tinted_white_tent_rim_and_accepts_true_green_check() {
        let mut base = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let i = (y * MINI_SIZE + x) * 3;
                base[i] = 55;
                base[i + 1] = 85;
                base[i + 2] = 55;
            }
        }
        let mark = MinimapMark {
            center: Point2::new(130.0, 110.0),
            size: 22,
        };
        let cx = (mark.center.x + mark.size as f64 * 0.28).round() as usize;
        let cy = (mark.center.y + mark.size as f64 * 0.38).round() as usize;

        // Paint an uncompleted white tent body with green ambient tint (R=186, G=206, B=186 -> lead=20)
        let mut fake = base.clone();
        for dy in -5i32..=4 {
            for dx in -5i32..=2 {
                let idx = (((mark.center.y as i32 + dy) as usize) * MINI_SIZE
                    + (mark.center.x as i32 + dx) as usize)
                    * 3;
                fake[idx] = 186;
                fake[idx + 1] = 206;
                fake[idx + 2] = 186;
            }
        }
        // Paint a green-tinted white stroke matching the old lead>=20 rule (lead/G = 20/206 = 9.7%)
        for &(dx, dy) in &[(-1i32, -1i32), (0, 0), (1, -1), (2, -2)] {
            let idx = (((cy as i32 + dy) as usize) * MINI_SIZE + (cx as i32 + dx) as usize) * 3;
            fake[idx] = 186;
            fake[idx + 1] = 206;
            fake[idx + 2] = 186;
        }
        let fake_frame = MiniFrame::from_rgb(fake, 1000, false, 0);
        assert!(!has_challenge_green_check(&fake_frame, mark));

        // Now paint a real completed challenge: neutral white tent body + vivid green checkmark stroke
        let mut real = base;
        for dy in -5i32..=4 {
            for dx in -5i32..=2 {
                let idx = (((mark.center.y as i32 + dy) as usize) * MINI_SIZE
                    + (mark.center.x as i32 + dx) as usize)
                    * 3;
                real[idx] = 215;
                real[idx + 1] = 223;
                real[idx + 2] = 215;
            }
        }
        for &(dx, dy) in &[(-1i32, -1i32), (0, 0), (1, -1), (2, -2)] {
            let idx = (((cy as i32 + dy) as usize) * MINI_SIZE + (cx as i32 + dx) as usize) * 3;
            real[idx] = 120;
            real[idx + 1] = 165;
            real[idx + 2] = 124;
        }
        let real_frame = MiniFrame::from_rgb(real, 1100, false, 0);
        assert!(has_challenge_green_check(&real_frame, mark));
    }

    #[test]
    fn mini_frame_profile_preserves_tier_and_applies_terrain_thresholds() {
        // Soft-contrast terrain: variance ~82 (above Compact720's 72.0, below Standard1080's 95.0)
        // with clear local gradients (> 5 * count).
        let mut soft = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let i = (y * MINI_SIZE + x) * 3;
                let wave = (((x as f64) * 0.45).sin() * 9.0 + ((y as f64) * 0.45).cos() * 9.0).round();
                let v = (110.0 + wave).clamp(0.0, 255.0) as u8;
                soft[i] = v;
                soft[i + 1] = v;
                soft[i + 2] = v;
            }
        }
        let gray = rgb_to_gray(&soft);
        let (legacy_ok, legacy_hash) = has_terrain(&gray, MINI_SIZE);
        let (std_ok, std_hash) = has_terrain_with_profile(
            &gray,
            MINI_SIZE,
            CaptureMatchProfile::for_tier(ResolutionTier::Standard1080),
        );
        let (compact_ok, compact_hash) = has_terrain_with_profile(
            &gray,
            MINI_SIZE,
            CaptureMatchProfile::for_tier(ResolutionTier::Compact720),
        );
        assert!(!legacy_ok, "soft terrain should sit below Standard1080 variance floor 95.0");
        assert_eq!(legacy_ok, std_ok);
        assert_eq!(legacy_hash, std_hash);
        assert!(compact_ok, "soft terrain should pass Compact720 variance floor 72.0");
        assert_eq!(compact_hash, legacy_hash);

        let f_legacy = MiniFrame::from_rgb(soft.clone(), 1000, false, 0);
        assert_eq!(f_legacy.resolution_tier, ResolutionTier::Standard1080);
        assert!(!f_legacy.usable);
        assert!(f_legacy.ring_found);

        let f_ring = MiniFrame::from_rgb_with_ring(soft.clone(), 1000, false, 0, false);
        assert_eq!(f_ring.resolution_tier, ResolutionTier::Standard1080);
        assert!(!f_ring.ring_found);
        assert!(!f_ring.usable);

        let f_std = MiniFrame::from_rgb_with_profile(
            soft.clone(),
            1000,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        assert_eq!(f_std.resolution_tier, ResolutionTier::Standard1080);
        assert_eq!(f_std.usable, f_legacy.usable);
        assert_eq!(f_std.mini_hash, f_legacy.mini_hash);
        assert_eq!(f_std.image_hash, f_legacy.image_hash);

        let f_compact = MiniFrame::from_rgb_with_profile(
            soft,
            1000,
            false,
            0,
            true,
            ResolutionTier::Compact720,
        );
        assert_eq!(f_compact.resolution_tier, ResolutionTier::Compact720);
        assert!(f_compact.usable);
        assert_eq!(f_compact.mini_hash, f_legacy.mini_hash);

        // Flat / blank frame must be rejected on every tier
        let flat = vec![96u8; MINI_SIZE * MINI_SIZE * 3];
        let flat_compact = MiniFrame::from_rgb_with_profile(
            flat.clone(),
            1000,
            false,
            0,
            true,
            ResolutionTier::Compact720,
        );
        let flat_std = MiniFrame::from_rgb_with_profile(
            flat,
            1000,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        assert!(!flat_compact.usable);
        assert!(!flat_std.usable);
    }

    #[test]
    fn has_terrain_with_profile_respects_gradient_multiplier() {
        // Gentle diagonal ramp: high variance (> 300), average 2px gradient sum ~4.5 per sample
        // (> 4 for Compact720, <= 5 for Standard1080).
        let mut gray = vec![0u8; MINI_SIZE * MINI_SIZE];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                // Smooth diagonal ramp spanning [15, 240] across the inner disk (no saturation)
                // with 2px gradient |dx2| + |dy2| ~ 4.6 (> 4 for Compact720, <= 5 for Standard1080)
                let v = 15.0 + 1.15 * (x as f64 - 24.0).max(0.0) + 1.15 * (y as f64 - 24.0).max(0.0);
                gray[y * MINI_SIZE + x] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
        let (std_ok, _) = has_terrain(&gray, MINI_SIZE);
        let (compact_ok, _) = has_terrain_with_profile(
            &gray,
            MINI_SIZE,
            CaptureMatchProfile::for_tier(ResolutionTier::Compact720),
        );
        assert!(!std_ok, "gentle ramp should fail Standard1080 gradient mult 5");
        assert!(compact_ok, "gentle ramp should pass Compact720 gradient mult 4");
    }

    #[test]
    fn match_frame_motion_uses_profile_flow_patch_variance() {
        // Synthesize a rich non-repeating soft-contrast RGB terrain whose local 7x7 patch variance
        // sits in (38.0, 52.0) on BOTH gray and terrain_contrast channels (B == R => terrain_contrast flat,
        // so gray channel drives flow) while overall disk variance > 72.0 (passes Compact720 has_terrain).
        let make_frame = |ox: f64, oy: f64, detail_amp: f64| -> Vec<u8> {
            let mut rgb = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
            for y in 0..MINI_SIZE {
                for x in 0..MINI_SIZE {
                    let fx = x as f64 + ox;
                    let fy = y as f64 + oy;
                    // Very low-frequency shading raises full-disk variance (> 150) without
                    // contributing meaningfully (< 1.5) to local 7x7 patch variance.
                    let macro_shade = 14.0 * (fx * 0.02).sin() + 14.0 * (fy * 0.02).cos();
                    // High-frequency non-repeating pattern: uniform local 7x7 variance ~0.5*amp^2
                    // and strong 2px gradients (> 6) so has_terrain passes on every tier.
                    let detail = detail_amp
                        * ((fx * 0.52 + (fy * 0.08).sin() * 4.0).sin() * 0.72
                            + (fy * 0.56 + (fx * 0.09).cos() * 4.0).cos() * 0.72);
                    let px = (110.0 + macro_shade + detail).round().clamp(15.0, 175.0) as u8;
                    let i = (y * MINI_SIZE + x) * 3;
                    rgb[i] = px;
                    rgb[i + 1] = px;
                    rgb[i + 2] = px;
                }
            }
            rgb
        };

        // High-contrast terrain shifts identically on Standard1080 and Compact720
        let f1_hi = MiniFrame::from_rgb_with_profile(
            make_frame(0.0, 0.0, 18.0),
            1000,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        let f2_hi = MiniFrame::from_rgb_with_profile(
            make_frame(4.0, -3.0, 18.0),
            1100,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        let motion_hi = match_frame_motion_locked(&f1_hi, &f2_hi, false)
            .expect("high-contrast motion should track on Standard1080");
        let shift_hi = motion_hi.apply(MINI_CENTER);
        assert!(
            ((shift_hi.x - MINI_CENTER.x) - 4.0).abs() < 0.35
                && ((shift_hi.y - MINI_CENTER.y) - (-3.0)).abs() < 0.35,
            "unexpected high-contrast shift: dx={}, dy={}",
            shift_hi.x - MINI_CENTER.x,
            shift_hi.y - MINI_CENTER.y
        );

        // Soft-contrast local texture (detail_amp=9.1 => local 7x7 patch variance ~42-46,
        // strictly between Compact720's 38.0 and Standard1080's 52.0, while usable=true on both).
        let f1_std = MiniFrame::from_rgb_with_profile(
            make_frame(0.0, 0.0, 9.1),
            1000,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        let f2_std = MiniFrame::from_rgb_with_profile(
            make_frame(4.0, -3.0, 9.1),
            1100,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        let f1_c720 = MiniFrame::from_rgb_with_profile(
            make_frame(0.0, 0.0, 9.1),
            1000,
            false,
            0,
            true,
            ResolutionTier::Compact720,
        );
        let f2_c720 = MiniFrame::from_rgb_with_profile(
            make_frame(4.0, -3.0, 9.1),
            1100,
            false,
            0,
            true,
            ResolutionTier::Compact720,
        );
        assert!(f1_std.usable && f2_std.usable);
        assert!(f1_c720.usable && f2_c720.usable);
        assert!(
            match_frame_motion_locked(&f1_std, &f2_std, false).is_none(),
            "Standard1080 must still enforce strict flow_patch_variance 52.0"
        );
        let motion_c720 = match_frame_motion_locked(&f1_c720, &f2_c720, false)
            .expect("Compact720 flow_patch_variance 38.0 should recover soft-contrast motion");
        let shift_c720 = motion_c720.apply(MINI_CENTER);
        assert!(
            ((shift_c720.x - MINI_CENTER.x) - 4.0).abs() < 0.35
                && ((shift_c720.y - MINI_CENTER.y) - (-3.0)).abs() < 0.35,
            "unexpected Compact720 shift: dx={}, dy={}",
            shift_c720.x - MINI_CENTER.x,
            shift_c720.y - MINI_CENTER.y
        );
    }

    #[test]
    fn observe_icon_template_in_range_outer_radius_90_never_panics_and_guards_short_rgb() {
        // Textured usable frame
        let mut rgb = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let i = (y * MINI_SIZE + x) * 3;
                let v = (70 + ((x * 13 + y * 17) % 80)) as u8;
                rgb[i] = v;
                rgb[i + 1] = v.saturating_add(15);
                rgb[i + 2] = v.saturating_sub(10);
            }
        }
        let frame = MiniFrame::from_rgb(rgb, 1000, false, 0);
        assert!(frame.usable);
        let tpl = vec![120u8; TEMPLATE_BYTES];

        // Points near all 4 edges that sit within outer_radius=90.0 but exceed [TEMPLATE_RADIUS+5 .. MINI_SIZE-1-(TEMPLATE_RADIUS+5)]
        let edge_points = [
            Point2::new(182.0, MINI_CENTER_Y),
            Point2::new(3.0, MINI_CENTER_Y),
            Point2::new(MINI_CENTER_X, 3.0),
            Point2::new(MINI_CENTER_X, 182.0),
            Point2::new(175.0, MINI_CENTER_Y),
            Point2::new(10.0, MINI_CENTER_Y),
        ];
        for pt in edge_points {
            assert!(inside_mini(pt, 90.0), "test point {pt:?} should be inside outer_radius=90.0");
            assert_eq!(
                observe_icon_template_in_range(&frame, pt, &tpl, 0.0, 14.0, 90.0),
                Presence::Unknown,
                "out-of-bounds search pad point {pt:?} must return Unknown without panicking"
            );
        }

        // Truncated RGB buffer must also return Unknown without panicking
        let mut bad_frame = frame;
        bad_frame.rgb.truncate(100);
        assert_eq!(
            observe_icon_template_in_range(
                &bad_frame,
                Point2::new(120.0, 92.5),
                &tpl,
                0.0,
                14.0,
                90.0,
            ),
            Presence::Unknown
        );
    }

    #[test]
    fn refine_and_refine_local_anchor_honor_cancel_and_rotation_mode() {
        // Synthesize a rich 512x512 textured map raster (world_per_pixel = 1.0)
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
        let raster = GrayRaster::from_rgb(w, h, 1.0, &map_rgb);

        // Render a rotated minimap (true angle = 0.09 rad, scale = 1.5, centered at (256, 256))
        let truth = Similarity::at(1.5, 0.09, MINI_CENTER, Point2::new(256.0, 256.0));
        let mut mini_rgb = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let wp = truth.apply(Point2::new(x as f64, y as f64));
                let sx = (wp.x.round() as i32).clamp(0, (w - 1) as i32) as usize;
                let sy = (wp.y.round() as i32).clamp(0, (h - 1) as i32) as usize;
                let src = (sy * w + sx) * 3;
                let dst = (y * MINI_SIZE + x) * 3;
                mini_rgb[dst..dst + 3].copy_from_slice(&map_rgb[src..src + 3]);
            }
        }
        let frame = MiniFrame::from_rgb(mini_rgb, 1000, false, 0);
        assert!(frame.usable);

        // Estimate starts near north (|angle| = 0.03 < 0.06) while true rotation is 0.09 rad:
        // With allow_rotation = true, local reanchor MUST NOT snap angle to 0 and MUST recover ~0.09 rad.
        let est = Similarity::at(1.5, 0.03, MINI_CENTER, Point2::new(258.0, 254.0));
        let cancel = AtomicBool::new(false);
        let hit_rot = refine_local_anchor_with_rotation(&frame, &raster, est, 40.0, true, &cancel)
            .expect("allow_rotation=true must recover rotated local anchor");
        assert!(
            (hit_rot.transform.angle() - 0.09).abs() < 0.03,
            "expected recovered angle ~0.09, got {}",
            hit_rot.transform.angle()
        );

        // With cancel already set, refine_local_anchor_with_rotation returns None immediately
        let cancelled = AtomicBool::new(true);
        assert!(refine_local_anchor_with_rotation(&frame, &raster, est, 40.0, true, &cancelled).is_none());
    }

    #[test]
    fn find_absolute_rotated_with_hint_matches_rotated_frame_and_honors_cancel() {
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
        let raster = GrayRaster::from_rgb(w, h, 1.0, &map_rgb);

        // Render a strongly rotated minimap (angle = 1.25 rad, scale = 1.58, centered at (256, 256))
        let truth = Similarity::at(1.58, 1.25, MINI_CENTER, Point2::new(256.0, 256.0));
        let mut mini_rgb = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let wp = truth.apply(Point2::new(x as f64, y as f64));
                let sx = (wp.x.round() as i32).clamp(0, (w - 1) as i32) as usize;
                let sy = (wp.y.round() as i32).clamp(0, (h - 1) as i32) as usize;
                let src = (sy * w + sx) * 3;
                let dst = (y * MINI_SIZE + x) * 3;
                mini_rgb[dst..dst + 3].copy_from_slice(&map_rgb[src..src + 3]);
            }
        }
        let frame = MiniFrame::from_rgb(mini_rgb, 1000, false, 0);
        assert!(frame.usable);

        let cancel = AtomicBool::new(false);
        assert!(
            find_absolute_north_fast(&frame, &raster, Some(Point2::new(256.0, 256.0)), 80.0, Some(1.58), &cancel)
                .is_none(),
            "north-fast pass should not match a 1.25-rad rotated frame"
        );
        let hit = find_absolute_rotated_with_hint(
            &frame,
            &raster,
            Some(Point2::new(256.0, 256.0)),
            80.0,
            Some(1.58),
            &cancel,
        )
        .expect("find_absolute_rotated_with_hint must match rotated frame directly in Stages 2/3");
        let pos = hit.transform.apply(MINI_CENTER);
        assert!(
            pos.dist(Point2::new(256.0, 256.0)) < 6.0,
            "expected position near (256,256), got ({:.1},{:.1})",
            pos.x,
            pos.y
        );

        let cancelled = AtomicBool::new(true);
        assert!(
            find_absolute_rotated_with_hint(&frame, &raster, Some(Point2::new(256.0, 256.0)), 80.0, None, &cancelled)
                .is_none()
        );
    }

    #[test]
    fn short_rgb_miniframe_and_helpers_never_panic() {
        let short_frame = MiniFrame::from_rgb_with_profile(
            vec![128u8; 42],
            1000,
            false,
            0,
            true,
            ResolutionTier::Standard1080,
        );
        assert!(!short_frame.usable);
        assert!(!short_frame.ring_found);
        assert!(short_frame.player_heading.is_none());
        assert!(blue_overlay_mask(&short_frame).is_none());
        assert!(measure_player_heading(&short_frame.rgb).is_none());
        assert!(match_frame_motion_locked(&short_frame, &short_frame, false).is_none());
        assert_eq!(
            check_minimap_spot_clear(&short_frame, Point2::new(115.0, 75.0), Some(&[true; 4])),
            SpotClearStatus::Occluded
        );

        // Even if a caller mutates `usable = true` on truncated buffers, guards must hold
        let mut forged = short_frame;
        forged.usable = true;
        assert!(match_frame_motion_locked(&forged, &forged, true).is_none());
        assert!(collect_samples(&forged, &[], 8, 2, Some(&[true; 2])).is_empty());
        assert!(collect_samples(&forged, &vec![100u8; MINI_SIZE * MINI_SIZE], 0, 2, None).is_empty());
    }

    #[test]
    fn zero_sized_minimap_glyph_never_panics() {
        for (w, h) in [(0u32, 0u32), (0, 16), (16, 0)] {
            let icon = RgbaImage::new(w, h);
            let glyph = MinimapGlyph::from_rgba(&icon, WikiFeature::Astraxiom);
            assert!(glyph.shapes.is_empty());
            let frame = MiniFrame::from_rgb(vec![100u8; MINI_SIZE * MINI_SIZE * 3], 1000, false, 0);
            assert!(glyph.find_visible(&frame, Point2::new(115.0, 75.0)).is_none());
            assert!(!glyph.has_weak_match(&frame, Point2::new(115.0, 75.0)));
        }
    }

    #[test]
    fn degenerate_rasters_and_nan_inputs_never_panic() {
        let cancel = AtomicBool::new(false);
        let dummy_samples = vec![
            SamplePt { x: -10.0, y: -10.0, gray: 80.0, quadrant: 0 },
            SamplePt { x: 10.0, y: 10.0, gray: 160.0, quadrant: 3 },
        ];
        let valid_cand = Candidate {
            x: 10.0,
            y: 10.0,
            scale: 1.5,
            angle: 0.0,
            score: 0.5,
        };
        let nan_cand = Candidate {
            x: f64::NAN,
            y: 10.0,
            scale: 1.5,
            angle: f64::NAN,
            score: f64::NAN,
        };

        let bad_rasters = [
            GrayRaster::from_rgb(0, 0, 1.0, &[]),
            GrayRaster::from_rgb(1, 1, 1.0, &[10, 20, 30]),
            GrayRaster::from_rgb(16, 16, 1.0, &[10; 12]),
            GrayRaster::from_rgb(16, 16, f64::NAN, &[10; 16 * 16 * 3]),
            GrayRaster::from_rgb(16, 16, 0.0, &[10; 16 * 16 * 3]),
            GrayRaster::from_rgb(16, 16, -2.0, &[10; 16 * 16 * 3]),
            GrayRaster::from_rgb(16, 16, f64::INFINITY, &[10; 16 * 16 * 3]),
        ];
        for r in &bad_rasters {
            assert_eq!(r.width, 0);
            assert_eq!(r.height, 0);
            assert_eq!(r.sample(0.0, 0.0), 0.0);
            assert_eq!(r.sample(f64::NAN, f64::INFINITY), 0.0);
            assert_eq!(evaluate(r, &dummy_samples, valid_cand, None), -1.0);
            assert_eq!(evaluate(r, &dummy_samples, nan_cand, None), -1.0);
            assert!(scan_parallel(r, &dummy_samples, None, 0.0, NORTH_ONLY, SCALES, &cancel).is_empty());
        }

        // Valid 8x8 raster with NaN candidate / NaN anchor / out-of-range sample
        let ok_raster = GrayRaster::from_rgb(8, 8, 1.0, &[90u8; 8 * 8 * 3]);
        assert_eq!(ok_raster.sample(f64::NAN, 1.0), 0.0);
        assert_eq!(ok_raster.sample(-1.0, 1.0), 0.0);
        assert_eq!(ok_raster.sample(7.0, 7.0), 0.0);
        assert_eq!(evaluate(&ok_raster, &dummy_samples, nan_cand, None), -1.0);
        assert!(
            scan_parallel(
                &ok_raster,
                &dummy_samples,
                Some(Point2::new(f64::NAN, 4.0)),
                f64::NAN,
                NORTH_ONLY,
                SCALES,
                &cancel
            )
            .is_empty()
        );
        assert_eq!(correlation(10, f64::NAN, 1.0, 1.0, 1.0, 1.0), -1.0);

        // Zero-scale Similarity::unapply and NaN Similarity::fit
        let zero_sim = Similarity {
            a: 0.0,
            b: 0.0,
            x: 10.0,
            y: 20.0,
        };
        let unapplied = zero_sim.unapply(Point2::new(15.0, 25.0));
        assert!(unapplied.x.is_nan() && unapplied.y.is_nan());
        assert!(!inside_mini(unapplied, OUTER_VIEW_RADIUS));
        assert!(
            Similarity::fit(&[
                Landmark {
                    from: Point2::new(f64::NAN, 0.0),
                    to: Point2::new(1.0, 2.0),
                },
                Landmark {
                    from: Point2::new(10.0, 10.0),
                    to: Point2::new(20.0, 20.0),
                },
            ])
            .is_none()
        );
    }

    #[test]
    fn has_terrain_with_profile_and_challenge_green_check_guard_malformed_inputs() {
        let profile = CaptureMatchProfile::for_tier(ResolutionTier::Standard1080);
        assert!(!has_terrain_with_profile(&[], 0, profile).0);
        assert!(!has_terrain_with_profile(&vec![100u8; 100 * 100], 100, profile).0);
        assert!(!has_terrain_with_profile(&vec![100u8; 16], MINI_SIZE, profile).0);
        assert!(!has_terrain_with_profile(&[100u8; 16], usize::MAX, profile).0);

        // Short RGB + huge mark.size (i32::MAX / usize::MAX) must never overflow or panic
        let short_frame = MiniFrame::from_rgb(vec![0u8; 32], 1000, false, 0);
        let huge_mark = MinimapMark {
            center: Point2::new(120.0, 110.0),
            size: i32::MAX as usize,
        };
        assert!(!has_challenge_green_check(&short_frame, huge_mark));

        let valid_frame = MiniFrame::from_rgb(vec![80u8; MINI_SIZE * MINI_SIZE * 3], 1000, false, 0);
        assert!(!has_challenge_green_check(&valid_frame, huge_mark));
        assert!(!has_challenge_green_check(
            &valid_frame,
            MinimapMark {
                center: Point2::new(120.0, 110.0),
                size: usize::MAX,
            }
        ));

        // NaN angle_change in observe_icon_template_in_range must return Unknown
        let mut textured = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let i = (y * MINI_SIZE + x) * 3;
                let v = (60 + ((x * 13 + y * 17) % 90)) as u8;
                textured[i] = v;
                textured[i + 1] = v;
                textured[i + 2] = v;
            }
        }
        let usable_frame = MiniFrame::from_rgb(textured, 1000, false, 0);
        assert!(usable_frame.usable);
        let tpl = vec![120u8; TEMPLATE_BYTES];
        assert_eq!(
            observe_icon_template_in_range(
                &usable_frame,
                Point2::new(128.0, 92.5),
                &tpl,
                f64::NAN,
                INNER_VIEW_RADIUS,
                OUTER_VIEW_RADIUS,
            ),
            Presence::Unknown
        );
    }
}
