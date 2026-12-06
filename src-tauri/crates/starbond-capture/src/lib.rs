use anyhow::{Result, bail};
use image::{RgbImage, imageops};
use parking_lot::Mutex;
use starbond_domain::CaptureMatchProfile;
use starbond_vision::{MINI_SIZE, MiniFrame, has_terrain_with_profile, rgb_to_gray};
use starbond_win32::{EXPECTED_HEIGHT, EXPECTED_WIDTH, GameWindowHandle, Rect};
use std::f64::consts::PI;

pub mod ring_profile;
pub use ring_profile::MinimapExtractDiagnostics;

use ring_profile::{
    build_minimap_priors, default_height_prior, sample_crop_rgb_adaptive,
    should_use_area_downscale,
};

const PROBE_SIZE: usize = 224;
const MINIMAP_RADIUS: f64 = (MINI_SIZE as f64) / 2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropF {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl CropF {
    pub fn offset(self, dx: f64, dy: f64) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: self.w,
            h: self.h,
        }
    }
}

#[derive(Default, Clone)]
struct CropState {
    client_w: i32,
    client_h: i32,
    candidate: Option<CropF>,
    registered: Option<CropF>,
    registered_prior_name: Option<&'static str>,
    geometry: i32,
    missing_ring_streak: u32,
    last_diag: MinimapExtractDiagnostics,
}

#[inline]
fn advance_missing_streak(streak: u32) -> u32 {
    if streak >= 1_000_000 { 4 } else { streak + 1 }
}

pub struct MinimapCropTracker {
    state: Mutex<CropState>,
    ring_dirs: [(f64, f64); 64],
}

impl Default for MinimapCropTracker {
    fn default() -> Self {
        let mut ring_dirs = [(0.0, 0.0); 64];
        for (i, d) in ring_dirs.iter_mut().enumerate() {
            let a = (i as f64 + 0.5) * 2.0 * PI / 64.0;
            *d = (a.cos(), a.sin());
        }
        Self {
            state: Mutex::new(CropState::default()),
            ring_dirs,
        }
    }
}

impl MinimapCropTracker {
    pub fn reset(&self) {
        *self.state.lock() = CropState::default();
    }

    pub fn last_diagnostics(&self) -> MinimapExtractDiagnostics {
        self.state.lock().last_diag.clone()
    }

    pub fn extract_minimap(&self, full: &RgbImage, client: Rect, tick_ms: i64) -> MiniFrame {
        let loading = is_loading_screen(full, client);
        let profile = CaptureMatchProfile::for_client(client.width, client.height);
        let prior = default_height_prior(client);
        let mut state = self.state.lock();
        if loading || state.client_w != client.width || state.client_h != client.height {
            state.client_w = client.width;
            state.client_h = client.height;
            if state.registered.is_some() {
                state.geometry += 1;
            }
            state.registered = None;
            state.registered_prior_name = None;
            state.candidate = None;
            state.missing_ring_streak = 0;
        }
        let (crop, ring_found, ring_score, probe_terrain_ok, matched_prior) = if loading {
            (prior, false, 0.0, false, None)
        } else if let Some(reg) = state.registered {
            let abs = reg.offset(client.x as f64, client.y as f64);
            let (_, found, score, terrain_ok) =
                self.refine_circle(full, client, abs, true, profile);
            if found {
                state.candidate = None;
                state.missing_ring_streak = 0;
                (abs, true, score, terrain_ok, state.registered_prior_name)
            } else if state.missing_ring_streak >= 3 && state.missing_ring_streak % 4 != 0 {
                state.candidate = None;
                state.missing_ring_streak = advance_missing_streak(state.missing_ring_streak);
                (abs, false, score, terrain_ok, None)
            } else {
                let res = self.remeasure(full, client, prior, profile, &mut state);
                if res.1 {
                    state.missing_ring_streak = 0;
                } else {
                    state.missing_ring_streak = advance_missing_streak(state.missing_ring_streak);
                }
                res
            }
        } else if state.missing_ring_streak >= 3 && state.missing_ring_streak % 4 != 0 {
            let (_, found, score, terrain_ok) =
                self.refine_circle(full, client, prior, true, profile);
            if found {
                let res = self.remeasure(full, client, prior, profile, &mut state);
                if res.1 {
                    state.missing_ring_streak = 0;
                } else {
                    state.missing_ring_streak = advance_missing_streak(state.missing_ring_streak);
                }
                res
            } else {
                state.candidate = None;
                state.missing_ring_streak = advance_missing_streak(state.missing_ring_streak);
                (prior, false, score, terrain_ok, None)
            }
        } else {
            let res = self.remeasure(full, client, prior, profile, &mut state);
            if res.1 {
                state.missing_ring_streak = 0;
            } else {
                state.missing_ring_streak = advance_missing_streak(state.missing_ring_streak);
            }
            res
        };
        let geom = state.geometry;
        let rgb = sample_crop_rgb_adaptive(
            full,
            crop,
            MINI_SIZE,
            profile.use_catmull_rom_resample,
        );
        let frame = MiniFrame::from_rgb_with_profile(
            rgb,
            tick_ms,
            loading,
            geom,
            ring_found,
            profile.tier,
        );
        state.last_diag = MinimapExtractDiagnostics {
            client_width: client.width,
            client_height: client.height,
            resolution_tier: Some(profile.tier),
            aspect_class: Some(profile.aspect),
            ring_found,
            ring_score,
            terrain_ok: if loading {
                false
            } else if ring_found {
                probe_terrain_ok
            } else {
                frame.usable
            },
            matched_prior: matched_prior.map(str::to_string),
            used_catmull_rom: profile.use_catmull_rom_resample,
            used_area_downscale: !profile.use_catmull_rom_resample
                && should_use_area_downscale(crop, MINI_SIZE),
        };
        frame
    }

    fn remeasure(
        &self,
        full: &RgbImage,
        client: Rect,
        prior: CropF,
        profile: CaptureMatchProfile,
        state: &mut CropState,
    ) -> (CropF, bool, f64, bool, Option<&'static str>) {
        let (measured, ring_found, score, terrain_ok, matched_prior) =
            self.find_circle(full, client, prior, profile);
        let rel = measured.offset(-(client.x as f64), -(client.y as f64));
        let changed = ring_found
            && match state.registered {
                Some(r) => !similar_crops(rel, r, prior),
                None => measured != prior,
            };
        if changed {
            if let Some(cand) = state.candidate {
                if similar_crops(rel, cand, prior) {
                    state.registered = Some(rel);
                    state.registered_prior_name = matched_prior;
                    state.candidate = None;
                    state.geometry += 1;
                } else {
                    state.candidate = Some(rel);
                }
            } else {
                state.candidate = Some(rel);
            }
        } else {
            state.candidate = None;
            if ring_found {
                if state.registered.is_none() {
                    // Measured matches default prior: register immediately so subsequent
                    // frames enter the O(1) check_only fast path with ring_hold hysteresis.
                    state.registered = Some(rel);
                    state.registered_prior_name = matched_prior;
                } else if matched_prior.is_some() {
                    state.registered_prior_name = matched_prior;
                }
            }
        }
        let crop = match state.registered {
            Some(r) => r.offset(client.x as f64, client.y as f64),
            None if ring_found => measured,
            None => prior,
        };
        (crop, ring_found, score, terrain_ok, matched_prior)
    }

    fn find_circle(
        &self,
        full: &RgbImage,
        client: Rect,
        prior: CropF,
        profile: CaptureMatchProfile,
    ) -> (CropF, bool, f64, bool, Option<&'static str>) {
        let mut best_score = 0.0_f64;
        let mut best_terrain_ok = false;
        let mut best_hit: Option<(CropF, f64, bool, &'static str)> = None;
        for (name, cand_prior) in build_minimap_priors(client, profile) {
            if (cand_prior.w / cand_prior.h - 1.0).abs() > 0.05 {
                continue;
            }
            let (measured, found, score, terrain_ok) =
                self.refine_circle(full, client, cand_prior, false, profile);
            if found {
                // On 1080p+ preserve exact legacy first-match semantics; on Compact720 early-return
                // immediately on a strong lock (>= 12.0), otherwise let a much cleaner centered
                // fallback prior beat a weak grazing hit from an overlapping search box.
                if profile.tier != starbond_domain::ResolutionTier::Compact720 || score >= 12.0 {
                    if let Some((b_crop, b_score, b_ok, b_name)) = best_hit {
                        if !(score > b_score + 1.5) {
                            return (b_crop, true, b_score, b_ok, Some(b_name));
                        }
                    }
                    return (measured, true, score, terrain_ok, Some(name));
                }
                match best_hit {
                    None => best_hit = Some((measured, score, terrain_ok, name)),
                    Some((_, prev_score, _, _)) if score > prev_score + 1.5 => {
                        best_hit = Some((measured, score, terrain_ok, name));
                    }
                    _ => {}
                }
            } else if score > best_score {
                best_score = score;
                best_terrain_ok = terrain_ok;
            }
        }
        if let Some((b_crop, b_score, b_ok, b_name)) = best_hit {
            (b_crop, true, b_score, b_ok, Some(b_name))
        } else {
            (prior, false, best_score, best_terrain_ok, None)
        }
    }

    fn refine_circle(
        &self,
        full: &RgbImage,
        client: Rect,
        prior: CropF,
        check_only: bool,
        profile: CaptureMatchProfile,
    ) -> (CropF, bool, f64, bool) {
        let clip_left = client.x.max(0) as f64;
        let clip_top = client.y.max(0) as f64;
        let clip_right = client.right().min(full.width() as i32) as f64;
        let clip_bottom = client.bottom().min(full.height() as i32) as f64;
        if prior.w <= 1.0
            || prior.h <= 1.0
            || prior.x < clip_left
            || prior.y < clip_top
            || prior.x + prior.w > clip_right
            || prior.y + prior.h > clip_bottom
        {
            return (prior, false, 0.0, false);
        }
        let sx = prior.w / MINI_SIZE as f64;
        let sy = prior.h / MINI_SIZE as f64;
        let cx = prior.x + prior.w * 0.5;
        let cy = prior.y + prior.h * 0.5;
        let probe = CropF {
            x: cx - PROBE_SIZE as f64 * sx * 0.5,
            y: cy - PROBE_SIZE as f64 * sy * 0.5,
            w: PROBE_SIZE as f64 * sx,
            h: PROBE_SIZE as f64 * sy,
        };
        let max_overhang_x = 12.0 * sx;
        let max_overhang_y = 12.0 * sy;
        if probe.x < clip_left - max_overhang_x
            || probe.y < clip_top - max_overhang_y
            || probe.x + probe.w > clip_right + max_overhang_x
            || probe.y + probe.h > clip_bottom + max_overhang_y
        {
            return (prior, false, 0.0, false);
        }
        let min_col = if probe.x >= clip_left {
            0
        } else {
            (((clip_left - probe.x) / sx).ceil() as isize).clamp(0, PROBE_SIZE as isize)
        };
        let min_row = if probe.y >= clip_top {
            0
        } else {
            (((clip_top - probe.y) / sy).ceil() as isize).clamp(0, PROBE_SIZE as isize)
        };
        let max_col = if probe.x + probe.w <= clip_right {
            PROBE_SIZE as isize - 1
        } else {
            ((((clip_right - probe.x) / sx).floor() as isize) - 1)
                .clamp(-1, PROBE_SIZE as isize - 1)
        };
        let max_row = if probe.y + probe.h <= clip_bottom {
            PROBE_SIZE as isize - 1
        } else {
            ((((clip_bottom - probe.y) / sy).floor() as isize) - 1)
                .clamp(-1, PROBE_SIZE as isize - 1)
        };
        let bounds = (min_col, max_col, min_row, max_row);

        let probe_rgb = sample_crop_rgb_adaptive(
            full,
            probe,
            PROBE_SIZE,
            profile.use_catmull_rom_resample,
        );
        let gray = rgb_to_gray(&probe_rgb);
        let centered = self.ring_score(
            &gray,
            0,
            0,
            0,
            profile.ring_ray_contrast_min,
            profile.ring_quad_rays_min,
            bounds,
        );
        if check_only {
            let (ok, _) = has_terrain_with_profile(&gray, PROBE_SIZE, profile);
            return (
                prior,
                centered >= profile.ring_hold_score_floor && ok,
                centered,
                ok,
            );
        }
        let init_floor = profile.ring_init_score_floor;
        let mut best = init_floor.max(centered + 1.5);
        let mut best_observed = centered;
        let (mut bx, mut by, mut br) = (0i32, 0i32, 0i32);
        let dx_max = profile.ring_search_dx_max;
        let dr_max = profile.ring_search_dr_max;
        for dy in (-dx_max..=dx_max).step_by(2) {
            for dx in (-dx_max..=dx_max).step_by(2) {
                for dr in (-dr_max..=dr_max).step_by(2) {
                    let s = self.ring_score(
                        &gray,
                        dx,
                        dy,
                        dr,
                        profile.ring_ray_contrast_min,
                        profile.ring_quad_rays_min,
                        bounds,
                    ) - 0.12 * (dx.abs() + dy.abs() + dr.abs()) as f64;
                    if s > best_observed {
                        best_observed = s;
                    }
                    if s > best {
                        best = s;
                        bx = dx;
                        by = dy;
                        br = dr;
                    }
                }
            }
        }
        let adjusted = bx != 0 || by != 0 || br != 0;
        let score = if adjusted { best } else { centered };
        if !adjusted && centered < init_floor {
            return (prior, false, best_observed, false);
        }
        let (ok, _) = has_terrain_with_profile(&gray, PROBE_SIZE, profile);
        if !ok {
            return (prior, false, score, false);
        }
        if !adjusted {
            return (prior, true, centered, true);
        }
        let r = MINIMAP_RADIUS + br as f64;
        let adjusted_crop = CropF {
            x: cx + (bx as f64 - r) * sx,
            y: cy + (by as f64 - r) * sy,
            w: 2.0 * r * sx,
            h: 2.0 * r * sy,
        };
        if adjusted_crop.x < clip_left
            || adjusted_crop.y < clip_top
            || adjusted_crop.x + adjusted_crop.w > clip_right
            || adjusted_crop.y + adjusted_crop.h > clip_bottom
        {
            return (prior, false, score, ok);
        }
        (adjusted_crop, true, score, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn ring_score(
        &self,
        gray: &[u8],
        dx: i32,
        dy: i32,
        dr: i32,
        contrast_min: i32,
        quad_rays_min: i32,
        bounds: (isize, isize, isize, isize),
    ) -> f64 {
        let center = (PROBE_SIZE as f64 - 1.0) * 0.5;
        let x = center + dx as f64;
        let y = center + dy as f64;
        let radius = MINIMAP_RADIUS + dr as f64;
        let (min_col, max_col, min_row, max_row) = bounds;
        let sample = |dir: (f64, f64), r: f64| -> Option<i32> {
            let col = (x + dir.0 * r + 0.5).floor() as isize;
            let row = (y + dir.1 * r + 0.5).floor() as isize;
            if col < 0
                || row < 0
                || col >= PROBE_SIZE as isize
                || row >= PROBE_SIZE as isize
                || col < min_col
                || col > max_col
                || row < min_row
                || row > max_row
            {
                return None;
            }
            Some(gray[row as usize * PROBE_SIZE + col as usize] as i32)
        };
        let mut covered = 0;
        let mut quad = 0;
        let mut strength = 0;
        for (i, &dir) in self.ring_dirs.iter().enumerate() {
            if let (Some(p0), Some(p1), Some(inner), Some(outer)) = (
                sample(dir, radius - 1.0),
                sample(dir, radius),
                sample(dir, radius - 4.0),
                sample(dir, radius + 3.0),
            ) {
                let peak = p0.max(p1);
                let contrast = 2 * peak - inner - outer;
                strength += contrast.clamp(-16, 36);
                if contrast >= contrast_min {
                    quad += 1;
                }
            }
            if i % 16 == 15 {
                if quad >= quad_rays_min {
                    covered += 1;
                }
                quad = 0;
            }
        }
        if covered >= 3 {
            strength as f64 / (2.0 * self.ring_dirs.len() as f64)
        } else {
            0.0
        }
    }
}

fn similar_crops(a: CropF, b: CropF, prior: CropF) -> bool {
    let tx = 2.05 * prior.w / MINI_SIZE as f64;
    let ty = 2.05 * prior.h / MINI_SIZE as f64;
    ((a.x + a.w * 0.5) - (b.x + b.w * 0.5)).abs() <= tx
        && ((a.y + a.h * 0.5) - (b.y + b.h * 0.5)).abs() <= ty
        && (a.w - b.w).abs() <= 2.0 * tx
}

pub(crate) fn sample_crop_rgb(
    full: &RgbImage,
    crop: CropF,
    out_size: usize,
    bilinear: bool,
) -> Vec<u8> {
    if out_size == 0 {
        return Vec::new();
    }
    let mut out = vec![0u8; out_size * out_size * 3];
    let fw = full.width() as i32;
    let fh = full.height() as i32;
    if fw <= 0 || fh <= 0 {
        return out;
    }
    let raw = full.as_raw();
    for oy in 0..out_size {
        let sy = crop.y + (oy as f64 + 0.5) * crop.h / out_size as f64 - 0.5;
        for ox in 0..out_size {
            let sx = crop.x + (ox as f64 + 0.5) * crop.w / out_size as f64 - 0.5;
            let dst = (oy * out_size + ox) * 3;
            if bilinear {
                let x0 = (sx.floor() as i32).clamp(0, fw - 1);
                let y0 = (sy.floor() as i32).clamp(0, fh - 1);
                let x1 = (x0 + 1).min(fw - 1);
                let y1 = (y0 + 1).min(fh - 1);
                let fx = (sx - x0 as f64).clamp(0.0, 1.0);
                let fy = (sy - y0 as f64).clamp(0.0, 1.0);
                let i00 = (y0 * fw + x0) as usize * 3;
                let i10 = (y0 * fw + x1) as usize * 3;
                let i01 = (y1 * fw + x0) as usize * 3;
                let i11 = (y1 * fw + x1) as usize * 3;
                for c in 0..3 {
                    let top = raw[i00 + c] as f64 * (1.0 - fx) + raw[i10 + c] as f64 * fx;
                    let bot = raw[i01 + c] as f64 * (1.0 - fx) + raw[i11 + c] as f64 * fx;
                    out[dst + c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
            } else {
                let ix = (sx.round() as i32).clamp(0, fw - 1) as usize;
                let iy = (sy.round() as i32).clamp(0, fh - 1) as usize;
                let src = (iy * fw as usize + ix) * 3;
                out[dst..dst + 3].copy_from_slice(&raw[src..src + 3]);
            }
        }
    }
    out
}

/// Detect pale bottom hint banner during teleport loading screens.
pub fn is_loading_screen(image: &RgbImage, client: Rect) -> bool {
    const COLS: i32 = 16;
    const ROWS: i32 = 5;
    if client.width <= 0 || client.height <= 0 || image.width() == 0 || image.height() == 0 {
        return false;
    }
    let above = (client.y + client.height * 73 / 100).clamp(0, image.height() as i32 - 1) as u32;
    let mut pale_cols = 0;
    let mut edges = 0;
    for i in 0..COLS {
        let x = (client.x + client.width * (2 * i + 1) / (2 * COLS)).clamp(0, image.width() as i32 - 1) as u32;
        let mut pale_rows = 0;
        let mut light = 0i32;
        for row in 0..ROWS {
            let y = (client.y + client.height * (77 + row * 5) / 100).clamp(0, image.height() as i32 - 1) as u32;
            let p = image.get_pixel(x, y);
            let low = p[0].min(p[1]).min(p[2]) as i32;
            let high = p[0].max(p[1]).max(p[2]) as i32;
            if low >= 200 && high - low <= 30 {
                pale_rows += 1;
                light += low;
            }
        }
        if pale_rows < 4 {
            continue;
        }
        pale_cols += 1;
        let u = image.get_pixel(x, above);
        let upper_avg = (u[0] as i32 + u[1] as i32 + u[2] as i32) / 3;
        if light / pale_rows - upper_avg >= 25 {
            edges += 1;
        }
    }
    pale_cols >= 14 && edges >= 11
}

/// Convert a sub-rectangle of a top-down BGRA32 buffer into packed RGB24 using
/// pre-allocated row slices. Avoids intermediate full-frame RGB allocation and
/// per-byte `Vec::push` overhead on 4K (8.3M pixel) captures.
pub fn bgra_rect_to_rgb(bgra: &[u8], full_w: usize, full_h: usize, sub: Rect) -> Vec<u8> {
    if full_w == 0 || full_h == 0 || sub.width <= 0 || sub.height <= 0 {
        return Vec::new();
    }
    let Some(expected_len) = full_w.checked_mul(full_h).and_then(|n| n.checked_mul(4)) else {
        return Vec::new();
    };
    if bgra.len() < expected_len {
        return Vec::new();
    }
    let x0 = (sub.x as i64).clamp(0, full_w as i64) as usize;
    let y0 = (sub.y as i64).clamp(0, full_h as i64) as usize;
    let x1 = (sub.x as i64 + sub.width as i64).clamp(0, full_w as i64) as usize;
    let y1 = (sub.y as i64 + sub.height as i64).clamp(0, full_h as i64) as usize;
    let sub_w = x1.saturating_sub(x0);
    let sub_h = y1.saturating_sub(y0);
    if sub_w == 0 || sub_h == 0 {
        return Vec::new();
    }

    let mut rgb = vec![0u8; sub_w * sub_h * 3];
    let src_row_bytes = full_w * 4;
    let dst_row_bytes = sub_w * 3;
    let x0_bytes = x0 * 4;
    let row_span_bytes = sub_w * 4;

    for row in 0..sub_h {
        let src_start = (y0 + row) * src_row_bytes + x0_bytes;
        let src_row = &bgra[src_start..src_start + row_span_bytes];
        let dst_start = row * dst_row_bytes;
        let dst_row = &mut rgb[dst_start..dst_start + dst_row_bytes];
        for (src_px, dst_px) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(3)) {
            dst_px[0] = src_px[2]; // R
            dst_px[1] = src_px[1]; // G
            dst_px[2] = src_px[0]; // B
        }
    }
    rgb
}

#[cfg(windows)]
mod gdi_capture {
    use super::*;
    use std::cell::RefCell;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HBITMAP, HDC, HGDIOBJ,
        ReleaseDC, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};

    struct ScreenDcGuard(HDC);
    impl Drop for ScreenDcGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = ReleaseDC(None, self.0);
            }
        }
    }

    struct SelectedObjGuard {
        dc: HDC,
        old: Option<HGDIOBJ>,
    }
    impl SelectedObjGuard {
        fn restore(&mut self) {
            if let Some(old) = self.old.take() {
                unsafe {
                    let _ = SelectObject(self.dc, old);
                }
            }
        }
    }
    impl Drop for SelectedObjGuard {
        fn drop(&mut self) {
            self.restore();
        }
    }

    #[derive(Default)]
    struct GdiCaptureCache {
        mem_dc: Option<HDC>,
        bmp: Option<HBITMAP>,
        bmp_w: i32,
        bmp_h: i32,
        bgra_buf: Vec<u8>,
    }

    impl GdiCaptureCache {
        fn reset_gdi(&mut self) {
            unsafe {
                if let Some(bmp) = self.bmp.take() {
                    let _ = DeleteObject(bmp.into());
                }
                if let Some(dc) = self.mem_dc.take() {
                    let _ = DeleteDC(dc);
                }
            }
            self.bmp_w = 0;
            self.bmp_h = 0;
        }
    }

    impl Drop for GdiCaptureCache {
        fn drop(&mut self) {
            self.reset_gdi();
        }
    }

    thread_local! {
        static GDI_CAPTURE_CACHE: RefCell<GdiCaptureCache> = RefCell::new(GdiCaptureCache::default());
    }

    pub(super) fn with_captured_window_bgra<T>(
        game: &GameWindowHandle,
        f: impl FnOnce(&[u8], i32, i32, Rect) -> Result<T>,
    ) -> Result<T> {
        let (outer, client_screen) = game.read_bounds().map_err(|e| anyhow::anyhow!(e))?;
        if !game.is_responsive() {
            bail!("游戏窗口暂时无响应");
        }
        const MAX_CAPTURE_DIM: i32 = 8192;
        let w = outer.width;
        let h = outer.height;
        if w <= 0 || h <= 0 || w > MAX_CAPTURE_DIM || h > MAX_CAPTURE_DIM {
            bail!("无效或超出上限的窗口尺寸: {w}x{h}");
        }
        let byte_len = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| anyhow::anyhow!("截图缓冲尺寸溢出"))?;
        let rel_client = Rect {
            x: client_screen.x - outer.x,
            y: client_screen.y - outer.y,
            width: client_screen.width,
            height: client_screen.height,
        };

        GDI_CAPTURE_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            unsafe {
                let need_alloc = cache.mem_dc.is_none()
                    || cache.bmp.is_none()
                    || cache.bmp_w != w
                    || cache.bmp_h != h;
                if need_alloc {
                    let raw_screen_dc = GetDC(None);
                    if raw_screen_dc.is_invalid() {
                        cache.reset_gdi();
                        bail!("GetDC 获取屏幕设备上下文失败");
                    }
                    let screen_dc = ScreenDcGuard(raw_screen_dc);

                    if cache.mem_dc.is_none() {
                        let raw_mem_dc = CreateCompatibleDC(Some(screen_dc.0));
                        if raw_mem_dc.is_invalid() {
                            cache.reset_gdi();
                            bail!("CreateCompatibleDC 创建内存设备上下文失败");
                        }
                        cache.mem_dc = Some(raw_mem_dc);
                    }

                    if cache.bmp.is_none() || cache.bmp_w != w || cache.bmp_h != h {
                        if let Some(old_bmp) = cache.bmp.take() {
                            let _ = DeleteObject(old_bmp.into());
                        }
                        cache.bmp_w = 0;
                        cache.bmp_h = 0;
                        let raw_bmp = CreateCompatibleBitmap(screen_dc.0, w, h);
                        if raw_bmp.is_invalid() {
                            cache.reset_gdi();
                            bail!("CreateCompatibleBitmap 创建兼容位图失败");
                        }
                        cache.bmp = Some(raw_bmp);
                        cache.bmp_w = w;
                        cache.bmp_h = h;
                    }
                }

                let mem_dc = cache.mem_dc.expect("mem_dc initialized");
                let bmp = cache.bmp.expect("bmp initialized");

                let raw_old = SelectObject(mem_dc, bmp.into());
                if raw_old.is_invalid() || raw_old.0 == (-1isize as *mut core::ffi::c_void) {
                    cache.reset_gdi();
                    bail!("SelectObject 选入位图失败");
                }
                let mut selected = SelectedObjGuard {
                    dc: mem_dc,
                    old: Some(raw_old),
                };

                let ok = PrintWindow(game.hwnd(), mem_dc, PRINT_WINDOW_FLAGS(2)).as_bool();
                // Win32 contract: bitmap MUST be deselected from mem_dc BEFORE calling GetDIBits or reset_gdi.
                selected.restore();
                if !ok {
                    cache.reset_gdi();
                    bail!("PrintWindow 读取游戏画面失败");
                }

                if cache.bgra_buf.len() != byte_len {
                    cache.bgra_buf.resize(byte_len, 0);
                    if cache.bgra_buf.capacity() > byte_len.saturating_mul(2)
                        && cache.bgra_buf.capacity() > 16 * 1024 * 1024
                    {
                        cache.bgra_buf.shrink_to(byte_len);
                    }
                }
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h, // top-down
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let copied_lines = GetDIBits(
                    mem_dc,
                    bmp,
                    0,
                    h as u32,
                    Some(cache.bgra_buf.as_mut_ptr() as *mut core::ffi::c_void),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if copied_lines == 0 {
                    cache.reset_gdi();
                    bail!("GetDIBits 读取游戏画面像素失败");
                }
            }
            f(&cache.bgra_buf[..byte_len], w, h, rel_client)
        })
    }
}

#[cfg(windows)]
pub fn capture_window_rgb(game: &GameWindowHandle) -> Result<(RgbImage, Rect)> {
    gdi_capture::with_captured_window_bgra(game, |bgra, w, h, rel_client| {
        let rgb = bgra_rect_to_rgb(
            bgra,
            w as usize,
            h as usize,
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
        );
        let img = RgbImage::from_raw(w as u32, h as u32, rgb)
            .ok_or_else(|| anyhow::anyhow!("创建截图缓冲失败"))?;
        Ok((img, rel_client))
    })
}

/// Capture only the game client area directly from the BGRA capture buffer without an
/// intermediate full-frame RGB allocation or full-frame 1080p resampling.
/// Ideal for live field reward OCR which already scales its small sub-region coordinates proportionally.
#[cfg(windows)]
pub fn capture_client_rgb(game: &GameWindowHandle) -> Result<RgbImage> {
    gdi_capture::with_captured_window_bgra(game, |bgra, w, h, rel_client| {
        let fw = w as usize;
        let fh = h as usize;
        let x0 = (rel_client.x.max(0) as usize).min(fw);
        let y0 = (rel_client.y.max(0) as usize).min(fh);
        let cw = (rel_client.width.max(0) as usize).min(fw - x0);
        let ch = (rel_client.height.max(0) as usize).min(fh - y0);
        if cw == 0 || ch == 0 {
            bail!("无效的客户区截图尺寸");
        }
        let clamped = Rect {
            x: x0 as i32,
            y: y0 as i32,
            width: cw as i32,
            height: ch as i32,
        };
        let rgb = bgra_rect_to_rgb(bgra, fw, fh, clamped);
        RgbImage::from_raw(cw as u32, ch as u32, rgb)
            .ok_or_else(|| anyhow::anyhow!("创建客户区截图缓冲失败"))
    })
}

#[cfg(windows)]
pub fn capture_normalized_1080p(game: &GameWindowHandle) -> Result<RgbImage> {
    let cropped = capture_client_rgb(game)?;
    if cropped.width() == EXPECTED_WIDTH as u32 && cropped.height() == EXPECTED_HEIGHT as u32 {
        Ok(cropped)
    } else {
        Ok(imageops::resize(
            &cropped,
            EXPECTED_WIDTH as u32,
            EXPECTED_HEIGHT as u32,
            imageops::FilterType::CatmullRom,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_rect_to_rgb_swaps_channels_and_crops_subrect_accurately() {
        let full_w = 6usize;
        let full_h = 5usize;
        let mut bgra = vec![0u8; full_w * full_h * 4];
        for y in 0..full_h {
            for x in 0..full_w {
                let off = (y * full_w + x) * 4;
                // Distinct B, G, R, A values per coordinate
                bgra[off] = (10 + x * 7 + y) as u8; // B
                bgra[off + 1] = (80 + x + y * 9) as u8; // G
                bgra[off + 2] = (160 + x * 5 + y * 3) as u8; // R
                bgra[off + 3] = 255; // A
            }
        }

        // 1. Sub-rect crop (simulating client rect inside window border/titlebar)
        let sub = Rect {
            x: 2,
            y: 1,
            width: 3,
            height: 2,
        };
        let rgb_sub = bgra_rect_to_rgb(&bgra, full_w, full_h, sub);
        assert_eq!(rgb_sub.len(), 3 * 2 * 3);
        for ry in 0..2usize {
            for rx in 0..3usize {
                let sx = rx + 2;
                let sy = ry + 1;
                let dst = (ry * 3 + rx) * 3;
                let expected_r = (160 + sx * 5 + sy * 3) as u8;
                let expected_g = (80 + sx + sy * 9) as u8;
                let expected_b = (10 + sx * 7 + sy) as u8;
                assert_eq!(
                    &rgb_sub[dst..dst + 3],
                    &[expected_r, expected_g, expected_b],
                    "mismatch at sub ({rx},{ry})"
                );
            }
        }

        // 2. Full-frame conversion
        let rgb_full = bgra_rect_to_rgb(
            &bgra,
            full_w,
            full_h,
            Rect {
                x: 0,
                y: 0,
                width: full_w as i32,
                height: full_h as i32,
            },
        );
        assert_eq!(rgb_full.len(), full_w * full_h * 3);
        assert_eq!(&rgb_full[0..3], &[160, 80, 10]);

        // 3. Out-of-bounds / clamping / empty guards
        let clamped = bgra_rect_to_rgb(
            &bgra,
            full_w,
            full_h,
            Rect {
                x: 4,
                y: 3,
                width: 10,
                height: 10,
            },
        );
        // Clamped to 2x2 starting at (4,3)
        assert_eq!(clamped.len(), 2 * 2 * 3);
        assert_eq!(
            &clamped[0..3],
            &[(160 + 4 * 5 + 3 * 3) as u8, (80 + 4 + 3 * 9) as u8, (10 + 4 * 7 + 3) as u8]
        );
        assert!(bgra_rect_to_rgb(&bgra, full_w, full_h, Rect { x: 0, y: 0, width: 0, height: 2 }).is_empty());
        assert!(bgra_rect_to_rgb(&bgra, full_w, full_h, Rect { x: -5, y: 0, width: 3, height: 2 }).is_empty());
        let neg_partial = bgra_rect_to_rgb(&bgra, full_w, full_h, Rect { x: -2, y: -1, width: 4, height: 3 });
        assert_eq!(neg_partial.len(), 2 * 2 * 3);
        assert_eq!(&neg_partial[0..3], &[160, 80, 10]);
        assert!(bgra_rect_to_rgb(&bgra[..12], full_w, full_h, sub).is_empty());
    }

    #[test]
    fn is_loading_screen_returns_false_for_zero_sized_image_without_panic() {
        let client = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        assert!(!is_loading_screen(&RgbImage::new(0, 0), client));
        assert!(!is_loading_screen(&RgbImage::new(0, 1080), client));
        assert!(!is_loading_screen(&RgbImage::new(1920, 0), client));
    }

    fn make_ring_test_frame(
        w: i32,
        h: i32,
        cx: f64,
        cy: f64,
        radius: f64,
        tint_center_red: bool,
    ) -> (RgbImage, Rect) {
        let mut img = RgbImage::from_pixel(w as u32, h as u32, image::Rgb([55, 62, 68]));
        let scale = radius / 93.0;
        let ring_half_w = 0.95 * scale;
        let feather = (0.75 * scale).max(0.55);
        let bound = (radius + 6.0 * scale.max(0.6)).ceil() as i32;
        let x0 = ((cx as i32) - bound).max(0);
        let y0 = ((cy as i32) - bound).max(0);
        let x1 = ((cx as i32) + bound).min(w - 1);
        let y1 = ((cy as i32) + bound).min(h - 1);
        for iy in y0..=y1 {
            for ix in x0..=x1 {
                let dx = ix as f64 - cx;
                let dy = iy as f64 - cy;
                let dist = dx.hypot(dy);
                let mx = dx / scale;
                let my = dy / scale;
                let (mut r, mut g, mut b) = if dist <= radius {
                    let ridge = ((mx * 0.22).sin() * (my * 0.19).cos() * 36.0)
                        + ((mx * 0.55 + my * 0.42).sin() * 20.0);
                    if tint_center_red && dist < 12.0 * scale {
                        (210.0, 48.0, 48.0)
                    } else {
                        (
                            (90.0 + ridge).clamp(25.0, 210.0),
                            (118.0 + ridge * 0.9).clamp(30.0, 220.0),
                            (74.0 + ridge * 0.7).clamp(25.0, 195.0),
                        )
                    }
                } else {
                    (55.0, 62.0, 68.0)
                };
                let ring_d = (dist - (radius - 0.5 * scale)).abs();
                if ring_d <= ring_half_w + feather {
                    let alpha = ((ring_half_w + feather - ring_d) / (2.0 * feather)).clamp(0.0, 1.0);
                    r = r * (1.0 - alpha) + 185.0 * alpha;
                    g = g * (1.0 - alpha) + 182.0 * alpha;
                    b = b * (1.0 - alpha) + 175.0 * alpha;
                }
                img.put_pixel(
                    ix as u32,
                    iy as u32,
                    image::Rgb([
                        r.round().clamp(0.0, 255.0) as u8,
                        g.round().clamp(0.0, 255.0) as u8,
                        b.round().clamp(0.0, 255.0) as u8,
                    ]),
                );
            }
        }
        (
            img,
            Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
        )
    }

    #[test]
    fn standard_16x9_registers_immediately_and_uses_fast_path_on_frame_2() {
        let tracker = MinimapCropTracker::default();
        let (img, client) = make_ring_test_frame(1920, 1080, 147.0, 124.0, 93.0, false);

        assert!(tracker.state.lock().registered.is_none());
        let f1 = tracker.extract_minimap(&img, client, 1000);
        let d1 = tracker.last_diagnostics();
        assert!(f1.ring_found && f1.usable);
        assert_eq!(f1.capture_geometry, 0);
        assert_eq!(d1.matched_prior.as_deref(), Some("standard_height"));

        // Frame 1 at default prior MUST register immediately so Frame 2 enters check_only fast path
        {
            let st = tracker.state.lock();
            assert!(
                st.registered.is_some(),
                "standard 16:9 must register immediately on frame 1"
            );
            assert_eq!(st.registered_prior_name, Some("standard_height"));
            assert!(st.candidate.is_none());
        }

        // Frame 2 hits the registered check_only path with stable geometry & preserved prior name
        let f2 = tracker.extract_minimap(&img, client, 1090);
        let d2 = tracker.last_diagnostics();
        assert!(f2.ring_found && f2.usable);
        assert_eq!(f2.capture_geometry, 0);
        assert_eq!(d2.matched_prior.as_deref(), Some("standard_height"));
        assert!(tracker.state.lock().registered.is_some());
    }

    #[test]
    fn shifted_first_frame_samples_measured_crop_before_two_frame_registration() {
        let tracker = MinimapCropTracker::default();
        // Match compact_wide_offset (cx=0.152*720=109.44, cy=0.132*720=95.04, r=0.095*720=68.4)
        // with a vivid red marker at its center (which sits outside the center of default prior!)
        let (img, client) = make_ring_test_frame(
            1280,
            720,
            0.152 * 720.0,
            0.132 * 720.0,
            0.095 * 720.0,
            true,
        );

        let f1 = tracker.extract_minimap(&img, client, 1000);
        let d1 = tracker.last_diagnostics();
        assert!(f1.ring_found && f1.usable);
        assert_eq!(d1.matched_prior.as_deref(), Some("compact_wide_offset"));
        assert_eq!(f1.capture_geometry, 0);
        // Frame 1 is NOT permanently registered yet (2-frame debounce via candidate)
        {
            let st = tracker.state.lock();
            assert!(st.registered.is_none());
            assert!(st.candidate.is_some());
        }
        // Center pixel of f1 MUST reflect the red center of `measured`, NOT stale `prior`
        let center_idx = (93 * MINI_SIZE + 93) * 3;
        assert!(
            f1.rgb[center_idx] > 180 && f1.rgb[center_idx + 1] < 80,
            "frame 1 must sample measured crop (got RGB={:?})",
            &f1.rgb[center_idx..center_idx + 3]
        );

        // Frame 2 confirms candidate -> promotes to registered & increments geometry
        let f2 = tracker.extract_minimap(&img, client, 1090);
        assert!(f2.ring_found && f2.usable);
        assert_eq!(f2.capture_geometry, 1);
        assert!(tracker.state.lock().registered.is_some());
    }

    #[test]
    fn menu_missing_ring_backoff_recovers_immediately_and_resets_on_resize() {
        let tracker = MinimapCropTracker::default();
        let (ring_img, client) = make_ring_test_frame(1920, 1080, 147.0, 124.0, 93.0, false);
        let menu_img = RgbImage::from_pixel(1920, 1080, image::Rgb([30, 34, 42]));

        // Frame 1: register standard minimap
        let f1 = tracker.extract_minimap(&ring_img, client, 1000);
        assert!(f1.ring_found);
        assert_eq!(tracker.state.lock().missing_ring_streak, 0);

        // Simulate 6 consecutive menu frames (streak reaches 6; frames 4 & 6 skip heavy find_circle)
        for i in 1..=6u32 {
            let mf = tracker.extract_minimap(&menu_img, client, 1000 + i as i64 * 90);
            assert!(!mf.ring_found);
            assert_eq!(tracker.state.lock().missing_ring_streak, i);
        }

        // Next tick (while streak=6 -> would have skipped remeasure on failure) minimap reappears:
        // check_only MUST recover immediately in 1 tick and reset missing_ring_streak to 0!
        let rec = tracker.extract_minimap(&ring_img, client, 2000);
        assert!(rec.ring_found && rec.usable);
        assert_eq!(tracker.state.lock().missing_ring_streak, 0);

        // Enter menu again, build up streak, then resize client -> streak MUST reset and detect immediately
        for i in 1..=5u32 {
            let mf = tracker.extract_minimap(&menu_img, client, 2000 + i as i64 * 90);
            assert!(!mf.ring_found);
        }
        assert_eq!(tracker.state.lock().missing_ring_streak, 5);

        let (ring_720, client_720) = make_ring_test_frame(
            1280,
            720,
            147.0 * 720.0 / 1080.0,
            124.0 * 720.0 / 1080.0,
            93.0 * 720.0 / 1080.0,
            false,
        );
        let after_resize = tracker.extract_minimap(&ring_720, client_720, 3000);
        assert!(after_resize.ring_found && after_resize.usable);
        assert_eq!(tracker.state.lock().missing_ring_streak, 0);
    }
}
