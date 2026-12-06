/// Resolution-aware OCR resize scaling profile for live field-reward and HUD UID reads.
///
/// Keeps 720p (`width < 1450`) and 1080p (`1450..=2100`) 100% bit-for-bit identical to
/// legacy production scaling (including `3x == 4x` dual-scale HUD UID agreement), while
/// preventing 2K/4K crops from exceeding WinRT's `MaxImageDimension` (~2600 px) or
/// over-scaling glyphs out of WinRT's optimal character-height sweet spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OcrScaleProfile {
    pub strip_scale: u32,
    pub prog_scale: u32,
    pub prog_alt_scale: u32,
    pub bonus_scale: u32,
    pub name_scale: u32,
    pub name_alt_scale: u32,
    pub uid_scale_a_num: u32,
    pub uid_scale_a_den: u32,
    pub uid_scale_b_num: u32,
    pub uid_scale_b_den: u32,
}

impl OcrScaleProfile {
    /// Resolution-aware profile accounting for ultrawide monitors (e.g. 3440x1440, 2560x1080,
    /// 3840x1080) where HUD/UI glyph height is governed by the 16:9-equivalent height rather than
    /// raw horizontal width.
    pub fn for_frame_size(width: u32, height: u32) -> Self {
        let effective_w = if height > 0 {
            width.min(((height as f64) * 16.0 / 9.0).round() as u32)
        } else {
            width
        };
        Self::for_frame_width(effective_w)
    }

    pub fn for_frame_width(width: u32) -> Self {
        if width < 1450 {
            // Compact / 720p — 100% identical to legacy
            Self {
                strip_scale: 2,
                prog_scale: 4,
                prog_alt_scale: 3,
                bonus_scale: 2,
                name_scale: 3,
                name_alt_scale: 4,
                uid_scale_a_num: 3,
                uid_scale_a_den: 1,
                uid_scale_b_num: 4,
                uid_scale_b_den: 1,
            }
        } else if width <= 2100 {
            // Standard 1080p — 100% identical to legacy
            Self {
                strip_scale: 2,
                prog_scale: 3,
                prog_alt_scale: 4,
                bonus_scale: 2,
                name_scale: 3,
                name_alt_scale: 4,
                uid_scale_a_num: 3,
                uid_scale_a_den: 1,
                uid_scale_b_num: 4,
                uid_scale_b_den: 1,
            }
        } else if width <= 3000 {
            // 2K (2560x1440) & 4K@150%/200% L-docked (2976x1674 / 2688x1512)
            Self {
                strip_scale: 2,
                prog_scale: 2,
                prog_alt_scale: 3,
                bonus_scale: 2,
                name_scale: 2,
                name_alt_scale: 3,
                uid_scale_a_num: 2,
                uid_scale_a_den: 1,
                uid_scale_b_num: 3,
                uid_scale_b_den: 1,
            }
        } else {
            // 4K UHD (3840x2160+)
            // strip_rect [50, 320, 230, 680] @ 4K is 460x1360 -> scale=1 matches 1080p scale=2
            // HUD UID [125, 1054, 210, 26] @ 4K is 420x52 -> 3/2 gives 630x78 (= 1080p s=3),
            // 2/1 gives 840x104 (= 1080p s=4), preserving strict dual-scale agreement!
            Self {
                strip_scale: 1,
                prog_scale: 2,
                prog_alt_scale: 1,
                bonus_scale: 1,
                name_scale: 2,
                name_alt_scale: 1,
                uid_scale_a_num: 3,
                uid_scale_a_den: 2,
                uid_scale_b_num: 2,
                uid_scale_b_den: 1,
            }
        }
    }
}

/// Compute target OCR bitmap dimensions for rational scale factor `num / den`
/// using rounded integer division clamped to at least 1x1.
#[inline]
pub fn target_scaled_dims(w: u32, h: u32, num: u32, den: u32) -> (u32, u32) {
    let d = den.max(1) as u64;
    let n = num as u64;
    let tw = ((w as u64 * n + d / 2) / d).max(1) as u32;
    let th = ((h as u64 * n + d / 2) / d).max(1) as u32;
    (tw, th)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scaled_1080p_rect_dims(frame_w: u32, frame_h: u32, r: [u32; 4]) -> (u32, u32) {
        let x0 = (frame_w * r[0] / 1920).min(frame_w);
        let y0 = (frame_h * r[1] / 1080).min(frame_h);
        let x1 = (((frame_w * (r[0] + r[2])) as f64 / 1920.0).ceil() as u32).min(frame_w);
        let y1 = (((frame_h * (r[1] + r[3])) as f64 / 1080.0).ceil() as u32).min(frame_h);
        (x1.saturating_sub(x0), y1.saturating_sub(y0))
    }

    #[test]
    fn ocr_scale_profile_preserves_legacy_720p_and_1080p_exact_values() {
        let p720 = OcrScaleProfile::for_frame_width(1280);
        assert_eq!(
            p720,
            OcrScaleProfile {
                strip_scale: 2,
                prog_scale: 4,
                prog_alt_scale: 3,
                bonus_scale: 2,
                name_scale: 3,
                name_alt_scale: 4,
                uid_scale_a_num: 3,
                uid_scale_a_den: 1,
                uid_scale_b_num: 4,
                uid_scale_b_den: 1,
            }
        );

        let p1080 = OcrScaleProfile::for_frame_width(1920);
        assert_eq!(
            p1080,
            OcrScaleProfile {
                strip_scale: 2,
                prog_scale: 3,
                prog_alt_scale: 4,
                bonus_scale: 2,
                name_scale: 3,
                name_alt_scale: 4,
                uid_scale_a_num: 3,
                uid_scale_a_den: 1,
                uid_scale_b_num: 4,
                uid_scale_b_den: 1,
            }
        );

        // Boundary check at 1449 / 1450 / 2100
        assert_eq!(OcrScaleProfile::for_frame_width(1449), p720);
        assert_eq!(OcrScaleProfile::for_frame_width(1450), p1080);
        assert_eq!(OcrScaleProfile::for_frame_width(2100), p1080);
    }

    #[test]
    fn ocr_scale_profile_targets_safe_bitmap_dims_across_720p_1080p_2k_and_4k() {
        const WINRT_MAX_DIM: u32 = 2600;
        const STRIP_1080: [u32; 4] = [50, 320, 230, 680];
        const UID_1080: [u32; 4] = [125, 1054, 210, 26];

        // 1080p reference UID bitmap sizes (s=3 and s=4)
        let p1080 = OcrScaleProfile::for_frame_width(1920);
        let (uid1080_w, uid1080_h) = scaled_1080p_rect_dims(1920, 1080, UID_1080);
        assert_eq!((uid1080_w, uid1080_h), (210, 26));
        let uid1080_a = target_scaled_dims(uid1080_w, uid1080_h, p1080.uid_scale_a_num, p1080.uid_scale_a_den);
        let uid1080_b = target_scaled_dims(uid1080_w, uid1080_h, p1080.uid_scale_b_num, p1080.uid_scale_b_den);
        assert_eq!(uid1080_a, (630, 78));
        assert_eq!(uid1080_b, (840, 104));

        // 720p
        let p720 = OcrScaleProfile::for_frame_width(1280);
        let (strip720_w, strip720_h) = scaled_1080p_rect_dims(1280, 720, STRIP_1080);
        let strip720_scaled = target_scaled_dims(strip720_w, strip720_h, p720.strip_scale, 1);
        assert!(strip720_scaled.0 < WINRT_MAX_DIM && strip720_scaled.1 < WINRT_MAX_DIM);
        let (uid720_w, uid720_h) = scaled_1080p_rect_dims(1280, 720, UID_1080);
        assert_eq!(
            target_scaled_dims(uid720_w, uid720_h, p720.uid_scale_a_num, p720.uid_scale_a_den),
            (uid720_w * 3, uid720_h * 3)
        );
        assert_eq!(
            target_scaled_dims(uid720_w, uid720_h, p720.uid_scale_b_num, p720.uid_scale_b_den),
            (uid720_w * 4, uid720_h * 4)
        );

        // 2K (2560x1440) and 4K L-docked (2688x1512 & 2976x1674)
        for &(fw, fh) in &[(2560u32, 1440u32), (2688, 1512), (2976, 1674)] {
            let p = OcrScaleProfile::for_frame_width(fw);
            assert_eq!(p.strip_scale, 2);
            assert_eq!(p.prog_scale, 2);
            assert_eq!(p.prog_alt_scale, 3);
            assert_eq!(p.bonus_scale, 2);
            assert_eq!(p.name_scale, 2);
            assert_eq!(p.name_alt_scale, 3);
            assert_eq!((p.uid_scale_a_num, p.uid_scale_a_den), (2, 1));
            assert_eq!((p.uid_scale_b_num, p.uid_scale_b_den), (3, 1));

            let (sw, sh) = scaled_1080p_rect_dims(fw, fh, STRIP_1080);
            let (ssw, ssh) = target_scaled_dims(sw, sh, p.strip_scale, 1);
            assert!(
                ssw < WINRT_MAX_DIM && ssh < WINRT_MAX_DIM,
                "{fw}x{fh} strip bitmap ({ssw}x{ssh}) must stay below {WINRT_MAX_DIM}"
            );
            let (uw, uh) = scaled_1080p_rect_dims(fw, fh, UID_1080);
            let ua = target_scaled_dims(uw, uh, p.uid_scale_a_num, p.uid_scale_a_den);
            let ub = target_scaled_dims(uw, uh, p.uid_scale_b_num, p.uid_scale_b_den);
            assert_ne!(ua, ub, "dual-scale UID reads must use distinct bitmap scales");
            assert!(ub.0 < WINRT_MAX_DIM && ub.1 < WINRT_MAX_DIM);
        }

        // 4K UHD (3840x2160)
        let p4k = OcrScaleProfile::for_frame_width(3840);
        assert_eq!(p4k.strip_scale, 1);
        assert_eq!(p4k.prog_scale, 2);
        assert_eq!(p4k.prog_alt_scale, 1);
        assert_eq!(p4k.bonus_scale, 1);
        assert_eq!(p4k.name_scale, 2);
        assert_eq!(p4k.name_alt_scale, 1);
        assert_eq!((p4k.uid_scale_a_num, p4k.uid_scale_a_den), (3, 2));
        assert_eq!((p4k.uid_scale_b_num, p4k.uid_scale_b_den), (2, 1));

        let (strip4k_w, strip4k_h) = scaled_1080p_rect_dims(3840, 2160, STRIP_1080);
        assert_eq!((strip4k_w, strip4k_h), (460, 1360));
        let strip4k_scaled = target_scaled_dims(strip4k_w, strip4k_h, p4k.strip_scale, 1);
        assert_eq!(strip4k_scaled, (460, 1360));
        assert!(strip4k_scaled.1 < WINRT_MAX_DIM);

        // 4K HUD UID (420x52) produces exact (630, 78) and (840, 104), matching 1080p s=3 & s=4!
        let (uid4k_w, uid4k_h) = scaled_1080p_rect_dims(3840, 2160, UID_1080);
        assert_eq!((uid4k_w, uid4k_h), (420, 52));
        let uid4k_a = target_scaled_dims(uid4k_w, uid4k_h, p4k.uid_scale_a_num, p4k.uid_scale_a_den);
        let uid4k_b = target_scaled_dims(uid4k_w, uid4k_h, p4k.uid_scale_b_num, p4k.uid_scale_b_den);
        assert_eq!(uid4k_a, uid1080_a);
        assert_eq!(uid4k_b, uid1080_b);

        // Rounding and >= 1 clamping edge cases
        assert_eq!(target_scaled_dims(0, 0, 3, 2), (1, 1));
        assert_eq!(target_scaled_dims(3, 5, 3, 2), (5, 8));
        assert_eq!(target_scaled_dims(10, 20, 2, 0), (20, 40));
    }

    #[test]
    fn ocr_scale_profile_for_frame_size_handles_ultrawide_and_standard_tiers() {
        let p720 = OcrScaleProfile::for_frame_width(1280);
        let p1080 = OcrScaleProfile::for_frame_width(1920);
        let p2k = OcrScaleProfile::for_frame_width(2560);
        let p4k = OcrScaleProfile::for_frame_width(3840);

        // Ultrawide 21:9 1440p -> 2K tier (NOT 4K!)
        assert_eq!(OcrScaleProfile::for_frame_size(3440, 1440), p2k);
        // Ultrawide 21:9 & 32:9 1080p -> 1080p tier
        assert_eq!(OcrScaleProfile::for_frame_size(2560, 1080), p1080);
        assert_eq!(OcrScaleProfile::for_frame_size(3840, 1080), p1080);
        // Standard 16:9 4K -> 4K tier
        assert_eq!(OcrScaleProfile::for_frame_size(3840, 2160), p4k);
        // Standard 16:9 720p & 16:10 1920x1200
        assert_eq!(OcrScaleProfile::for_frame_size(1280, 720), p720);
        assert_eq!(OcrScaleProfile::for_frame_size(1920, 1200), p1080);
        // Defensive height == 0 fallback delegates to raw width
        assert_eq!(OcrScaleProfile::for_frame_size(3840, 0), p4k);
    }
}
