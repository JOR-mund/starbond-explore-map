use crate::CropF;
use image::RgbImage;
use serde::{Deserialize, Serialize};
use starbond_domain::{AspectClass, CaptureMatchProfile, ResolutionTier};
use starbond_win32::Rect;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinimapExtractDiagnostics {
    pub client_width: i32,
    pub client_height: i32,
    pub resolution_tier: Option<ResolutionTier>,
    pub aspect_class: Option<AspectClass>,
    pub ring_found: bool,
    pub ring_score: f64,
    pub terrain_ok: bool,
    pub matched_prior: Option<String>,
    pub used_catmull_rom: bool,
    #[serde(default)]
    pub used_area_downscale: bool,
}

#[inline]
pub fn square_prior_from_scale(client: Rect, scale: f64) -> CropF {
    CropF {
        x: client.x as f64 + 54.0 * scale,
        y: client.y as f64 + 31.0 * scale,
        w: 186.0 * scale,
        h: 186.0 * scale,
    }
}

/// Uniform top-left-anchored square minimap prior scaled by client height (`H / 1080`).
/// Bit-for-bit identical to the legacy 1920x1080 prior on exact 16:9 screens while
/// staying a true square circle on 16:10, clamped windowed 720p, and ultrawide screens.
pub fn default_height_prior(client: Rect) -> CropF {
    square_prior_from_scale(client, client.height as f64 / 1080.0)
}

#[inline]
fn larger_prior(client: Rect) -> CropF {
    let h = client.height as f64;
    let r = 0.107 * h;
    CropF {
        x: client.x as f64 + 0.170 * h - r,
        y: client.y as f64 + 0.152 * h - r,
        w: 2.0 * r,
        h: 2.0 * r,
    }
}

#[inline]
fn centered_square(client: Rect, cx_ratio: f64, cy_ratio: f64, r_ratio: f64) -> CropF {
    let h = client.height as f64;
    let r = r_ratio * h;
    let cx = client.x as f64 + cx_ratio * h;
    let cy = client.y as f64 + cy_ratio * h;
    CropF {
        x: cx - r,
        y: cy - r,
        w: 2.0 * r,
        h: 2.0 * r,
    }
}

/// Build candidate minimap circle priors in priority order for the given client geometry and profile.
pub fn build_minimap_priors(
    client: Rect,
    profile: CaptureMatchProfile,
) -> Vec<(&'static str, CropF)> {
    let mut priors = Vec::with_capacity(6);
    priors.push(("standard_height", default_height_prior(client)));
    if profile.aspect != AspectClass::Standard16x9 {
        priors.push((
            "standard_width",
            square_prior_from_scale(client, client.width as f64 / 1920.0),
        ));
    }
    priors.push(("larger_hud", larger_prior(client)));
    if profile.tier == ResolutionTier::Compact720 {
        priors.push(("compact_mid_scale", centered_square(client, 0.136, 0.115, 0.0965)));
        priors.push(("compact_tight_corner", centered_square(client, 0.128, 0.108, 0.0861)));
        priors.push(("compact_wide_offset", centered_square(client, 0.152, 0.132, 0.095)));
    }
    priors
}

#[inline]
fn catmull_rom_weights(t: f64) -> [f64; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

#[inline]
fn build_axis_taps(
    start: f64,
    span: f64,
    out_size: usize,
    src_len: usize,
) -> Vec<([usize; 4], [f64; 4])> {
    let max_idx = (src_len - 1) as i32;
    let max_coord = max_idx as f64;
    let scale = span / out_size as f64;
    let mut taps = Vec::with_capacity(out_size);
    for o in 0..out_size {
        let raw = start + (o as f64 + 0.5) * scale - 0.5;
        let coord = if raw.is_finite() {
            raw.clamp(0.0, max_coord)
        } else {
            0.0
        };
        let base = coord.floor() as i32;
        let frac = (coord - base as f64).clamp(0.0, 1.0);
        let idx = [
            (base - 1).clamp(0, max_idx) as usize,
            base.clamp(0, max_idx) as usize,
            (base + 1).clamp(0, max_idx) as usize,
            (base + 2).clamp(0, max_idx) as usize,
        ];
        taps.push((idx, catmull_rom_weights(frac)));
    }
    taps
}

/// Fast separable 4-tap Catmull-Rom cubic interpolation directly over subpixel `crop` bounds
/// into an `out_size x out_size` RGB24 buffer. Preserves crisp ring and terrain edges when
/// upsampling compact (<= 720p) captures to 186x186 / 224x224.
pub fn sample_crop_rgb_catmull_rom(full: &RgbImage, crop: CropF, out_size: usize) -> Vec<u8> {
    if out_size == 0 {
        return Vec::new();
    }
    let fw = full.width() as usize;
    let fh = full.height() as usize;
    let mut out = vec![0u8; out_size * out_size * 3];
    if fw == 0 || fh == 0 {
        return out;
    }

    let x_taps = build_axis_taps(crop.x, crop.w, out_size, fw);
    let y_taps = build_axis_taps(crop.y, crop.h, out_size, fh);

    let mut unique_rows = Vec::with_capacity(out_size * 2);
    for (ys, _) in &y_taps {
        unique_rows.extend_from_slice(ys);
    }
    unique_rows.sort_unstable();
    unique_rows.dedup();

    let raw = full.as_raw();
    let row_stride = out_size * 3;
    let mut horiz = vec![0.0_f64; unique_rows.len() * row_stride];

    // Pass 1: Horizontal 4-tap Catmull-Rom across each needed source row
    for (u_idx, &src_y) in unique_rows.iter().enumerate() {
        let src_row_off = src_y * fw;
        let dst_row = &mut horiz[u_idx * row_stride..(u_idx + 1) * row_stride];
        for (ox, &(xs, wx)) in x_taps.iter().enumerate() {
            let p0 = (src_row_off + xs[0]) * 3;
            let p1 = (src_row_off + xs[1]) * 3;
            let p2 = (src_row_off + xs[2]) * 3;
            let p3 = (src_row_off + xs[3]) * 3;
            let dst = ox * 3;
            for c in 0..3 {
                dst_row[dst + c] = raw[p0 + c] as f64 * wx[0]
                    + raw[p1 + c] as f64 * wx[1]
                    + raw[p2 + c] as f64 * wx[2]
                    + raw[p3 + c] as f64 * wx[3];
            }
        }
    }

    // Pass 2: Vertical 4-tap Catmull-Rom over the horizontally resampled rows
    for (oy, &(ys, wy)) in y_taps.iter().enumerate() {
        let r0 = unique_rows.binary_search(&ys[0]).unwrap_or(0) * row_stride;
        let r1 = unique_rows.binary_search(&ys[1]).unwrap_or(0) * row_stride;
        let r2 = unique_rows.binary_search(&ys[2]).unwrap_or(0) * row_stride;
        let r3 = unique_rows.binary_search(&ys[3]).unwrap_or(0) * row_stride;
        let dst_row = &mut out[oy * row_stride..(oy + 1) * row_stride];
        for i in 0..row_stride {
            let v = horiz[r0 + i] * wy[0]
                + horiz[r1 + i] * wy[1]
                + horiz[r2 + i] * wy[2]
                + horiz[r3 + i] * wy[3];
            dst_row[i] = v.round().clamp(0.0, 255.0) as u8;
        }
    }

    out
}

#[derive(Debug, Clone, Copy)]
struct AreaSpan {
    src_start: usize,
    weight_offset: usize,
    count: usize,
}

fn build_area_axis(
    start: f64,
    span: f64,
    out_size: usize,
    src_len: usize,
) -> (Vec<AreaSpan>, Vec<f64>) {
    let max_idx = src_len - 1;
    let src_len_f = src_len as f64;
    let mut spans = Vec::with_capacity(out_size);
    let mut weights = Vec::with_capacity(out_size * 4);

    if !start.is_finite() || !span.is_finite() {
        for _ in 0..out_size {
            let offset = weights.len();
            weights.push(1.0);
            spans.push(AreaSpan {
                src_start: 0,
                weight_offset: offset,
                count: 1,
            });
        }
        return (spans, weights);
    }

    let step = span / out_size as f64;
    for o in 0..out_size {
        let a_raw = start + o as f64 * step;
        let b_raw = start + (o + 1) as f64 * step;
        let (a, b) = if a_raw <= b_raw {
            (a_raw, b_raw)
        } else {
            (b_raw, a_raw)
        };
        let offset = weights.len();

        if b - a <= 1e-12 {
            let idx = (a.floor() as isize).clamp(0, max_idx as isize) as usize;
            weights.push(1.0);
            spans.push(AreaSpan {
                src_start: idx,
                weight_offset: offset,
                count: 1,
            });
            continue;
        }

        if b <= 0.0 {
            weights.push(1.0);
            spans.push(AreaSpan {
                src_start: 0,
                weight_offset: offset,
                count: 1,
            });
            continue;
        }

        if a >= src_len_f {
            weights.push(1.0);
            spans.push(AreaSpan {
                src_start: max_idx,
                weight_offset: offset,
                count: 1,
            });
            continue;
        }

        let left_overhang = (0.0 - a).max(0.0);
        let right_overhang = (b - src_len_f).max(0.0);
        let ca = a.max(0.0);
        let cb = b.min(src_len_f);

        let k_min = if left_overhang > 0.0 {
            0
        } else {
            (ca.floor() as usize).min(max_idx)
        };
        let k_max = if right_overhang > 0.0 {
            max_idx
        } else {
            (cb.ceil() as usize).saturating_sub(1).clamp(k_min, max_idx)
        };

        let mut w_sum = 0.0;
        for k in k_min..=k_max {
            let mut w = (cb.min((k + 1) as f64) - ca.max(k as f64)).max(0.0);
            if k == 0 {
                w += left_overhang;
            }
            if k == max_idx {
                w += right_overhang;
            }
            weights.push(w);
            w_sum += w;
        }

        let count = k_max - k_min + 1;
        if w_sum > 0.0 {
            let inv = 1.0 / w_sum;
            for w in &mut weights[offset..offset + count] {
                *w *= inv;
            }
        } else {
            let uniform = 1.0 / count as f64;
            for w in &mut weights[offset..offset + count] {
                *w = uniform;
            }
        }

        spans.push(AreaSpan {
            src_start: k_min,
            weight_offset: offset,
            count,
        });
    }

    (spans, weights)
}

/// Fast separable 2-pass exact fractional-overlap box-area downsampler over
/// `[crop.x, crop.x + crop.w] x [crop.y, crop.y + crop.h]` into `out_size x out_size` RGB24.
/// Eliminates 2K/4K downscale aliasing & moiré on thin bright minimap rings, roads,
/// and 1px encounter icons/green checkmarks.
pub fn sample_crop_rgb_area_box(full: &RgbImage, crop: CropF, out_size: usize) -> Vec<u8> {
    if out_size == 0 {
        return Vec::new();
    }
    let fw = full.width() as usize;
    let fh = full.height() as usize;
    let mut out = vec![0u8; out_size * out_size * 3];
    if fw == 0 || fh == 0 {
        return out;
    }

    let (x_spans, x_weights) = build_area_axis(crop.x, crop.w, out_size, fw);
    let (y_spans, y_weights) = build_area_axis(crop.y, crop.h, out_size, fh);

    let mut min_src_y = fh - 1;
    let mut max_src_y = 0usize;
    for sp in &y_spans {
        min_src_y = min_src_y.min(sp.src_start);
        max_src_y = max_src_y.max(sp.src_start + sp.count - 1);
    }

    let row_stride = out_size * 3;
    let needed_rows = max_src_y - min_src_y + 1;
    let mut horiz = vec![0.0_f64; needed_rows * row_stride];
    let raw = full.as_raw();

    // Pass 1: Horizontal fractional-overlap box integration across needed source rows
    for src_y in min_src_y..=max_src_y {
        let src_row_off = src_y * fw;
        let dst_row =
            &mut horiz[(src_y - min_src_y) * row_stride..(src_y - min_src_y + 1) * row_stride];
        for (ox, sp) in x_spans.iter().enumerate() {
            let ws = &x_weights[sp.weight_offset..sp.weight_offset + sp.count];
            let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
            for (k, &w) in ws.iter().enumerate() {
                let p = (src_row_off + sp.src_start + k) * 3;
                r += raw[p] as f64 * w;
                g += raw[p + 1] as f64 * w;
                b += raw[p + 2] as f64 * w;
            }
            let dst = ox * 3;
            dst_row[dst] = r;
            dst_row[dst + 1] = g;
            dst_row[dst + 2] = b;
        }
    }

    // Pass 2: Vertical fractional-overlap box integration over horizontally integrated rows
    let mut acc = vec![0.0_f64; row_stride];
    for (oy, sp) in y_spans.iter().enumerate() {
        acc.fill(0.0);
        let ws = &y_weights[sp.weight_offset..sp.weight_offset + sp.count];
        for (k, &w) in ws.iter().enumerate() {
            let h_off = (sp.src_start + k - min_src_y) * row_stride;
            let src_row = &horiz[h_off..h_off + row_stride];
            for i in 0..row_stride {
                acc[i] += src_row[i] * w;
            }
        }
        let dst_row = &mut out[oy * row_stride..(oy + 1) * row_stride];
        for i in 0..row_stride {
            dst_row[i] = acc[i].round().clamp(0.0, 255.0) as u8;
        }
    }

    out
}

/// Returns true when downscaling a high-resolution crop (> 1.15x target size), activating
/// exact area-box anti-aliasing for 2K/4K while leaving 1080p and 720p untouched.
#[inline]
pub fn should_use_area_downscale(crop: CropF, out_size: usize) -> bool {
    out_size > 0 && (crop.w > out_size as f64 * 1.15 || crop.h > out_size as f64 * 1.15)
}

/// Adaptive crop resampler: uses Catmull-Rom cubic interpolation for compact resolutions (<= 720p),
/// exact fractional-overlap box-area downsampling for high-res 2K/4K crops (> 1.15x),
/// and the legacy bilinear sampler for 1080p (100% bit-for-bit unchanged).
pub fn sample_crop_rgb_adaptive(
    full: &RgbImage,
    crop: CropF,
    out_size: usize,
    use_catmull_rom: bool,
) -> Vec<u8> {
    if use_catmull_rom {
        sample_crop_rgb_catmull_rom(full, crop, out_size)
    } else if should_use_area_downscale(crop, out_size) {
        sample_crop_rgb_area_box(full, crop, out_size)
    } else {
        crate::sample_crop_rgb(full, crop, out_size, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MinimapCropTracker;
    use image::Rgb;

    /// Render a realistic synthetic game window with optional titlebar/borders and a circular
    /// minimap (textured terrain + thin anti-aliased bright outer ring + subtle inner/outer rim).
    fn render_synthetic_frame(
        client_w: i32,
        client_h: i32,
        border_x: i32,
        titlebar_h: i32,
        minimap: Option<(f64, f64, f64)>, // (rel_cx, rel_cy, radius)
    ) -> (RgbImage, Rect) {
        let full_w = (client_w + border_x * 2) as u32;
        let full_h = (client_h + titlebar_h + border_x) as u32;
        let client = Rect {
            x: border_x,
            y: titlebar_h,
            width: client_w,
            height: client_h,
        };
        let mut img = RgbImage::new(full_w, full_h);

        // Fill window chrome (bright Windows titlebar + dark borders) and muted 3D scene backdrop
        for y in 0..full_h {
            for x in 0..full_w {
                let ix = x as i32;
                let iy = y as i32;
                let px = if iy < client.y {
                    Rgb([236, 239, 245]) // Windows titlebar
                } else if !client.contains(ix, iy) {
                    Rgb([34, 38, 44]) // Window frame border
                } else {
                    let rx = (ix - client.x) as f64;
                    let ry = (iy - client.y) as f64;
                    let bg_r = (68.0 + 18.0 * (rx * 0.015).sin() + 10.0 * (ry * 0.02).cos())
                        .clamp(0.0, 255.0) as u8;
                    let bg_g = (78.0 + 16.0 * (ry * 0.017).sin()).clamp(0.0, 255.0) as u8;
                    let bg_b = (74.0 + 14.0 * ((rx + ry) * 0.01).cos()).clamp(0.0, 255.0) as u8;
                    Rgb([bg_r, bg_g, bg_b])
                };
                img.put_pixel(x, y, px);
            }
        }

        if let Some((rel_cx, rel_cy, radius)) = minimap {
            let cx = client.x as f64 + rel_cx;
            let cy = client.y as f64 + rel_cy;
            let scale = radius / 93.0;
            // Realistic thin anti-aliased silver-gold minimap bezel (~1.0px half-width at 1080p,
            // scaling down proportionally at 720p / 594p without an artificial dark inner trench).
            let ring_half_w = 0.95 * scale;
            let outer_margin = (radius + 5.0 * scale.max(0.6)).ceil() as i32;
            let x0 = ((cx as i32) - outer_margin).max(client.x);
            let y0 = ((cy as i32) - outer_margin).max(client.y);
            let x1 = ((cx as i32) + outer_margin).min(client.right() - 1);
            let y1 = ((cy as i32) + outer_margin).min(client.bottom() - 1);

            for iy in y0..=y1 {
                for ix in x0..=x1 {
                    let dx = ix as f64 - cx;
                    let dy = iy as f64 - cy;
                    let dist = dx.hypot(dy);
                    // Normalize to canonical 186px minimap coordinates so terrain texture is scale-consistent
                    let mx = dx / scale;
                    let my = dy / scale;

                    if dist <= radius + 3.0 * scale.max(0.6) {
                        let base_bg = img.get_pixel(ix as u32, iy as u32).0;
                        let (mut r, mut g, mut b) = if dist <= radius {
                            // Realistic multi-scale map terrain (grass, dirt, contour ridges)
                            let ridge = ((mx * 0.22).sin() * (my * 0.19).cos() * 34.0)
                                + ((mx * 0.55 + my * 0.42).sin() * 18.0)
                                + if ((mx.floor() as i32 / 14) + (my.floor() as i32 / 14)) % 2 == 0
                                {
                                    14.0
                                } else {
                                    -10.0
                                };
                            (
                                (92.0 + ridge * 0.95).clamp(25.0, 210.0),
                                (118.0 + ridge * 0.85).clamp(30.0, 220.0),
                                (76.0 + ridge * 0.65).clamp(25.0, 195.0),
                            )
                        } else {
                            (base_bg[0] as f64, base_bg[1] as f64, base_bg[2] as f64)
                        };

                        // Semi-translucent bright silver-gold circular minimap border (~150-165 luma)
                        let ring_d = (dist - (radius - 0.5 * scale)).abs();
                        let feather = (0.75 * scale).max(0.55);
                        if ring_d <= ring_half_w + feather {
                            let alpha =
                                ((ring_half_w + feather - ring_d) / (2.0 * feather)).clamp(0.0, 1.0);
                            // Modulate subtly around the circle as in real stylized game frames
                            let angle = dy.atan2(dx);
                            let rim_luma = 158.0 + 14.0 * (angle * 2.0).cos();
                            r = r * (1.0 - alpha) + (rim_luma + 4.0) * alpha;
                            g = g * (1.0 - alpha) + rim_luma * alpha;
                            b = b * (1.0 - alpha) + (rim_luma - 6.0) * alpha;
                        }

                        img.put_pixel(
                            ix as u32,
                            iy as u32,
                            Rgb([
                                r.round().clamp(0.0, 255.0) as u8,
                                g.round().clamp(0.0, 255.0) as u8,
                                b.round().clamp(0.0, 255.0) as u8,
                            ]),
                        );
                    }
                }
            }
        }

        (img, client)
    }

    fn standard_height_circle(client_h: i32) -> (f64, f64, f64) {
        let s = client_h as f64 / 1080.0;
        (147.0 * s, 124.0 * s, 93.0 * s)
    }

    #[test]
    fn default_height_prior_matches_legacy_16x9_and_stays_square_on_all_aspects() {
        let c1080 = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let p1080 = default_height_prior(c1080);
        assert_eq!(p1080.x, 54.0);
        assert_eq!(p1080.y, 31.0);
        assert_eq!(p1080.w, 186.0);
        assert_eq!(p1080.h, 186.0);

        // Exact 16:9 720p with window offset
        let c720 = Rect {
            x: 8,
            y: 31,
            width: 1280,
            height: 720,
        };
        let p720 = default_height_prior(c720);
        assert!((p720.x - (8.0 + 36.0)).abs() < 1e-9);
        assert!((p720.y - (31.0 + 31.0 * 720.0 / 1080.0)).abs() < 1e-9);
        assert!((p720.w - 124.0).abs() < 1e-9);
        assert!((p720.w - p720.h).abs() < 1e-9);

        // 16:10, clamped 720p, and ultrawide all stay strictly square
        for &(w, h) in &[(1280, 800), (1264, 681), (2560, 1080)] {
            let p = default_height_prior(Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            });
            assert_eq!(p.w, p.h, "prior must be square for {w}x{h}");
        }

        // Standard 1080p 16:9 keeps exact 2-prior legacy search list
        let priors_1080 =
            build_minimap_priors(c1080, CaptureMatchProfile::for_client(1920, 1080));
        let names_1080: Vec<&str> = priors_1080.iter().map(|(n, _)| *n).collect();
        assert_eq!(names_1080, vec!["standard_height", "larger_hud"]);

        // 16:10 Compact720 includes standard_width plus compact priors
        let c800 = Rect {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        };
        let priors_800 = build_minimap_priors(c800, CaptureMatchProfile::for_client(1280, 800));
        let names_800: Vec<&str> = priors_800.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names_800,
            vec![
                "standard_height",
                "standard_width",
                "larger_hud",
                "compact_mid_scale",
                "compact_tight_corner",
                "compact_wide_offset",
            ]
        );
    }

    #[test]
    fn extract_minimap_succeeds_across_resolutions_and_rejects_blank_menu() {
        // 1. 1920x1080 standard
        {
            let tracker = MinimapCropTracker::default();
            let (img, client) = render_synthetic_frame(
                1920,
                1080,
                0,
                0,
                Some(standard_height_circle(1080)),
            );
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(frame.ring_found, "1920x1080 ring should be detected");
            assert!(frame.usable, "1920x1080 frame should be usable");
            assert_eq!(frame.resolution_tier, ResolutionTier::Standard1080);
            assert_eq!(diag.client_width, 1920);
            assert_eq!(diag.client_height, 1080);
            assert_eq!(diag.resolution_tier, Some(ResolutionTier::Standard1080));
            assert_eq!(diag.aspect_class, Some(AspectClass::Standard16x9));
            assert!(diag.ring_found && diag.terrain_ok);
            assert!(!diag.used_catmull_rom);
            assert!(!diag.used_area_downscale);
            assert_eq!(diag.matched_prior.as_deref(), Some("standard_height"));
            assert!(diag.ring_score >= 6.0, "1920x1080 score={}", diag.ring_score);
            println!("[case 1] 1920x1080: prior={:?} score={:.2}", diag.matched_prior, diag.ring_score);
        }

        // 2. 1280x720 standard 16:9 with realistic windowed titlebar + border offset
        {
            let tracker = MinimapCropTracker::default();
            let (img, client) = render_synthetic_frame(
                1280,
                720,
                8,
                31,
                Some(standard_height_circle(720)),
            );
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(frame.ring_found, "1280x720 windowed ring should be detected");
            assert!(frame.usable, "1280x720 windowed frame should be usable");
            assert_eq!(frame.resolution_tier, ResolutionTier::Compact720);
            assert_eq!(diag.client_width, 1280);
            assert_eq!(diag.client_height, 720);
            assert_eq!(diag.resolution_tier, Some(ResolutionTier::Compact720));
            assert_eq!(diag.aspect_class, Some(AspectClass::Standard16x9));
            assert!(diag.ring_found && diag.terrain_ok && diag.used_catmull_rom);
            assert!(!diag.used_area_downscale);
            assert_eq!(diag.matched_prior.as_deref(), Some("standard_height"));
            assert!(diag.ring_score >= 4.8, "1280x720 score={}", diag.ring_score);
            println!("[case 2] 1280x720 windowed: prior={:?} score={:.2}", diag.matched_prior, diag.ring_score);
        }

        // 3. 1056x594 (L-docked on 1080p@150% DPI)
        {
            let tracker = MinimapCropTracker::default();
            let (img, client) = render_synthetic_frame(
                1056,
                594,
                8,
                31,
                Some(standard_height_circle(594)),
            );
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(frame.ring_found, "1056x594 ring should be detected");
            assert!(frame.usable, "1056x594 frame should be usable");
            assert_eq!(frame.resolution_tier, ResolutionTier::Compact720);
            assert_eq!(diag.resolution_tier, Some(ResolutionTier::Compact720));
            assert_eq!(diag.aspect_class, Some(AspectClass::Standard16x9));
            assert!(diag.ring_found && diag.terrain_ok && diag.used_catmull_rom);
            assert!(!diag.used_area_downscale);
            assert_eq!(diag.matched_prior.as_deref(), Some("standard_height"));
            assert!(diag.ring_score >= 4.8, "1056x594 score={}", diag.ring_score);
            println!("[case 3] 1056x594 L-docked: prior={:?} score={:.2}", diag.matched_prior, diag.ring_score);
        }

        // 4. 1264x681 (clamped windowed 720p, Near16x9)
        {
            let tracker = MinimapCropTracker::default();
            let (img, client) = render_synthetic_frame(
                1264,
                681,
                8,
                31,
                Some(standard_height_circle(681)),
            );
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(frame.ring_found, "1264x681 ring should be detected");
            assert!(frame.usable, "1264x681 frame should be usable");
            assert_eq!(frame.resolution_tier, ResolutionTier::Compact720);
            assert_eq!(diag.aspect_class, Some(AspectClass::Near16x9));
            assert!(diag.ring_found && diag.terrain_ok && diag.used_catmull_rom);
            assert!(!diag.used_area_downscale);
            assert_eq!(diag.matched_prior.as_deref(), Some("standard_height"));
            assert!(diag.ring_score >= 4.8, "1264x681 score={}", diag.ring_score);
            println!("[case 4] 1264x681 clamped: prior={:?} score={:.2}", diag.matched_prior, diag.ring_score);
        }

        // 5a. 1280x800 (16:10 laptop, Match-Height HUD)
        {
            let tracker = MinimapCropTracker::default();
            let (img, client) = render_synthetic_frame(
                1280,
                800,
                0,
                0,
                Some(standard_height_circle(800)),
            );
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(frame.ring_found, "1280x800 match-height ring should be detected");
            assert!(frame.usable);
            assert_eq!(frame.resolution_tier, ResolutionTier::Compact720);
            assert_eq!(diag.aspect_class, Some(AspectClass::NonStandard));
            assert_eq!(diag.matched_prior.as_deref(), Some("standard_height"));
            assert!(diag.ring_score >= 4.8, "1280x800-h score={}", diag.ring_score);
            println!("[case 5a] 1280x800 match-height: prior={:?} score={:.2}", diag.matched_prior, diag.ring_score);
        }

        // 5b. 1280x800 (16:10 laptop, Match-Width HUD -> exercises standard_width prior & registration hold)
        {
            let tracker = MinimapCropTracker::default();
            let sw = 1280.0 / 1920.0;
            let (img, client) = render_synthetic_frame(
                1280,
                800,
                0,
                0,
                Some((147.0 * sw, 124.0 * sw, 93.0 * sw)),
            );
            let f1 = tracker.extract_minimap(&img, client, 1000);
            let d1 = tracker.last_diagnostics();
            assert!(f1.ring_found, "1280x800 match-width frame 1 ring should be detected");
            assert!(f1.usable);
            assert_eq!(d1.matched_prior.as_deref(), Some("standard_width"));
            // 2nd frame registers the alternate prior, 3rd frame holds via check_only
            let f2 = tracker.extract_minimap(&img, client, 1100);
            assert!(f2.ring_found && f2.usable);
            assert_eq!(f2.capture_geometry, f1.capture_geometry + 1);
            let f3 = tracker.extract_minimap(&img, client, 1200);
            let d3 = tracker.last_diagnostics();
            assert!(f3.ring_found && f3.usable);
            assert_eq!(f3.capture_geometry, f2.capture_geometry);
            assert_eq!(d3.matched_prior.as_deref(), Some("standard_width"));
            assert!(d3.ring_score >= 6.2, "1280x800-w hold score={}", d3.ring_score);
            println!("[case 5b] 1280x800 match-width: prior={:?} init={:.2} hold={:.2}", d3.matched_prior, d1.ring_score, d3.ring_score);
        }

        // 6. 1280x720 with shifted / 1.12x scaled minimap (non-proportional HUD test!)
        {
            let tracker = MinimapCropTracker::default();
            // 1.12x standard radius (0.0965 * 720 = 69.48 vs standard 62.0) + slight shift
            let cx = 0.136 * 720.0 + 1.5;
            let cy = 0.115 * 720.0 + 1.5;
            let r = 0.0965 * 720.0;
            let (img, client) = render_synthetic_frame(1280, 720, 8, 31, Some((cx, cy, r)));
            let f1 = tracker.extract_minimap(&img, client, 1000);
            let d1 = tracker.last_diagnostics();
            assert!(f1.ring_found, "1280x720 shifted 1.12x ring should be detected");
            assert!(f1.usable);
            assert_eq!(f1.resolution_tier, ResolutionTier::Compact720);
            assert_eq!(d1.matched_prior.as_deref(), Some("compact_mid_scale"));
            assert!(d1.used_catmull_rom);
            assert!(d1.ring_score >= 4.8, "1280x720-1.12x score={}", d1.ring_score);
            // Verify registration lock-in on frame 2 & steady hold on frame 3
            let f2 = tracker.extract_minimap(&img, client, 1100);
            assert!(f2.ring_found && f2.usable);
            assert_eq!(f2.capture_geometry, f1.capture_geometry + 1);
            let f3 = tracker.extract_minimap(&img, client, 1200);
            let d3 = tracker.last_diagnostics();
            assert!(f3.ring_found && f3.usable);
            assert_eq!(f3.capture_geometry, f2.capture_geometry);
            assert_eq!(d3.matched_prior.as_deref(), Some("compact_mid_scale"));
            println!("[case 6] 1280x720 shifted 1.12x: prior={:?} init={:.2} hold={:.2}", d3.matched_prior, d1.ring_score, d3.ring_score);
        }

        // 7a. 1280x720 menu screen with rectangular UI panels (no circular ring) -> must reject
        {
            let tracker = MinimapCropTracker::default();
            let (mut img, client) = render_synthetic_frame(1280, 720, 8, 31, None);
            for y in 60..220u32 {
                for x in 30..260u32 {
                    let border = y == 60 || y == 219 || x == 30 || x == 259;
                    let px = if border {
                        Rgb([230, 232, 236])
                    } else {
                        Rgb([52, 58, 70])
                    };
                    img.put_pixel(x, y, px);
                }
            }
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(!frame.ring_found, "menu screen without circular ring must return ring_found == false");
            assert!(!diag.ring_found);
            assert_eq!(diag.matched_prior, None);
            assert_eq!(diag.resolution_tier, Some(ResolutionTier::Compact720));
            println!("[case 7a] 1280x720 menu without ring: ring_found={} score={:.2}", diag.ring_found, diag.ring_score);
        }

        // 7b. 1280x720 blank solid-color screen -> must reject both ring and terrain
        {
            let tracker = MinimapCropTracker::default();
            let img = RgbImage::from_pixel(1280, 720, Rgb([24, 28, 36]));
            let client = Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            };
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(!frame.ring_found);
            assert!(!frame.usable);
            assert!(!diag.ring_found);
            assert!(!diag.terrain_ok);
            assert_eq!(diag.matched_prior, None);
            println!("[case 7b] 1280x720 blank screen: ring_found={} score={:.2}", diag.ring_found, diag.ring_score);
        }
    }

    #[test]
    fn catmull_rom_sampler_produces_clean_edges_and_handles_edge_crops_without_panic() {
        // Sharp step edge image: left half dark (30), right half bright (220)
        let mut img = RgbImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let v = if x < 16 { 30 } else { 220 };
                img.put_pixel(x, y, Rgb([v, v.saturating_add(5), v.saturating_sub(5)]));
            }
        }
        let crop = CropF {
            x: 8.0,
            y: 8.0,
            w: 16.0,
            h: 16.0,
        };
        let cr = sample_crop_rgb_catmull_rom(&img, crop, 64);
        let bl = sample_crop_rgb_adaptive(&img, crop, 64, false);
        assert_eq!(cr.len(), 64 * 64 * 3);
        assert_eq!(bl.len(), 64 * 64 * 3);

        // Flat regions away from the edge must reproduce exact input pixel values
        let left_px = (32 * 64 + 8) * 3;
        assert_eq!(&cr[left_px..left_px + 3], &[30, 35, 25]);
        let right_px = (32 * 64 + 56) * 3;
        assert_eq!(&cr[right_px..right_px + 3], &[220, 225, 215]);

        // Edge transition slope around center x=31..32 should be at least as sharp as bilinear
        let row = 32 * 64;
        let cr_jump = (cr[(row + 33) * 3] as i32 - cr[(row + 30) * 3] as i32).abs();
        let bl_jump = (bl[(row + 33) * 3] as i32 - bl[(row + 30) * 3] as i32).abs();
        assert!(
            cr_jump >= bl_jump,
            "Catmull-Rom transition ({cr_jump}) should be at least as sharp as bilinear ({bl_jump})"
        );

        // Tiny / edge / out-of-bounds / 1x1 / zero-size crops must never panic
        let edge_crops = [
            CropF { x: -10.5, y: -5.25, w: 8.0, h: 8.0 },
            CropF { x: 28.5, y: 29.5, w: 12.0, h: 12.0 },
            CropF { x: 0.0, y: 0.0, w: 0.5, h: 0.5 },
            CropF { x: 15.0, y: 15.0, w: 0.0, h: 0.0 },
            CropF { x: -100.0, y: 100.0, w: 5.0, h: 5.0 },
        ];
        for c in edge_crops {
            let out = sample_crop_rgb_catmull_rom(&img, c, 24);
            assert_eq!(out.len(), 24 * 24 * 3);
        }

        let tiny = RgbImage::from_pixel(1, 1, Rgb([77, 88, 99]));
        let out_tiny = sample_crop_rgb_catmull_rom(
            &tiny,
            CropF { x: -2.0, y: -2.0, w: 5.0, h: 5.0 },
            8,
        );
        assert_eq!(out_tiny.len(), 8 * 8 * 3);
        for px in out_tiny.chunks_exact(3) {
            assert_eq!(px, &[77, 88, 99]);
        }

        assert!(sample_crop_rgb_catmull_rom(&img, crop, 0).is_empty());
    }

    #[test]
    fn extract_minimap_handles_compact_wide_offset_and_tiny_clients_safely() {
        // Shifted + scaled HUD targeting compact_wide_offset (cx=0.152*H, cy=0.132*H, r=0.095*H)
        let tracker = MinimapCropTracker::default();
        let (img, client) = render_synthetic_frame(
            1280,
            720,
            8,
            31,
            Some((0.152 * 720.0, 0.132 * 720.0, 0.095 * 720.0)),
        );
        let f1 = tracker.extract_minimap(&img, client, 1000);
        let d1 = tracker.last_diagnostics();
        assert!(f1.ring_found && f1.usable);
        assert_eq!(d1.matched_prior.as_deref(), Some("compact_wide_offset"));
        println!(
            "[case 6b] 1280x720 wide-offset: prior={:?} score={:.2}",
            d1.matched_prior, d1.ring_score
        );

        // Tiny / degenerate client rects must never panic in ring_score or sampler
        let tiny_img = RgbImage::from_pixel(64, 64, Rgb([40, 40, 40]));
        let tiny_client = Rect {
            x: 0,
            y: 0,
            width: 64,
            height: 64,
        };
        let f_tiny = tracker.extract_minimap(&tiny_img, tiny_client, 2000);
        assert!(!f_tiny.ring_found);
        assert!(!f_tiny.usable);
    }

    #[test]
    fn area_box_sampler_conserves_area_anti_aliases_4k_patterns_and_handles_oob_safely() {
        // 1. Threshold check: activates on 2K/4K (> 1.15x) and stays off on 1080p / 720p
        assert!(!should_use_area_downscale(
            CropF { x: 54.0, y: 31.0, w: 186.0, h: 186.0 },
            186
        ));
        assert!(!should_use_area_downscale(
            CropF { x: 36.0, y: 20.6, w: 124.0, h: 124.0 },
            186
        ));
        assert!(should_use_area_downscale(
            CropF { x: 72.0, y: 41.3, w: 248.0, h: 248.0 },
            186
        )); // 2K 2560x1440
        assert!(should_use_area_downscale(
            CropF { x: 83.7, y: 48.0, w: 288.3, h: 288.3 },
            186
        )); // 4K L-dock 2976x1674
        assert!(should_use_area_downscale(
            CropF { x: 108.0, y: 62.0, w: 372.0, h: 372.0 },
            186
        )); // 4K UHD 3840x2160
        assert!(!should_use_area_downscale(
            CropF { x: 0.0, y: 0.0, w: 372.0, h: 372.0 },
            0
        ));

        // 2. Exact fractional area conservation (3x3 -> 2x2):
        // Source row/col values [0, 90, 180] integrated over [0, 1.5) and [1.5, 3.0):
        // Left bin:  (1.0 * 0 + 0.5 * 90) / 1.5 = 30
        // Right bin: (0.5 * 90 + 1.0 * 180) / 1.5 = 150
        let mut grad = RgbImage::new(3, 3);
        let vals = [0u8, 90u8, 180u8];
        for y in 0..3 {
            for x in 0..3 {
                grad.put_pixel(x, y, Rgb([vals[x as usize], vals[y as usize], 120]));
            }
        }
        let frac_out = sample_crop_rgb_area_box(
            &grad,
            CropF { x: 0.0, y: 0.0, w: 3.0, h: 3.0 },
            2,
        );
        assert_eq!(&frac_out[0..3], &[30, 30, 120]);
        assert_eq!(&frac_out[3..6], &[150, 30, 120]);
        assert_eq!(&frac_out[6..9], &[30, 150, 120]);
        assert_eq!(&frac_out[9..12], &[150, 150, 120]);

        // 3. 4K (3840x2160) high-frequency 1px checkerboard + 1px bright vertical line inside
        // the minimap ROI [108, 62, 372, 372] downsampled to 186x186 (exact 2:1):
        // - Area box must average 1px checkerboard (20 / 220) to uniform 120 (zero moiré!).
        // - Every 1px bright vertical line (255 on dark 15 background) must remain visible at
        //   50% intensity (~135) instead of being skipped or aliased away by point/bilinear sampling.
        let mut img_4k = RgbImage::from_pixel(3840, 2160, Rgb([20, 20, 20]));
        for y in 62..434u32 {
            for x in 108..480u32 {
                let lx = x - 108;
                let ly = y - 62;
                let px = if lx < 200 {
                    // 1px checkerboard (20 vs 220)
                    let v = if (lx + ly) % 2 == 0 { 20 } else { 220 };
                    Rgb([v, v, v])
                } else if lx == 251 || lx == 272 {
                    // 1px bright vertical lines on odd & even columns
                    Rgb([255, 255, 15])
                } else {
                    Rgb([15, 15, 15])
                };
                img_4k.put_pixel(x, y, px);
            }
        }
        let crop_4k = CropF {
            x: 108.0,
            y: 62.0,
            w: 372.0,
            h: 372.0,
        };
        let ds_4k = sample_crop_rgb_adaptive(&img_4k, crop_4k, 186, false);
        assert_eq!(ds_4k.len(), 186 * 186 * 3);

        // Checkerboard region (out cols 0..100): exact area average (20 + 220) / 2 = 120 everywhere
        for oy in 4..182 {
            for ox in 4..96 {
                let idx = (oy * 186 + ox) * 3;
                assert_eq!(
                    &ds_4k[idx..idx + 3],
                    &[120, 120, 120],
                    "4K checkerboard moiré at ({ox},{oy}): {:?}",
                    &ds_4k[idx..idx + 3]
                );
            }
        }
        // Thin 1px bright lines at local x=251 (-> out x=125) and x=272 (-> out x=136):
        // exact 2px horizontal average = (255 + 15) / 2 = 135 on R & G, 15 on B
        for &ox in &[125usize, 136usize] {
            let idx = (90 * 186 + ox) * 3;
            assert_eq!(&ds_4k[idx..idx + 3], &[135, 135, 15]);
        }

        // 4. Out-of-bounds, degenerate, empty, and 1x1 safety (never panics)
        let small = RgbImage::from_pixel(16, 16, Rgb([42, 84, 126]));
        for c in [
            CropF { x: -20.5, y: -15.25, w: 10.0, h: 10.0 },
            CropF { x: -4.5, y: -2.5, w: 30.0, h: 30.0 },
            CropF { x: 14.2, y: 14.8, w: 12.0, h: 12.0 },
            CropF { x: 50.0, y: 50.0, w: 10.0, h: 10.0 },
            CropF { x: 4.0, y: 4.0, w: 0.0, h: 0.0 },
            CropF { x: f64::NAN, y: f64::INFINITY, w: 8.0, h: 8.0 },
        ] {
            let out = sample_crop_rgb_area_box(&small, c, 12);
            assert_eq!(out.len(), 12 * 12 * 3);
            for px in out.chunks_exact(3) {
                assert_eq!(px, &[42, 84, 126]);
            }
        }
        assert!(sample_crop_rgb_area_box(&small, CropF { x: 0.0, y: 0.0, w: 8.0, h: 8.0 }, 0).is_empty());
        let empty = RgbImage::new(0, 0);
        assert_eq!(
            sample_crop_rgb_area_box(&empty, CropF { x: 0.0, y: 0.0, w: 8.0, h: 8.0 }, 4).len(),
            4 * 4 * 3
        );
    }

    #[test]
    fn extract_minimap_4k_and_2k_high_res_uses_area_downscale_with_high_ring_score() {
        let cases = [
            ("4K UHD 3840x2160 borderless", 3840, 2160, 0, 0),
            ("4K L-docked 2976x1674 windowed", 2976, 1674, 8, 31),
            ("2K QHD 2560x1440 windowed", 2560, 1440, 8, 31),
        ];

        for (label, w, h, bx, th) in cases {
            let tracker = MinimapCropTracker::default();
            let (img, client) =
                render_synthetic_frame(w, h, bx, th, Some(standard_height_circle(h)));
            let frame = tracker.extract_minimap(&img, client, 1000);
            let diag = tracker.last_diagnostics();
            assert!(frame.ring_found, "{label}: ring_found must be true");
            assert!(frame.usable, "{label}: frame must be usable");
            assert_eq!(frame.resolution_tier, ResolutionTier::HighRes, "{label}");
            assert_eq!(diag.client_width, w);
            assert_eq!(diag.client_height, h);
            assert_eq!(diag.resolution_tier, Some(ResolutionTier::HighRes));
            assert_eq!(diag.aspect_class, Some(AspectClass::Standard16x9));
            assert!(diag.ring_found && diag.terrain_ok, "{label}");
            assert!(diag.used_area_downscale, "{label}: used_area_downscale must be true");
            assert!(!diag.used_catmull_rom, "{label}: used_catmull_rom must be false");
            assert_eq!(diag.matched_prior.as_deref(), Some("standard_height"));
            assert!(
                diag.ring_score >= 14.0,
                "{label}: expected ring_score >= 14.0, got {:.2}",
                diag.ring_score
            );
            println!(
                "[high-res] {label}: prior={:?} score={:.2} area_downscale={}",
                diag.matched_prior, diag.ring_score, diag.used_area_downscale
            );
        }
    }
}
