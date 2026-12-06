use crate::{MINI_SIZE, MiniFrame};
use std::cell::RefCell;

const W3D: usize = 960;
const H3D: usize = 540;
const ROI3D_X0: usize = 20;
const ROI3D_X1: usize = 812;
const ROI3D_Y0: usize = 44;
const ROI3D_Y1: usize = 486;

struct Shiny3dScratch {
    resized: Vec<u8>,
    violet: Vec<u8>,
    gold: Vec<u8>,
    sat_v: Vec<u32>,
    sat_g: Vec<u32>,
    x_taps: Vec<(usize, usize, u32, u32)>,
    y_taps: Vec<(usize, usize, u32, u32)>,
}

impl Shiny3dScratch {
    fn new() -> Self {
        Self {
            resized: Vec::new(),
            violet: Vec::new(),
            gold: Vec::new(),
            sat_v: Vec::new(),
            sat_g: Vec::new(),
            x_taps: Vec::with_capacity(ROI3D_X1 - ROI3D_X0),
            y_taps: Vec::with_capacity(ROI3D_Y1 - ROI3D_Y0),
        }
    }

    fn ensure_base(&mut self) {
        if self.resized.len() != W3D * H3D * 3 {
            self.resized.resize(W3D * H3D * 3, 0);
        }
        if self.violet.len() != W3D * H3D {
            self.violet.resize(W3D * H3D, 0);
        }
        if self.gold.len() != W3D * H3D {
            self.gold.resize(W3D * H3D, 0);
        }
    }
}

thread_local! {
    static SHINY_3D_SCRATCH: RefCell<Shiny3dScratch> = RefCell::new(Shiny3dScratch::new());
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShinyVisualHit {
    pub x: f64,
    pub y: f64,
    pub score: f64,
    pub confidence: f64,
}

#[inline]
fn is_minimap_violet(r: i32, g: i32, b: i32) -> bool {
    b >= 165 && r >= 115 && b - g >= 24 && r - g >= 4 && r + b >= 2 * g + 36
}

#[inline]
fn is_minimap_gold(r: i32, g: i32, b: i32) -> bool {
    r >= 170 && g >= 125 && r - b >= 35 && g - b >= 12
}

#[inline]
fn is_world3d_violet(r: i32, g: i32, b: i32) -> bool {
    b >= 170 && b >= r + 6 && r >= 120 && b - g >= 28 && r - g >= 6 && r + b >= 2 * g + 44
}

#[inline]
fn is_world3d_gold(r: i32, g: i32, b: i32) -> bool {
    r >= 180 && g >= 135 && r - b >= 42 && g - b >= 14
}

#[inline]
fn pixel_lum(rgb: &[u8], w: usize, x: usize, y: usize) -> i32 {
    let idx = (y * w + x) * 3;
    let r = rgb[idx] as i32;
    let g = rgb[idx + 1] as i32;
    let b = rgb[idx + 2] as i32;
    (77 * r + 150 * g + 29 * b + 128) >> 8
}

/// Vertical color-dipole verifier: confirms a crisp violet crown (`top_y..=mid_y`)
/// directly above a warm golden base (`mid_y+1..=bot_y`), rejecting cyan/blue crystals,
/// magenta effects, pure golden quest stars, and flat purple foliage.
pub fn vertical_dipole_score(
    rgb: &[u8],
    w: usize,
    h: usize,
    cx: usize,
    cy: usize,
    half_w: isize,
    top_y: isize,
    mid_y: isize,
    bot_y: isize,
) -> f64 {
    if w == 0 || h == 0 || rgb.len() < w.saturating_mul(h).saturating_mul(3) {
        return 0.0;
    }
    let wi = w as isize;
    let hi = h as isize;
    let cxi = cx as isize;
    let cyi = cy as isize;

    let mut up_cnt = 0usize;
    let mut up_bg_sum = 0i64;
    let mut up_rg_sum = 0i64;

    for oy in top_y..=mid_y {
        let py = cyi + oy;
        if py < 0 || py >= hi {
            continue;
        }
        let row_base = (py as usize) * w;
        for ox in -half_w..=half_w {
            let px = cxi + ox;
            if px < 0 || px >= wi {
                continue;
            }
            let idx = (row_base + px as usize) * 3;
            let r = rgb[idx] as i32;
            let g = rgb[idx + 1] as i32;
            let b = rgb[idx + 2] as i32;
            if b >= 155 && b - g >= 18 {
                up_cnt += 1;
                up_bg_sum += (b - g) as i64;
                up_rg_sum += (r - g) as i64;
            }
        }
    }

    if up_cnt < 12 {
        return 0.0;
    }

    let mut lo_cnt = 0usize;
    let mut lo_rb_sum = 0i64;
    let mut lo_gb_sum = 0i64;

    for oy in (mid_y + 1)..=bot_y {
        let py = cyi + oy;
        if py < 0 || py >= hi {
            continue;
        }
        let row_base = (py as usize) * w;
        for ox in -half_w..=half_w {
            let px = cxi + ox;
            if px < 0 || px >= wi {
                continue;
            }
            let idx = (row_base + px as usize) * 3;
            let r = rgb[idx] as i32;
            let g = rgb[idx + 1] as i32;
            let b = rgb[idx + 2] as i32;
            if r >= 160 && r - b >= 25 {
                lo_cnt += 1;
                lo_rb_sum += (r - b) as i64;
                lo_gb_sum += (g - b) as i64;
            }
        }
    }

    if lo_cnt < 6 {
        return 0.0;
    }

    let avg_up_bg = up_bg_sum as f64 / up_cnt as f64;
    let avg_up_rg = up_rg_sum as f64 / up_cnt as f64;
    let avg_lo_rb = lo_rb_sum as f64 / lo_cnt as f64;
    let avg_lo_gb = lo_gb_sum as f64 / lo_cnt as f64;

    if avg_up_bg >= 28.0 && avg_up_rg >= 8.0 && avg_lo_rb >= 45.0 && avg_lo_gb >= 18.0 {
        avg_up_bg + avg_lo_rb
    } else {
        0.0
    }
}

#[inline]
fn eval_minimap_candidate(
    rgb: &[u8],
    violet: &[u8],
    gold: &[u8],
    cx: usize,
    cy: usize,
) -> Option<f64> {
    let mut v_cnt = 0usize;
    for oy in -7isize..=4 {
        let row = (cy as isize + oy) as usize * MINI_SIZE;
        for ox in -6isize..=6 {
            let idx = row + (cx as isize + ox) as usize;
            v_cnt += violet[idx] as usize;
        }
    }
    if v_cnt < 18 {
        return None;
    }

    let mut g_cnt = 0usize;
    for oy in 4isize..=11 {
        let row = (cy as isize + oy) as usize * MINI_SIZE;
        for ox in -6isize..=6 {
            let idx = row + (cx as isize + ox) as usize;
            g_cnt += gold[idx] as usize;
        }
    }
    if g_cnt < 8 {
        return None;
    }

    // Outer isolation ring: d2 in 144..=361 (radius 12..=19), step 2
    let mut ring_total = 0usize;
    let mut ring_bg = 0usize;
    let mut oy = -19isize;
    while oy <= 19 {
        let py = cy as isize + oy;
        if py >= 0 && (py as usize) < MINI_SIZE {
            let row = (py as usize) * MINI_SIZE;
            let oy2 = oy * oy;
            let mut ox = -19isize;
            while ox <= 19 {
                let d2 = ox * ox + oy2;
                if (144..=361).contains(&d2) {
                    let px = cx as isize + ox;
                    if px >= 0 && (px as usize) < MINI_SIZE {
                        let idx = row + px as usize;
                        ring_total += 1;
                        if violet[idx] != 0 || gold[idx] != 0 {
                            ring_bg += 1;
                        }
                    }
                }
                ox += 2;
            }
        }
        oy += 2;
    }
    if ring_total == 0 || (ring_bg as f64 / ring_total as f64) > 0.14 {
        return None;
    }

    if vertical_dipole_score(rgb, MINI_SIZE, MINI_SIZE, cx, cy, 6, -7, 4, 11) <= 0.0 {
        return None;
    }

    let score = v_cnt as f64 + (g_cnt.min(24) as f64) * 0.6;
    if score >= 34.0 { Some(score) } else { None }
}

/// Detect the violet-over-gold Shiny Chipo badge on a 186x186 normalized minimap frame.
/// Returns minimap pixel coordinates `(x, y)` in `[0..186)`.
pub fn detect_shiny_in_minimap(frame: &MiniFrame) -> Option<ShinyVisualHit> {
    if !frame.ring_found
        || !frame.usable
        || frame.loading_screen
        || frame.rgb.len() < MINI_SIZE * MINI_SIZE * 3
    {
        return None;
    }

    let mut violet = [0u8; MINI_SIZE * MINI_SIZE];
    let mut gold = [0u8; MINI_SIZE * MINI_SIZE];
    let mut violet_total = 0usize;
    let mut gold_total = 0usize;

    for y in 0..MINI_SIZE {
        let dy = y as f64 - 93.0;
        let dy2 = dy * dy;
        if dy2 > 84.0 * 84.0 {
            continue;
        }
        let row = y * MINI_SIZE;
        for x in 0..MINI_SIZE {
            let dx = x as f64 - 93.0;
            if dx * dx + dy2 > 84.0 * 84.0 {
                continue;
            }
            let idx = row + x;
            let p = idx * 3;
            let r = frame.rgb[p] as i32;
            let g = frame.rgb[p + 1] as i32;
            let b = frame.rgb[p + 2] as i32;
            if is_minimap_violet(r, g, b) {
                violet[idx] = 1;
                violet_total += 1;
            }
            if is_minimap_gold(r, g, b) {
                gold[idx] = 1;
                gold_total += 1;
            }
        }
    }

    if violet_total < 18 || gold_total < 8 {
        return None;
    }

    let mut best: Option<(usize, usize, f64)> = None;
    let mut cy = 16usize;
    while cy < MINI_SIZE - 16 {
        let dy = cy as f64 - 93.0;
        let dy2 = dy * dy;
        if dy2 <= 80.0 * 80.0 {
            let mut cx = 16usize;
            while cx < MINI_SIZE - 16 {
                let dx = cx as f64 - 93.0;
                if dx * dx + dy2 <= 80.0 * 80.0 {
                    if let Some(score) = eval_minimap_candidate(&frame.rgb, &violet, &gold, cx, cy)
                    {
                        if best.is_none_or(|(_, _, bs)| score > bs) {
                            best = Some((cx, cy, score));
                        }
                    }
                }
                cx += 2;
            }
        }
        cy += 2;
    }

    let (mut best_x, mut best_y, mut best_score) = best?;

    // Gentle 1px local refinement around the winning coarse grid point
    let rx0 = best_x.saturating_sub(1).max(16);
    let rx1 = (best_x + 1).min(MINI_SIZE - 17);
    let ry0 = best_y.saturating_sub(1).max(16);
    let ry1 = (best_y + 1).min(MINI_SIZE - 17);
    for ry in ry0..=ry1 {
        let dy = ry as f64 - 93.0;
        for rx in rx0..=rx1 {
            let dx = rx as f64 - 93.0;
            if dx * dx + dy * dy <= 80.0 * 80.0 {
                if let Some(score) = eval_minimap_candidate(&frame.rgb, &violet, &gold, rx, ry) {
                    if score > best_score {
                        best_x = rx;
                        best_y = ry;
                        best_score = score;
                    }
                }
            }
        }
    }

    let confidence = ((best_score - 28.0) / 45.0).clamp(0.35, 1.0);
    Some(ShinyVisualHit {
        x: best_x as f64,
        y: best_y as f64,
        score: best_score,
        confidence,
    })
}

#[inline]
fn rect_sum(sat: &[u32], stride: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> usize {
    let a = sat[y0 * stride + x0];
    let b = sat[y0 * stride + (x1 + 1)];
    let c = sat[(y1 + 1) * stride + x0];
    let d = sat[(y1 + 1) * stride + (x1 + 1)];
    (d + a - b - c) as usize
}

/// Detect the floating 3D-world Shiny Chipo indicator + crisp white distance tag (`"57m"`)
/// in a captured game client RGB24 frame.
/// Returns normalized screen coordinates `(x, y)` in `[0.0, 1.0]`.
pub fn detect_shiny_in_world_3d(rgb: &[u8], width: u32, height: u32) -> Option<ShinyVisualHit> {
    detect_shiny_in_world_3d_subrect(rgb, width, height, 0, 0, width, height)
}

/// Zero-copy subrect entry point for 3D-world Shiny Chipo detection directly over a full-window
/// RGB24 buffer `(full_w x full_h)` restricted to the client rect `(rx, ry, rw, rh)`.
/// Resizes only the active scan ROI (`x in 20..812, y in 44..486`), reuses thread-local scratch
/// buffers with zero per-call heap allocations, and early-exits before SAT construction whenever
/// total violet/gold pixels in the ROI cannot satisfy candidate thresholds.
pub fn detect_shiny_in_world_3d_subrect(
    rgb: &[u8],
    full_w: u32,
    full_h: u32,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<ShinyVisualHit> {
    let fw = full_w as usize;
    let fh = full_h as usize;
    let x0 = rx as usize;
    let y0 = ry as usize;
    let w = rw as usize;
    let h = rh as usize;
    let needed = fw.checked_mul(fh)?.checked_mul(3)?;
    if w < 320
        || h < 180
        || rgb.len() < needed
        || x0.checked_add(w).is_none_or(|r| r > fw)
        || y0.checked_add(h).is_none_or(|b| b > fh)
    {
        return None;
    }

    SHINY_3D_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        scratch.ensure_base();
        let Shiny3dScratch {
            resized,
            violet,
            gold,
            sat_v,
            sat_g,
            x_taps,
            y_taps,
        } = &mut *scratch;

        let mut violet_total = 0usize;
        let mut gold_total = 0usize;

        // Resize ONLY the active scan ROI (`y in 44..486, x in 20..812`) directly from the subrect
        // while simultaneously building violet/gold masks and counting totals for fast early-exit.
        if w == W3D && h == H3D {
            let src_stride = fw * 3;
            let x0_bytes = x0 * 3;
            for oy in ROI3D_Y0..ROI3D_Y1 {
                let src_row = (y0 + oy) * src_stride + x0_bytes;
                let dst_row_px = oy * W3D;
                for ox in ROI3D_X0..ROI3D_X1 {
                    let s = src_row + ox * 3;
                    let idx = dst_row_px + ox;
                    let d = idx * 3;
                    let r = rgb[s];
                    let g = rgb[s + 1];
                    let b = rgb[s + 2];
                    resized[d] = r;
                    resized[d + 1] = g;
                    resized[d + 2] = b;

                    let (ri, gi, bi) = (r as i32, g as i32, b as i32);
                    let is_v = is_world3d_violet(ri, gi, bi);
                    let is_g = is_world3d_gold(ri, gi, bi);
                    violet[idx] = is_v as u8;
                    gold[idx] = is_g as u8;
                    violet_total += is_v as usize;
                    gold_total += is_g as usize;
                }
            }
        } else {
            let max_x = (w - 1) as f64;
            let max_y = (h - 1) as f64;
            let scale_x = w as f64 / W3D as f64;
            let scale_y = h as f64 / H3D as f64;

            x_taps.clear();
            for ox in ROI3D_X0..ROI3D_X1 {
                let sx = ((ox as f64 + 0.5) * scale_x - 0.5).clamp(0.0, max_x);
                let ix0 = sx.floor() as usize;
                let ix1 = (ix0 + 1).min(w - 1);
                let wx1 = ((sx - ix0 as f64) * 256.0).round().clamp(0.0, 256.0) as u32;
                let wx0 = 256 - wx1;
                x_taps.push(((x0 + ix0) * 3, (x0 + ix1) * 3, wx0, wx1));
            }

            y_taps.clear();
            let src_stride = fw * 3;
            for oy in ROI3D_Y0..ROI3D_Y1 {
                let sy = ((oy as f64 + 0.5) * scale_y - 0.5).clamp(0.0, max_y);
                let iy0 = sy.floor() as usize;
                let iy1 = (iy0 + 1).min(h - 1);
                let wy1 = ((sy - iy0 as f64) * 256.0).round().clamp(0.0, 256.0) as u32;
                let wy0 = 256 - wy1;
                y_taps.push(((y0 + iy0) * src_stride, (y0 + iy1) * src_stride, wy0, wy1));
            }

            for (y_off, &(row0, row1, wy0, wy1)) in y_taps.iter().enumerate() {
                let oy = ROI3D_Y0 + y_off;
                let dst_row_px = oy * W3D;
                for (x_off, &(tx0, tx1, wx0, wx1)) in x_taps.iter().enumerate() {
                    let ox = ROI3D_X0 + x_off;
                    let p00 = row0 + tx0;
                    let p01 = row0 + tx1;
                    let p10 = row1 + tx0;
                    let p11 = row1 + tx1;

                    let r_top = rgb[p00] as u32 * wx0 + rgb[p01] as u32 * wx1;
                    let r_bot = rgb[p10] as u32 * wx0 + rgb[p11] as u32 * wx1;
                    let r = ((r_top * wy0 + r_bot * wy1 + 32_768) >> 16) as u8;

                    let g_top = rgb[p00 + 1] as u32 * wx0 + rgb[p01 + 1] as u32 * wx1;
                    let g_bot = rgb[p10 + 1] as u32 * wx0 + rgb[p11 + 1] as u32 * wx1;
                    let g = ((g_top * wy0 + g_bot * wy1 + 32_768) >> 16) as u8;

                    let b_top = rgb[p00 + 2] as u32 * wx0 + rgb[p01 + 2] as u32 * wx1;
                    let b_bot = rgb[p10 + 2] as u32 * wx0 + rgb[p11 + 2] as u32 * wx1;
                    let b = ((b_top * wy0 + b_bot * wy1 + 32_768) >> 16) as u8;

                    let idx = dst_row_px + ox;
                    let d = idx * 3;
                    resized[d] = r;
                    resized[d + 1] = g;
                    resized[d + 2] = b;

                    let (ri, gi, bi) = (r as i32, g as i32, b as i32);
                    let is_v = is_world3d_violet(ri, gi, bi);
                    let is_g = is_world3d_gold(ri, gi, bi);
                    violet[idx] = is_v as u8;
                    gold[idx] = is_g as u8;
                    violet_total += is_v as usize;
                    gold_total += is_g as usize;
                }
            }
        }

        // Fast exact early-exit before allocating/building 4.16 MB SATs and 66k-window scan
        if violet_total < 16 || gold_total < 10 {
            return None;
        }

        // Build summed-area tables over the active ROI for O(1) window counts
        let stride = W3D + 1;
        let sat_len = (H3D + 1) * stride;
        if sat_v.len() != sat_len {
            sat_v.resize(sat_len, 0);
        }
        if sat_g.len() != sat_len {
            sat_g.resize(sat_len, 0);
        }
        let top_row = ROI3D_Y0 * stride;
        sat_v[top_row + ROI3D_X0..=top_row + ROI3D_X1].fill(0);
        sat_g[top_row + ROI3D_X0..=top_row + ROI3D_X1].fill(0);
        for y in ROI3D_Y0..ROI3D_Y1 {
            let mut rv = 0u32;
            let mut rg = 0u32;
            let src_row = y * W3D;
            let prev_row = y * stride;
            let cur_row = (y + 1) * stride;
            sat_v[cur_row + ROI3D_X0] = 0;
            sat_g[cur_row + ROI3D_X0] = 0;
            for x in ROI3D_X0..ROI3D_X1 {
                rv += violet[src_row + x] as u32;
                rg += gold[src_row + x] as u32;
                sat_v[cur_row + x + 1] = sat_v[prev_row + x + 1] + rv;
                sat_g[cur_row + x + 1] = sat_g[prev_row + x + 1] + rg;
            }
        }

        let mut best: Option<(usize, usize, f64)> = None;
        let mut cy = 64usize;
        while cy < 460 {
            let mut cx = 42usize;
            while cx < 785 {
                if cx < 225 && cy < 255 {
                    cx += 2;
                    continue;
                }

                // Respect exclusion bounds (y in 55..470, x in 35..795, skip minimap+quest box)
                let v_cnt = rect_sum(sat_v, stride, cx - 5, cy - 5, cx + 5, cy + 3);
                if !(16..=44).contains(&v_cnt) {
                    cx += 2;
                    continue;
                }
                let g_cnt = rect_sum(sat_g, stride, cx - 5, cy + 3, cx + 5, cy + 9);
                if g_cnt < 10 {
                    cx += 2;
                    continue;
                }

                // Outer isolation ring: d2 in 100..=256 (radius 10..=16), step 2
                let mut ring_total = 0usize;
                let mut ring_bg = 0usize;
                let mut oy = -16isize;
                while oy <= 16 {
                    let py = (cy as isize + oy) as usize;
                    let row = py * W3D;
                    let oy2 = oy * oy;
                    let mut ox = -16isize;
                    while ox <= 16 {
                        let d2 = ox * ox + oy2;
                        if (100..=256).contains(&d2) {
                            let px = (cx as isize + ox) as usize;
                            let idx = row + px;
                            ring_total += 1;
                            if violet[idx] != 0 || gold[idx] != 0 {
                                ring_bg += 1;
                            }
                        }
                        ox += 2;
                    }
                    oy += 2;
                }
                if ring_total == 0 || (ring_bg as f64 / ring_total as f64) > 0.08 {
                    cx += 2;
                    continue;
                }

                // Crisp white distance text ("57m") directly beneath the gold base: oy 10..=23, ox -13..=13
                let mut wt = 0usize;
                for oy in 10isize..=23 {
                    let py = (cy as isize + oy) as usize;
                    if py >= H3D {
                        continue;
                    }
                    let row = py * W3D;
                    for ox in -13isize..=13 {
                        let px = (cx as isize + ox) as usize;
                        if px == 0 || px + 1 >= W3D {
                            continue;
                        }
                        let p = (row + px) * 3;
                        let r = resized[p] as i32;
                        let g = resized[p + 1] as i32;
                        let b = resized[p + 2] as i32;
                        let min_c = r.min(g).min(b);
                        let max_c = r.max(g).max(b);
                        if min_c >= 190 && (max_c - min_c) <= 28 {
                            let lum = (77 * r + 150 * g + 29 * b + 128) >> 8;
                            let lum_l = pixel_lum(resized, W3D, px - 1, py);
                            let lum_r = pixel_lum(resized, W3D, px + 1, py);
                            if lum - lum_l.min(lum_r) >= 45 {
                                wt += 1;
                            }
                        }
                    }
                }
                if wt < 6 {
                    cx += 2;
                    continue;
                }

                if vertical_dipole_score(resized, W3D, H3D, cx, cy, 5, -5, 3, 9) <= 0.0 {
                    cx += 2;
                    continue;
                }

                // Cool-indigo B-R dominance check: real 3D Shiny Chipo violet crowns have cool
                // periwinkle/indigo cores (avg B-R >= +18, >= 10 pixels with B-R >= 15), rejecting
                // warm pink/rose/lavender hair or UI badges over gold & white strokes.
                let mut up_br_sum = 0i64;
                let mut blue_dom_cnt = 0usize;
                for oy in -5isize..=3 {
                    let py = (cy as isize + oy) as usize;
                    let row = py * W3D;
                    for ox in -5isize..=5 {
                        let px = (cx as isize + ox) as usize;
                        let idx = row + px;
                        if violet[idx] != 0 {
                            let p = idx * 3;
                            let br = resized[p + 2] as i32 - resized[p] as i32;
                            up_br_sum += br as i64;
                            if br >= 15 {
                                blue_dom_cnt += 1;
                            }
                        }
                    }
                }
                let avg_up_br = up_br_sum as f64 / v_cnt as f64;
                if avg_up_br < 18.0 || blue_dom_cnt < 10 {
                    cx += 2;
                    continue;
                }

                let score =
                    v_cnt as f64 + (g_cnt.min(16) as f64) * 0.7 + (wt.min(20) as f64) * 0.5;
                if score >= 36.0 && best.is_none_or(|(_, _, bs)| score > bs) {
                    best = Some((cx, cy, score));
                }
                cx += 2;
            }
            cy += 2;
        }

        let (bx, by, bscore) = best?;
        let confidence = ((bscore - 32.0) / 30.0).clamp(0.4, 1.0);
        Some(ShinyVisualHit {
            x: bx as f64 / W3D as f64,
            y: by as f64 / H3D as f64,
            score: bscore,
            confidence,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_terrain_minimap_rgb() -> Vec<u8> {
        // Textured greenish terrain so MiniFrame::from_rgb_with_ring marks `usable == true`
        let mut rgb = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for y in 0..MINI_SIZE {
            for x in 0..MINI_SIZE {
                let p = (y * MINI_SIZE + x) * 3;
                let wave = (((x * 19 + y * 13) % 41) as i32) - 20;
                let checker = if ((x / 4) + (y / 4)) % 2 == 0 { 16 } else { -16 };
                let r = (72 + wave + checker).clamp(20, 140) as u8;
                let g = (108 + wave + checker).clamp(30, 170) as u8;
                let b = (62 + wave / 2).clamp(20, 120) as u8;
                rgb[p] = r;
                rgb[p + 1] = g;
                rgb[p + 2] = b;
            }
        }
        rgb
    }

    fn paint_rect(
        rgb: &mut [u8],
        w: usize,
        h: usize,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        color: [u8; 3],
    ) {
        for y in y0..=y1.min(h - 1) {
            for x in x0..=x1.min(w - 1) {
                let p = (y * w + x) * 3;
                rgb[p] = color[0];
                rgb[p + 1] = color[1];
                rgb[p + 2] = color[2];
            }
        }
    }

    #[test]
    fn empty_and_short_buffers_never_panic() {
        let empty = MiniFrame::from_rgb(Vec::new(), 0, false, 0);
        assert!(detect_shiny_in_minimap(&empty).is_none());

        let loading = MiniFrame::from_rgb_with_ring(make_terrain_minimap_rgb(), 0, true, 0, true);
        assert!(detect_shiny_in_minimap(&loading).is_none());

        assert!(detect_shiny_in_world_3d(&[], 0, 0).is_none());
        assert!(detect_shiny_in_world_3d(&[0u8; 100], 960, 540).is_none());
        assert!(detect_shiny_in_world_3d(&[0u8; 320 * 100 * 3], 320, 100).is_none());
        assert_eq!(vertical_dipole_score(&[], 0, 0, 0, 0, 5, -5, 3, 9), 0.0);
    }

    #[test]
    fn minimap_detector_finds_synthetic_shiny_and_rejects_decoys() {
        // 1. Positive synthetic violet-over-gold sprite at (120, 62)
        let mut rgb = make_terrain_minimap_rgb();
        paint_rect(&mut rgb, MINI_SIZE, MINI_SIZE, 116, 56, 124, 65, [158, 122, 232]); // violet crown
        paint_rect(&mut rgb, MINI_SIZE, MINI_SIZE, 117, 66, 123, 71, [238, 198, 72]); // gold base
        let frame = MiniFrame::from_rgb_with_ring(rgb, 100, false, 0, true);
        assert!(frame.usable, "synthetic terrain must be usable");
        let hit = detect_shiny_in_minimap(&frame).expect("expected shiny minimap hit");
        assert!((hit.x - 120.0).abs() <= 4.0, "hit.x={}", hit.x);
        assert!((hit.y - 62.0).abs() <= 4.0, "hit.y={}", hit.y);
        assert!(hit.confidence >= 0.35 && hit.confidence <= 1.0);

        // 2. Reject uniform purple field (fails isolation ring + gold base)
        let mut purple_field = make_terrain_minimap_rgb();
        paint_rect(&mut purple_field, MINI_SIZE, MINI_SIZE, 80, 40, 150, 110, [160, 120, 235]);
        let purple_frame = MiniFrame::from_rgb_with_ring(purple_field, 100, false, 0, true);
        assert!(detect_shiny_in_minimap(&purple_frame).is_none());

        // 3. Reject golden quest star without violet crown
        let mut gold_only = make_terrain_minimap_rgb();
        paint_rect(&mut gold_only, MINI_SIZE, MINI_SIZE, 116, 56, 124, 70, [242, 202, 74]);
        let gold_frame = MiniFrame::from_rgb_with_ring(gold_only, 100, false, 0, true);
        assert!(detect_shiny_in_minimap(&gold_frame).is_none());

        // 4. Reject pure cyan/blue crystal over gold (avg_up_rg < 8)
        let mut cyan_crystal = make_terrain_minimap_rgb();
        paint_rect(&mut cyan_crystal, MINI_SIZE, MINI_SIZE, 116, 56, 124, 65, [90, 155, 240]);
        paint_rect(&mut cyan_crystal, MINI_SIZE, MINI_SIZE, 117, 66, 123, 71, [238, 198, 72]);
        let cyan_frame = MiniFrame::from_rgb_with_ring(cyan_crystal, 100, false, 0, true);
        assert!(detect_shiny_in_minimap(&cyan_frame).is_none());
    }

    #[test]
    fn world_3d_detector_finds_synthetic_shiny_with_distance_tag_and_rejects_decoys() {
        let mut bg = vec![55u8; W3D * H3D * 3];
        // Paint synthetic 3D indicator at (640, 200)
        paint_rect(&mut bg, W3D, H3D, 637, 196, 643, 202, [165, 118, 242]); // violet upper
        paint_rect(&mut bg, W3D, H3D, 637, 203, 643, 208, [242, 196, 68]); // gold lower
        // Paint crisp white distance digits ("57m") at y=213..=220 with dark background around strokes
        for &sx in &[634usize, 638, 642, 646] {
            for sy in 213..=219 {
                let p = (sy * W3D + sx) * 3;
                bg[p] = 245;
                bg[p + 1] = 245;
                bg[p + 2] = 245;
            }
        }
        let hit = detect_shiny_in_world_3d(&bg, W3D as u32, H3D as u32)
            .expect("expected 3D world shiny hit");
        assert!((hit.x - 640.0 / W3D as f64).abs() <= 0.015, "x={}", hit.x);
        assert!((hit.y - 200.0 / H3D as f64).abs() <= 0.02, "y={}", hit.y);

        // Without crisp white distance text -> rejected!
        let mut no_text = vec![55u8; W3D * H3D * 3];
        paint_rect(&mut no_text, W3D, H3D, 637, 196, 643, 202, [165, 118, 242]);
        paint_rect(&mut no_text, W3D, H3D, 637, 203, 643, 208, [242, 196, 68]);
        assert!(detect_shiny_in_world_3d(&no_text, W3D as u32, H3D as u32).is_none());

        // Inside excluded minimap/quest box (100, 120) -> rejected!
        let mut in_quest_box = vec![55u8; W3D * H3D * 3];
        paint_rect(&mut in_quest_box, W3D, H3D, 97, 116, 103, 122, [165, 118, 242]);
        paint_rect(&mut in_quest_box, W3D, H3D, 97, 123, 103, 128, [242, 196, 68]);
        for &sx in &[94usize, 98, 102, 106] {
            for sy in 133..=139 {
                let p = (sy * W3D + sx) * 3;
                in_quest_box[p] = 245;
                in_quest_box[p + 1] = 245;
                in_quest_box[p + 2] = 245;
            }
        }
        assert!(detect_shiny_in_world_3d(&in_quest_box, W3D as u32, H3D as u32).is_none());
    }

    #[test]
    fn world_3d_detector_rejects_pink_hair_and_warm_lavender_decoys_while_keeping_cool_violet() {
        let build_scene = |upper_rgb: [u8; 3]| -> Vec<u8> {
            let mut img = vec![55u8; W3D * H3D * 3];
            // Upper crown matching p_028.png / real 3D geometry at (546, 280)
            paint_rect(&mut img, W3D, H3D, 543, 276, 549, 282, upper_rgb);
            // Golden crest / base directly beneath
            paint_rect(&mut img, W3D, H3D, 543, 283, 549, 288, [240, 195, 70]);
            // Crisp white strokes below (matching collar / distance digits)
            for &sx in &[540usize, 544, 548, 552] {
                for sy in 293..=299 {
                    let p = (sy * W3D + sx) * 3;
                    img[p] = 245;
                    img[p + 1] = 245;
                    img[p + 2] = 245;
                }
            }
            img
        };

        // 1. Pink/rose anime hair decoy from p_028.png (`[220, 175, 218]`, B-R = -2) -> REJECTED!
        let pink_hair = build_scene([220, 175, 218]);
        assert!(
            detect_shiny_in_world_3d(&pink_hair, W3D as u32, H3D as u32).is_none(),
            "pink/rose hair over gold+white decoy must be rejected"
        );

        // 2. Slightly cool lavender-pink decoy (`[205, 160, 215]`, B-R = +10) passes pixel gate
        //    `b >= r + 6`, but MUST be rejected by cool-indigo `avg_up_br >= 18 && blue_dom >= 10`!
        let warm_lavender = build_scene([205, 160, 215]);
        assert!(
            detect_shiny_in_world_3d(&warm_lavender, W3D as u32, H3D as u32).is_none(),
            "weakly blue-shifted lavender decoy (B-R=+10) must be rejected by B-R dominance check"
        );

        // 3. Real cool-violet Shiny Chipo crown (`[165, 118, 242]`, B-R = +77) -> STILL DETECTED!
        let cool_violet = build_scene([165, 118, 242]);
        let hit = detect_shiny_in_world_3d(&cool_violet, W3D as u32, H3D as u32)
            .expect("real cool-violet Shiny Chipo indicator must still pass");
        assert!((hit.x - 546.0 / W3D as f64).abs() <= 0.015, "x={}", hit.x);
        assert!((hit.y - 280.0 / H3D as f64).abs() <= 0.02, "y={}", hit.y);
    }

    #[test]
    fn world_3d_subrect_matches_cropped_and_has_no_scratch_leakage() {
        // Embed a 1280x720 game client inside a larger 1320x780 window frame with titlebar + border
        let full_w = 1320usize;
        let full_h = 780usize;
        let rx = 18usize;
        let ry = 35usize;
        let cw = 1280usize;
        let ch = 720usize;
        let mut full = vec![48u8; full_w * full_h * 3];
        // Fill bright titlebar noise outside client rect to confirm subrect never reads outside (rx,ry,cw,ch)
        paint_rect(&mut full, full_w, full_h, 0, 0, full_w - 1, ry - 1, [245, 245, 245]);

        // Paint scaled 3D Shiny Chipo badge + white distance digits inside client rect
        // Canonical (640, 200) on 960x540 -> (853, 267) on 1280x720 (4/3x scale)
        paint_rect(&mut full, full_w, full_h, rx + 849, ry + 261, rx + 858, ry + 269, [165, 118, 242]);
        paint_rect(&mut full, full_w, full_h, rx + 849, ry + 270, rx + 858, ry + 278, [242, 196, 68]);
        for &sx in &[845usize, 851, 856, 862] {
            for sy in 284..=293 {
                for ox in 0..=1 {
                    let p = ((ry + sy) * full_w + (rx + sx + ox)) * 3;
                    full[p] = 245;
                    full[p + 1] = 245;
                    full[p + 2] = 245;
                }
            }
        }

        let cropped = crop_rgb(&full, full_w, rx, ry, cw, ch);
        let hit_cropped = detect_shiny_in_world_3d(&cropped, cw as u32, ch as u32)
            .expect("cropped 1280x720 shiny must be detected");
        let hit_subrect = detect_shiny_in_world_3d_subrect(
            &full,
            full_w as u32,
            full_h as u32,
            rx as u32,
            ry as u32,
            cw as u32,
            ch as u32,
        )
        .expect("subrect 1280x720 shiny must be detected");
        assert_eq!(hit_subrect, hit_cropped);

        // Repeat with a clean blank frame to verify zero scratch leakage across thread-local reuse
        let blank = vec![50u8; full_w * full_h * 3];
        assert!(detect_shiny_in_world_3d_subrect(
            &blank,
            full_w as u32,
            full_h as u32,
            rx as u32,
            ry as u32,
            cw as u32,
            ch as u32,
        )
        .is_none());

        // Out-of-bounds / overflowing subrect safely returns None without panicking
        assert!(detect_shiny_in_world_3d_subrect(&full, full_w as u32, full_h as u32, u32::MAX, 0, 960, 540).is_none());
        assert!(detect_shiny_in_world_3d_subrect(&full, full_w as u32, full_h as u32, 500, 0, 960, 540).is_none());
        assert!(detect_shiny_in_world_3d_subrect(&full, full_w as u32, full_h as u32, 0, 0, 319, 180).is_none());

        // Re-running positive hit after negative frame must still produce exact same result
        let hit_again = detect_shiny_in_world_3d_subrect(
            &full,
            full_w as u32,
            full_h as u32,
            rx as u32,
            ry as u32,
            cw as u32,
            ch as u32,
        )
        .expect("second subrect pass must remain identical");
        assert_eq!(hit_again, hit_cropped);
    }

    /// Locate the `AzurPromilia` game client rect `(x, y, w, h)` inside a full-desktop
    /// recording frame by finding its bordered bright Windows titlebar (`16..=38px` tall,
    /// width >= 700, 16:9 client area below). Returns `None` on pure desktop / Explorer / OBS
    /// frames where the game window is not shown.
    fn detect_game_client_rect(
        rgb: &[u8],
        w: usize,
        h: usize,
    ) -> Option<(usize, usize, usize, usize)> {
        if w < 1000 || h < 600 {
            return Some((0, 0, w, h));
        }
        let is_title_bright = |x: usize, y: usize| -> bool {
            let p = (y * w + x) * 3;
            let (r, g, b) = (rgb[p], rgb[p + 1], rgb[p + 2]);
            let min_c = r.min(g).min(b);
            let max_c = r.max(g).max(b);
            min_c >= 205 && (max_c - min_c) <= 24
        };
        let is_pure_white = |x: usize, y: usize| -> bool {
            let p = (y * w + x) * 3;
            rgb[p] >= 235 && rgb[p + 1] >= 235 && rgb[p + 2] >= 235
        };

        // Probe near x = 1050 (always inside both centered windowed and L-frame docked AzurPromilia)
        let probe_x = (w * 55 / 100).min(w - 1);
        for y in 140..560.min(h.saturating_sub(200)) {
            let lum_prev = pixel_lum(rgb, w, probe_x, y - 1);
            if lum_prev >= 205 || !is_title_bright(probe_x, y) {
                continue;
            }
            let mut y1 = y;
            while y1 < h && is_title_bright(probe_x, y1) {
                y1 += 1;
            }
            let bh = y1.saturating_sub(y);
            if !(15..=38).contains(&bh) || y1 + 360 > h {
                continue;
            }
            // Measure horizontal titlebar extent near the top of the bar (above icon/caption text)
            let ym = (y + 2).min(y1 - 1);
            let mut xl = probe_x;
            while xl > 0 && is_title_bright(xl - 1, ym) {
                xl -= 1;
            }
            let mut xr = probe_x;
            while xr + 1 < w && is_title_bright(xr + 1, ym) {
                xr += 1;
            }
            // Also cross-check bottom of titlebar in case top border had slight anti-aliasing
            let ym2 = y1.saturating_sub(2).max(y);
            let mut xl2 = probe_x;
            while xl2 > 0 && is_title_bright(xl2 - 1, ym2) {
                xl2 -= 1;
            }
            let mut xr2 = probe_x;
            while xr2 + 1 < w && is_title_bright(xr2 + 1, ym2) {
                xr2 += 1;
            }
            let x0 = xl.min(xl2);
            let x1 = xr.max(xr2);
            let cw = x1.saturating_sub(x0) + 1;
            if cw < 700 {
                continue;
            }
            // Require dark top window border across most of the titlebar (rejects white UI panels)
            let mut border_dark = 0usize;
            let mut border_total = 0usize;
            for sx in (x0 + 40..x1.saturating_sub(40)).step_by(40) {
                border_total += 1;
                if pixel_lum(rgb, w, sx, y - 1) < 205 {
                    border_dark += 1;
                }
            }
            if border_total == 0 || border_dark * 10 < border_total * 7 {
                continue;
            }
            // Require game content below (not mostly white Explorer/companion panel)
            let mut non_white_below = 0usize;
            let mut below_total = 0usize;
            let probe_y = (y1 + 12).min(h - 1);
            for sx in (x0 + 40..x1.saturating_sub(40)).step_by(40) {
                below_total += 1;
                if !is_pure_white(sx, probe_y) {
                    non_white_below += 1;
                }
            }
            if below_total == 0 || non_white_below * 10 < below_total * 6 {
                continue;
            }
            // Reject OBS / Explorer: game client bottom must fit ~16:9 within desktop above taskbar
            let expected_h = (cw as f64 * 9.0 / 16.0).round() as usize;
            if y1 + expected_h > h + 16 {
                continue;
            }
            let ch = expected_h.min(h - y1);
            if ch >= 360 {
                return Some((x0, y1, cw, ch));
            }
        }
        None
    }

    fn crop_rgb(rgb: &[u8], w: usize, x0: usize, y0: usize, cw: usize, ch: usize) -> Vec<u8> {
        let mut out = vec![0u8; cw * ch * 3];
        for y in 0..ch {
            let src = ((y0 + y) * w + x0) * 3;
            let dst = y * cw * 3;
            out[dst..dst + cw * 3].copy_from_slice(&rgb[src..src + cw * 3]);
        }
        out
    }

    fn extract_minimap_prior_rgb(
        full_rgb: &[u8],
        full_w: usize,
        full_h: usize,
        cx: usize,
        cy: usize,
        ch: usize,
    ) -> Vec<u8> {
        let scale = ch as f64 / 1080.0;
        let x0 = cx as f64 + 54.0 * scale;
        let y0 = cy as f64 + 31.0 * scale;
        let span = 186.0 * scale;
        let step = span / MINI_SIZE as f64;
        let max_x = (full_w - 1) as f64;
        let max_y = (full_h - 1) as f64;

        let mut out = vec![0u8; MINI_SIZE * MINI_SIZE * 3];
        for oy in 0..MINI_SIZE {
            let sy = (y0 + (oy as f64 + 0.5) * step - 0.5).clamp(0.0, max_y);
            let iy0 = sy.floor() as usize;
            let iy1 = (iy0 + 1).min(full_h - 1);
            let fy = sy - iy0 as f64;
            for ox in 0..MINI_SIZE {
                let sx = (x0 + (ox as f64 + 0.5) * step - 0.5).clamp(0.0, max_x);
                let ix0 = sx.floor() as usize;
                let ix1 = (ix0 + 1).min(full_w - 1);
                let fx = sx - ix0 as f64;
                let p00 = (iy0 * full_w + ix0) * 3;
                let p01 = (iy0 * full_w + ix1) * 3;
                let p10 = (iy1 * full_w + ix0) * 3;
                let p11 = (iy1 * full_w + ix1) * 3;
                let d = (oy * MINI_SIZE + ox) * 3;
                for c in 0..3 {
                    let top = full_rgb[p00 + c] as f64 * (1.0 - fx) + full_rgb[p01 + c] as f64 * fx;
                    let bot = full_rgb[p10 + c] as f64 * (1.0 - fx) + full_rgb[p11 + c] as f64 * fx;
                    out[d + c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        out
    }

    #[test]
    #[ignore]
    fn replay_real_shiny_and_negative_frames_from_env() {
        let pos_dir = std::env::var("STARBOND_SHINY_POS_DIR")
            .expect("set STARBOND_SHINY_POS_DIR to run real shiny replay");
        let neg_dir = std::env::var("STARBOND_SHINY_NEG_DIR")
            .expect("set STARBOND_SHINY_NEG_DIR to run real shiny replay");

        let collect_pngs = |dir: &str| -> Vec<std::path::PathBuf> {
            let mut paths: Vec<_> = std::fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("failed to read {dir}: {e}"))
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case("png"))
                })
                .collect();
            paths.sort();
            paths
        };

        let pos_files = collect_pngs(&pos_dir);
        let neg_files = collect_pngs(&neg_dir);
        assert!(!pos_files.is_empty(), "empty POS dir");
        assert!(!neg_files.is_empty(), "empty NEG dir");

        let mut pos_game_frames = 0usize;
        let mut pos_mm = 0usize;
        let mut pos_3d = 0usize;
        let mut pos_any = 0usize;
        let mut pos_skipped = Vec::new();
        for path in &pos_files {
            let img = image::open(path).unwrap().to_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let raw = img.as_raw();
            let Some((cx, cy, cw, ch)) = detect_game_client_rect(raw, w, h) else {
                pos_skipped.push(
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("?")
                        .to_string(),
                );
                continue;
            };
            pos_game_frames += 1;
            let client = crop_rgb(raw, w, cx, cy, cw, ch);
            let mini_rgb = extract_minimap_prior_rgb(raw, w, h, cx, cy, ch);
            let mini_frame = MiniFrame::from_rgb_with_ring(mini_rgb, 0, false, 0, true);
            let mm_hit = detect_shiny_in_minimap(&mini_frame);
            let w3_hit = detect_shiny_in_world_3d(&client, cw as u32, ch as u32);
            if mm_hit.is_some() {
                pos_mm += 1;
            }
            if w3_hit.is_some() {
                pos_3d += 1;
            }
            if mm_hit.is_some() || w3_hit.is_some() {
                pos_any += 1;
            }
        }

        let mut neg_game_frames = 0usize;
        let mut neg_mm = 0usize;
        let mut neg_3d = 0usize;
        let mut neg_any = 0usize;
        let mut neg_skipped = Vec::new();
        for path in &neg_files {
            let img = image::open(path).unwrap().to_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let raw = img.as_raw();
            let Some((cx, cy, cw, ch)) = detect_game_client_rect(raw, w, h) else {
                neg_skipped.push(
                    path.file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("?")
                        .to_string(),
                );
                continue;
            };
            neg_game_frames += 1;
            let client = crop_rgb(raw, w, cx, cy, cw, ch);
            let mini_rgb = extract_minimap_prior_rgb(raw, w, h, cx, cy, ch);
            let mini_frame = MiniFrame::from_rgb_with_ring(mini_rgb, 0, false, 0, true);
            let mm_hit = detect_shiny_in_minimap(&mini_frame);
            let w3_hit = detect_shiny_in_world_3d(&client, cw as u32, ch as u32);
            if mm_hit.is_some() {
                neg_mm += 1;
                eprintln!(
                    "[NEG FP MINIMAP] {:?} rect=({},{},{}x{}): {:?}",
                    path.file_name(),
                    cx,
                    cy,
                    cw,
                    ch,
                    mm_hit
                );
            }
            if w3_hit.is_some() {
                neg_3d += 1;
                eprintln!(
                    "[NEG FP WORLD3D] {:?} rect=({},{},{}x{}): {:?}",
                    path.file_name(),
                    cx,
                    cy,
                    cw,
                    ch,
                    w3_hit
                );
            }
            if mm_hit.is_some() || w3_hit.is_some() {
                neg_any += 1;
            }
        }

        eprintln!(
            "[SHINY REPLAY] POS ({} game / {} total, skipped non-game={:?}): minimap={}, world3d={}, any={}",
            pos_game_frames,
            pos_files.len(),
            pos_skipped,
            pos_mm,
            pos_3d,
            pos_any
        );
        eprintln!(
            "[SHINY REPLAY] NEG ({} game / {} total, skipped non-game={:?}): minimap={}, world3d={}, any={}",
            neg_game_frames,
            neg_files.len(),
            neg_skipped,
            neg_mm,
            neg_3d,
            neg_any
        );

        assert_eq!(
            neg_any,
            0,
            "expected 0 false positives across {} negative frames, got mm={} 3d={}",
            neg_files.len(),
            neg_mm,
            neg_3d
        );
        assert!(
            pos_mm >= 15 && pos_3d >= 10 && pos_any >= 20,
            "unexpectedly low positive recall: mm={pos_mm}, 3d={pos_3d}, any={pos_any}"
        );
    }

    #[test]
    #[ignore]
    fn replay_interval_video_from_env() {
        let dir = std::env::var("STARBOND_SHINY_VIDEO_DIR")
            .expect("set STARBOND_SHINY_VIDEO_DIR to run interval video replay");
        let pos_start: usize = std::env::var("STARBOND_SHINY_POS_START")
            .expect("set STARBOND_SHINY_POS_START")
            .parse()
            .expect("invalid STARBOND_SHINY_POS_START");
        let pos_end: usize = std::env::var("STARBOND_SHINY_POS_END")
            .expect("set STARBOND_SHINY_POS_END")
            .parse()
            .expect("invalid STARBOND_SHINY_POS_END");

        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("failed to read {dir}: {e}"))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("png"))
            })
            .collect();
        files.sort();
        assert!(!files.is_empty(), "empty video dir");

        let mut in_game = 0usize;
        let mut in_mm = 0usize;
        let mut in_3d = 0usize;
        let mut in_any = 0usize;
        let mut out_game = 0usize;
        let mut out_mm = 0usize;
        let mut out_3d = 0usize;
        let mut out_any = 0usize;

        for path in &files {
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let digits: String = stem.chars().filter(|c| c.is_ascii_digit()).collect();
            let frame_no: usize = digits.parse().unwrap_or(0);
            let inside = (pos_start..=pos_end).contains(&frame_no);

            let img = image::open(path).unwrap().to_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let raw = img.as_raw();
            let Some((cx, cy, cw, ch)) = detect_game_client_rect(raw, w, h) else {
                continue;
            };
            let client = crop_rgb(raw, w, cx, cy, cw, ch);
            let mini_rgb = extract_minimap_prior_rgb(raw, w, h, cx, cy, ch);
            let mini_frame = MiniFrame::from_rgb_with_ring(mini_rgb, 0, false, 0, true);
            let mm_hit = detect_shiny_in_minimap(&mini_frame);
            let w3_hit = detect_shiny_in_world_3d(&client, cw as u32, ch as u32);

            if inside {
                in_game += 1;
                if mm_hit.is_some() {
                    in_mm += 1;
                }
                if w3_hit.is_some() {
                    in_3d += 1;
                }
                if mm_hit.is_some() || w3_hit.is_some() {
                    in_any += 1;
                }
            } else {
                out_game += 1;
                if mm_hit.is_some() {
                    out_mm += 1;
                    eprintln!("[OUTSIDE FP MINIMAP] {:?}: {:?}", path.file_name(), mm_hit);
                }
                if w3_hit.is_some() {
                    out_3d += 1;
                    eprintln!("[OUTSIDE FP WORLD3D] {:?}: {:?}", path.file_name(), w3_hit);
                }
                if mm_hit.is_some() || w3_hit.is_some() {
                    out_any += 1;
                }
            }
        }

        eprintln!(
            "[INTERVAL REPLAY] dir={} interval=[{}..={}] IN({} game): mm={}, 3d={}, any={} | OUT({} game): mm={}, 3d={}, any={}",
            dir, pos_start, pos_end, in_game, in_mm, in_3d, in_any, out_game, out_mm, out_3d, out_any
        );
        assert_eq!(
            out_any, 0,
            "expected 0 hits outside [{}..={}], got mm={} 3d={}",
            pos_start, pos_end, out_mm, out_3d
        );
        assert!(
            in_mm >= 5 && in_3d >= 5,
            "expected strong recall on both channels inside [{}..={}], got mm={} 3d={}",
            pos_start,
            pos_end,
            in_mm,
            in_3d
        );
    }
}
