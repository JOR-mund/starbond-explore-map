use anyhow::{Result, bail};
use image::{RgbImage, imageops};
use parking_lot::Mutex;
use starbond_vision::{MINI_SIZE, MiniFrame, has_terrain, rgb_to_gray};
use starbond_win32::{EXPECTED_HEIGHT, EXPECTED_WIDTH, GameWindowHandle, Rect};
use std::f64::consts::PI;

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
    geometry: i32,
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

    pub fn extract_minimap(&self, full: &RgbImage, client: Rect, tick_ms: i64) -> MiniFrame {
        let loading = is_loading_screen(full, client);
        let mut state = self.state.lock();
        let prior = default_prior(client);
        if loading || state.client_w != client.width || state.client_h != client.height {
            state.client_w = client.width;
            state.client_h = client.height;
            if state.registered.is_some() {
                state.geometry += 1;
            }
            state.registered = None;
            state.candidate = None;
        }
        let crop = if loading {
            prior
        } else if let Some(reg) = state.registered {
            let abs = reg.offset(client.x as f64, client.y as f64);
            let (_, found) = self.refine_circle(full, client, abs, true);
            if found {
                state.candidate = None;
                abs
            } else {
                self.remeasure(full, client, prior, &mut state)
            }
        } else {
            self.remeasure(full, client, prior, &mut state)
        };
        let geom = state.geometry;
        drop(state);

        let rgb = sample_crop_rgb(full, crop, MINI_SIZE, false);
        MiniFrame::from_rgb(rgb, tick_ms, loading, geom)
    }

    fn remeasure(&self, full: &RgbImage, client: Rect, prior: CropF, state: &mut CropState) -> CropF {
        let (measured, ring_found) = self.find_circle(full, client, prior);
        let rel = measured.offset(-(client.x as f64), -(client.y as f64));
        let changed = ring_found
            && match state.registered {
                Some(r) => !similar_crops(rel, r, prior),
                None => measured != prior,
            };
        if changed {
            if let Some(cand) = state.candidate {
                if similar_crops(rel, cand, prior) {
                    state.registered = if measured == prior { None } else { Some(rel) };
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
        }
        match state.registered {
            Some(r) => r.offset(client.x as f64, client.y as f64),
            None => prior,
        }
    }

    fn find_circle(&self, full: &RgbImage, client: Rect, prior: CropF) -> (CropF, bool) {
        if (prior.w / prior.h - 1.0).abs() > 0.05 {
            return (prior, false);
        }
        let (m, found) = self.refine_circle(full, client, prior, false);
        if found {
            return (m, true);
        }
        let r = 0.107 * client.height as f64;
        let larger = CropF {
            x: client.x as f64 + 0.170 * client.height as f64 - r,
            y: client.y as f64 + 0.152 * client.height as f64 - r,
            w: 2.0 * r,
            h: 2.0 * r,
        };
        let (m2, found2) = self.refine_circle(full, client, larger, false);
        if found2 { (m2, true) } else { (prior, false) }
    }

    fn refine_circle(
        &self,
        full: &RgbImage,
        client: Rect,
        prior: CropF,
        check_only: bool,
    ) -> (CropF, bool) {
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
        if probe.x < client.x as f64
            || probe.y < client.y as f64
            || probe.x + probe.w > client.right() as f64
            || probe.y + probe.h > client.bottom() as f64
            || probe.x < 0.0
            || probe.y < 0.0
            || probe.x + probe.w > full.width() as f64
            || probe.y + probe.h > full.height() as f64
        {
            return (prior, false);
        }
        let probe_rgb = sample_crop_rgb(full, probe, PROBE_SIZE, true);
        let gray = rgb_to_gray(&probe_rgb);
        let centered = self.ring_score(&gray, 0, 0, 0);
        if check_only {
            let (ok, _) = has_terrain(&gray, PROBE_SIZE);
            return (prior, centered >= 8.0 && ok);
        }
        let mut best = 6.0_f64.max(centered + 1.5);
        let (mut bx, mut by, mut br) = (0i32, 0i32, 0i32);
        for dy in (-6..=6).step_by(2) {
            for dx in (-6..=6).step_by(2) {
                for dr in (-4..=4).step_by(2) {
                    let s = self.ring_score(&gray, dx, dy, dr)
                        - 0.12 * (dx.abs() + dy.abs() + dr.abs()) as f64;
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
        if !adjusted && centered < 6.0 {
            return (prior, false);
        }
        let (ok, _) = has_terrain(&gray, PROBE_SIZE);
        if !ok {
            return (prior, false);
        }
        if !adjusted {
            return (prior, true);
        }
        let r = MINIMAP_RADIUS + br as f64;
        (
            CropF {
                x: cx + (bx as f64 - r) * sx,
                y: cy + (by as f64 - r) * sy,
                w: 2.0 * r * sx,
                h: 2.0 * r * sy,
            },
            true,
        )
    }

    fn ring_score(&self, gray: &[u8], dx: i32, dy: i32, dr: i32) -> f64 {
        let center = (PROBE_SIZE as f64 - 1.0) * 0.5;
        let x = center + dx as f64;
        let y = center + dy as f64;
        let radius = MINIMAP_RADIUS + dr as f64;
        let sample = |dir: (f64, f64), r: f64| -> i32 {
            let col = (x + dir.0 * r + 0.5) as usize;
            let row = (y + dir.1 * r + 0.5) as usize;
            gray[row * PROBE_SIZE + col] as i32
        };
        let mut covered = 0;
        let mut quad = 0;
        let mut strength = 0;
        for (i, &dir) in self.ring_dirs.iter().enumerate() {
            let peak = sample(dir, radius - 1.0).max(sample(dir, radius));
            let contrast = 2 * peak - sample(dir, radius - 4.0) - sample(dir, radius + 3.0);
            strength += contrast.clamp(-16, 36);
            if contrast >= 8 {
                quad += 1;
            }
            if i % 16 == 15 {
                if quad >= 8 {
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

fn default_prior(client: Rect) -> CropF {
    let l = client.x as f64 + client.width as f64 * 54.0 / 1920.0;
    let t = client.y as f64 + client.height as f64 * 31.0 / 1080.0;
    let r = client.x as f64 + client.width as f64 * 240.0 / 1920.0;
    let b = client.y as f64 + client.height as f64 * 217.0 / 1080.0;
    CropF {
        x: l,
        y: t,
        w: r - l,
        h: b - t,
    }
}

fn similar_crops(a: CropF, b: CropF, prior: CropF) -> bool {
    let tx = 2.05 * prior.w / MINI_SIZE as f64;
    let ty = 2.05 * prior.h / MINI_SIZE as f64;
    ((a.x + a.w * 0.5) - (b.x + b.w * 0.5)).abs() <= tx
        && ((a.y + a.h * 0.5) - (b.y + b.h * 0.5)).abs() <= ty
        && (a.w - b.w).abs() <= 2.0 * tx
}

fn sample_crop_rgb(full: &RgbImage, crop: CropF, out_size: usize, bilinear: bool) -> Vec<u8> {
    let mut out = vec![0u8; out_size * out_size * 3];
    let fw = full.width() as i32;
    let fh = full.height() as i32;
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
    if client.width <= 0 || client.height <= 0 {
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

#[cfg(windows)]
pub fn capture_window_rgb(game: &GameWindowHandle) -> Result<(RgbImage, Rect)> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};

    let (outer, client_screen) = game.read_bounds().map_err(|e| anyhow::anyhow!(e))?;
    if !game.is_responsive() {
        bail!("游戏窗口暂时无响应");
    }
    let w = outer.width;
    let h = outer.height;
    if w <= 0 || h <= 0 {
        bail!("无效的窗口尺寸");
    }

    let bgra = unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old = SelectObject(mem_dc, bmp.into());
        let ok = PrintWindow(game.hwnd(), mem_dc, PRINT_WINDOW_FLAGS(2)).as_bool();

        let mut buf = vec![0u8; (w * h * 4) as usize];
        if ok {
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
            let _ = GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            );
        }

        SelectObject(mem_dc, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        if !ok {
            bail!("PrintWindow 读取游戏画面失败");
        }
        buf
    };

    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in bgra.chunks_exact(4) {
        rgb.push(px[2]); // R
        rgb.push(px[1]); // G
        rgb.push(px[0]); // B
    }
    let img = RgbImage::from_raw(w as u32, h as u32, rgb)
        .ok_or_else(|| anyhow::anyhow!("创建截图缓冲失败"))?;
    let rel_client = Rect {
        x: client_screen.x - outer.x,
        y: client_screen.y - outer.y,
        width: client_screen.width,
        height: client_screen.height,
    };
    Ok((img, rel_client))
}

#[cfg(windows)]
pub fn capture_normalized_1080p(game: &GameWindowHandle) -> Result<RgbImage> {
    let (full, client) = capture_window_rgb(game)?;
    let cropped = imageops::crop_imm(
        &full,
        client.x.max(0) as u32,
        client.y.max(0) as u32,
        client.width.max(1) as u32,
        client.height.max(1) as u32,
    )
    .to_image();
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
