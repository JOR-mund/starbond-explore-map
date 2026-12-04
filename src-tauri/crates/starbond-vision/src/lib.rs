use image::{DynamicImage, GenericImageView, RgbaImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use starbond_domain::WikiFeature;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

pub const MINI_SIZE: usize = 186;
pub const MINI_CENTER_X: f64 = 92.5;
pub const MINI_CENTER_Y: f64 = 92.5;
pub const INNER_VIEW_RADIUS: f64 = 28.0;
pub const OUTER_VIEW_RADIUS: f64 = 63.0;
pub const DIRECT_ABSENT_INNER_RADIUS: f64 = 16.0;
pub const DIRECT_ABSENT_RADIUS: f64 = 70.0;
pub const ASTRAXIOM_RADIUS: f64 = 42.0;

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
        if norm <= 0.0 {
            return None;
        }
        let a = along / norm;
        let b = across / norm;
        Some(Self {
            a,
            b,
            x: tx - a * sx + b * sy,
            y: ty - b * sx - a * sy,
        })
    }
}

pub fn wrap_pi(angle: f64) -> f64 {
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
    if px < nf * 12.0 || py < nf * 12.0 {
        return -1.0;
    }
    (dot - sum_x * sum_y / nf) / (px * py).sqrt()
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
    let mut count = 0usize;
    let mut sum = 0u64;
    let mut square = 0u64;
    let mut gradients = 0u64;
    let mut hash = 14695981039346656037u64;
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
    let usable = mean > 9.0 && mean < 247.0 && variance > 95.0 && gradients > (count as u64) * 5;
    (usable, hash)
}

#[derive(Clone)]
pub struct MiniFrame {
    /// RGB24 bytes, 186 * 186 * 3
    pub rgb: Vec<u8>,
    pub gray: Vec<u8>,
    pub icon_brightness: Vec<u8>,
    pub tick_ms: i64,
    pub capture_geometry: i32,
    pub image_hash: u64,
    pub mini_hash: u64,
    pub usable: bool,
    pub loading_screen: bool,
    pub player_heading: Option<f64>,
}

impl MiniFrame {
    pub fn from_rgb(rgb: Vec<u8>, tick_ms: i64, loading_screen: bool, capture_geometry: i32) -> Self {
        assert_eq!(rgb.len(), MINI_SIZE * MINI_SIZE * 3);
        let gray = rgb_to_gray(&rgb);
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
        let (terrain_ok, mini_hash) = has_terrain(&gray, MINI_SIZE);
        let usable = terrain_ok && !loading_screen;
        let player_heading = if usable {
            measure_player_heading(&rgb)
        } else {
            None
        };
        Self {
            rgb,
            gray,
            icon_brightness,
            tick_ms,
            capture_geometry,
            image_hash,
            mini_hash,
            usable,
            loading_screen,
            player_heading,
        }
    }
}

/// Measure golden player triangle arrow heading in radians (0 = right, PI/2 = down).
pub fn measure_player_heading(rgb: &[u8]) -> Option<f64> {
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
    if !previous.usable || !next.usable {
        return None;
    }
    if previous.mini_hash == next.mini_hash {
        return Some(Similarity::IDENTITY);
    }
    match_frame_step(previous, next, 17).or_else(|| match_frame_step(previous, next, 13))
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

fn match_frame_step(previous: &MiniFrame, next: &MiniFrame, step: usize) -> Option<Similarity> {
    let offsets = patch_offsets();
    let mut matches = Vec::new();
    let mut y = 31usize;
    while y < 160 {
        let mut x = 31usize;
        while x < 160 {
            let pt = Point2::new(x as f64, y as f64);
            if inside_mini(pt, 65.0) && !inside_mini(pt, 23.0) {
                if let Some(at) = find_block(&previous.gray, &next.gray, x, y, &offsets) {
                    matches.push(Landmark { from: at, to: pt });
                }
            }
            x += step;
        }
        y += step;
    }
    consensus_motion(&matches)
}

fn find_block(
    earlier: &[u8],
    current: &[u8],
    origin_x: usize,
    origin_y: usize,
    offsets: &[isize; 49],
) -> Option<Point2> {
    const SEARCH: isize = 24;
    const PATCH_R: usize = 6;
    let start = (origin_y * MINI_SIZE + origin_x) as isize;
    let mut patch = [0u8; 49];
    let mut sum = 0i32;
    let mut sq = 0i32;
    for i in 0..49 {
        let v = earlier[(start + offsets[i]) as usize];
        patch[i] = v;
        let vi = v as i32;
        sum += vi;
        sq += vi * vi;
    }
    if (sq as f64) - (sum as f64).powi(2) / 49.0 < 49.0 * 58.0 {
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
        Some(Point2::new(best_x as f64, best_y as f64))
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

fn consensus_motion(matches: &[Landmark]) -> Option<Similarity> {
    if matches.len() < 8 {
        return None;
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
}

impl GrayRaster {
    pub fn from_rgb(width: usize, height: usize, world_per_pixel: f64, rgb: &[u8]) -> Self {
        let terrain = Self {
            width,
            height,
            world_per_pixel,
            gray: rgb_to_terrain_contrast(rgb),
            terrain: None,
        };
        Self {
            width,
            height,
            world_per_pixel,
            gray: rgb_to_gray(rgb),
            terrain: Some(Box::new(terrain)),
        }
    }

    pub fn reduce(&self, factor: usize) -> Self {
        if factor <= 1 {
            return self.clone();
        }
        let w = self.width / factor;
        let h = self.height / factor;
        let mut out = vec![0u8; w * h];
        let area = (factor * factor) as u32;
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0u32;
                for dy in 0..factor {
                    let row = (y * factor + dy) * self.width + x * factor;
                    for dx in 0..factor {
                        sum += self.gray[row + dx] as u32;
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
        }
    }

    #[inline]
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        let left = x as usize;
        let top = y as usize;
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

const CROSS_CHANNEL_FLOOR: f64 = 0.55;
const NEAR_NORTH: &[f64] = &[-0.20, 0.0, 0.20];
const SCALES: &[f64] = &[1.31, 1.58, 1.90, 2.273, 2.72, 3.26, 3.91, 4.69];

fn full_circle_angles() -> Vec<f64> {
    (0..24).map(|i| i as f64 * PI / 12.0).collect()
}

pub fn find_absolute(
    frame: &MiniFrame,
    reference: &GrayRaster,
    anchor: Option<Point2>,
    radius: f64,
    cancel: &AtomicBool,
) -> Option<AbsoluteMatch> {
    if !frame.usable || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let m = find_channel(frame, reference, &frame.gray, None, anchor, radius, cancel, None);
    let Some(ref terrain_ref) = reference.terrain else {
        return m;
    };
    if m.is_some_and(|hit| hit.score >= 0.86) {
        return m;
    }
    let contrast = rgb_to_terrain_contrast(&frame.rgb);
    let terrain = find_channel(
        frame,
        terrain_ref,
        &contrast,
        Some(reference),
        anchor,
        radius,
        cancel,
        None,
    );
    if terrain.is_some_and(|t| m.is_none() || t.score >= 0.90) {
        return terrain;
    }
    let overlay = blue_overlay_mask(frame);
    if let Some(hit) = m {
        if terrain_supports(frame, terrain_ref, &contrast, overlay.as_deref(), hit.transform) {
            return Some(hit);
        }
    }
    if terrain.is_some() {
        return terrain;
    }
    let mask = overlay?;
    find_channel(
        frame,
        terrain_ref,
        &contrast,
        Some(reference),
        anchor,
        radius,
        cancel,
        Some(&mask),
    )
}

fn terrain_supports(
    frame: &MiniFrame,
    terrain: &GrayRaster,
    contrast: &[u8],
    overlay: Option<&[bool]>,
    fit: Similarity,
) -> bool {
    let fine = terrain.reduce((terrain.width / 1080).max(1));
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
    if evaluate(&fine, &samples, cand, None) < CROSS_CHANNEL_FLOOR {
        return false;
    }
    verify_regions(&fine, &samples, cand, CROSS_CHANNEL_FLOOR, 3)
        || verify_regions(&fine, &samples, cand, 0.86, 2)
}

#[allow(clippy::too_many_arguments)]
fn find_channel(
    frame: &MiniFrame,
    reference: &GrayRaster,
    channel: &[u8],
    luminance: Option<&GrayRaster>,
    anchor: Option<Point2>,
    radius: f64,
    cancel: &AtomicBool,
    overlay: Option<&[bool]>,
) -> Option<AbsoluteMatch> {
    let fine = reference.reduce((reference.width / 1080).max(1));
    let use_fine =
        overlay.is_some() && anchor.is_some() && radius <= fine.world_per_pixel * 23.0;
    let coarse = if use_fine {
        fine.clone()
    } else {
        reference.reduce((reference.width / 480).max(1))
    };
    let sparse = collect_samples(frame, channel, 15, 4, overlay);
    let dense = dense_samples(frame, channel, fine.world_per_pixel, overlay);
    if sparse.len() < 30 || dense.len() < 60 {
        return None;
    }
    let full = full_circle_angles();
    if let Some(lum) = luminance {
        let lum_samples = collect_samples(frame, &frame.gray, 8, 2, overlay);
        if lum_samples.len() < 60 {
            return None;
        }
        return search_angles(
            &coarse,
            &fine,
            &sparse,
            &dense,
            anchor,
            radius,
            &full,
            cancel,
            Some(lum),
            Some(&lum_samples),
        );
    }
    let near = search_angles(
        &coarse,
        &fine,
        &sparse,
        &dense,
        anchor,
        radius,
        NEAR_NORTH,
        cancel,
        reference.terrain.as_deref(),
        None,
    );
    if near.is_some_and(|m| m.score >= 0.86) {
        return near;
    }
    let all = search_angles(
        &coarse,
        &fine,
        &sparse,
        &dense,
        anchor,
        radius,
        &full,
        cancel,
        reference.terrain.as_deref(),
        None,
    );
    match (near, all) {
        (Some(n), Some(a)) => Some(if a.score > n.score { a } else { n }),
        (None, Some(a)) => Some(a),
        (Some(n), None) => Some(n),
        (None, None) => None,
    }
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
    cancel: &AtomicBool,
    other_raster: Option<&GrayRaster>,
    luminance_samples: Option<&[SamplePt]>,
) -> Option<AbsoluteMatch> {
    let candidates = scan_parallel(coarse, sparse, anchor, radius, angles, cancel);
    if candidates.is_empty() || cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut ranked: Vec<Candidate> = candidates
        .into_par_iter()
        .map(|seed| refine(fine, dense, seed, coarse.world_per_pixel, anchor, radius))
        .collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score));
    let best = ranked[0];
    let separate = 44.0_f64.max(best.scale * 18.0);
    let rival = ranked
        .iter()
        .filter(|c| Point2::new(c.x, c.y).dist(Point2::new(best.x, best.y)) > separate)
        .map(|c| c.score)
        .fold(0.50_f64, f64::max);
    let margin = best.score - rival;

    let terrain_mode = luminance_samples.is_some();
    let min_score = if terrain_mode { 0.86 } else { 0.75 };
    let min_margin = if terrain_mode { 0.10 } else { 0.075 };
    let region_floor = if terrain_mode { 0.60 } else { 0.54 };

    if best.score < min_score
        || margin < min_margin
        || !verify_regions(fine, dense, best, region_floor, 3)
    {
        return None;
    }
    if let (true, Some(lum), Some(ls)) = (terrain_mode, other_raster, luminance_samples) {
        if evaluate(lum, ls, best, None) < CROSS_CHANNEL_FLOOR {
            return None;
        }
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
    cancel: &AtomicBool,
) -> Vec<Candidate> {
    const BIN: usize = 18;
    let cols = raster.width.div_ceil(BIN);
    let rows = raster.height.div_ceil(BIN);
    let cell_count = cols * rows;
    let world = raster.world_per_pixel;
    let origin = (world - 1.0) * 0.5;
    let gray: Vec<f64> = samples.iter().map(|s| s.gray).collect();
    let sum_x: f64 = gray.iter().sum();
    let sq_x: f64 = gray.iter().map(|g| g * g).sum();
    let stride = if anchor.is_some() { 1usize } else { 2usize };

    let jobs: Vec<(f64, f64)> = SCALES
        .iter()
        .flat_map(|&s| angles.iter().map(move |&a| (s, a)))
        .collect();

    let merged = jobs
        .par_iter()
        .fold(
            || vec![Candidate::default(); cell_count],
            |mut cells, &(scale, angle)| {
                if cancel.load(Ordering::Relaxed) {
                    return cells;
                }
                let a = scale / world * angle.cos();
                let b = scale / world * angle.sin();
                let mut x_off = Vec::with_capacity(samples.len());
                let mut y_off = Vec::with_capacity(samples.len());
                let mut offsets = Vec::with_capacity(samples.len());
                let (mut min_xo, mut max_xo, mut min_yo, mut max_yo) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
                for s in samples {
                    let xo = (a * s.x - b * s.y).round() as i32;
                    let yo = (b * s.x + a * s.y).round() as i32;
                    min_xo = min_xo.min(xo);
                    max_xo = max_xo.max(xo);
                    min_yo = min_yo.min(yo);
                    max_yo = max_yo.max(yo);
                    x_off.push(xo);
                    y_off.push(yo);
                    offsets.push(xo as isize + yo as isize * raster.width as isize);
                }

                let mut left = (-min_xo).max(0);
                let mut top = (-min_yo).max(0);
                let mut right = (raster.width as i32 - max_xo).min(raster.width as i32);
                let mut bottom = (raster.height as i32 - max_yo).min(raster.height as i32);

                if let Some(anc) = anchor {
                    left = left.max(((anc.x - radius - origin) / world).ceil() as i32);
                    top = top.max(((anc.y - radius - origin) / world).ceil() as i32);
                    right = right.min(((anc.x + radius - origin) / world).floor() as i32 + 1);
                    bottom = bottom.min(((anc.y + radius - origin) / world).floor() as i32 + 1);
                }
                if left >= right || top >= bottom {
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
                            if score > cells[cell].score {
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
            },
        )
        .reduce(
            || vec![Candidate::default(); cell_count],
            |mut acc, part| {
                for (a, b) in acc.iter_mut().zip(part.into_iter()) {
                    if b.score > a.score {
                        *a = b;
                    }
                }
                acc
            },
        );

    let mut top: Vec<Candidate> = merged.into_iter().filter(|c| c.score > 0.28).collect();
    top.sort_by(|a, b| b.score.total_cmp(&a.score));
    top.truncate(18);
    top
}

#[inline]
fn in_anchor(x: f64, y: f64, anchor: Option<Point2>, radius: f64) -> bool {
    match anchor {
        None => true,
        Some(a) => (x - a.x).powi(2) + (y - a.y).powi(2) <= radius * radius,
    }
}

fn refine(
    raster: &GrayRaster,
    dense: &[SamplePt],
    seed: Candidate,
    coarse_step: f64,
    anchor: Option<Point2>,
    radius: f64,
) -> Candidate {
    let mut best = seed;
    best.score = evaluate(raster, dense, best, None);
    let mut step = (raster.world_per_pixel * 0.5).max(coarse_step * 0.5);
    for pass in 0..4 {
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
        for da in -1..=1 {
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
    best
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
        if x < 0.0 || y < 0.0 || x >= max_x || y >= max_y {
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
                            || overlay.is_some_and(|m| m[idx])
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

fn blue_overlay_mask(frame: &MiniFrame) -> Option<Vec<bool>> {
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
                for dx in -1isize..=1 {
                    let nb = (cur as isize + dy * MINI_SIZE as isize + dx) as usize;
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

#[derive(Debug, Default, Clone)]
pub struct DirectAbsenceTracker {
    absent_frames: u32,
    first_absent_ms: i64,
    last_frame_ms: i64,
}

impl DirectAbsenceTracker {
    pub fn observe(&mut self, presence: Presence, tick_ms: i64) -> bool {
        if self.last_frame_ms != 0
            && (tick_ms <= self.last_frame_ms || tick_ms - self.last_frame_ms > 1200)
        {
            self.absent_frames = 0;
            self.first_absent_ms = 0;
        }
        self.last_frame_ms = tick_ms;
        match presence {
            Presence::Present => {
                self.absent_frames = 0;
                self.first_absent_ms = 0;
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
        let dyn_img = DynamicImage::ImageRgba8(icon.clone());
        let (iw, ih) = dyn_img.dimensions();
        let mut shapes = Vec::new();
        for &size in &[11usize, 14, 17, 20, 22, 24, 26] {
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

    /// Relaxed low-contrast / slight-offset glyph guard used before confirming direct pass-by absence.
    pub fn has_weak_match(&self, frame: &MiniFrame, expected: Point2) -> bool {
        if !frame.usable
            || frame.icon_brightness.len() < MINI_SIZE * MINI_SIZE
            || !inside_mini(expected, Self::VISIBLE_RADIUS)
        {
            return false;
        }
        const WEAK_RADIUS: i32 = 8;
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
                        Self::score_raw(&frame.icon_brightness, index, shape, 132, 28.0)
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
    ) -> Option<(i32, f64)> {
        let sum_in: i32 = shape
            .inside
            .iter()
            .map(|&off| brightness[(index + off) as usize] as i32)
            .sum();
        if sum_in < shape.inside.len() as i32 * min_inside_avg {
            return None;
        }
        let sum_out: i32 = shape
            .outside
            .iter()
            .map(|&off| brightness[(index + off) as usize] as i32)
            .sum();
        let contrast =
            sum_in as f64 / shape.inside.len() as f64 - sum_out as f64 / shape.outside.len() as f64;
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
        let Some((sum_in, m)) = Self::score_raw(brightness, index, shape, min_avg, 33.0) else {
            return 0.0;
        };
        let mut floor = if for_progress { 0.68 } else { 0.59 };
        if !for_progress && self.is_astraxiom && sum_in < shape.inside.len() as i32 * BRIGHT_GLYPH {
            floor = 0.66;
        }
        if m >= floor { m } else { 0.0 }
    }
}

pub fn has_challenge_green_check(frame: &MiniFrame, mark: MinimapMark) -> bool {
    if mark.size < 18
        || !inside_mini(mark.center, DIRECT_ABSENT_RADIUS)
        || inside_mini(mark.center, DIRECT_ABSENT_INNER_RADIUS)
    {
        return false;
    }
    let cx = (mark.center.x + mark.size as f64 * 0.28).round() as i32;
    let cy = (mark.center.y + mark.size as f64 * 0.38).round() as i32;
    if cx < 3 || cy < 4 || cx + 6 >= MINI_SIZE as i32 || cy + 4 >= MINI_SIZE as i32 {
        return false;
    }
    let stroke = |x: i32, y: i32| -> i32 {
        let i = (y as usize * MINI_SIZE + x as usize) * 3;
        let (r, g, b) = (frame.rgb[i] as i32, frame.rgb[i + 1] as i32, frame.rgb[i + 2] as i32);
        let lead = g - r.max(b);
        if g < 128 || lead < 20 {
            return 0;
        }
        let blue_tinted = g >= 160 && lead >= 35 && b >= r && b - r <= lead;
        if (r - b).abs() <= 14 || blue_tinted { g } else { 0 }
    };
    let green = |x: i32, y: i32| -> i32 {
        frame.rgb[(y as usize * MINI_SIZE + x as usize) * 3 + 1] as i32
    };
    for y in (cy - 2)..=(cy + 2) {
        for x in (cx - 2)..=(cx + 2) {
            let (first, elbow, middle, last) = (
                stroke(x - 1, y - 1),
                stroke(x, y),
                stroke(x + 1, y - 1),
                stroke(x + 2, y - 2),
            );
            if first == 0 || elbow == 0 || middle == 0 || last == 0 {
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
    if !frame.usable || !inside_mini(point, OUTER_VIEW_RADIUS) || inside_mini(point, INNER_VIEW_RADIUS) {
        return None;
    }
    let cx = point.x.round() as i32;
    let cy = point.y.round() as i32;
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
    if template.len() != TEMPLATE_BYTES
        || !frame.usable
        || !inside_mini(expected, OUTER_VIEW_RADIUS)
        || inside_mini(expected, INNER_VIEW_RADIUS)
        || wrap_pi(angle_change).abs() > 0.16
    {
        return Presence::Unknown;
    }
    let cx = expected.x.round() as i32;
    let cy = expected.y.round() as i32;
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
}
