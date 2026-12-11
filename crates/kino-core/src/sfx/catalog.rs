use serde::Serialize;

#[derive(Debug, Clone, Copy)]
pub struct PresetMeta {
    pub name: &'static str,
    pub family: &'static str,
    pub use_group: &'static str,
    pub duration_s: f64,
    pub peak_frac: f64,
    pub pitched: bool,
    pub atmosphere: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SfxCategoryInfo {
    pub category: &'static str,
    pub presets: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SfxUseGroupInfo {
    #[serde(rename = "use")]
    pub use_group: &'static str,
    pub family: &'static str,
    pub presets: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SfxPresetInfo {
    pub name: &'static str,
    pub category: &'static str,
    #[serde(rename = "use")]
    pub use_group: &'static str,
    pub duration_s: f64,
    pub peak_s: f64,
    pub pitched: bool,
    pub atmosphere: bool,
}

pub const BASIC_SFX: &[&str] = &[
    "click_soft",
    "click_hard",
    "key_tap",
    "whoosh_soft",
    "whoosh_fast",
    "sub_hit",
    "boom",
    "pop",
    "chime",
    "riser",
    "tick",
];

pub const SFX_MATERIALS: &[&str] = &[
    "wood",
    "glass",
    "metal",
    "paper",
    "stone",
    "water",
    "air",
    "tape",
    "digital",
];

pub const SYNTH_WAVES: &[&str] = &[
    "sine",
    "triangle",
    "saw",
    "square",
    "noise_white",
    "noise_pink",
    "noise_brown",
    "pluck",
    "fm",
    "modal",
];

pub const SYNTH_FILTERS: &[&str] = &["lowpass", "highpass", "bandpass"];

pub const PRESET_CATALOG: &[PresetMeta] = &[
    PresetMeta { name: "btn_pill", family: "ui", use_group: "button press", duration_s: 0.045, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "btn_glass", family: "ui", use_group: "button press", duration_s: 0.068, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "btn_rubber", family: "ui", use_group: "button press", duration_s: 0.055, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "btn_crisp", family: "ui", use_group: "button press", duration_s: 0.032, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "btn_bubble", family: "ui", use_group: "button press", duration_s: 0.068, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "btn_wood", family: "ui", use_group: "button press", duration_s: 0.054, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "toggle_on", family: "ui", use_group: "toggle & switch", duration_s: 0.090, peak_frac: 0.34, pitched: false, atmosphere: false },
    PresetMeta { name: "toggle_off", family: "ui", use_group: "toggle & switch", duration_s: 0.090, peak_frac: 0.12, pitched: false, atmosphere: false },
    PresetMeta { name: "switch_flip", family: "ui", use_group: "toggle & switch", duration_s: 0.070, peak_frac: 0.28, pitched: false, atmosphere: false },
    PresetMeta { name: "switch_heavy", family: "ui", use_group: "toggle & switch", duration_s: 0.115, peak_frac: 0.32, pitched: false, atmosphere: false },
    PresetMeta { name: "checkbox_pop", family: "ui", use_group: "toggle & switch", duration_s: 0.060, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_hover", family: "ui", use_group: "hover, focus & nav", duration_s: 0.036, peak_frac: 0.22, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_focus", family: "ui", use_group: "hover, focus & nav", duration_s: 0.105, peak_frac: 0.38, pitched: false, atmosphere: false },
    PresetMeta { name: "tab_switch", family: "ui", use_group: "hover, focus & nav", duration_s: 0.080, peak_frac: 0.42, pitched: false, atmosphere: false },
    PresetMeta { name: "menu_open", family: "ui", use_group: "hover, focus & nav", duration_s: 0.245, peak_frac: 0.20, pitched: false, atmosphere: false },
    PresetMeta { name: "modal_in", family: "ui", use_group: "hover, focus & nav", duration_s: 0.340, peak_frac: 0.64, pitched: false, atmosphere: false },
    PresetMeta { name: "modal_out", family: "ui", use_group: "hover, focus & nav", duration_s: 0.170, peak_frac: 0.18, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_confirm", family: "ui", use_group: "confirm & notify", duration_s: 0.210, peak_frac: 0.38, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_success", family: "ui", use_group: "confirm & notify", duration_s: 0.360, peak_frac: 0.52, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_notify", family: "ui", use_group: "confirm & notify", duration_s: 0.290, peak_frac: 0.35, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_badge", family: "ui", use_group: "confirm & notify", duration_s: 0.110, peak_frac: 0.34, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_copy", family: "ui", use_group: "confirm & notify", duration_s: 0.120, peak_frac: 0.42, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_send", family: "ui", use_group: "confirm & notify", duration_s: 0.220, peak_frac: 0.48, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_error", family: "ui", use_group: "error & dismiss", duration_s: 0.250, peak_frac: 0.12, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_warn", family: "ui", use_group: "error & dismiss", duration_s: 0.300, peak_frac: 0.10, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_cancel", family: "ui", use_group: "error & dismiss", duration_s: 0.130, peak_frac: 0.15, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_delete", family: "ui", use_group: "error & dismiss", duration_s: 0.170, peak_frac: 0.22, pitched: false, atmosphere: false },
    PresetMeta { name: "ui_undo", family: "ui", use_group: "error & dismiss", duration_s: 0.180, peak_frac: 0.72, pitched: false, atmosphere: false },

    PresetMeta { name: "click_soft", family: "mechanical", use_group: "clicks & taps", duration_s: 0.028, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "click_hard", family: "mechanical", use_group: "clicks & taps", duration_s: 0.036, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "mouse_double", family: "mechanical", use_group: "clicks & taps", duration_s: 0.095, peak_frac: 0.56, pitched: false, atmosphere: false },
    PresetMeta { name: "trackpad_tap", family: "mechanical", use_group: "clicks & taps", duration_s: 0.030, peak_frac: 0.12, pitched: false, atmosphere: false },
    PresetMeta { name: "pen_click", family: "mechanical", use_group: "clicks & taps", duration_s: 0.074, peak_frac: 0.40, pitched: false, atmosphere: false },
    PresetMeta { name: "key_tap", family: "mechanical", use_group: "typing & keys", duration_s: 0.044, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "key_mech", family: "mechanical", use_group: "typing & keys", duration_s: 0.058, peak_frac: 0.16, pitched: false, atmosphere: false },
    PresetMeta { name: "typewriter", family: "mechanical", use_group: "typing & keys", duration_s: 0.092, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "key_thock", family: "mechanical", use_group: "typing & keys", duration_s: 0.068, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "spacebar_thud", family: "mechanical", use_group: "typing & keys", duration_s: 0.088, peak_frac: 0.15, pitched: false, atmosphere: false },
    PresetMeta { name: "tick", family: "mechanical", use_group: "ticks, dials & gears", duration_s: 0.022, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "ratchet", family: "mechanical", use_group: "ticks, dials & gears", duration_s: 0.185, peak_frac: 0.78, pitched: false, atmosphere: false },
    PresetMeta { name: "dial_detent", family: "mechanical", use_group: "ticks, dials & gears", duration_s: 0.040, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "scroll_wheel", family: "mechanical", use_group: "ticks, dials & gears", duration_s: 0.135, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "clock_tock", family: "mechanical", use_group: "ticks, dials & gears", duration_s: 0.048, peak_frac: 0.07, pitched: false, atmosphere: false },
    PresetMeta { name: "shutter", family: "mechanical", use_group: "camera, latch & relay", duration_s: 0.115, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "latch", family: "mechanical", use_group: "camera, latch & relay", duration_s: 0.095, peak_frac: 0.36, pitched: false, atmosphere: false },
    PresetMeta { name: "relay_click", family: "mechanical", use_group: "camera, latch & relay", duration_s: 0.064, peak_frac: 0.10, pitched: false, atmosphere: false },
    PresetMeta { name: "lens_focus", family: "mechanical", use_group: "camera, latch & relay", duration_s: 0.165, peak_frac: 0.76, pitched: false, atmosphere: false },
    PresetMeta { name: "coin_drop", family: "mechanical", use_group: "camera, latch & relay", duration_s: 0.380, peak_frac: 0.06, pitched: false, atmosphere: false },

    PresetMeta { name: "whoosh_soft", family: "motion", use_group: "page & card transitions", duration_s: 0.310, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "whoosh_fast", family: "motion", use_group: "page & card transitions", duration_s: 0.155, peak_frac: 0.44, pitched: false, atmosphere: false },
    PresetMeta { name: "swipe_clean", family: "motion", use_group: "page & card transitions", duration_s: 0.185, peak_frac: 0.46, pitched: false, atmosphere: false },
    PresetMeta { name: "swipe_silky", family: "motion", use_group: "page & card transitions", duration_s: 0.270, peak_frac: 0.52, pitched: false, atmosphere: false },
    PresetMeta { name: "card_slide", family: "motion", use_group: "page & card transitions", duration_s: 0.215, peak_frac: 0.74, pitched: false, atmosphere: false },
    PresetMeta { name: "page_turn", family: "motion", use_group: "page & card transitions", duration_s: 0.320, peak_frac: 0.42, pitched: false, atmosphere: false },
    PresetMeta { name: "drawer_slide", family: "motion", use_group: "page & card transitions", duration_s: 0.295, peak_frac: 0.82, pitched: false, atmosphere: false },
    PresetMeta { name: "zoom_whoosh", family: "motion", use_group: "page & card transitions", duration_s: 0.245, peak_frac: 0.54, pitched: false, atmosphere: false },
    PresetMeta { name: "whoosh_deep", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.540, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "air_puff", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.220, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "flyby_jet", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.620, peak_frac: 0.48, pitched: false, atmosphere: false },
    PresetMeta { name: "blade_slice", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.205, peak_frac: 0.36, pitched: false, atmosphere: false },
    PresetMeta { name: "whip_crack", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.195, peak_frac: 0.76, pitched: false, atmosphere: false },
    PresetMeta { name: "wind_gust_pass", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.590, peak_frac: 0.52, pitched: false, atmosphere: false },
    PresetMeta { name: "vapor_hiss", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.480, peak_frac: 0.10, pitched: false, atmosphere: false },
    PresetMeta { name: "sub_swell_pass", family: "motion", use_group: "cinematic & air sweeps", duration_s: 0.500, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "riser", family: "motion", use_group: "risers & buildups", duration_s: 1.100, peak_frac: 0.94, pitched: false, atmosphere: false },
    PresetMeta { name: "reverse_swell", family: "motion", use_group: "risers & buildups", duration_s: 0.750, peak_frac: 0.95, pitched: false, atmosphere: false },
    PresetMeta { name: "riser_tonal", family: "motion", use_group: "risers & buildups", duration_s: 0.960, peak_frac: 0.93, pitched: false, atmosphere: false },
    PresetMeta { name: "riser_analog", family: "motion", use_group: "risers & buildups", duration_s: 1.200, peak_frac: 0.94, pitched: false, atmosphere: false },
    PresetMeta { name: "riser_shimmer", family: "motion", use_group: "risers & buildups", duration_s: 0.860, peak_frac: 0.93, pitched: false, atmosphere: false },
    PresetMeta { name: "riser_digital", family: "motion", use_group: "risers & buildups", duration_s: 0.790, peak_frac: 0.94, pitched: false, atmosphere: false },
    PresetMeta { name: "reverse_cymbal", family: "motion", use_group: "risers & buildups", duration_s: 0.890, peak_frac: 0.95, pitched: false, atmosphere: false },
    PresetMeta { name: "tension_pull", family: "motion", use_group: "risers & buildups", duration_s: 0.920, peak_frac: 0.92, pitched: false, atmosphere: false },
    PresetMeta { name: "faller", family: "motion", use_group: "drops, stops & tails", duration_s: 0.850, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "tape_stop", family: "motion", use_group: "drops, stops & tails", duration_s: 0.560, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "vinyl_brake", family: "motion", use_group: "drops, stops & tails", duration_s: 0.430, peak_frac: 0.10, pitched: false, atmosphere: false },
    PresetMeta { name: "power_down", family: "motion", use_group: "drops, stops & tails", duration_s: 0.660, peak_frac: 0.07, pitched: false, atmosphere: false },
    PresetMeta { name: "power_up", family: "motion", use_group: "drops, stops & tails", duration_s: 0.590, peak_frac: 0.88, pitched: false, atmosphere: false },
    PresetMeta { name: "impact_tail", family: "motion", use_group: "drops, stops & tails", duration_s: 0.950, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "sub_dive", family: "motion", use_group: "drops, stops & tails", duration_s: 0.720, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "glitch_burst", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.180, peak_frac: 0.12, pitched: false, atmosphere: false },
    PresetMeta { name: "data_zip", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.165, peak_frac: 0.55, pitched: false, atmosphere: false },
    PresetMeta { name: "bit_wipe", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.255, peak_frac: 0.48, pitched: false, atmosphere: false },
    PresetMeta { name: "scan_sweep", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.345, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "warp_phase", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.425, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "modem_chirp", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.215, peak_frac: 0.32, pitched: false, atmosphere: false },
    PresetMeta { name: "portal_shift", family: "motion", use_group: "glitch & digital transitions", duration_s: 0.485, peak_frac: 0.50, pitched: false, atmosphere: false },
    PresetMeta { name: "fabric_snap", family: "motion", use_group: "tactile & mechanical transitions", duration_s: 0.165, peak_frac: 0.22, pitched: false, atmosphere: false },
    PresetMeta { name: "zip_fast", family: "motion", use_group: "tactile & mechanical transitions", duration_s: 0.195, peak_frac: 0.60, pitched: false, atmosphere: false },
    PresetMeta { name: "velcro_rip", family: "motion", use_group: "tactile & mechanical transitions", duration_s: 0.360, peak_frac: 0.45, pitched: false, atmosphere: false },
    PresetMeta { name: "mech_slide", family: "motion", use_group: "tactile & mechanical transitions", duration_s: 0.265, peak_frac: 0.78, pitched: false, atmosphere: false },
    PresetMeta { name: "gear_whir", family: "motion", use_group: "tactile & mechanical transitions", duration_s: 0.355, peak_frac: 0.44, pitched: false, atmosphere: false },
    PresetMeta { name: "tonal_swoosh", family: "motion", use_group: "tactile & mechanical transitions", duration_s: 0.325, peak_frac: 0.50, pitched: false, atmosphere: false },

    PresetMeta { name: "wood_tap", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.095, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "wood_thud", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.195, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "ceramic_tap", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.160, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "stone_thud", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.260, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "bamboo_clack", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.115, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "wood_creak", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.480, peak_frac: 0.48, pitched: false, atmosphere: false },
    PresetMeta { name: "gravel_crunch", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.285, peak_frac: 0.34, pitched: false, atmosphere: false },
    PresetMeta { name: "pebble_clink", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.115, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "clay_pot", family: "material", use_group: "wood, stone & ceramic", duration_s: 0.180, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "glass_ping", family: "material", use_group: "glass & metal", duration_s: 0.420, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "glass_chime", family: "material", use_group: "glass & metal", duration_s: 0.950, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "metal_clink", family: "material", use_group: "glass & metal", duration_s: 0.380, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "metal_gong", family: "material", use_group: "glass & metal", duration_s: 1.650, peak_frac: 0.10, pitched: false, atmosphere: false },
    PresetMeta { name: "crystal_sparkle", family: "material", use_group: "glass & metal", duration_s: 0.520, peak_frac: 0.28, pitched: false, atmosphere: false },
    PresetMeta { name: "bottle_pop", family: "material", use_group: "glass & metal", duration_s: 0.150, peak_frac: 0.12, pitched: false, atmosphere: false },
    PresetMeta { name: "tin_tap", family: "material", use_group: "glass & metal", duration_s: 0.215, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "anvil_ring", family: "material", use_group: "glass & metal", duration_s: 0.780, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "chain_rattle", family: "material", use_group: "glass & metal", duration_s: 0.365, peak_frac: 0.32, pitched: false, atmosphere: false },
    PresetMeta { name: "paper_flick", family: "material", use_group: "paper, fabric & organic", duration_s: 0.075, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "paper_rustle", family: "material", use_group: "paper, fabric & organic", duration_s: 0.340, peak_frac: 0.42, pitched: false, atmosphere: false },
    PresetMeta { name: "cloth_brush", family: "material", use_group: "paper, fabric & organic", duration_s: 0.260, peak_frac: 0.35, pitched: false, atmosphere: false },
    PresetMeta { name: "crust_crack", family: "material", use_group: "paper, fabric & organic", duration_s: 0.160, peak_frac: 0.25, pitched: false, atmosphere: false },
    PresetMeta { name: "ice_crack", family: "material", use_group: "paper, fabric & organic", duration_s: 0.325, peak_frac: 0.28, pitched: false, atmosphere: false },
    PresetMeta { name: "water_drop", family: "material", use_group: "water & electric", duration_s: 0.140, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "water_splash", family: "material", use_group: "water & electric", duration_s: 0.480, peak_frac: 0.12, pitched: false, atmosphere: false },
    PresetMeta { name: "bubble_pop", family: "material", use_group: "water & electric", duration_s: 0.210, peak_frac: 0.20, pitched: false, atmosphere: false },
    PresetMeta { name: "spark_zap", family: "material", use_group: "water & electric", duration_s: 0.110, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "static_snap", family: "material", use_group: "water & electric", duration_s: 0.068, peak_frac: 0.10, pitched: false, atmosphere: false },

    PresetMeta { name: "sub_hit", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 0.480, peak_frac: 0.03, pitched: false, atmosphere: false },
    PresetMeta { name: "boom", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 1.500, peak_frac: 0.03, pitched: false, atmosphere: false },
    PresetMeta { name: "sub_drop", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 1.150, peak_frac: 0.03, pitched: false, atmosphere: false },
    PresetMeta { name: "cine_hit", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 0.860, peak_frac: 0.03, pitched: false, atmosphere: false },
    PresetMeta { name: "chest_thump", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 0.225, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "door_slam", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 0.365, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "metal_slam", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 0.445, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "cardboard_thump", family: "impact", use_group: "heavy & cinematic impacts", duration_s: 0.185, peak_frac: 0.07, pitched: false, atmosphere: false },
    PresetMeta { name: "kick", family: "impact", use_group: "percussion & accents", duration_s: 0.200, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "snare_brush", family: "impact", use_group: "percussion & accents", duration_s: 0.200, peak_frac: 0.06, pitched: false, atmosphere: false },
    PresetMeta { name: "rimshot", family: "impact", use_group: "percussion & accents", duration_s: 0.090, peak_frac: 0.04, pitched: false, atmosphere: false },
    PresetMeta { name: "pop", family: "impact", use_group: "percussion & accents", duration_s: 0.075, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "finger_snap", family: "impact", use_group: "percussion & accents", duration_s: 0.088, peak_frac: 0.08, pitched: false, atmosphere: false },
    PresetMeta { name: "hand_clap", family: "impact", use_group: "percussion & accents", duration_s: 0.195, peak_frac: 0.14, pitched: false, atmosphere: false },
    PresetMeta { name: "woodblock", family: "impact", use_group: "percussion & accents", duration_s: 0.118, peak_frac: 0.05, pitched: false, atmosphere: false },
    PresetMeta { name: "tambourine", family: "impact", use_group: "percussion & accents", duration_s: 0.265, peak_frac: 0.08, pitched: false, atmosphere: false },

    PresetMeta { name: "chime", family: "tonal", use_group: "melodic percussion & bells", duration_s: 0.750, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "marimba", family: "tonal", use_group: "melodic percussion & bells", duration_s: 0.550, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "kalimba", family: "tonal", use_group: "melodic percussion & bells", duration_s: 0.650, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "bell", family: "tonal", use_group: "melodic percussion & bells", duration_s: 1.200, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "vibraphone", family: "tonal", use_group: "melodic percussion & bells", duration_s: 1.100, peak_frac: 0.05, pitched: true, atmosphere: false },
    PresetMeta { name: "glockenspiel", family: "tonal", use_group: "melodic percussion & bells", duration_s: 0.700, peak_frac: 0.03, pitched: true, atmosphere: false },
    PresetMeta { name: "steel_drum", family: "tonal", use_group: "melodic percussion & bells", duration_s: 0.620, peak_frac: 0.08, pitched: true, atmosphere: false },
    PresetMeta { name: "pluck", family: "tonal", use_group: "plucked strings", duration_s: 0.850, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "harp_pluck", family: "tonal", use_group: "plucked strings", duration_s: 1.150, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "pizzicato", family: "tonal", use_group: "plucked strings", duration_s: 0.240, peak_frac: 0.05, pitched: true, atmosphere: false },
    PresetMeta { name: "koto_pluck", family: "tonal", use_group: "plucked strings", duration_s: 0.720, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "muted_guitar", family: "tonal", use_group: "plucked strings", duration_s: 0.220, peak_frac: 0.06, pitched: true, atmosphere: false },
    PresetMeta { name: "synth_ping", family: "tonal", use_group: "synths, keys & brass", duration_s: 0.550, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "brass_stab", family: "tonal", use_group: "synths, keys & brass", duration_s: 0.480, peak_frac: 0.08, pitched: true, atmosphere: false },
    PresetMeta { name: "pad_chord", family: "tonal", use_group: "synths, keys & brass", duration_s: 2.200, peak_frac: 0.42, pitched: true, atmosphere: false },
    PresetMeta { name: "bass_note", family: "tonal", use_group: "synths, keys & brass", duration_s: 1.100, peak_frac: 0.05, pitched: true, atmosphere: false },
    PresetMeta { name: "epiano_tone", family: "tonal", use_group: "synths, keys & brass", duration_s: 0.950, peak_frac: 0.04, pitched: true, atmosphere: false },
    PresetMeta { name: "flute_breath", family: "tonal", use_group: "synths, keys & brass", duration_s: 0.820, peak_frac: 0.22, pitched: true, atmosphere: false },
    PresetMeta { name: "synth_arp", family: "tonal", use_group: "synths, keys & brass", duration_s: 0.520, peak_frac: 0.50, pitched: true, atmosphere: false },
    PresetMeta { name: "glass_harp", family: "tonal", use_group: "synths, keys & brass", duration_s: 1.350, peak_frac: 0.44, pitched: true, atmosphere: false },

    PresetMeta { name: "room_tone", family: "atmosphere", use_group: "room, analog & urban beds", duration_s: 3.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "vinyl_crackle", family: "atmosphere", use_group: "room, analog & urban beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "tape_hum", family: "atmosphere", use_group: "room, analog & urban beds", duration_s: 3.500, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "server_hum", family: "atmosphere", use_group: "room, analog & urban beds", duration_s: 3.500, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "fluorescent_buzz", family: "atmosphere", use_group: "room, analog & urban beds", duration_s: 3.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "cafe_murmur", family: "atmosphere", use_group: "room, analog & urban beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "wind", family: "atmosphere", use_group: "nature & organic beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "ocean", family: "atmosphere", use_group: "nature & organic beds", duration_s: 4.500, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "rain", family: "atmosphere", use_group: "nature & organic beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "fire_crackle", family: "atmosphere", use_group: "nature & organic beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "underwater_bed", family: "atmosphere", use_group: "nature & organic beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "night_crickets", family: "atmosphere", use_group: "nature & organic beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
    PresetMeta { name: "drone", family: "atmosphere", use_group: "musical & tonal beds", duration_s: 4.000, peak_frac: 0.50, pitched: true, atmosphere: true },
    PresetMeta { name: "pulse_bed", family: "atmosphere", use_group: "musical & tonal beds", duration_s: 4.000, peak_frac: 0.50, pitched: true, atmosphere: true },
    PresetMeta { name: "shimmer_bed", family: "atmosphere", use_group: "musical & tonal beds", duration_s: 4.000, peak_frac: 0.50, pitched: true, atmosphere: true },
    PresetMeta { name: "sub_rumble_bed", family: "atmosphere", use_group: "musical & tonal beds", duration_s: 4.000, peak_frac: 0.50, pitched: false, atmosphere: true },
];

pub const SFX_PRESETS: &[&str] = &[
    "click",
    "whoosh",
    "btn_pill", "btn_glass", "btn_rubber", "btn_crisp", "btn_bubble", "btn_wood",
    "toggle_on", "toggle_off", "switch_flip", "switch_heavy", "checkbox_pop",
    "ui_hover", "ui_focus", "tab_switch", "menu_open", "modal_in", "modal_out",
    "ui_confirm", "ui_success", "ui_notify", "ui_badge", "ui_copy", "ui_send",
    "ui_error", "ui_warn", "ui_cancel", "ui_delete", "ui_undo",
    "click_soft", "click_hard", "mouse_double", "trackpad_tap", "pen_click",
    "key_tap", "key_mech", "typewriter", "key_thock", "spacebar_thud",
    "tick", "ratchet", "dial_detent", "scroll_wheel", "clock_tock",
    "shutter", "latch", "relay_click", "lens_focus", "coin_drop",
    "whoosh_soft", "whoosh_fast", "swipe_clean", "swipe_silky", "card_slide", "page_turn", "drawer_slide", "zoom_whoosh",
    "whoosh_deep", "air_puff", "flyby_jet", "blade_slice", "whip_crack", "wind_gust_pass", "vapor_hiss", "sub_swell_pass",
    "riser", "reverse_swell", "riser_tonal", "riser_analog", "riser_shimmer", "riser_digital", "reverse_cymbal", "tension_pull",
    "faller", "tape_stop", "vinyl_brake", "power_down", "power_up", "impact_tail", "sub_dive",
    "glitch_burst", "data_zip", "bit_wipe", "scan_sweep", "warp_phase", "modem_chirp", "portal_shift",
    "fabric_snap", "zip_fast", "velcro_rip", "mech_slide", "gear_whir", "tonal_swoosh",
    "wood_tap", "wood_thud", "ceramic_tap", "stone_thud", "bamboo_clack", "wood_creak", "gravel_crunch", "pebble_clink", "clay_pot",
    "glass_ping", "glass_chime", "metal_clink", "metal_gong", "crystal_sparkle", "bottle_pop", "tin_tap", "anvil_ring", "chain_rattle",
    "paper_flick", "paper_rustle", "cloth_brush", "crust_crack", "ice_crack",
    "water_drop", "water_splash", "bubble_pop", "spark_zap", "static_snap",
    "sub_hit", "boom", "sub_drop", "cine_hit", "chest_thump", "door_slam", "metal_slam", "cardboard_thump",
    "kick", "snare_brush", "rimshot", "pop", "finger_snap", "hand_clap", "woodblock", "tambourine",
    "chime", "marimba", "kalimba", "bell", "vibraphone", "glockenspiel", "steel_drum",
    "pluck", "harp_pluck", "pizzicato", "koto_pluck", "muted_guitar",
    "synth_ping", "brass_stab", "pad_chord", "bass_note", "epiano_tone", "flute_breath", "synth_arp", "glass_harp",
    "room_tone", "vinyl_crackle", "tape_hum", "server_hum", "fluorescent_buzz", "cafe_murmur",
    "wind", "ocean", "rain", "fire_crackle", "underwater_bed", "night_crickets",
    "drone", "pulse_bed", "shimmer_bed", "sub_rumble_bed",
];

pub fn lookup_preset(canonical: &str) -> Option<&'static PresetMeta> {
    PRESET_CATALOG.iter().find(|p| p.name == canonical)
}

pub fn canonical_sfx_name(raw: &str) -> Option<&'static str> {
    let key = raw.trim().strip_prefix("sfx:").unwrap_or(raw.trim());
    let lower = key.to_ascii_lowercase();
    match lower.as_str() {
        "click" => return Some("click_soft"),
        "key" => return Some("key_tap"),
        "whoosh" => return Some("whoosh_soft"),
        "whip" => return Some("whoosh_fast"),
        "impact" => return Some("sub_hit"),
        _ => {}
    }
    PRESET_CATALOG
        .iter()
        .find(|p| p.name == lower)
        .map(|p| p.name)
}

pub fn default_preset_duration(name: &str) -> f64 {
    lookup_preset(name).map(|p| p.duration_s).unwrap_or(0.25)
}

pub fn preset_peak_fraction(name: &str) -> f64 {
    lookup_preset(name).map(|p| p.peak_frac).unwrap_or(0.04)
}

pub fn is_valid_sfx(raw: &str) -> bool {
    canonical_sfx_name(raw).is_some()
}

pub fn is_atmosphere_preset(raw: &str) -> bool {
    canonical_sfx_name(raw)
        .and_then(lookup_preset)
        .map(|p| p.atmosphere)
        .unwrap_or(false)
}

pub fn is_valid_material(raw: &str) -> bool {
    let k = raw.trim().to_ascii_lowercase();
    SFX_MATERIALS.contains(&k.as_str())
}

pub fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub fn sfx_catalog_info() -> Vec<SfxPresetInfo> {
    PRESET_CATALOG
        .iter()
        .map(|p| SfxPresetInfo {
            name: p.name,
            category: p.family,
            use_group: p.use_group,
            duration_s: round3(p.duration_s),
            peak_s: round3(p.duration_s * p.peak_frac),
            pitched: p.pitched,
            atmosphere: p.atmosphere,
        })
        .collect()
}

pub fn sfx_catalog_by_category() -> Vec<SfxCategoryInfo> {
    let mut out: Vec<SfxCategoryInfo> = Vec::new();
    for p in PRESET_CATALOG {
        if let Some(cat) = out.iter_mut().find(|c| c.category == p.family) {
            cat.presets.push(p.name);
        } else {
            out.push(SfxCategoryInfo {
                category: p.family,
                presets: vec![p.name],
            });
        }
    }
    out
}

pub fn sfx_catalog_by_use() -> Vec<SfxUseGroupInfo> {
    let mut out: Vec<SfxUseGroupInfo> = Vec::new();
    for p in PRESET_CATALOG {
        if let Some(grp) = out.iter_mut().find(|g| g.use_group == p.use_group) {
            grp.presets.push(p.name);
        } else {
            out.push(SfxUseGroupInfo {
                use_group: p.use_group,
                family: p.family,
                presets: vec![p.name],
            });
        }
    }
    out
}
