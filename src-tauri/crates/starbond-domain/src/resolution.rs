use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionTier {
    Compact720,
    Standard1080,
    HighRes,
}

impl ResolutionTier {
    pub fn from_client_size(width: i32, height: i32) -> Self {
        let effective_h = if width > 0 && height > 0 {
            height.min(((width as f64) * 9.0 / 16.0).round() as i32)
        } else {
            height
        };
        if effective_h < 900 {
            Self::Compact720
        } else if effective_h <= 1200 {
            Self::Standard1080
        } else {
            Self::HighRes
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Compact720 => "720p 自适应",
            Self::Standard1080 => "1080p 标准",
            Self::HighRes => "高分标准",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AspectClass {
    Standard16x9,
    Near16x9,
    NonStandard,
}

impl AspectClass {
    pub fn from_client_size(width: i32, height: i32) -> Self {
        if width <= 0 || height <= 0 {
            return Self::NonStandard;
        }
        let ratio = width as f64 / height as f64;
        let rel_diff = (ratio / (16.0 / 9.0) - 1.0).abs();
        if rel_diff <= 0.015 {
            Self::Standard16x9
        } else if rel_diff <= 0.06 {
            Self::Near16x9
        } else {
            Self::NonStandard
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaptureMatchProfile {
    pub tier: ResolutionTier,
    pub aspect: AspectClass,
    pub client_width: i32,
    pub client_height: i32,
    pub use_catmull_rom_resample: bool,
    pub ring_search_dx_max: i32,
    pub ring_search_dr_max: i32,
    pub ring_init_score_floor: f64,
    pub ring_hold_score_floor: f64,
    pub ring_ray_contrast_min: i32,
    pub ring_quad_rays_min: i32,
    pub terrain_variance_floor: f64,
    pub terrain_gradient_mult: u64,
    pub flow_patch_variance: f64,
    pub terrain_global_score: f64,
    pub terrain_local_score: f64,
    pub gray_score_floor: f64,
    pub terrain_region_floor: f64,
    pub gray_region_floor: f64,
    pub reanchor_accept_score: f64,
    pub cross_region_fast_score: f64,
    pub cross_region_min_score: f64,
}

impl Default for CaptureMatchProfile {
    fn default() -> Self {
        Self::for_tier(ResolutionTier::Standard1080)
    }
}

impl CaptureMatchProfile {
    pub fn for_tier(tier: ResolutionTier) -> Self {
        match tier {
            ResolutionTier::Compact720 => Self {
                tier,
                aspect: AspectClass::Standard16x9,
                client_width: 1280,
                client_height: 720,
                use_catmull_rom_resample: true,
                ring_search_dx_max: 8,
                ring_search_dr_max: 6,
                ring_init_score_floor: 4.8,
                ring_hold_score_floor: 6.2,
                ring_ray_contrast_min: 6,
                ring_quad_rays_min: 7,
                terrain_variance_floor: 72.0,
                terrain_gradient_mult: 4,
                flow_patch_variance: 38.0,
                terrain_global_score: 0.78,
                terrain_local_score: 0.74,
                gray_score_floor: 0.71,
                terrain_region_floor: 0.54,
                gray_region_floor: 0.50,
                reanchor_accept_score: 0.74,
                cross_region_fast_score: 0.81,
                cross_region_min_score: 0.75,
            },
            ResolutionTier::Standard1080 | ResolutionTier::HighRes => {
                let (client_width, client_height) = match tier {
                    ResolutionTier::HighRes => (2560, 1440),
                    _ => (1920, 1080),
                };
                Self {
                    tier,
                    aspect: AspectClass::Standard16x9,
                    client_width,
                    client_height,
                    use_catmull_rom_resample: false,
                    ring_search_dx_max: 6,
                    ring_search_dr_max: 4,
                    ring_init_score_floor: 6.0,
                    ring_hold_score_floor: 8.0,
                    ring_ray_contrast_min: 8,
                    ring_quad_rays_min: 8,
                    terrain_variance_floor: 95.0,
                    terrain_gradient_mult: 5,
                    flow_patch_variance: 52.0,
                    terrain_global_score: 0.82,
                    terrain_local_score: 0.78,
                    gray_score_floor: 0.75,
                    terrain_region_floor: 0.58,
                    gray_region_floor: 0.54,
                    reanchor_accept_score: 0.78,
                    cross_region_fast_score: 0.84,
                    cross_region_min_score: 0.78,
                }
            }
        }
    }

    pub fn for_client(width: i32, height: i32) -> Self {
        let tier = ResolutionTier::from_client_size(width, height);
        let aspect = AspectClass::from_client_size(width, height);
        Self {
            aspect,
            client_width: width,
            client_height: height,
            ..Self::for_tier(tier)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_tier_classifies_common_and_edge_sizes() {
        assert_eq!(
            ResolutionTier::from_client_size(1280, 720),
            ResolutionTier::Compact720
        );
        assert_eq!(
            ResolutionTier::from_client_size(1056, 594),
            ResolutionTier::Compact720
        );
        assert_eq!(
            ResolutionTier::from_client_size(1264, 681),
            ResolutionTier::Compact720
        );
        assert_eq!(
            ResolutionTier::from_client_size(1280, 800),
            ResolutionTier::Compact720
        );
        assert_eq!(
            ResolutionTier::from_client_size(1600, 900),
            ResolutionTier::Standard1080
        );
        assert_eq!(
            ResolutionTier::from_client_size(1920, 1080),
            ResolutionTier::Standard1080
        );
        assert_eq!(
            ResolutionTier::from_client_size(2560, 1440),
            ResolutionTier::HighRes
        );
        assert_eq!(
            ResolutionTier::from_client_size(2560, 1080),
            ResolutionTier::Standard1080
        );
        assert_eq!(ResolutionTier::Compact720.short_label(), "720p 自适应");
        assert_eq!(ResolutionTier::Standard1080.short_label(), "1080p 标准");
        assert_eq!(ResolutionTier::HighRes.short_label(), "高分标准");
    }

    #[test]
    fn aspect_class_classifies_standard_near_and_non_standard() {
        assert_eq!(
            AspectClass::from_client_size(1280, 720),
            AspectClass::Standard16x9
        );
        assert_eq!(
            AspectClass::from_client_size(1056, 594),
            AspectClass::Standard16x9
        );
        assert_eq!(
            AspectClass::from_client_size(1264, 681),
            AspectClass::Near16x9
        );
        assert_eq!(
            AspectClass::from_client_size(1280, 800),
            AspectClass::NonStandard
        );
        assert_eq!(
            AspectClass::from_client_size(1600, 900),
            AspectClass::Standard16x9
        );
        assert_eq!(
            AspectClass::from_client_size(1920, 1080),
            AspectClass::Standard16x9
        );
        assert_eq!(
            AspectClass::from_client_size(2560, 1440),
            AspectClass::Standard16x9
        );
        assert_eq!(
            AspectClass::from_client_size(2560, 1080),
            AspectClass::NonStandard
        );
        assert_eq!(
            AspectClass::from_client_size(0, 720),
            AspectClass::NonStandard
        );
        assert_eq!(
            AspectClass::from_client_size(1280, 0),
            AspectClass::NonStandard
        );
    }

    #[test]
    fn serde_uses_snake_case_for_resolution_and_aspect_enums() {
        assert_eq!(
            serde_json::to_string(&ResolutionTier::Compact720).unwrap(),
            "\"compact720\""
        );
        assert_eq!(
            serde_json::to_string(&ResolutionTier::Standard1080).unwrap(),
            "\"standard1080\""
        );
        assert_eq!(
            serde_json::to_string(&ResolutionTier::HighRes).unwrap(),
            "\"high_res\""
        );
        assert_eq!(
            serde_json::from_str::<ResolutionTier>("\"compact720\"").unwrap(),
            ResolutionTier::Compact720
        );
        assert_eq!(
            serde_json::from_str::<ResolutionTier>("\"standard1080\"").unwrap(),
            ResolutionTier::Standard1080
        );
        assert_eq!(
            serde_json::from_str::<ResolutionTier>("\"high_res\"").unwrap(),
            ResolutionTier::HighRes
        );

        assert_eq!(
            serde_json::to_string(&AspectClass::Standard16x9).unwrap(),
            "\"standard16x9\""
        );
        assert_eq!(
            serde_json::to_string(&AspectClass::Near16x9).unwrap(),
            "\"near16x9\""
        );
        assert_eq!(
            serde_json::to_string(&AspectClass::NonStandard).unwrap(),
            "\"non_standard\""
        );
    }

    #[test]
    fn standard_1080_and_high_res_preserve_exact_production_constants() {
        let p1080 = CaptureMatchProfile::for_tier(ResolutionTier::Standard1080);
        assert_eq!(p1080.tier, ResolutionTier::Standard1080);
        assert_eq!(p1080.aspect, AspectClass::Standard16x9);
        assert_eq!(p1080.client_width, 1920);
        assert_eq!(p1080.client_height, 1080);
        assert!(!p1080.use_catmull_rom_resample);
        assert_eq!(p1080.ring_search_dx_max, 6);
        assert_eq!(p1080.ring_search_dr_max, 4);
        assert_eq!(p1080.ring_init_score_floor, 6.0);
        assert_eq!(p1080.ring_hold_score_floor, 8.0);
        assert_eq!(p1080.ring_ray_contrast_min, 8);
        assert_eq!(p1080.ring_quad_rays_min, 8);
        assert_eq!(p1080.terrain_variance_floor, 95.0);
        assert_eq!(p1080.terrain_gradient_mult, 5);
        assert_eq!(p1080.flow_patch_variance, 52.0);
        assert_eq!(p1080.terrain_global_score, 0.82);
        assert_eq!(p1080.terrain_local_score, 0.78);
        assert_eq!(p1080.gray_score_floor, 0.75);
        assert_eq!(p1080.terrain_region_floor, 0.58);
        assert_eq!(p1080.gray_region_floor, 0.54);
        assert_eq!(p1080.reanchor_accept_score, 0.78);
        assert_eq!(p1080.cross_region_fast_score, 0.84);
        assert_eq!(p1080.cross_region_min_score, 0.78);

        let phigh = CaptureMatchProfile::for_tier(ResolutionTier::HighRes);
        assert_eq!(phigh.tier, ResolutionTier::HighRes);
        assert_eq!(phigh.client_width, 2560);
        assert_eq!(phigh.client_height, 1440);
        assert!(!phigh.use_catmull_rom_resample);
        assert_eq!(phigh.terrain_global_score, p1080.terrain_global_score);
        assert_eq!(phigh.cross_region_min_score, p1080.cross_region_min_score);
    }

    #[test]
    fn compact_720_and_for_client_populate_expected_thresholds_and_metadata() {
        let p720 = CaptureMatchProfile::for_client(1264, 681);
        assert_eq!(p720.tier, ResolutionTier::Compact720);
        assert_eq!(p720.aspect, AspectClass::Near16x9);
        assert_eq!(p720.client_width, 1264);
        assert_eq!(p720.client_height, 681);
        assert!(p720.use_catmull_rom_resample);
        assert_eq!(p720.ring_search_dx_max, 8);
        assert_eq!(p720.ring_search_dr_max, 6);
        assert_eq!(p720.ring_init_score_floor, 4.8);
        assert_eq!(p720.ring_hold_score_floor, 6.2);
        assert_eq!(p720.ring_ray_contrast_min, 6);
        assert_eq!(p720.ring_quad_rays_min, 7);
        assert_eq!(p720.terrain_variance_floor, 72.0);
        assert_eq!(p720.terrain_gradient_mult, 4);
        assert_eq!(p720.flow_patch_variance, 38.0);
        assert_eq!(p720.terrain_global_score, 0.78);
        assert_eq!(p720.terrain_local_score, 0.74);
        assert_eq!(p720.gray_score_floor, 0.71);
        assert_eq!(p720.terrain_region_floor, 0.54);
        assert_eq!(p720.gray_region_floor, 0.50);
        assert_eq!(p720.reanchor_accept_score, 0.74);
        assert_eq!(p720.cross_region_fast_score, 0.81);
        assert_eq!(p720.cross_region_min_score, 0.75);

        let p_uw = CaptureMatchProfile::for_client(2560, 1080);
        assert_eq!(p_uw.tier, ResolutionTier::Standard1080);
        assert_eq!(p_uw.aspect, AspectClass::NonStandard);
        assert_eq!(p_uw.client_width, 2560);
        assert_eq!(p_uw.client_height, 1080);
        assert!(!p_uw.use_catmull_rom_resample);
    }
}
