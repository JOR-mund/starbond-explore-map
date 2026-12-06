use anyhow::Result;
use image::{RgbImage, imageops};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use starbond_domain::{ChipoSpecies, REWARD_GOAL, StarbondStatus};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub mod scale_profile;
pub use scale_profile::OcrScaleProfile;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUid {
    pub uid: String,
    pub hash: String,
}

#[derive(Debug, Clone, Default)]
pub struct FieldRewardFrame {
    pub account_screen: bool,
    pub progress_text: bool,
    pub notice: Option<RewardNotice>,
    pub notices: Vec<RewardNotice>,
    pub raw_card_hits: Vec<String>,
    pub account_hash: Option<String>,
    pub account_uid: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RewardStripSignature {
    pub width: u32,
    pub height: u32,
    pub samples: Vec<u8>,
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

const MAX_OCR_BGRA_BYTES: usize = 64 * 1024 * 1024;

#[inline]
fn checked_ocr_bgra_len(w: u32, h: u32) -> Option<usize> {
    (w as usize)
        .checked_mul(h as usize)
        .and_then(|n| n.checked_mul(4))
        .filter(|&n| n <= MAX_OCR_BGRA_BYTES)
}

#[cfg(windows)]
mod winrt_ocr {
    use super::*;
    use std::cell::RefCell;
    use std::time::{Duration, Instant};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;

    const ENGINE_RETRY_BACKOFF: Duration = Duration::from_secs(60);

    enum EngineCacheState {
        Uninitialized,
        Ready(OcrEngine),
        UnavailableSince(Instant),
    }

    thread_local! {
        static CACHED_ENGINE: RefCell<EngineCacheState> =
            const { RefCell::new(EngineCacheState::Uninitialized) };
    }

    fn get_or_create_engine() -> Result<OcrEngine> {
        CACHED_ENGINE.with(|cell| {
            match &*cell.borrow() {
                EngineCacheState::Ready(eng) => return Ok(eng.clone()),
                EngineCacheState::UnavailableSince(since)
                    if since.elapsed() < ENGINE_RETRY_BACKOFF =>
                {
                    return Err(anyhow::anyhow!("简体中文 Windows OCR 组件未安装。"));
                }
                _ => {}
            }
            let created = Language::CreateLanguage(&windows::core::HSTRING::from("zh-Hans"))
                .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang));
            match created {
                Ok(engine) => {
                    *cell.borrow_mut() = EngineCacheState::Ready(engine.clone());
                    Ok(engine)
                }
                Err(_) => {
                    *cell.borrow_mut() = EngineCacheState::UnavailableSince(Instant::now());
                    Err(anyhow::anyhow!("简体中文 Windows OCR 组件未安装。"))
                }
            }
        })
    }

    fn checked_dims_and_bgra_len(img: &RgbImage) -> Result<Option<(i32, i32, usize)>> {
        let uw = img.width();
        let uh = img.height();
        if uw == 0 || uh == 0 {
            return Ok(None);
        }
        let w = i32::try_from(uw).map_err(|_| anyhow::anyhow!("OCR 图像宽度超出范围: {uw}"))?;
        let h = i32::try_from(uh).map_err(|_| anyhow::anyhow!("OCR 图像高度超出范围: {uh}"))?;
        let bgra_len = checked_ocr_bgra_len(uw, uh)
            .ok_or_else(|| anyhow::anyhow!("OCR 图像缓冲尺寸过大或溢出: {uw}x{uh}"))?;
        Ok(Some((w, h, bgra_len)))
    }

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
        // Zero-PNG-encode direct BGRA8 buffer -> SoftwareBitmap
        let Some((w, h, bgra_len)) = checked_dims_and_bgra_len(img)? else {
            return Ok(vec![]);
        };
        let engine = get_or_create_engine()?;
        let mut bgra = Vec::with_capacity(bgra_len);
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
        let Some((w, h, bgra_len)) = checked_dims_and_bgra_len(img)? else {
            return Ok(vec![]);
        };
        let engine = get_or_create_engine()?;
        let mut bgra = Vec::with_capacity(bgra_len);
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

fn normalize_uid_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{3000}' => out.push(' '),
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

pub fn parse_uid_info(lines: &[String]) -> Option<ParsedUid> {
    static RE: OnceLock<Regex> = OnceLock::new();
    // Preserve internal whitespace inside digit runs so dropped-digit OCR lines like
    // "UID ： 14141783 84" or "UID ： 14141 83984" are rejected instead of concatenated
    // into a bogus 10-digit UID.
    let re = RE.get_or_init(|| {
        Regex::new(r"(?i)^[\[《引\s]*U[I1|]D\s*[:：]?\s*([0-9]{10,12})\s*$").unwrap()
    });
    let joined = lines
        .iter()
        .map(|s| normalize_uid_line(s))
        .collect::<Vec<_>>()
        .join(" ");
    let caps = re.captures(joined.trim())?;
    let uid = caps[1].to_string();
    let mut hasher = Sha256::new();
    hasher.update(uid.as_bytes());
    let hash: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect();
    Some(ParsedUid { uid, hash })
}

pub fn parse_uid_hash(lines: &[String]) -> Option<String> {
    parse_uid_info(lines).map(|u| u.hash)
}

pub fn uid_edit_distance(a: &str, b: &str) -> usize {
    char_edit_distance(a, b)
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
    _bonus: &str,
    catalog: &[ChipoSpecies],
) -> Option<RewardNotice> {
    static RE_PROG: OnceLock<Regex> = OnceLock::new();
    static RE_NAME: OnceLock<Regex> = OnceLock::new();
    let re_prog = RE_PROG.get_or_init(|| {
        Regex::new(r"(?:奇波)?星结进度[^0-9/]{0,4}(?P<used>[1-9][0-9]?)/(?P<total>[1-9][0-9]?)")
            .unwrap()
    });
    let re_name = RE_NAME.get_or_init(|| {
        Regex::new(r"(?i)Lv[.:·]?[0-9]{1,3}(?P<name>\p{Han}+)").unwrap()
    });

    let prog_c = compact(progress);
    let prog_caps = re_prog.captures(&prog_c)?;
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

    // Stage 2: Globally unique edit-distance-<=1 fallback across ALL species (including 2-char
    // species so e.g. "库库一" sees both #187 库库 and #188 库库尔 and rejects ambiguity),
    // adopting a sole hit ONLY when its canonical name has >= 3 chars.
    if name.chars().count() >= 2 {
        let fuzzy: Vec<(&ChipoSpecies, usize)> = catalog
            .iter()
            .filter_map(|s| {
                if s.reward_goal != total {
                    return None;
                }
                let sc = compact(&s.name);
                if char_edit_distance(name, &sc) <= 1 {
                    Some((s, sc.chars().count()))
                } else {
                    None
                }
            })
            .take(2)
            .collect();
        if fuzzy.len() == 1 && fuzzy[0].1 >= 3 {
            return Some(RewardNotice {
                species_id: fuzzy[0].0.id.clone(),
                species_name: fuzzy[0].0.name.clone(),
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
    if w == 0
        || h == 0
        || x.checked_add(w).is_none_or(|r| r > game.width())
        || y.checked_add(h).is_none_or(|b| b > game.height())
    {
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
        let (Some(sw), Some(sh)) = (w.checked_mul(scale), h.checked_mul(scale)) else {
            return Ok(vec![]);
        };
        if checked_ocr_bgra_len(sw, sh).is_none() {
            return Ok(vec![]);
        }
        imageops::resize(&crop, sw, sh, imageops::FilterType::CatmullRom)
    } else {
        crop
    };
    if pad_white {
        // Match legacy ScreenText.cs ReadRegions: 12px white border prevents edge clipping on light-bg / masked crops
        const PAD: u32 = 12;
        let (Some(pw), Some(ph)) = (
            scaled.width().checked_add(PAD * 2),
            scaled.height().checked_add(PAD * 2),
        ) else {
            return Ok(vec![]);
        };
        if checked_ocr_bgra_len(pw, ph).is_none() {
            return Ok(vec![]);
        }
        let mut padded = RgbImage::from_pixel(pw, ph, image::Rgb([255, 255, 255]));
        imageops::overlay(&mut padded, &scaled, PAD as i64, PAD as i64);
        recognize_rgb(&padded)
    } else {
        recognize_rgb(&scaled)
    }
}

fn read_region_rational(
    game: &RgbImage,
    rect: [u32; 4],
    num: u32,
    den: u32,
    mask: Option<fn(u8, u8, u8) -> bool>,
) -> Result<Vec<String>> {
    if den <= 1 {
        return read_region(game, rect, num, mask);
    }
    let [x, y, w, h] = rect;
    if w == 0
        || h == 0
        || x.checked_add(w).is_none_or(|r| r > game.width())
        || y.checked_add(h).is_none_or(|b| b > game.height())
    {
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
    let (tw, th) = scale_profile::target_scaled_dims(w, h, num, den);
    let scaled = if tw != w || th != h {
        if checked_ocr_bgra_len(tw, th).is_none() {
            return Ok(vec![]);
        }
        imageops::resize(&crop, tw, th, imageops::FilterType::CatmullRom)
    } else {
        crop
    };
    if mask.is_some() {
        const PAD: u32 = 12;
        let (Some(pw), Some(ph)) = (
            scaled.width().checked_add(PAD * 2),
            scaled.height().checked_add(PAD * 2),
        ) else {
            return Ok(vec![]);
        };
        if checked_ocr_bgra_len(pw, ph).is_none() {
            return Ok(vec![]);
        }
        let mut padded = RgbImage::from_pixel(pw, ph, image::Rgb([255, 255, 255]));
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
    if w == 0
        || h == 0
        || x.checked_add(w).is_none_or(|r| r > game.width())
        || y.checked_add(h).is_none_or(|b| b > game.height())
    {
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
        let (Some(sw), Some(sh)) = (w.checked_mul(scale_eff), h.checked_mul(scale_eff)) else {
            return Ok(vec![]);
        };
        if checked_ocr_bgra_len(sw, sh).is_none() {
            return Ok(vec![]);
        }
        imageops::resize(&crop, sw, sh, imageops::FilterType::CatmullRom)
    } else {
        crop
    };
    let raw_boxes = if pad_white {
        const PAD: u32 = 12;
        let (Some(pw), Some(ph)) = (
            scaled.width().checked_add(PAD * 2),
            scaled.height().checked_add(PAD * 2),
        ) else {
            return Ok(vec![]);
        };
        if checked_ocr_bgra_len(pw, ph).is_none() {
            return Ok(vec![]);
        }
        let mut padded = RgbImage::from_pixel(pw, ph, image::Rgb([255, 255, 255]));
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

/// Read the bottom-left HUD `UID:...` with a tightened crop that avoids the `Tab`/`X`
/// button edges above it, requiring dual-scale OCR agreement (`scale_a == scale_b`, i.e.
/// `3x == 4x` on <=1080p, `2x == 3x` on 2K/L-dock, `1.5x == 2x` on 4K) so single-digit
/// `3`↔`5` scaling hallucinations are discarded before reaching account logic.
pub fn read_hud_uid(game: &RgbImage) -> Option<ParsedUid> {
    read_hud_uid_in_rect(game, 0, 0, game.width(), game.height())
}

fn read_hud_uid_in_rect(full: &RgbImage, rx: u32, ry: u32, rw: u32, rh: u32) -> Option<ParsedUid> {
    let rect = scale_rect_1080p_in_rect(rx, ry, rw, rh, [125, 1054, 210, 26]);
    let prof = OcrScaleProfile::for_frame_size(rw, rh);
    let p_a = read_region_rational(full, rect, prof.uid_scale_a_num, prof.uid_scale_a_den, None)
        .ok()
        .and_then(|l| parse_uid_info(&l))?;
    let p_b = read_region_rational(full, rect, prof.uid_scale_b_num, prof.uid_scale_b_den, None)
        .ok()
        .and_then(|l| parse_uid_info(&l))?;
    if p_a.uid == p_b.uid {
        Some(p_a)
    } else {
        None
    }
}

pub fn read_hud_uid_hash(game: &RgbImage) -> Option<String> {
    read_hud_uid(game).map(|u| u.hash)
}

fn clamp_client_rect(
    full: &RgbImage,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> Option<(u32, u32, u32, u32)> {
    let fw = full.width();
    let fh = full.height();
    if rw == 0 || rh == 0 || rx >= fw || ry >= fh {
        return None;
    }
    let cw = rw.min(fw - rx);
    let ch = rh.min(fh - ry);
    if cw == 0 || ch == 0 {
        None
    } else {
        Some((rx, ry, cw, ch))
    }
}

fn scale_rect_1080p_in_rect(rx: u32, ry: u32, rw: u32, rh: u32, r: [u32; 4]) -> [u32; 4] {
    let gw = rw as u64;
    let gh = rh as u64;
    let x0 = (gw * r[0] as u64 / 1920).min(gw) as u32;
    let y0 = (gh * r[1] as u64 / 1080).min(gh) as u32;
    let x1 = (((gw * (r[0] as u64 + r[2] as u64)) as f64 / 1920.0).ceil() as u64).min(gw) as u32;
    let y1 = (((gh * (r[1] as u64 + r[3] as u64)) as f64 / 1080.0).ceil() as u64).min(gh) as u32;
    [
        rx.saturating_add(x0),
        ry.saturating_add(y0),
        x1.saturating_sub(x0),
        y1.saturating_sub(y0),
    ]
}

/// Compute a compact 16x40 (640-byte) downsampled luma signature over the left field-reward
/// notification strip (`[50, 320, 230, 680]` scaled to client rect `(rx, ry, rw, rh)`).
/// Runs in < 0.01ms with zero full-frame copying so static frames skip WinRT OCR cleanly.
pub fn compute_reward_strip_signature_in_rect(
    full: &RgbImage,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
) -> RewardStripSignature {
    const COLS: usize = 16;
    const ROWS: usize = 40;
    let Some((cx, cy, cw, ch)) = clamp_client_rect(full, rx, ry, rw, rh) else {
        return RewardStripSignature::default();
    };
    let [sx, sy, sw, sh] = scale_rect_1080p_in_rect(cx, cy, cw, ch, [50, 320, 230, 680]);
    if sw == 0
        || sh == 0
        || sx.checked_add(sw).is_none_or(|r| r > full.width())
        || sy.checked_add(sh).is_none_or(|b| b > full.height())
    {
        return RewardStripSignature::default();
    }
    let full_w = full.width() as usize;
    let raw = full.as_raw();
    let mut samples = Vec::with_capacity(COLS * ROWS);
    for row in 0..ROWS {
        let py = sy
            + (((row as u64 * 2 + 1) * sh as u64) / (2 * ROWS as u64)).min((sh - 1) as u64) as u32;
        let row_off = py as usize * full_w;
        for col in 0..COLS {
            let px = sx
                + (((col as u64 * 2 + 1) * sw as u64) / (2 * COLS as u64)).min((sw - 1) as u64)
                    as u32;
            let idx = (row_off + px as usize) * 3;
            let r = raw[idx] as u32;
            let g = raw[idx + 1] as u32;
            let b = raw[idx + 2] as u32;
            let lum = ((77 * r + 150 * g + 29 * b + 128) >> 8) as u8;
            samples.push(lum);
        }
    }
    RewardStripSignature {
        width: cw,
        height: ch,
        samples,
    }
}

/// Returns `true` only when two reward-strip signatures have matching dimensions and negligible
/// pixel delta (mean abs diff < 2.0 AND < 1.2% of samples shifted by >= 14 luma units), so any
/// reward card sliding into even ~1.5% of the strip immediately triggers OCR.
pub fn reward_strip_visually_unchanged(
    prev: &RewardStripSignature,
    curr: &RewardStripSignature,
) -> bool {
    if prev.width == 0
        || prev.height == 0
        || prev.width != curr.width
        || prev.height != curr.height
        || prev.samples.is_empty()
        || prev.samples.len() != curr.samples.len()
    {
        return false;
    }
    let n = prev.samples.len();
    let mut diff_sum: u64 = 0;
    let mut changed_cnt: usize = 0;
    for (&a, &b) in prev.samples.iter().zip(curr.samples.iter()) {
        let d = a.abs_diff(b);
        diff_sum += d as u64;
        if d >= 14 {
            changed_cnt += 1;
        }
    }
    let mean_abs_diff = diff_sum as f64 / n as f64;
    let changed_frac = changed_cnt as f64 / n as f64;
    mean_abs_diff < 2.0 && changed_frac < 0.012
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

#[allow(clippy::too_many_arguments)]
fn parse_card_at_center_y_in_rect(
    full: &RgbImage,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
    catalog: &[ChipoSpecies],
    cy: f64,
    prof: OcrScaleProfile,
) -> (Option<RewardNotice>, String) {
    let clamp_y = |top: f64, h: u32| -> u32 {
        top.round().clamp(0.0, 1080u32.saturating_sub(h) as f64) as u32
    };
    let prog_rect = scale_rect_1080p_in_rect(rx, ry, rw, rh, [62, clamp_y(cy - 28.0, 56), 194, 56]);
    let bonus_rect =
        scale_rect_1080p_in_rect(rx, ry, rw, rh, [312, clamp_y(cy - 29.0, 58), 126, 58]);
    let tight_name_rect =
        scale_rect_1080p_in_rect(rx, ry, rw, rh, [191, clamp_y(cy - 94.0, 58), 170, 58]);
    let wide_name_rect =
        scale_rect_1080p_in_rect(rx, ry, rw, rh, [184, clamp_y(cy - 96.0, 62), 234, 62]);
    let retry_rect =
        scale_rect_1080p_in_rect(rx, ry, rw, rh, [174, clamp_y(cy - 102.0, 70), 246, 70]);

    let prog_lines = read_region(full, prog_rect, prof.prog_scale, None).unwrap_or_default();
    let mut progress: String = prog_lines.iter().map(|l| compact(l)).collect();
    if !progress.contains('/') {
        let retry_prog: String = read_region(full, prog_rect, prof.prog_alt_scale, None)
            .unwrap_or_default()
            .iter()
            .map(|l| compact(l))
            .collect();
        if retry_prog.contains("星结") || retry_prog.contains('/') {
            progress = retry_prog;
        }
    }
    // Single fast white-text OCR pass on bonus_rect for diagnostics (optional, never blocks valid catches)
    let bonus: String = read_region(full, bonus_rect, prof.bonus_scale, Some(white_text))
        .unwrap_or_default()
        .iter()
        .map(|l| compact(l))
        .collect();

    let try_name = |rect: [u32; 4], sc: u32, mask: Option<fn(u8, u8, u8) -> bool>| {
        read_region(full, rect, sc, mask)
            .ok()
            .and_then(|n| parse_field_reward_layout(&n, &progress, &bonus, catalog))
    };

    let notice = try_name(tight_name_rect, prof.name_scale, Some(field_nameplate_ink_soft))
        .or_else(|| try_name(tight_name_rect, prof.name_scale, None))
        .or_else(|| try_name(tight_name_rect, prof.name_alt_scale, Some(field_nameplate_ink)))
        .or_else(|| try_name(wide_name_rect, prof.name_scale, Some(field_nameplate_ink_soft)))
        .or_else(|| try_name(retry_rect, prof.name_scale, None));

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
    read_field_reward_frame_in_rect(
        game,
        0,
        0,
        game.width(),
        game.height(),
        catalog,
        check_uid,
        true,
    )
}

/// Zero-copy subrect entry point for live field-reward + HUD UID OCR directly over a full-window
/// capture `full` restricted to client rect `(rx, ry, rw, rh)`. Only crops the small needed ROIs
/// without ever cloning the full client `RgbImage`.
#[allow(clippy::too_many_arguments)]
pub fn read_field_reward_frame_in_rect(
    full: &RgbImage,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
    species: &[ChipoSpecies],
    read_uid: bool,
    scan_rewards: bool,
) -> FieldRewardFrame {
    if !scan_rewards && !read_uid {
        return FieldRewardFrame::default();
    }
    let Some((cx, cy_off, cw, ch)) = clamp_client_rect(full, rx, ry, rw, rh) else {
        return FieldRewardFrame::default();
    };
    let prof = OcrScaleProfile::for_frame_size(cw, ch);
    let parsed_uid = if read_uid {
        read_hud_uid_in_rect(full, cx, cy_off, cw, ch)
    } else {
        None
    };
    let account_hash = parsed_uid.as_ref().map(|u| u.hash.clone());
    let account_uid = parsed_uid.map(|u| u.uid);

    if !scan_rewards {
        return FieldRewardFrame {
            account_hash,
            account_uid,
            ..FieldRewardFrame::default()
        };
    }

    // Scan the entire left notification strip to locate all stacked starbond cards simultaneously.
    let strip_rect = scale_rect_1080p_in_rect(cx, cy_off, cw, ch, [50, 320, 230, 680]);
    let strip_boxes =
        read_region_boxes(full, strip_rect, prof.strip_scale, None).unwrap_or_default();
    let y_to_1080 = 1080.0 / (ch.max(1) as f64);
    let raw_centers: Vec<f64> = strip_boxes
        .iter()
        .filter_map(|line| {
            let c = compact(&line.text);
            if c.contains("星结进度") || (c.contains("星结") && c.contains('/')) {
                Some((line.y - cy_off as f64 + line.height * 0.5) * y_to_1080)
            } else {
                None
            }
        })
        .collect();
    let mut centers = cluster_card_centers(raw_centers, 28.0);

    // Lightweight Slot 1 fallback in case strip scan missed a faint card
    if centers.is_empty() {
        let fallback_prog: String = read_region(
            full,
            scale_rect_1080p_in_rect(cx, cy_off, cw, ch, [64, 618, 184, 52]),
            prof.prog_scale,
            None,
        )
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
            account_uid,
        };
    }

    let mut notices: Vec<RewardNotice> = Vec::with_capacity(centers.len());
    let mut raw_card_hits: Vec<String> = Vec::with_capacity(centers.len());
    for cy in centers {
        let (parsed, summary) =
            parse_card_at_center_y_in_rect(full, cx, cy_off, cw, ch, species, cy, prof);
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
        account_uid,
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

const CATALOG_DIGIT_W: usize = 11;
const CATALOG_DIGIT_H: usize = 15;

/// Blue-channel white-on-gold ink templates (11x15, values 0..=255) for digits `1..=5`
/// in the Starbond Catalog detail golden reward pill (`还可获取[1-5]次数奖励`) at 1920x1080.
/// WinRT zh-Hans OCR systematically confuses this game font's flat-topped `3` with `5` on
/// low-contrast white-on-gold text; ZNCC on the high-contrast blue channel separates all 5
/// digits with >0.95 correlation and >0.18 margin even down to 720p captures.
const CATALOG_DIGIT_TEMPLATES: [[u8; CATALOG_DIGIT_W * CATALOG_DIGIT_H]; 5] = [
    // Digit 1
    [
          0,   0,   0,   0,  26,  48,  11,   0,   0,   0,   0,
          0,   0,   0,  26, 111, 153,  96,  26,   0,   0,   0,
          0,  31, 108, 201, 255, 255, 176,  94,  28,   0,   0,
          0,  60, 162, 204, 235, 255, 193, 108,  40,   0,   0,
          0,  34, 108, 111, 139, 232, 184, 113,  45,   0,   0,
          0,   0,   0,   0,  54, 173, 181, 133,  57,   0,   0,
          0,   0,   0,   0,  48, 176, 181, 136,  62,   0,   0,
          0,   0,   0,   0,  54, 181, 173, 122,  54,   0,   0,
          0,   0,   0,   0,  57, 184, 162, 105,  40,   0,   0,
          0,   0,   0,   0,  62, 187, 170, 116,  48,   0,   0,
          0,   0,   0,   0,  68, 196, 176, 116,  45,   0,   0,
          0,   0,   0,   0,  77, 207, 179, 116,  45,   0,   0,
          0,   0,   0,   6,  82, 210, 173, 113,  51,   0,   0,
          0,   0,   0,   0,  43, 145, 145,  99,  37,   0,   0,
          0,   0,   0,   0,   3,  45,  65,  60,  34,   0,   0,
    ],
    // Digit 2
    [
          0,   0,   0,  28,  82, 113,  94,   3,   0,   0,   0,
          0,  20,  88, 133, 176, 187, 153,  60,   9,   0,   0,
         11, 130, 238, 221, 181, 167, 198, 210, 153,  60,   0,
         26, 142, 232, 156,  88,  85, 164, 232, 193,  82,   6,
         11,  77, 119,  48,   0,   6, 105, 221, 207,  85,   0,
          0,   0,   0,   0,   0,   0,  60, 227, 224,  85,   0,
          0,   0,   0,   0,   0,   0, 102, 227, 210,  82,   0,
          0,   0,   0,   0,  28, 113, 173, 150,  96,  31,   0,
          0,   0,   0,  17, 139, 232, 207,  43,   0,   0,   0,
          0,   0,   3,  85, 187, 210, 108,   3,   0,   0,   0,
          0,  31, 162, 213, 187, 133,  77,   9,   0,   0,   0,
          0, 128, 255, 255, 198, 119, 122,  74,  43,  26,   0,
         51, 184, 255, 255, 230, 207, 218, 181, 125,  62,   0,
         85, 162, 190, 176, 170, 176, 184, 156, 108,  51,   0,
         45,  77,  74,  71,  85,  99,  96,  65,  37,  17,   0,
    ],
    // Digit 3
    [
          0,  11,  51,  45,  62,  74,  74,  57,  28,   0,   0,
         20, 102, 150, 147, 159, 170, 167, 156,  96,  14,   0,
         48, 147, 215, 213, 232, 252, 255, 230, 150,  54,   0,
          0,  62, 119,  99, 170, 252, 255, 201, 116,  48,   0,
          0,   0,  20,  26, 136, 232, 230, 111,  43,  23,   0,
          0,   0,   6,  94, 198, 227, 133,  11,   0,   3,   0,
          0,   6,  94, 170, 224, 244, 207,  71,   0,   0,   0,
          0,   0,  79, 142, 167, 184, 207, 164,  91,  14,   0,
          0,   0,   0,  48,  62,  82, 136, 230, 210,  88,   0,
          0,   0,   0,   0,   6,  17,  57, 196, 224, 125,   0,
          0,  11,  57,  26,  17,  20,  48, 207, 255, 167,   0,
         14,  99, 156,  91,  62,  62,  96, 244, 255, 184,   0,
         45, 142, 204, 150, 116, 125, 181, 255, 255, 147,   0,
          0,  57, 164, 176, 193, 204, 196, 145,  77,  11,   0,
          0,   0,  82,  99, 139, 159, 130,  34,   0,   0,   0,
    ],
    // Digit 4
    [
          0,   0,   0,   0,  23,  82,  79,  34,   0,   0,   0,
          0,   0,   0,   0,  79, 173, 176,  96,  31,   0,   0,
          0,   0,   0,  57, 170, 255, 252, 139,  65,  34,   0,
          0,   0,  20, 116, 181, 232, 255, 159,  77,  34,   0,
          0,   0,  82, 176, 159, 164, 252, 162,  79,  26,   0,
          0,  11, 196, 230, 133, 102, 221, 153,  85,  28,   0,
          0,  71, 255, 204, 105,  96, 221, 150,  79,  28,   0,
          0, 130, 247, 136,  62,  88, 221, 147,  74,  20,   0,
         82, 170, 201,  94,  45,  94, 215, 156,  85,  28,   0,
        125, 190, 201, 176, 139, 147, 218, 179, 139,  91,   0,
        130, 187, 218, 215, 210, 213, 224, 241, 224, 153,   0,
         88, 133, 179, 176, 193, 215, 238, 255, 247, 164,   3,
          0,  26,  57,  54,  65, 130, 247, 201, 156, 108,   0,
          0,   0,   0,   0,   0,  65, 156, 125,  77,  34,   0,
          0,   0,   0,   0,   0,   6,  43,  43,  23,   0,   0,
    ],
    // Digit 5
    [
          0,   9,  57,  57,  43,  43,  57,  34,   6,   0,   0,
          0,  77, 156, 153, 145, 136, 133, 119,  60,   0,   0,
         23, 150, 255, 235, 196, 167, 162, 156,  88,   0,   0,
         31, 164, 255, 181, 102,  60,  65,  68,  37,   0,   0,
         40, 164, 244, 122,  40,   3,   6,   0,   0,   0,   0,
         60, 179, 241, 130,  88,  77,  62,  11,   0,  11,   0,
         60, 179, 255, 218, 201, 201, 193, 105,  37,   0,   0,
         54, 167, 255, 227, 187, 173, 204, 190, 128,  40,   0,
         31, 125, 198, 170,  88,  54, 122, 232, 227, 113,   0,
          0,  20,  91,  94,  48,  17,  45, 201, 247, 156,   0,
          0,  51, 108,  79,  37,   9,  34, 210, 255, 170,   0,
         62, 136, 179, 113,  57,  40,  82, 244, 255, 167,   3,
        111, 201, 235, 173, 111, 102, 170, 255, 252, 139,   0,
          3, 108, 204, 187, 184, 187, 179, 128,  68,  20,   0,
          0,  20, 105, 116, 139, 139, 102,  14,   0,   0,   0,
    ],
];

fn catalog_badge_blue_ink(r: u8, g: u8, b: u8) -> f32 {
    if r < 185 || g < 160 {
        return 0.0;
    }
    ((b as f32 - 140.0) / 90.0).clamp(0.0, 1.0)
}

fn zncc_u8_template(patch: &[f32; CATALOG_DIGIT_W * CATALOG_DIGIT_H], tpl: &[u8; CATALOG_DIGIT_W * CATALOG_DIGIT_H]) -> f32 {
    const N: usize = CATALOG_DIGIT_W * CATALOG_DIGIT_H;
    let nf = N as f32;
    let ma: f32 = patch.iter().sum::<f32>() / nf;
    let mb: f32 = tpl.iter().map(|&v| v as f32).sum::<f32>() / nf;
    let mut num = 0.0f32;
    let mut da = 0.0f32;
    let mut db = 0.0f32;
    for i in 0..N {
        let xa = patch[i] - ma;
        let xb = tpl[i] as f32 - mb;
        num += xa * xb;
        da += xa * xa;
        db += xb * xb;
    }
    let denom = (da * db).sqrt();
    if denom < 1e-5 { 0.0 } else { num / denom }
}

/// Classify the remaining-count digit (`1..=5`) inside the 1920x1080 catalog golden reward badge
/// using translation-tolerant blue-channel ZNCC. Returns `(digit, best_score, margin)`.
pub fn classify_catalog_badge_digit(game: &RgbImage) -> Option<(i32, f32, f32)> {
    if !has_catalog_reward_badge(game) || game.width() < 1710 || game.height() < 778 {
        return None;
    }
    let mut best_scores = [-1.0f32; 5];
    let mut patch = [0.0f32; CATALOG_DIGIT_W * CATALOG_DIGIT_H];
    for y0 in 751u32..=759u32 {
        for x0 in 1679u32..=1691u32 {
            for dy in 0..CATALOG_DIGIT_H {
                for dx in 0..CATALOG_DIGIT_W {
                    let p = game.get_pixel(x0 + dx as u32, y0 + dy as u32);
                    patch[dy * CATALOG_DIGIT_W + dx] = catalog_badge_blue_ink(p[0], p[1], p[2]);
                }
            }
            for (d, tpl) in CATALOG_DIGIT_TEMPLATES.iter().enumerate() {
                let sc = zncc_u8_template(&patch, tpl);
                if sc > best_scores[d] {
                    best_scores[d] = sc;
                }
            }
        }
    }
    let mut best_idx = 0usize;
    let mut best = f32::NEG_INFINITY;
    let mut second = f32::NEG_INFINITY;
    for (idx, &sc) in best_scores.iter().enumerate() {
        if sc > best {
            second = best;
            best = sc;
            best_idx = idx;
        } else if sc > second {
            second = sc;
        }
    }
    if best <= 0.0 {
        None
    } else {
        Some(((best_idx + 1) as i32, best, best - second))
    }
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

fn catalog_title_number_decision(lines: &[String], expected_number: &str) -> Option<bool> {
    let nums: HashSet<String> = lines
        .iter()
        .filter_map(|l| parse_catalog_number(l))
        .collect();
    if nums.is_empty() {
        None
    } else if nums.len() == 1 && nums.contains(expected_number) {
        Some(true)
    } else {
        // Any parsed number that disagrees with expected_number is a strict reject!
        Some(false)
    }
}

fn catalog_title_exact_name_matches(lines: &[String], species_name: &str) -> bool {
    static RE_PREFIX: OnceLock<Regex> = OnceLock::new();
    let re = RE_PREFIX.get_or_init(|| {
        Regex::new(
            r"^(?i)[|¦.·:：,，、。;；\-_《〈「」]*(?:[N丶乁](?:[O0]|\(\))[.,:·。、，．：]*[0-9A-Za-z|!?_\-.,:·。、，．：]*)?",
        )
        .unwrap()
    });
    let name = compact(species_name);
    if name.is_empty() {
        return false;
    }
    lines.iter().any(|l| {
        let c = compact(l);
        let stripped = re.replace(&c, "");
        let trimmed = stripped.trim_matches(
            &[
                '。', '.', '，', ',', '；', ';', '：', ':', '·', '、', '|', '¦', '《', '》', '〈',
                '〉', '「', '」',
            ][..],
        );
        trimmed == name
    })
}

/// Pure title match decision for a single OCR crop of a catalog detail header.
/// - If any OCR line parses a catalog number: returns `Some(true)` iff all parsed numbers
///   match `species.number`, or `Some(false)` (strict reject — never falls through to name!).
/// - Only when NO catalog number was parsed, allows exact name match after stripping leading
///   `NO.xxx` / punctuation (never `.contains()` or `.ends_with()`).
pub fn catalog_title_decision(lines: &[String], species: &ChipoSpecies) -> Option<bool> {
    if let Some(decision) = catalog_title_number_decision(lines, &species.number) {
        return Some(decision);
    }
    if catalog_title_exact_name_matches(lines, &species.name) {
        return Some(true);
    }
    None
}

fn has_catalog_detail_title(game: &RgbImage, species: &ChipoSpecies) -> bool {
    let number = &species.number;
    if let Ok(title) = read_region_padded(game, [86, 227, 194, 50], 3, None) {
        if let Some(decision) = catalog_title_number_decision(&title, number) {
            return decision;
        }
    }
    if let Ok(title) = read_region(game, [86, 227, 194, 50], 3, None) {
        if let Some(decision) = catalog_title_number_decision(&title, number) {
            return decision;
        }
    }
    let full = read_region_padded(game, [85, 220, 280, 61], 4, None).unwrap_or_default();
    if let Some(decision) = catalog_title_number_decision(&full, number) {
        return decision;
    }
    // Multi-crop 4x ink-masked number fallback (handles rare Hanzi like 鸮 and bright backgrounds)
    // Run before exact-name fallback so any conflicting number detected here strictly rejects.
    for rect in [
        [86, 227, 194, 50],
        [93, 228, 104, 46],
        [90, 226, 91, 45],
        [89, 224, 113, 48],
        [85, 220, 280, 61],
    ] {
        if let Ok(lines) = read_region_padded(game, rect, 4, Some(catalog_number_ink)) {
            if let Some(decision) = catalog_title_number_decision(&lines, number) {
                return decision;
            }
        }
    }
    // Only when NO crop parsed any conflicting number, allow exact-name fallback on `full`
    catalog_title_decision(&full, species) == Some(true)
}

fn read_catalog_remaining_ocr(game: &RgbImage, has_badge: bool) -> Option<i32> {
    let count_lines = read_region(game, [1587, 744, 192, 35], 3, None).unwrap_or_default();
    let mut rem = parse_catalog_remaining(&count_lines);
    if rem.is_none() {
        let text_lines = read_region(game, [1608, 745, 165, 32], 3, None).unwrap_or_default();
        rem = parse_catalog_remaining(&text_lines);
        if rem.is_none() && has_badge {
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
    rem
}

pub fn read_catalog_detail_reward(game: &RgbImage, species: &ChipoSpecies) -> Option<(StarbondStatus, Option<i32>)> {
    if !is_catalog_info_tab_selected(game) {
        return None;
    }
    if !has_catalog_detail_title(game, species) {
        return None;
    }

    let has_badge = has_catalog_reward_badge(game);
    if has_badge {
        if let Some((zncc_digit, score, margin)) = classify_catalog_badge_digit(game) {
            if zncc_digit <= species.reward_goal && score >= 0.84 && margin >= 0.14 {
                return Some((StarbondStatus::Remaining, Some(zncc_digit)));
            }
            if let Some(ocr_rem) = read_catalog_remaining_ocr(game, true) {
                let final_rem = if ocr_rem > 0
                    && zncc_digit <= species.reward_goal
                    && score >= 0.78
                    && margin >= 0.10
                {
                    zncc_digit
                } else {
                    ocr_rem
                };
                let status = if final_rem == 0 {
                    StarbondStatus::Completed
                } else {
                    StarbondStatus::Remaining
                };
                return Some((status, Some(final_rem)));
            }
        }
    }

    let rem = read_catalog_remaining_ocr(game, has_badge)?;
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
    fn parse_uid_info_rejects_dropped_digit_spaces_and_preserves_raw_uid() {
        let ok1 = parse_uid_info(&["UID ： 14141783984".into()]).expect("valid UID must parse");
        assert_eq!(ok1.uid, "14141783984");
        assert_eq!(
            ok1.hash,
            "575AF866358EE6B5EC39D54B39FCF33888A5F377AA8EDD0D16358854C98E7AFA"
        );
        let ok2 = parse_uid_info(&["[ UID ： 14141783984".into()]).expect("leading bracket ok");
        assert_eq!(ok2, ok1);

        // Dropped digits produce internal spaces in WinRT OCR — MUST be rejected, never glued into 10-digit UIDs!
        assert!(parse_uid_info(&["UID ： 14141783 84".into()]).is_none());
        assert!(parse_uid_info(&["UID ： 141417839 4".into()]).is_none());
        assert!(parse_uid_info(&["UID ： 14141 83984".into()]).is_none());
        assert!(parse_uid_info(&["UID ： 141 1783984".into()]).is_none());

        assert_eq!(uid_edit_distance("14141783984", "14141785984"), 1);
        assert_eq!(uid_edit_distance("14141783984", "1414178398"), 1);
        assert!(uid_edit_distance("14141783984", "99887766554") >= 8);
    }

    #[test]
    fn classify_catalog_badge_digit_separates_all_five_digits_including_3_vs_5() {
        for expected in 1..=5i32 {
            let mut img = RgbImage::from_pixel(1920, 1080, image::Rgb([30, 30, 30]));
            // Paint golden pill covering anchor checks and digit region
            for y in 744..=778 {
                for x in 1595..=1765 {
                    img.put_pixel(x, y, image::Rgb([233, 187, 108]));
                }
            }
            // Render digit template at shifted offset (1685, 756) to verify translation tolerance
            let tpl = &CATALOG_DIGIT_TEMPLATES[(expected - 1) as usize];
            for dy in 0..CATALOG_DIGIT_H {
                for dx in 0..CATALOG_DIGIT_W {
                    let ink = tpl[dy * CATALOG_DIGIT_W + dx] as f32 / 255.0;
                    let r = (233.0 + (252.0 - 233.0) * ink).round() as u8;
                    let g = (187.0 + (250.0 - 187.0) * ink).round() as u8;
                    let b = if ink > 0.0 {
                        (140.0 + 90.0 * ink).round() as u8
                    } else {
                        108
                    };
                    img.put_pixel(1685 + dx as u32, 756 + dy as u32, image::Rgb([r, g, b]));
                }
            }
            let (digit, score, margin) =
                classify_catalog_badge_digit(&img).expect("badge digit must classify");
            assert_eq!(digit, expected, "digit {expected} misclassified as {digit}");
            assert!(score >= 0.98, "digit {expected} score too low: {score}");
            assert!(margin >= 0.28, "digit {expected} margin too narrow: {margin}");
        }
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
    fn parse_field_reward_layout_counts_two_char_species_in_fuzzy_and_ignores_truncated_bonus() {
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
            make_sp("500187", "库库", "187"),
            make_sp("500188", "库库尔", "188"),
            make_sp("500023", "苗鸡", "12"),
        ];

        // "库库一" is edit-distance 1 from BOTH #187 库库 (2-char) and #188 库库尔 (3-char) -> MUST reject!
        assert!(
            parse_field_reward_layout(
                &["Lv.18 库库一".into()],
                "奇波星结进度:2/5",
                "+50",
                &catalog,
            )
            .is_none()
        );

        // Truncated '+' bonus text must NEVER block a valid catch (bonus_rect is diagnostic-only)
        for truncated_bonus in ["+", "+星", "+奖", "+."] {
            let parsed = parse_field_reward_layout(
                &["Lv.12 苗鸡".into()],
                "奇波星结进度:2/5",
                truncated_bonus,
                &catalog,
            )
            .expect("truncated diagnostic bonus must not block valid reward");
            assert_eq!(parsed.species_id, "500023");
            assert_eq!(parsed.remaining, 3);
        }
    }

    #[test]
    fn catalog_title_decision_strictly_rejects_mismatched_numbers_and_substrings() {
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
        let sp_169 = make_sp("500169", "浮蝶", "169");
        let sp_187 = make_sp("500187", "库库", "187");
        let sp_188 = make_sp("500188", "库库尔", "188");
        let sp_12 = make_sp("500023", "苗鸡", "12");
        let sp_12a = make_sp("500024", "苗鸡", "12A");
        let sp_83b = make_sp("500083", "乌尔·狼神降临", "83B");

        // Conflicting catalog numbers MUST return Some(false) — NEVER fall through to name matching
        assert_eq!(
            catalog_title_decision(&["NO.168 小浮蝶".into()], &sp_169),
            Some(false)
        );
        assert_eq!(
            catalog_title_decision(&["NO.189 库库尔克".into()], &sp_187),
            Some(false)
        );
        assert_eq!(
            catalog_title_decision(&["NO.189 库库尔克".into()], &sp_188),
            Some(false)
        );
        assert_eq!(
            catalog_title_decision(&["NO.12A 苗鸡".into()], &sp_12),
            Some(false)
        );
        assert_eq!(
            catalog_title_decision(&["NO.012 苗鸡".into()], &sp_12a),
            Some(false)
        );
        // Even if another line has exact name, conflicting number strictly rejects
        assert_eq!(
            catalog_title_decision(&["NO.168".into(), "浮蝶".into()], &sp_169),
            Some(false)
        );

        // Without any parsed number, substring/suffix matches MUST NOT pass
        assert_eq!(catalog_title_decision(&["小浮蝶".into()], &sp_169), None);
        assert_eq!(catalog_title_decision(&["库库尔克".into()], &sp_187), None);
        assert_eq!(catalog_title_decision(&["库库尔克".into()], &sp_188), None);
        assert_eq!(catalog_title_decision(&["NO.??? 小浮蝶".into()], &sp_169), None);

        // Exact catalog number matches pass cleanly
        assert_eq!(
            catalog_title_decision(&["NO.169 浮蝶".into()], &sp_169),
            Some(true)
        );
        assert_eq!(
            catalog_title_decision(&["NO.012 苗鸡".into()], &sp_12),
            Some(true)
        );
        assert_eq!(
            catalog_title_decision(&["NO.012A 苗鸡".into()], &sp_12a),
            Some(true)
        );

        // Exact name fallback (only when NO number was parsed) passes cleanly
        assert_eq!(catalog_title_decision(&["浮蝶".into()], &sp_169), Some(true));
        assert_eq!(
            catalog_title_decision(&["| 浮蝶。".into()], &sp_169),
            Some(true)
        );
        assert_eq!(
            catalog_title_decision(&["NO.??? 浮蝶".into()], &sp_169),
            Some(true)
        );
        assert_eq!(
            catalog_title_decision(&["乌尔·狼神降临".into()], &sp_83b),
            Some(true)
        );
    }

    #[test]
    fn recognize_rgb_and_region_helpers_handle_empty_and_overflow_safely() {
        for (w, h) in [(0u32, 0u32), (0, 16), (16, 0)] {
            let empty = RgbImage::new(w, h);
            assert!(recognize_rgb(&empty).expect("empty recognize_rgb must return Ok").is_empty());
            assert!(
                recognize_rgb_lines(&empty)
                    .expect("empty recognize_rgb_lines must return Ok")
                    .is_empty()
            );
        }

        let small = RgbImage::new(32, 32);
        // Overflowing rect coordinates must return Ok(vec![]) cleanly without panicking
        assert!(read_region(&small, [u32::MAX, 0, 10, 10], 2, None).unwrap().is_empty());
        assert!(read_region(&small, [0, u32::MAX, 10, 10], 2, None).unwrap().is_empty());
        assert!(read_region_rational(&small, [u32::MAX, 0, 10, 10], 3, 2, None).unwrap().is_empty());
        assert!(read_region_boxes(&small, [u32::MAX, 0, 10, 10], 2, None).unwrap().is_empty());
        // Overflowing or excessive scale factor must return Ok(vec![]) cleanly without OOM/panic
        assert!(read_region(&small, [0, 0, 16, 16], u32::MAX, None).unwrap().is_empty());
        assert!(read_region(&small, [0, 0, 16, 16], 1000, None).unwrap().is_empty());
        assert!(read_region_boxes(&small, [0, 0, 16, 16], u32::MAX, None).unwrap().is_empty());
        assert!(checked_ocr_bgra_len(u32::MAX, u32::MAX).is_none());
        assert!(checked_ocr_bgra_len(8192, 8192).is_none());
        assert_eq!(checked_ocr_bgra_len(1920, 1080), Some(1920 * 1080 * 4));
    }

    #[test]
    fn reward_strip_signature_detects_card_entry_and_tolerates_tiny_noise() {
        // Embed a 1920x1080 client inside a 1936x1119 bordered window (rx=8, ry=31)
        let rx = 8u32;
        let ry = 31u32;
        let cw = 1920u32;
        let ch = 1080u32;
        let mut full = RgbImage::from_pixel(cw + 16, ch + 39, image::Rgb([60, 72, 84]));
        // Add subtle spatial texture inside the strip so cropped vs offset equality is non-trivial
        for y in 320..1000u32 {
            for x in 50..280u32 {
                let v = ((x * 3 + y * 5) % 40) as u8;
                full.put_pixel(rx + x, ry + y, image::Rgb([50 + v, 65 + v, 75 + v]));
            }
        }

        let sig_a = compute_reward_strip_signature_in_rect(&full, rx, ry, cw, ch);
        assert_eq!(sig_a.width, cw);
        assert_eq!(sig_a.height, ch);
        assert_eq!(sig_a.samples.len(), 640);
        assert!(reward_strip_visually_unchanged(&sig_a, &sig_a));

        // Direct subrect signature must match cropping client first bit-for-bit
        let cropped = imageops::crop_imm(&full, rx, ry, cw, ch).to_image();
        let sig_cropped = compute_reward_strip_signature_in_rect(&cropped, 0, 0, cw, ch);
        assert_eq!(sig_a.samples, sig_cropped.samples);

        // 1-unit per-pixel noise across entire strip -> still visually unchanged
        let mut noisy = full.clone();
        for y in 320..1000u32 {
            for x in 50..280u32 {
                let p = noisy.get_pixel_mut(rx + x, ry + y);
                p[0] = p[0].saturating_add(1);
                p[1] = p[1].saturating_add(1);
                p[2] = p[2].saturating_add(1);
            }
        }
        let sig_noisy = compute_reward_strip_signature_in_rect(&noisy, rx, ry, cw, ch);
        assert!(
            reward_strip_visually_unchanged(&sig_a, &sig_noisy),
            "1-unit noise must remain visually unchanged"
        );

        // Small high-contrast card patch (~3% of strip area) -> MUST report changed immediately!
        let mut with_card = full.clone();
        for y in 600..655u32 {
            for x in 70..190u32 {
                with_card.put_pixel(rx + x, ry + y, image::Rgb([240, 236, 224]));
            }
        }
        let sig_card = compute_reward_strip_signature_in_rect(&with_card, rx, ry, cw, ch);
        assert!(
            !reward_strip_visually_unchanged(&sig_a, &sig_card),
            "incoming card patch must immediately trigger visual change"
        );

        // Empty / mismatched dimensions must never claim unchanged
        let empty_sig = compute_reward_strip_signature_in_rect(&full, cw + 100, 0, cw, ch);
        assert!(empty_sig.samples.is_empty());
        assert!(!reward_strip_visually_unchanged(&empty_sig, &empty_sig));
        let smaller_sig = compute_reward_strip_signature_in_rect(&full, rx, ry, 1280, 720);
        assert!(!reward_strip_visually_unchanged(&sig_a, &smaller_sig));
    }

    #[test]
    fn read_field_reward_frame_in_rect_handles_noop_and_invalid_bounds_safely() {
        let img = RgbImage::from_pixel(64, 64, image::Rgb([20, 20, 20]));
        // Both flags false -> fast empty default without touching OCR
        let noop = read_field_reward_frame_in_rect(&img, 0, 0, 64, 64, &[], false, false);
        assert!(!noop.progress_text);
        assert!(noop.notices.is_empty());
        assert!(noop.account_uid.is_none());

        // Zero / out-of-bounds / overflowing rect bounds never panic
        for &(rx, ry, rw, rh) in &[
            (0u32, 0u32, 0u32, 64u32),
            (0, 0, 64, 0),
            (64, 0, 10, 10),
            (0, 64, 10, 10),
            (u32::MAX, u32::MAX, 100, 100),
        ] {
            let f = read_field_reward_frame_in_rect(&img, rx, ry, rw, rh, &[], true, true);
            assert!(!f.progress_text);
            assert!(f.notices.is_empty());
            assert!(f.account_uid.is_none());
        }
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
