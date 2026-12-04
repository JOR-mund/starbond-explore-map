use anyhow::Result;
use image::{RgbImage, imageops};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use starbond_domain::{ChipoSpecies, REWARD_GOAL, StarbondStatus};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecognitionState {
    Ready,
    Missing,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountPage {
    Hud,
    Profile,
    Tasks,
    CatalogList,
    CatalogDetail,
    CatalogFilter,
    HomeCenter,
    HomeEntry,
    HomeExit,
}

#[derive(Debug, Clone)]
pub struct MainStoryRead {
    pub title: String,
    pub objective: Option<String>,
    pub excerpt_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewardNotice {
    pub species_id: String,
    pub species_name: String,
    pub remaining: i32,
}

#[derive(Debug, Clone)]
pub struct FieldRewardFrame {
    pub account_screen: bool,
    pub progress_text: bool,
    pub notice: Option<RewardNotice>,
    pub notices: Vec<RewardNotice>,
    pub raw_card_hits: Vec<String>,
    pub account_hash: Option<String>,
}

#[derive(Debug, Default)]
pub struct RewardNoticeGate {
    pending_counts: HashMap<(String, i32), u32>,
    confirmed_min_remaining: HashMap<String, i32>,
    clear_samples: u32,
    ready: bool,
}

impl RewardNoticeGate {
    pub fn reset(&mut self) {
        self.pending_counts.clear();
        self.confirmed_min_remaining.clear();
        self.clear_samples = 0;
        self.ready = false;
    }

    pub fn clear_pending(&mut self) {
        self.pending_counts.clear();
    }

    pub fn observe_many(&mut self, notices: &[RewardNotice], has_progress: bool) -> Vec<RewardNotice> {
        if notices.is_empty() {
            self.clear_samples = if has_progress {
                0
            } else {
                (self.clear_samples + 1).min(2)
            };
            if self.clear_samples == 2 {
                self.ready = true;
                self.confirmed_min_remaining.clear();
            }
            self.pending_counts.clear();
            return Vec::new();
        }

        self.clear_samples = 0;
        let mut next_pending: HashMap<(String, i32), u32> = HashMap::with_capacity(notices.len());
        let mut unique_notices: Vec<&RewardNotice> = Vec::with_capacity(notices.len());
        for notice in notices {
            let key = (notice.species_id.clone(), notice.remaining);
            if !next_pending.contains_key(&key) {
                let prev = self.pending_counts.get(&key).copied().unwrap_or(0);
                next_pending.insert(key, prev.saturating_add(1));
                unique_notices.push(notice);
            }
        }
        self.pending_counts = next_pending;

        let mut confirmed = Vec::new();
        if self.ready {
            for notice in unique_notices {
                let key = (notice.species_id.clone(), notice.remaining);
                let count = self.pending_counts.get(&key).copied().unwrap_or(0);
                let progresses_beyond_last = self
                    .confirmed_min_remaining
                    .get(&notice.species_id)
                    .is_none_or(|&last_min| notice.remaining < last_min);
                if count >= 2 && progresses_beyond_last {
                    self.confirmed_min_remaining
                        .insert(notice.species_id.clone(), notice.remaining);
                    confirmed.push(notice.clone());
                }
            }
        }
        confirmed
    }

    pub fn observe(&mut self, notice: Option<RewardNotice>, has_progress: bool) -> Option<RewardNotice> {
        match notice {
            Some(n) => self.observe_many(&[n], has_progress).into_iter().next(),
            None => {
                let _ = self.observe_many(&[], has_progress);
                None
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct OcrLineBox {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone)]
pub struct CatalogRailCard {
    pub species_id: String,
    pub number: String,
    pub index: usize,
    pub left: i32,
    pub click_x: i32,
    pub click_y: i32,
    pub undiscovered: Option<bool>,
    pub signature: Option<u64>,
}

// ---------- Direct Zero-Reflection WinRT OCR Engine ----------

#[cfg(windows)]
mod winrt_ocr {
    use super::*;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;

    pub fn check_chinese_ocr() -> RecognitionState {
        let Ok(lang) = Language::CreateLanguage(&windows::core::HSTRING::from("zh-Hans")) else {
            return RecognitionState::Unavailable;
        };
        match OcrEngine::TryCreateFromLanguage(&lang) {
            Ok(_) => RecognitionState::Ready,
            Err(_) => RecognitionState::Missing,
        }
    }

    pub fn recognize_rgb(img: &RgbImage) -> Result<Vec<String>> {
        let lang = Language::CreateLanguage(&windows::core::HSTRING::from("zh-Hans"))?;
        let engine = OcrEngine::TryCreateFromLanguage(&lang)
            .map_err(|_| anyhow::anyhow!("简体中文 Windows OCR 组件未安装。"))?;

        // Zero-PNG-encode direct BGRA8 buffer -> SoftwareBitmap
        let w = img.width() as i32;
        let h = img.height() as i32;
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for px in img.as_raw().chunks_exact(3) {
            bgra.push(px[2]);
            bgra.push(px[1]);
            bgra.push(px[0]);
            bgra.push(255);
        }
        let ibuf = CryptographicBuffer::CreateFromByteArray(&bgra)?;
        let sb = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            w,
            h,
        )?;
        let pre = SoftwareBitmap::ConvertWithAlpha(
            &sb,
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
        )?;
        let res = engine.RecognizeAsync(&pre)?.get()?;
        let lines = res.Lines()?;
        let mut out = Vec::with_capacity(lines.Size()? as usize);
        for i in 0..lines.Size()? {
            let line = lines.GetAt(i)?;
            out.push(line.Text()?.to_string_lossy());
        }
        Ok(out)
    }

    pub fn recognize_rgb_lines(img: &RgbImage) -> Result<Vec<OcrLineBox>> {
        let lang = Language::CreateLanguage(&windows::core::HSTRING::from("zh-Hans"))?;
        let engine = OcrEngine::TryCreateFromLanguage(&lang)
            .map_err(|_| anyhow::anyhow!("简体中文 Windows OCR 组件未安装。"))?;

        let w = img.width() as i32;
        let h = img.height() as i32;
        if w <= 0 || h <= 0 {
            return Ok(vec![]);
        }
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for px in img.as_raw().chunks_exact(3) {
            bgra.push(px[2]);
            bgra.push(px[1]);
            bgra.push(px[0]);
            bgra.push(255);
        }
        let ibuf = CryptographicBuffer::CreateFromByteArray(&bgra)?;
        let sb = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            w,
            h,
        )?;
        let pre = SoftwareBitmap::ConvertWithAlpha(
            &sb,
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
        )?;
        let res = engine.RecognizeAsync(&pre)?.get()?;
        let lines = res.Lines()?;
        let mut out = Vec::with_capacity(lines.Size()? as usize);
        for i in 0..lines.Size()? {
            let line = lines.GetAt(i)?;
            let text = line.Text()?.to_string_lossy();
            let words = line.Words()?;
            let wc = words.Size()?;
            if wc == 0 {
                continue;
            }
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_r = f64::NEG_INFINITY;
            let mut max_b = f64::NEG_INFINITY;
            for j in 0..wc {
                let word = words.GetAt(j)?;
                let rc = word.BoundingRect()?;
                let wx = rc.X as f64;
                let wy = rc.Y as f64;
                let wr = wx + rc.Width as f64;
                let wb = wy + rc.Height as f64;
                min_x = min_x.min(wx);
                min_y = min_y.min(wy);
                max_r = max_r.max(wr);
                max_b = max_b.max(wb);
            }
            if min_x.is_finite() && min_y.is_finite() && max_r >= min_x && max_b >= min_y {
                out.push(OcrLineBox {
                    text,
                    x: min_x,
                    y: min_y,
                    width: max_r - min_x,
                    height: max_b - min_y,
                });
            }
        }
        Ok(out)
    }
}

#[cfg(not(windows))]
mod winrt_ocr {
    use super::*;
    pub fn check_chinese_ocr() -> RecognitionState {
        RecognitionState::Unavailable
    }
    pub fn recognize_rgb(_img: &RgbImage) -> Result<Vec<String>> {
        Ok(vec![])
    }
    pub fn recognize_rgb_lines(_img: &RgbImage) -> Result<Vec<OcrLineBox>> {
        Ok(vec![])
    }
}

pub use winrt_ocr::{check_chinese_ocr, recognize_rgb, recognize_rgb_lines};

pub fn compact(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_whitespace() || c == '\u{3000}' {
            continue;
        }
        match c {
            // NFKC compatibility mappings commonly emitted by WinRT zh-Hans OCR
            '\u{2116}' => out.push_str("No"), // №
            '\u{FF01}'..='\u{FF5E}' => {
                if let Some(ascii) = char::from_u32(c as u32 - 0xFEE0) {
                    out.push(ascii);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

pub fn normalize_catalog_number(value: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)^NO\.([0-9]{1,4})([ABC]?)$").unwrap());
    let caps = re.captures(value.trim())?;
    let num: u32 = caps.get(1)?.as_str().parse().ok()?;
    if !(1..=999).contains(&num) {
        return None;
    }
    let suffix = caps.get(2).map(|m| m.as_str().to_ascii_uppercase()).unwrap_or_default();
    Some(format!("{num}{suffix}"))
}

pub fn parse_catalog_number(text: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^[N丶乁](?:[O0]|\(\))[.,:·。、，．：]*([0-9IOL|!]{1,4})([ABC]?)(?:$|[.,:·。、，．：\p{Han}])")
            .unwrap()
    });
    let upper = compact(text)
        .trim_start_matches(&['|', '¦', '.', '·', ':', ' '][..])
        .to_ascii_uppercase();
    let caps = re.captures(&upper)?;
    let digits: String = caps
        .get(1)?
        .as_str()
        .chars()
        .map(|c| match c {
            'I' | 'L' | '|' | '!' => '1',
            'O' => '0',
            other => other,
        })
        .collect();
    let suffix = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    normalize_catalog_number(&format!("NO.{digits}{suffix}"))
}

pub fn parse_catalog_remaining(lines: &[String]) -> Option<i32> {
    static RE_REM: OnceLock<Regex> = OnceLock::new();
    static RE_DONE: OnceLock<Regex> = OnceLock::new();
    let re_rem = RE_REM.get_or_init(|| {
        Regex::new(
            r"(?:还可|还有|剩余|可)(?:获取|领取|获得)?[:]?(?P<count>[0-9]{1,2})次(?:数)?(?:星结)?奖励|(?:星结)?奖励(?:获取|领取)?(?:次数)?(?:还可(?:获取|领取)|剩余)[:]?(?P<count2>[0-9]{1,2})次?|剩余(?:星结)?奖励(?:获取|领取)?次数[:]?(?P<count3>[0-9]{1,2})",
        )
        .unwrap()
    });
    let re_done = RE_DONE.get_or_init(|| {
        Regex::new(
            r"^(?:已领完|已领满)$|(?:星结)?奖励已(?:领完|领满|领取完毕|获取完毕|全部领取|领取全部)|已(?:领完(?:全部)?|领满|领取全部|全部领取|获取全部)(?:星结)?奖励|(?:星结奖励|星结|奖励)(?:领取|获取)?次数(?:已满|已达到?上限)",
        )
        .unwrap()
    });
    let text: String = lines
        .iter()
        .map(|l| compact(l))
        .collect::<Vec<_>>()
        .join("");
    let trimmed = text.trim_matches(&['。', '.', '，', ',', '!', '！'][..]);
    let mut counts = HashSet::new();
    if re_done.is_match(trimmed) {
        counts.insert(0);
    }
    for caps in re_rem.captures_iter(trimmed) {
        let raw = caps
            .name("count")
            .or_else(|| caps.name("count2"))
            .or_else(|| caps.name("count3"));
        if let Some(m) = raw {
            if let Ok(c) = m.as_str().parse::<i32>() {
                if c > REWARD_GOAL {
                    return None;
                }
                counts.insert(c);
            }
        }
    }
    if counts.len() == 1 {
        counts.into_iter().next()
    } else {
        None
    }
}

pub fn parse_badge_level(lines: &[String], menu: bool) -> Option<i32> {
    static RE_MENU: OnceLock<Regex> = OnceLock::new();
    static RE_BADGE: OnceLock<Regex> = OnceLock::new();
    let re = if menu {
        RE_MENU.get_or_init(|| Regex::new(r"(?i)^L(?:v)?[.:·]?([0-9]{1,3})$").unwrap())
    } else {
        RE_BADGE.get_or_init(|| Regex::new(r"^([0-9]{1,3})$").unwrap())
    };
    let mut found = HashSet::new();
    for line in lines {
        if let Some(caps) = re.captures(&compact(line)) {
            if let Ok(v) = caps[1].parse::<i32>() {
                if (1..=999).contains(&v) {
                    found.insert(v);
                }
            }
        }
    }
    if found.len() == 1 {
        found.into_iter().next()
    } else {
        None
    }
}

pub fn parse_uid_hash(lines: &[String]) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)^U[I1|]D:?([0-9]{10,12})$").unwrap());
    let joined: String = lines.iter().map(|s| compact(s)).collect();
    let trimmed = joined.trim_start_matches(&['[', '《', '引'][..]);
    let caps = re.captures(trimmed)?;
    let uid = &caps[1];
    let mut hasher = Sha256::new();
    hasher.update(uid.as_bytes());
    Some(
        hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect(),
    )
}

fn char_edit_distance(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let m = ac.len();
    let n = bc.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = usize::from(ac[i - 1] != bc[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

pub fn parse_field_reward_layout(
    nameplate: &[String],
    progress: &str,
    bonus: &str,
    catalog: &[ChipoSpecies],
) -> Option<RewardNotice> {
    static RE_PROG: OnceLock<Regex> = OnceLock::new();
    static RE_BONUS: OnceLock<Regex> = OnceLock::new();
    static RE_NAME: OnceLock<Regex> = OnceLock::new();
    let re_prog = RE_PROG.get_or_init(|| {
        Regex::new(r"(?:奇波)?星结进度[^0-9/]{0,4}(?P<used>[1-9][0-9]?)/(?P<total>[1-9][0-9]?)")
            .unwrap()
    });
    let re_bonus = RE_BONUS.get_or_init(|| {
        Regex::new(r"^\+(?:奖励|(?:星识经验)?[1-9][0-9]{0,5}(?:星识经验)?)$").unwrap()
    });
    let re_name = RE_NAME.get_or_init(|| {
        Regex::new(r"(?i)Lv[.:·]?[0-9]{1,3}(?P<name>\p{Han}+)").unwrap()
    });

    let prog_c = compact(progress);
    let bonus_c = compact(bonus);
    let bonus_trim = bonus_c.trim_end_matches(&['.', '。'][..]);
    let prog_caps = re_prog.captures(&prog_c)?;
    if bonus_trim.starts_with('+')
        && !re_bonus.is_match(bonus_trim)
        && !bonus_trim.chars().any(|c| c.is_ascii_digit())
    {
        return None;
    }
    let name_joined: String = nameplate.iter().map(|l| compact(l)).collect();
    let name_caps = re_name.captures(&name_joined)?;
    let name_match = name_caps.name("name")?;
    let name = name_match.as_str();
    let tail = &name_joined[name_match.start()..];

    let used: i32 = prog_caps["used"].parse().ok()?;
    let total: i32 = prog_caps["total"].parse().ok()?;
    if used > total {
        return None;
    }

    // Stage 1: Exact match (supports pure-Han names stripped of crown artifacts + full tail compatibility)
    let exact: Vec<&ChipoSpecies> = catalog
        .iter()
        .filter(|s| {
            let sc = compact(&s.name);
            s.reward_goal == total && (sc == name || sc == tail)
        })
        .take(2)
        .collect();
    if exact.len() == 1 {
        return Some(RewardNotice {
            species_id: exact[0].id.clone(),
            species_name: exact[0].name.clone(),
            remaining: total - used,
        });
    }
    if !exact.is_empty() {
        return None;
    }

    // Stage 2: Globally unique edit-distance-1 fallback ONLY for >=3-char species names
    if name.chars().count() >= 2 {
        let fuzzy: Vec<&ChipoSpecies> = catalog
            .iter()
            .filter(|s| {
                if s.reward_goal != total {
                    return false;
                }
                let sc = compact(&s.name);
                sc.chars().count() >= 3 && char_edit_distance(name, &sc) == 1
            })
            .take(2)
            .collect();
        if fuzzy.len() == 1 {
            return Some(RewardNotice {
                species_id: fuzzy[0].id.clone(),
                species_name: fuzzy[0].name.clone(),
                remaining: total - used,
            });
        }
    }
    None
}

pub fn read_region(
    game: &RgbImage,
    rect: [u32; 4],
    scale: u32,
    mask: Option<fn(u8, u8, u8) -> bool>,
) -> Result<Vec<String>> {
    read_region_with_padding(game, rect, scale, mask, mask.is_some())
}

pub fn read_region_padded(
    game: &RgbImage,
    rect: [u32; 4],
    scale: u32,
    mask: Option<fn(u8, u8, u8) -> bool>,
) -> Result<Vec<String>> {
    read_region_with_padding(game, rect, scale, mask, true)
}

fn read_region_with_padding(
    game: &RgbImage,
    rect: [u32; 4],
    scale: u32,
    mask: Option<fn(u8, u8, u8) -> bool>,
    pad_white: bool,
) -> Result<Vec<String>> {
    let [x, y, w, h] = rect;
    if x + w > game.width() || y + h > game.height() || w == 0 || h == 0 {
        return Ok(vec![]);
    }
    let mut crop = imageops::crop_imm(game, x, y, w, h).to_image();
    if let Some(pred) = mask {
        for px in crop.pixels_mut() {
            let ink = if pred(px[0], px[1], px[2]) { 0 } else { 255 };
            px[0] = ink;
            px[1] = ink;
            px[2] = ink;
        }
    }
    let scaled = if scale > 1 {
        imageops::resize(&crop, w * scale, h * scale, imageops::FilterType::CatmullRom)
    } else {
        crop
    };
    if pad_white {
        // Match legacy ScreenText.cs ReadRegions: 12px white border prevents edge clipping on light-bg / masked crops
        const PAD: u32 = 12;
        let mut padded = RgbImage::from_pixel(
            scaled.width() + PAD * 2,
            scaled.height() + PAD * 2,
            image::Rgb([255, 255, 255]),
        );
        imageops::overlay(&mut padded, &scaled, PAD as i64, PAD as i64);
        recognize_rgb(&padded)
    } else {
        recognize_rgb(&scaled)
    }
}

pub fn read_region_boxes(
    game: &RgbImage,
    rect: [u32; 4],
    scale: u32,
    mask: Option<fn(u8, u8, u8) -> bool>,
) -> Result<Vec<OcrLineBox>> {
    let [x, y, w, h] = rect;
    if x + w > game.width() || y + h > game.height() || w == 0 || h == 0 {
        return Ok(vec![]);
    }
    let scale_eff = scale.max(1);
    let pad_white = mask.is_some();
    let pad = if pad_white { 12.0 } else { 0.0 };

    let mut crop = imageops::crop_imm(game, x, y, w, h).to_image();
    if let Some(pred) = mask {
        for px in crop.pixels_mut() {
            let ink = if pred(px[0], px[1], px[2]) { 0 } else { 255 };
            px[0] = ink;
            px[1] = ink;
            px[2] = ink;
        }
    }
    let scaled = if scale_eff > 1 {
        imageops::resize(&crop, w * scale_eff, h * scale_eff, imageops::FilterType::CatmullRom)
    } else {
        crop
    };
    let raw_boxes = if pad_white {
        const PAD: u32 = 12;
        let mut padded = RgbImage::from_pixel(
            scaled.width() + PAD * 2,
            scaled.height() + PAD * 2,
            image::Rgb([255, 255, 255]),
        );
        imageops::overlay(&mut padded, &scaled, PAD as i64, PAD as i64);
        recognize_rgb_lines(&padded)?
    } else {
        recognize_rgb_lines(&scaled)?
    };

    let inv_scale = 1.0 / (scale_eff as f64);
    Ok(raw_boxes
        .into_iter()
        .map(|b| OcrLineBox {
            text: b.text,
            x: x as f64 + (b.x - pad).max(0.0) * inv_scale,
            y: y as f64 + (b.y - pad).max(0.0) * inv_scale,
            width: b.width * inv_scale,
            height: b.height * inv_scale,
        })
        .collect())
}

pub fn white_text(r: u8, g: u8, b: u8) -> bool {
    let low = r.min(g).min(b) as i32;
    let high = r.max(g).max(b) as i32;
    low > 170 && high - low < 75
}

pub fn home_level_text(r: u8, g: u8, b: u8) -> bool {
    (g as i32) < 147 && (r as i32 - g as i32) >= 38 && (g as i32 - b as i32) >= 10
}

pub fn catalog_number_ink(r: u8, g: u8, b: u8) -> bool {
    r < 185 && g < 180 && b < 165
}

pub fn rail_number_ink(r: u8, g: u8, b: u8) -> bool {
    r < 214 && g < 211 && b < 202
}

pub fn field_nameplate_ink(r: u8, g: u8, b: u8) -> bool {
    r.max(g).max(b) < 120
}

pub fn field_nameplate_ink_soft(r: u8, g: u8, b: u8) -> bool {
    r.max(g).max(b) < 150
}

pub fn has_text(
    game: &RgbImage,
    rect: [u32; 4],
    expected: &str,
    scale: u32,
    mask: Option<fn(u8, u8, u8) -> bool>,
) -> bool {
    read_region(game, rect, scale, mask)
        .unwrap_or_default()
        .into_iter()
        .any(|line| compact(&line).trim_end_matches(&['?', '。'][..]) == expected)
}

pub fn is_hud(game: &RgbImage) -> bool {
    let check = |lines: Vec<String>| {
        lines
            .into_iter()
            .any(|t| compact(&t).eq_ignore_ascii_case("Esc"))
    };
    check(read_region(game, [38, 74, 27, 15], 4, None).unwrap_or_default())
        || check(read_region(game, [30, 66, 41, 36], 3, None).unwrap_or_default())
}

pub fn is_profile(game: &RgbImage) -> bool {
    read_region(game, [98, 167, 130, 48], 2, None)
        .unwrap_or_default()
        .into_iter()
        .any(|t| compact(&t).starts_with("连结力"))
}

pub fn read_star_level(game: &RgbImage) -> Option<i32> {
    if !is_profile(game) {
        return None;
    }
    let lines = read_region(game, [511, 40, 75, 44], 3, None).ok()?;
    parse_badge_level(&lines, true)
}

pub fn is_own_home(game: &RgbImage) -> bool {
    is_hud(game)
        && read_region(game, [359, 31, 118, 30], 2, Some(white_text))
            .unwrap_or_default()
            .into_iter()
            .any(|t| compact(&t).ends_with("的家园"))
        && has_text(game, [1732, 670, 112, 46], "家园中枢", 2, None)
}

pub fn read_home_level(game: &RgbImage) -> Option<i32> {
    if !is_own_home(game) {
        return None;
    }
    parse_badge_level(
        &read_region(game, [322, 40, 29, 25], 4, Some(home_level_text)).unwrap_or_default(),
        false,
    )
    .or_else(|| {
        parse_badge_level(
            &read_region(game, [319, 36, 34, 32], 4, None).unwrap_or_default(),
            false,
        )
    })
}

pub fn read_hud_uid_hash(game: &RgbImage) -> Option<String> {
    let scale_rect = |r: [u32; 4]| -> [u32; 4] {
        let gw = game.width();
        let gh = game.height();
        let x0 = gw * r[0] / 1920;
        let y0 = gh * r[1] / 1080;
        let x1 = ((gw * (r[0] + r[2])) as f64 / 1920.0).ceil() as u32;
        let y1 = ((gh * (r[1] + r[3])) as f64 / 1080.0).ceil() as u32;
        [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
    };
    let s = if game.width() < 1450 { 4 } else { 3 };
    let lines = read_region(game, scale_rect([125, 1046, 200, 34]), s, None).ok()?;
    parse_uid_hash(&lines)
}

fn scale_rect_1080p(game: &RgbImage, r: [u32; 4]) -> [u32; 4] {
    let gw = game.width();
    let gh = game.height();
    let x0 = (gw * r[0] / 1920).min(gw);
    let y0 = (gh * r[1] / 1080).min(gh);
    let x1 = (((gw * (r[0] + r[2])) as f64 / 1920.0).ceil() as u32).min(gw);
    let y1 = (((gh * (r[1] + r[3])) as f64 / 1080.0).ceil() as u32).min(gh);
    [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
}

fn cluster_card_centers(mut ys: Vec<f64>, merge_dist: f64) -> Vec<f64> {
    if ys.is_empty() {
        return ys;
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    let mut clusters: Vec<(f64, usize)> = Vec::new();
    for y in ys {
        if let Some((sum, count)) = clusters.last_mut() {
            let avg = *sum / (*count as f64);
            if (y - avg).abs() <= merge_dist {
                *sum += y;
                *count += 1;
                continue;
            }
        }
        clusters.push((y, 1));
    }
    clusters
        .into_iter()
        .map(|(sum, count)| sum / (count as f64))
        .collect()
}

fn parse_card_at_center_y(
    game: &RgbImage,
    catalog: &[ChipoSpecies],
    cy: f64,
    scale: u32,
) -> (Option<RewardNotice>, String) {
    let clamp_y = |top: f64, h: u32| -> u32 {
        top.round().clamp(0.0, 1080u32.saturating_sub(h) as f64) as u32
    };
    let prog_rect = scale_rect_1080p(game, [62, clamp_y(cy - 28.0, 56), 194, 56]);
    let bonus_rect = scale_rect_1080p(game, [312, clamp_y(cy - 29.0, 58), 126, 58]);
    let tight_name_rect = scale_rect_1080p(game, [191, clamp_y(cy - 94.0, 58), 170, 58]);
    let wide_name_rect = scale_rect_1080p(game, [184, clamp_y(cy - 96.0, 62), 234, 62]);
    let retry_rect = scale_rect_1080p(game, [174, clamp_y(cy - 102.0, 70), 246, 70]);

    let prog_lines = read_region(game, prog_rect, scale, None).unwrap_or_default();
    let mut progress: String = prog_lines.iter().map(|l| compact(l)).collect();
    let alt_s = if scale == 3 { 4 } else { 3 };
    if !progress.contains('/') {
        let retry_prog: String = read_region(game, prog_rect, alt_s, None)
            .unwrap_or_default()
            .iter()
            .map(|l| compact(l))
            .collect();
        if retry_prog.contains("星结") || retry_prog.contains('/') {
            progress = retry_prog;
        }
    }
    // Single fast white-text OCR pass on bonus_rect for diagnostics (optional, never blocks valid catches)
    let bonus: String = read_region(game, bonus_rect, 2, Some(white_text))
        .unwrap_or_default()
        .iter()
        .map(|l| compact(l))
        .collect();

    let try_name = |rect: [u32; 4], sc: u32, mask: Option<fn(u8, u8, u8) -> bool>| {
        read_region(game, rect, sc, mask)
            .ok()
            .and_then(|n| parse_field_reward_layout(&n, &progress, &bonus, catalog))
    };

    let notice = try_name(tight_name_rect, 3, Some(field_nameplate_ink_soft))
        .or_else(|| try_name(tight_name_rect, 3, None))
        .or_else(|| try_name(tight_name_rect, 4, Some(field_nameplate_ink)))
        .or_else(|| try_name(wide_name_rect, 3, Some(field_nameplate_ink_soft)))
        .or_else(|| try_name(retry_rect, 3, None));

    let summary = match &notice {
        Some(n) => format!(
            "y={:.0} prog={} bonus={} => ok:{}(rem={})",
            cy, progress, bonus, n.species_name, n.remaining
        ),
        None => format!("y={:.0} prog={} bonus={} => miss", cy, progress, bonus),
    };
    (notice, summary)
}

pub fn read_field_reward_frame(game: &RgbImage, catalog: &[ChipoSpecies]) -> FieldRewardFrame {
    read_field_reward_frame_opts(game, catalog, true)
}

pub fn read_field_reward_frame_opts(
    game: &RgbImage,
    catalog: &[ChipoSpecies],
    check_uid: bool,
) -> FieldRewardFrame {
    let s = if game.width() < 1450 { 4 } else { 3 };
    let account_hash = if check_uid {
        read_region(game, scale_rect_1080p(game, [125, 1046, 200, 34]), s, None)
            .ok()
            .and_then(|l| parse_uid_hash(&l))
    } else {
        None
    };

    // Scan the entire left notification strip to locate all stacked starbond cards simultaneously.
    let strip_rect = scale_rect_1080p(game, [50, 320, 230, 680]);
    let strip_boxes = read_region_boxes(game, strip_rect, 2, None).unwrap_or_default();
    let y_to_1080 = 1080.0 / (game.height().max(1) as f64);
    let raw_centers: Vec<f64> = strip_boxes
        .iter()
        .filter_map(|line| {
            let c = compact(&line.text);
            if c.contains("星结进度") || (c.contains("星结") && c.contains('/')) {
                Some((line.y + line.height * 0.5) * y_to_1080)
            } else {
                None
            }
        })
        .collect();
    let mut centers = cluster_card_centers(raw_centers, 28.0);

    // Lightweight Slot 1 fallback in case scale=2 strip scan missed a faint card
    if centers.is_empty() {
        let fallback_prog: String =
            read_region(game, scale_rect_1080p(game, [64, 618, 184, 52]), s, None)
                .unwrap_or_default()
                .iter()
                .map(|l| compact(l))
                .collect();
        if fallback_prog.contains("星结进度") {
            centers.push(644.0);
        }
    }

    if centers.is_empty() {
        return FieldRewardFrame {
            account_screen: false,
            progress_text: false,
            notice: None,
            notices: Vec::new(),
            raw_card_hits: Vec::new(),
            account_hash,
        };
    }

    let mut notices: Vec<RewardNotice> = Vec::with_capacity(centers.len());
    let mut raw_card_hits: Vec<String> = Vec::with_capacity(centers.len());
    for cy in centers {
        let (parsed, summary) = parse_card_at_center_y(game, catalog, cy, s);
        if let Some(n) = parsed {
            if !notices
                .iter()
                .any(|existing| existing.species_id == n.species_id && existing.remaining == n.remaining)
            {
                notices.push(n);
            }
        }
        raw_card_hits.push(summary);
    }

    let first_notice = notices.first().cloned();
    FieldRewardFrame {
        account_screen: false,
        progress_text: true,
        notice: first_notice,
        notices,
        raw_card_hits,
        account_hash,
    }
}

pub fn read_account_page(game: &RgbImage) -> Option<AccountPage> {
    if has_text(game, [800, 501, 320, 67], "是否要进入家园", 2, None)
        && has_text(game, [1180, 640, 140, 43], "确认", 2, None)
    {
        return Some(AccountPage::HomeEntry);
    }
    if has_text(game, [800, 501, 320, 67], "是否要离开家园", 2, None)
        && has_text(game, [1180, 640, 140, 43], "确认", 2, None)
    {
        return Some(AccountPage::HomeExit);
    }
    if is_hud(game) {
        return Some(AccountPage::Hud);
    }
    if is_profile(game) {
        return Some(AccountPage::Profile);
    }
    if has_text(game, [89, 23, 69, 54], "任务", 2, None) {
        return Some(AccountPage::Tasks);
    }
    if let Some(cat) = read_catalog_page(game) {
        return Some(cat);
    }
    if has_text(game, [89, 23, 126, 54], "家园中枢", 2, None) {
        return Some(AccountPage::HomeCenter);
    }
    None
}

pub fn read_catalog_page(game: &RgbImage) -> Option<AccountPage> {
    if game.width() != 1920 || game.height() < 900 {
        return None;
    }
    if !has_text(game, [89, 23, 126, 54], "星临图志", 2, None)
        && !has_text(game, [89, 23, 126, 54], "星临图志", 3, Some(catalog_number_ink))
    {
        return None;
    }
    if is_catalog_info_tab_selected(game) {
        return Some(AccountPage::CatalogDetail);
    }
    if has_text(game, [1560, 22, 142, 47], "属性加成总览", 2, None)
        || has_text(game, [1560, 22, 142, 47], "属性加成总览", 3, None)
    {
        return Some(AccountPage::CatalogList);
    }
    if has_text(game, [797, 40, 61, 25], "信息", 2, None)
        && has_text(game, [1060, 40, 81, 25], "栖息地", 2, None)
    {
        return Some(AccountPage::CatalogDetail);
    }
    None
}

pub fn is_catalog_info_tab_selected(game: &RgbImage) -> bool {
    if game.width() != 1920 || game.height() < 100 {
        return false;
    }
    let gray = |x: u32, y: u32| -> bool {
        let p = game.get_pixel(x, y);
        (109..=128).contains(&p[0])
            && (p[0] as i32 - p[1] as i32).abs() <= 8
            && (p[0] as i32 - p[2] as i32).abs() <= 8
    };
    game.get_pixel(746, 54)[0] >= 230
        && game.get_pixel(885, 54)[0] >= 230
        && gray(951, 54)
        && gray(987, 44)
        && gray(987, 64)
        && gray(1160, 51)
        && game.get_pixel(990, 27)[0] >= 192
        && game.get_pixel(990, 84)[0] >= 192
}

pub fn read_catalog_rail(
    game: &RgbImage,
    catalog: &[ChipoSpecies],
    indexes: &HashMap<String, usize>,
) -> Vec<CatalogRailCard> {
    const RAIL_TOP: i32 = 880;
    const RAIL_LEFT: i32 = 338;
    const RAIL_RIGHT: i32 = 1590;
    const CARD_W: i32 = 118;
    const CARD_STEP: f64 = 165.6;

    if game.width() != 1920 || game.height() <= (RAIL_TOP + 138) as u32 {
        return vec![];
    }
    let is_paper = |r: u8, g: u8, b: u8| -> bool {
        r >= 230 && g >= 225 && r >= g && (r as i32 - b as i32) >= 3 && (r as i32 - b as i32) <= 23
    };
    let is_paper_col = |x: i32| -> bool {
        let mut m = 0;
        for dy in [2, 4, 6] {
            let p = game.get_pixel(x as u32, (RAIL_TOP + dy) as u32);
            if is_paper(p[0], p[1], p[2]) {
                m += 1;
            }
        }
        m >= 2
    };

    let mut paper = vec![false; RAIL_RIGHT as usize];
    for x in (RAIL_LEFT - 1)..RAIL_RIGHT {
        paper[x as usize] = is_paper_col(x);
    }

    let mut edges = Vec::new();
    for x in RAIL_LEFT..=(RAIL_RIGHT - CARD_W) {
        if !paper[x as usize] || paper[(x - 1) as usize] {
            continue;
        }
        let mut run = 0;
        for off in (4..=72).step_by(4) {
            if paper[(x + off) as usize] {
                run += 1;
            }
        }
        if run >= 16 {
            edges.push(x);
        }
    }
    let mut anchor = None;
    let mut best_support = 1usize;
    for &edge in &edges {
        let slots: HashSet<i32> = edges
            .iter()
            .filter_map(|&other| {
                let d = (other - edge) as f64;
                let slot = (d / CARD_STEP).round() as i32;
                if (d - slot as f64 * CARD_STEP).abs() <= 3.0 {
                    Some(slot)
                } else {
                    None
                }
            })
            .collect();
        if slots.len() > best_support {
            best_support = slots.len();
            anchor = Some(edge);
        }
    }
    let Some(anchor) = anchor else {
        return vec![];
    };

    let mut slots = Vec::new();
    let first = ((RAIL_LEFT - anchor) as f64 / CARD_STEP).ceil() as i32;
    let mut s = first;
    loop {
        let left = anchor + (s as f64 * CARD_STEP).round() as i32;
        if left + CARD_W > RAIL_RIGHT {
            break;
        }
        let header = (18..=74)
            .step_by(4)
            .filter(|&off| paper[(left + off) as usize])
            .count();
        let near = [6, 13, 20]
            .iter()
            .filter(|&&off| {
                let p = game.get_pixel((left + off) as u32, (RAIL_TOP + 138) as u32);
                is_paper(p[0], p[1], p[2])
            })
            .count();
        let far = [94, 101, 108]
            .iter()
            .filter(|&&off| {
                let p = game.get_pixel((left + off) as u32, (RAIL_TOP + 138) as u32);
                is_paper(p[0], p[1], p[2])
            })
            .count();
        if header >= 13 && near >= 1 && far >= 1 && near + far >= 4 {
            slots.push((s, left));
        }
        s += 1;
    }
    if slots.len() < 2 {
        return vec![];
    }

    let mut votes: HashMap<i32, usize> = HashMap::new();
    let mut read_nums: Vec<Vec<String>> = Vec::with_capacity(slots.len());
    for &(order, left) in &slots {
        let mut nums = Vec::new();
        for (rect, scale, mask) in [
            ([left as u32 + 6, RAIL_TOP as u32 + 6, 78, 21], 4, Some(rail_number_ink as fn(u8, u8, u8) -> bool)),
            ([left as u32 + 3, RAIL_TOP as u32 + 2, 85, 28], 4, None),
        ] {
            for line in read_region(game, rect, scale, mask).unwrap_or_default() {
                if let Some(n) = parse_catalog_number(line.trim().trim_start_matches(&['|', '¦'][..])) {
                    if !nums.contains(&n) {
                        nums.push(n);
                    }
                }
            }
        }
        if nums.is_empty() {
            for (rect, scale, mask) in [
                ([left as u32 + 3, RAIL_TOP as u32 + 3, 88, 27], 3, Some(catalog_number_ink as fn(u8, u8, u8) -> bool)),
                ([left as u32 + 7, RAIL_TOP as u32 + 6, 94, 19], 4, None),
            ] {
                for line in read_region(game, rect, scale, mask).unwrap_or_default() {
                    if let Some(n) = parse_catalog_number(&line) {
                        if !nums.contains(&n) {
                            nums.push(n);
                        }
                    }
                }
                if !nums.is_empty() {
                    break;
                }
            }
        }
        for n in &nums {
            if let Some(&idx) = indexes.get(n) {
                *votes.entry(idx as i32 - order).or_insert(0) += 1;
            }
        }
        read_nums.push(nums);
    }

    let mut ranked: Vec<(i32, usize)> = votes.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    if ranked.is_empty() || ranked[0].1 < 2 || (ranked.len() >= 2 && ranked[0].1 == ranked[1].1) {
        return vec![];
    }
    let start = ranked[0].0;

    let mut cards = Vec::new();
    for (i, &(order, left)) in slots.iter().enumerate() {
        let idx = start + order;
        if idx < 0 || idx as usize >= catalog.len() {
            continue;
        }
        let sp = &catalog[idx as usize];
        let confirmed = read_nums[i].contains(&sp.number);
        let undisc = read_rail_silhouette(game, left, RAIL_TOP);
        cards.push(CatalogRailCard {
            species_id: sp.id.clone(),
            number: sp.number.clone(),
            index: idx as usize,
            left,
            click_x: left + 57,
            click_y: RAIL_TOP + 73,
            undiscovered: undisc,
            signature: if confirmed { Some(1) } else { None },
        });
    }
    cards.sort_by_key(|c| c.index);
    cards
}

fn read_rail_silhouette(game: &RgbImage, left: i32, rail_top: i32) -> Option<bool> {
    let (mut samples, mut warm, mut olive) = (0, 0, 0);
    for y in (108..=124).step_by(2) {
        for x in (31..=81).step_by(2) {
            let p = game.get_pixel((left + x) as u32, (rail_top + y) as u32);
            let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
            if r - g >= 9 && r - b >= 18 {
                warm += 1;
            }
            if g >= r && g - b <= 15 && g < 187 {
                olive += 1;
            }
            samples += 1;
        }
    }
    if warm * 5 >= samples * 3 {
        Some(false)
    } else if warm * 20 <= samples && olive * 2 >= samples {
        Some(true)
    } else {
        None
    }
}

pub fn reward_badge_text(r: u8, _g: u8, b: u8) -> bool {
    r > 215 && b >= 184
}

pub fn has_catalog_reward_badge(game: &RgbImage) -> bool {
    if game.width() < 1760 || game.height() < 780 {
        return false;
    }
    let is_gold = |x: u32, y: u32| -> bool {
        let p = game.get_pixel(x, y);
        p[0] >= 205
            && p[1] >= 160
            && (p[0] as i32 - p[1] as i32) >= 18
            && (p[1] as i32 - p[2] as i32) >= 35
    };
    let hits = [
        is_gold(1604, 752),
        is_gold(1604, 772),
        is_gold(1757, 749),
        is_gold(1757, 772),
    ]
    .into_iter()
    .filter(|&ok| ok)
    .count();
    hits >= 3
}

pub fn parse_catalog_reward_badge(lines: &[String]) -> Option<i32> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^还可[\p{Han}]{0,2}(?P<count>[1-5])次数?奖(?:励|0)?$").unwrap()
    });
    let mut counts = HashSet::new();
    for line in lines {
        let cleaned = compact(line);
        let trimmed = cleaned.trim_matches(&['《', '〈', '，', ',', '。', '.', '「', '」'][..]);
        if let Some(caps) = re.captures(trimmed) {
            if let Ok(c) = caps["count"].parse::<i32>() {
                counts.insert(c);
            }
        }
    }
    if counts.len() == 1 {
        counts.into_iter().next()
    } else {
        None
    }
}

fn catalog_title_matches(lines: &[String], expected_number: &str) -> bool {
    let nums: HashSet<String> = lines
        .iter()
        .filter_map(|l| parse_catalog_number(l))
        .collect();
    nums.len() == 1 && nums.contains(expected_number)
}

fn has_catalog_detail_title(game: &RgbImage, species: &ChipoSpecies) -> bool {
    let number = &species.number;
    if let Ok(title) = read_region_padded(game, [86, 227, 194, 50], 3, None) {
        if catalog_title_matches(&title, number) {
            return true;
        }
    }
    if let Ok(title) = read_region(game, [86, 227, 194, 50], 3, None) {
        if catalog_title_matches(&title, number) {
            return true;
        }
    }
    let full = read_region_padded(game, [85, 220, 280, 61], 4, None).unwrap_or_default();
    if catalog_title_matches(&full, number) {
        return true;
    }
    let name = compact(&species.name);
    if !name.is_empty()
        && full.iter().any(|l| {
            let c = compact(l);
            let trimmed = c.trim_end_matches(&['。', '.', '，', ',', '；'][..]);
            trimmed.ends_with(&name) || trimmed.contains(&name)
        })
    {
        return true;
    }
    // Multi-crop 4x ink-masked number fallback (handles rare Hanzi like 鸮 and bright backgrounds)
    for rect in [
        [86, 227, 194, 50],
        [93, 228, 104, 46],
        [90, 226, 91, 45],
        [89, 224, 113, 48],
        [85, 220, 280, 61],
    ] {
        if let Ok(lines) = read_region_padded(game, rect, 4, Some(catalog_number_ink)) {
            if catalog_title_matches(&lines, number) {
                return true;
            }
        }
    }
    false
}

pub fn read_catalog_detail_reward(game: &RgbImage, species: &ChipoSpecies) -> Option<(StarbondStatus, Option<i32>)> {
    if !is_catalog_info_tab_selected(game) {
        return None;
    }
    if !has_catalog_detail_title(game, species) {
        return None;
    }

    let count_lines = read_region(game, [1587, 744, 192, 35], 3, None).unwrap_or_default();
    let mut rem = parse_catalog_remaining(&count_lines);
    if rem.is_none() {
        let text_lines = read_region(game, [1608, 745, 165, 32], 3, None).unwrap_or_default();
        rem = parse_catalog_remaining(&text_lines);
        if rem.is_none() && has_catalog_reward_badge(game) {
            let mut badge_lines = Vec::new();
            badge_lines.extend(count_lines.iter().cloned());
            badge_lines.extend(text_lines.iter().cloned());
            if let Ok(b5) = read_region(game, [1604, 747, 174, 28], 5, Some(reward_badge_text)) {
                badge_lines.extend(b5);
            }
            if let Ok(t5) = read_region(game, [1608, 745, 165, 32], 5, Some(reward_badge_text)) {
                badge_lines.extend(t5);
            }
            if let Ok(c4) = read_region(game, [1587, 744, 192, 35], 4, Some(reward_badge_text)) {
                badge_lines.extend(c4);
            }
            rem = parse_catalog_remaining(&badge_lines)
                .or_else(|| parse_catalog_reward_badge(&badge_lines));
        }
    }
    if rem.is_none() {
        let wide2 = read_region(game, [1341, 738, 440, 48], 2, None).unwrap_or_default();
        rem = parse_catalog_remaining(&wide2).or_else(|| {
            let wide3 = read_region(game, [1341, 735, 460, 58], 3, None).unwrap_or_default();
            parse_catalog_remaining(&wide3)
        });
    }
    let rem = rem?;
    let status = if rem == 0 {
        StarbondStatus::Completed
    } else {
        StarbondStatus::Remaining
    };
    Some((status, Some(rem)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_catalog_numbers_and_ocr_confusions() {
        assert_eq!(parse_catalog_number("NO.012 苗鸡"), Some("12".into()));
        assert_eq!(parse_catalog_number("N0.I2A"), Some("12A".into()));
        assert_eq!(parse_catalog_number("NO.0049"), Some("49".into()));
        assert_eq!(parse_catalog_number("|NO.118夜猫鸮"), Some("118".into()));
        assert_eq!(parse_catalog_number("NO.L18"), Some("118".into()));
        assert_eq!(parse_catalog_number("№ ． 118 夜 猫"), Some("118".into()));
        assert_eq!(parse_catalog_number("No ． 118 夜 猫"), Some("118".into()));
        assert_eq!(parse_catalog_number("丶 0 ． 118 夜 猫"), Some("118".into()));
    }

    #[test]
    fn parses_remaining_and_completed_starbond_phrases() {
        assert_eq!(
            parse_catalog_remaining(&["还可获取3次星结奖励".into()]),
            Some(3)
        );
        assert_eq!(
            parse_catalog_remaining(&["还可获取5次数奖励".into()]),
            Some(5)
        );
        assert_eq!(
            parse_catalog_remaining(&["星结奖励已领完".into()]),
            Some(0)
        );
        assert_eq!(
            parse_catalog_remaining(&["剩余星结奖励次数:2".into()]),
            Some(2)
        );
        assert_eq!(
            parse_catalog_reward_badge(&["还可获职5次数奖0".into()]),
            Some(5)
        );
        assert_eq!(
            parse_catalog_reward_badge(&["还可5次数奖".into()]),
            Some(5)
        );
    }

    #[test]
    fn reward_gate_requires_two_clear_then_two_identical_frames() {
        let mut gate = RewardNoticeGate::default();
        let n = RewardNotice {
            species_id: "500023".into(),
            species_name: "苗鸡".into(),
            remaining: 3,
        };
        assert!(gate.observe(Some(n.clone()), true).is_none());
        assert!(gate.observe(None, false).is_none());
        assert!(gate.observe(None, false).is_none());
        // Now ready: first frame
        assert!(gate.observe(Some(n.clone()), true).is_none());
        // Second identical frame confirms
        assert!(gate.observe(Some(n.clone()), true).is_some());
        // Duplicate third frame of same notice is ignored
        assert!(gate.observe(Some(n.clone()), true).is_none());
        // Continuous catching (星结连抓): remaining decreases 3 -> 2 without blank frames
        let n2 = RewardNotice { remaining: 2, ..n.clone() };
        assert!(gate.observe(Some(n2.clone()), true).is_none());
        assert!(gate.observe(Some(n2), true).is_some());
        // Continuous catching (星结连抓): immediately switching to another species
        let other = RewardNotice {
            species_id: "500024".into(),
            species_name: "菜鸡".into(),
            remaining: 4,
        };
        assert!(gate.observe(Some(other.clone()), true).is_none());
        assert!(gate.observe(Some(other), true).is_some());
        // Duplicate third frame does not re-fire
        assert!(gate.observe(Some(n), true).is_none());
    }

    #[test]
    fn reward_gate_observe_many_confirms_simultaneous_stacked_cards_and_sequential_drops() {
        let mut gate = RewardNoticeGate::default();
        let make = |id: &str, name: &str, rem: i32| RewardNotice {
            species_id: id.into(),
            species_name: name.into(),
            remaining: rem,
        };
        let a4 = make("500023", "苗鸡", 4);
        let b3 = make("500024", "菜鸡", 3);
        let a3 = make("500023", "苗鸡", 3);
        let c4 = make("500025", "布噜", 4);
        let d4 = make("500026", "绒兔", 4);

        // Cold start: requires 2 clear frames before confirming
        assert!(gate.observe_many(&[a4.clone(), b3.clone()], true).is_empty());
        assert!(gate.observe_many(&[], false).is_empty());
        assert!(gate.observe_many(&[], false).is_empty());

        // Simultaneous stacked cards A(rem=4) + B(rem=3): both confirm together on frame 2
        assert!(gate.observe_many(&[a4.clone(), b3.clone()], true).is_empty());
        let first_batch = gate.observe_many(&[a4.clone(), b3.clone()], true);
        assert_eq!(first_batch, vec![a4.clone(), b3.clone()]);

        // Next: A drops to rem=3 and C(rem=4) appears alongside still-visible B(rem=3)
        assert!(gate.observe_many(&[a3.clone(), b3.clone(), c4.clone()], true).is_empty());
        let second_batch = gate.observe_many(&[a3.clone(), b3.clone(), c4.clone()], true);
        assert_eq!(second_batch, vec![a3.clone(), c4.clone()]);

        // clear_pending() drops in-flight counts without resetting `ready` or already-confirmed minima
        assert!(gate.observe_many(&[d4.clone()], true).is_empty());
        gate.clear_pending();
        // After clear_pending, D needs 2 fresh frames (NOT 2 blank frames first!)
        assert!(gate.observe_many(&[d4.clone()], true).is_empty());
        assert_eq!(gate.observe_many(&[d4.clone()], true), vec![d4]);
        // Old B(rem=3) still does not re-fire without 2 blank frames
        assert!(gate.observe_many(&[b3.clone()], true).is_empty());
        assert!(gate.observe_many(&[b3], true).is_empty());
    }

    #[test]
    fn parse_field_reward_layout_accepts_optional_chipo_prefix() {
        let catalog = vec![ChipoSpecies {
            id: "500023".into(),
            name: "苗鸡".into(),
            number: "12".into(),
            reward_goal: 5,
            regions: vec![],
            spawn_regions: vec![],
            habitats: vec![],
            portrait: None,
        }];
        let nameplate = vec!["Lv.12 苗鸡".to_string()];

        let full = parse_field_reward_layout(&nameplate, "奇波星结进度:2/5", "+奖励", &catalog)
            .expect("full prefix should parse");
        assert_eq!(full.species_id, "500023");
        assert_eq!(full.remaining, 3);

        let short = parse_field_reward_layout(&nameplate, "星结进度:2/5", "+奖励", &catalog)
            .expect("short prefix without 奇波 should also parse");
        assert_eq!(short.species_id, "500023");
        assert_eq!(short.remaining, 3);
    }

    #[test]
    fn parse_field_reward_layout_handles_real_1080p_ocr_artifacts_and_strict_fuzzy_guard() {
        let make_sp = |id: &str, name: &str, num: &str| ChipoSpecies {
            id: id.into(),
            name: name.into(),
            number: num.into(),
            reward_goal: 5,
            regions: vec![],
            spawn_regions: vec![],
            habitats: vec![],
            portrait: None,
        };
        let catalog = vec![
            make_sp("500023", "苗鸡", "12"),
            make_sp("500101", "乐乐蛙", "41"),
            make_sp("500102", "雾粘蛙", "42"),
        ];

        // Real sample 1 (t=34.5s): leading comma + period + empty bonus over bright grass
        let s1 = parse_field_reward_layout(
            &["Lv.22 乐 乐 蛙".into()],
            "， 奇 波 星 结 进 度 。 3 / 5",
            "",
            &catalog,
        )
        .expect("real t=34.5s sample should parse");
        assert_eq!(s1.species_id, "500101");
        assert_eq!(s1.species_name, "乐乐蛙");
        assert_eq!(s1.remaining, 2);

        // Real sample 2 (t=69.0s): missing first char 雾 + leading 0 icon + empty bonus
        let s2 = parse_field_reward_layout(
            &["Lv.21 粘 蛙".into()],
            "0 奇 波 星 结 进 度 4 / 5",
            "",
            &catalog,
        )
        .expect("real t=69.0s sample should uniquely match 雾粘蛙");
        assert_eq!(s2.species_id, "500102");
        assert_eq!(s2.species_name, "雾粘蛙");
        assert_eq!(s2.remaining, 1);

        // Real sample 3 (t=88.0s): 雾 misread as 霉 + leading 0 icon + EXP diamond glued to +50
        let s3 = parse_field_reward_layout(
            &["Lv.21 霉 粘 蛙".into()],
            "0 奇 波 星 结 进 度 5 / 5",
            "EXP+50",
            &catalog,
        )
        .expect("real t=88.0s sample should uniquely match 雾粘蛙");
        assert_eq!(s3.species_id, "500102");
        assert_eq!(s3.species_name, "雾粘蛙");
        assert_eq!(s3.remaining, 0);

        // Guard 1: 2-char species names MUST NEVER fuzzy-match (猫鸡 != 苗鸡)
        assert!(
            parse_field_reward_layout(&["Lv.10 猫鸡".into()], "奇波星结进度:1/5", "+50", &catalog)
                .is_none()
        );

        // Guard 2: Ambiguous >=3-char fuzzy candidates MUST return None (never guess!)
        let ambiguous_catalog = vec![
            make_sp("500102", "雾粘蛙", "42"),
            make_sp("500103", "雨粘蛙", "43"),
        ];
        assert!(
            parse_field_reward_layout(
                &["Lv.21 粘 蛙".into()],
                "0 奇 波 星 结 进 度 4 / 5",
                "",
                &ambiguous_catalog,
            )
            .is_none()
        );
        assert!(
            parse_field_reward_layout(
                &["Lv.21 霉 粘 蛙".into()],
                "0 奇 波 星 结 进 度 5 / 5",
                "EXP+50",
                &ambiguous_catalog,
            )
            .is_none()
        );
    }

    #[test]
    #[ignore]
    fn replay_video_frames_from_env() {
        let dir = std::env::var("STARBOND_REPLAY_DIR")
            .expect("STARBOND_REPLAY_DIR must be set to a directory of 1920x1080 PNG frames");
        let catalog_path = std::env::var("STARBOND_CATALOG_PATH").unwrap_or_else(|_| {
            r"d:\蓝色星原地图辅助\release\星原探索地图-2.0-Windows-x64\assets-3217420\chipo\catalog.json"
                .to_string()
        });
        let catalog_json = std::fs::read_to_string(&catalog_path)
            .unwrap_or_else(|e| panic!("failed to read catalog at {catalog_path}: {e}"));
        let catalog: starbond_domain::ChipoCatalogFile = serde_json::from_str(&catalog_json)
            .unwrap_or_else(|e| panic!("failed to parse catalog JSON: {e}"));
        println!(
            "=== Replay Start: dir={dir}, catalog={} species ===",
            catalog.items.len()
        );

        let mut pngs: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("failed to read replay dir {dir}: {e}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            })
            .collect();
        pngs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        let mut gate = RewardNoticeGate::default();
        let mut all_confirmed: Vec<(String, RewardNotice)> = Vec::new();
        let started = std::time::Instant::now();

        for path in &pngs {
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("?")
                .to_string();
            let rgb = image::open(path)
                .unwrap_or_else(|e| panic!("failed to open {}: {e}", path.display()))
                .to_rgb8();
            let frame = read_field_reward_frame_opts(&rgb, &catalog.items, false);
            let confirmed = gate.observe_many(&frame.notices, frame.progress_text);
            if frame.progress_text
                || !frame.raw_card_hits.is_empty()
                || !frame.notices.is_empty()
                || !confirmed.is_empty()
            {
                println!(
                    "[{fname}] raw={:?} notices={:?} => CONFIRMED={:?}",
                    frame.raw_card_hits, frame.notices, confirmed
                );
            }
            for c in confirmed {
                all_confirmed.push((fname.clone(), c));
            }
        }

        let elapsed = started.elapsed();
        let avg_ms = if pngs.is_empty() {
            0.0
        } else {
            elapsed.as_secs_f64() * 1000.0 / pngs.len() as f64
        };
        println!(
            "=== Replay Summary: frames={} elapsed={:.2}s avg={:.1}ms/frame confirmed_count={} ===",
            pngs.len(),
            elapsed.as_secs_f64(),
            avg_ms,
            all_confirmed.len()
        );
        for (idx, (fname, ev)) in all_confirmed.iter().enumerate() {
            println!(
                "  #{}: [{}] {} ({}) remaining={}",
                idx + 1,
                fname,
                ev.species_name,
                ev.species_id,
                ev.remaining
            );
        }
    }
}
