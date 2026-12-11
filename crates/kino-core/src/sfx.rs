use anyhow::{anyhow, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

const SAMPLE_RATE: u32 = 48_000;
const SR: f64 = 48_000.0;

pub const SFX_PRESETS: &[&str] = &[
    "click",
    "click_soft",
    "click_hard",
    "key_tap",
    "key_mech",
    "tick",
    "shutter",
    "latch",
    "ratchet",
    "typewriter",
    "wood_tap",
    "wood_thud",
    "glass_ping",
    "glass_chime",
    "ceramic_tap",
    "metal_clink",
    "metal_gong",
    "paper_flick",
    "paper_rustle",
    "stone_thud",
    "cloth_brush",
    "water_drop",
    "water_splash",
    "crust_crack",
    "spark_zap",
    "whoosh",
    "whoosh_soft",
    "whoosh_fast",
    "whoosh_deep",
    "air_puff",
    "riser",
    "faller",
    "reverse_swell",
    "glitch_burst",
    "sub_hit",
    "boom",
    "kick",
    "snare_brush",
    "rimshot",
    "pop",
    "chime",
    "marimba",
    "pluck",
    "bell",
    "kalimba",
    "brass_stab",
    "synth_ping",
    "pad_chord",
    "bass_note",
    "room_tone",
    "wind",
    "ocean",
    "rain",
    "fire_crackle",
    "vinyl_crackle",
    "tape_hum",
    "drone",
    "pulse_bed",
];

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

#[derive(Debug, Clone, Serialize)]
pub struct SfxCategoryInfo {
    pub category: &'static str,
    pub presets: &'static [&'static str],
}

#[derive(Debug, Clone, Serialize)]
pub struct SfxPresetInfo {
    pub name: &'static str,
    pub category: &'static str,
    pub duration_s: f64,
    pub peak_s: f64,
    pub pitched: bool,
    pub atmosphere: bool,
}

pub fn sfx_seconds(raw: &str) -> Option<f64> {
    let name = canonical_sfx_name(raw)?;
    Some(default_preset_duration(name))
}

pub fn sfx_peak_seconds(raw: &str) -> Option<f64> {
    let name = canonical_sfx_name(raw)?;
    Some(round3(default_preset_duration(name) * preset_peak_fraction(name)))
}

pub fn sfx_params_duration_and_peak(params: &SfxParams) -> (f64, f64) {
    let base_dur = params
        .duration
        .or_else(|| params.synth.as_ref().and_then(|s| s.duration))
        .or_else(|| {
            params
                .preset
                .as_deref()
                .and_then(canonical_sfx_name)
                .map(default_preset_duration)
        })
        .unwrap_or_else(|| {
            params
                .layers
                .iter()
                .map(|l| l.delay.unwrap_or(0.0) + sfx_params_duration_and_peak(l).0)
                .fold(0.25_f64, f64::max)
        })
        .clamp(0.008, 60.0);

    let frac = if let Some(name) = params.preset.as_deref().and_then(canonical_sfx_name) {
        preset_peak_fraction(name)
    } else if let Some(syn) = &params.synth {
        let att = syn.attack.unwrap_or(0.006);
        (att / base_dur).clamp(0.01, 0.95)
    } else {
        0.08
    };

    let peak = if params.reverse {
        base_dur * (1.0 - frac).clamp(0.02, 0.98)
    } else {
        base_dur * frac
    };

    let total_dur = if let Some(sp) = params.space.filter(|&s| s > 0.005) {
        base_dur + 0.25 + sp.clamp(0.0, 1.0) * 1.45
    } else {
        base_dur
    };
    (round3(total_dur), round3(peak))
}

pub fn sfx_catalog_info() -> Vec<SfxPresetInfo> {
    let mut out = Vec::new();
    for cat in sfx_catalog_by_category() {
        for &name in cat.presets {
            let dur = default_preset_duration(name);
            let peak = round3(dur * preset_peak_fraction(name));
            out.push(SfxPresetInfo {
                name,
                category: cat.category,
                duration_s: round3(dur),
                peak_s: peak,
                pitched: cat.category == "tonal" || matches!(name, "drone" | "pulse_bed"),
                atmosphere: cat.category == "atmosphere",
            });
        }
    }
    out
}

fn preset_peak_fraction(name: &str) -> f64 {
    match name {
        "riser" => 0.94,
        "reverse_swell" => 0.95,
        "whoosh_soft" | "whoosh_fast" | "whoosh_deep" | "paper_rustle" | "cloth_brush" => 0.50,
        "pad_chord" => 0.42,
        "room_tone" | "wind" | "ocean" | "rain" | "fire_crackle" | "vinyl_crackle"
        | "tape_hum" | "drone" | "pulse_bed" => 0.50,
        "latch" => 0.36,
        "shutter" => 0.08,
        "ratchet" => 0.72,
        "crust_crack" => 0.25,
        "water_drop" => 0.14,
        "water_splash" => 0.12,
        "metal_gong" => 0.10,
        "brass_stab" => 0.08,
        "air_puff" => 0.08,
        "faller" => 0.05,
        "boom" => 0.03,
        "sub_hit" => 0.03,
        _ => 0.04,
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub fn sfx_catalog_by_category() -> Vec<SfxCategoryInfo> {
    vec![
        SfxCategoryInfo {
            category: "mechanical",
            presets: &[
                "click_soft",
                "click_hard",
                "key_tap",
                "key_mech",
                "tick",
                "shutter",
                "latch",
                "ratchet",
                "typewriter",
            ],
        },
        SfxCategoryInfo {
            category: "material",
            presets: &[
                "wood_tap",
                "wood_thud",
                "glass_ping",
                "glass_chime",
                "ceramic_tap",
                "metal_clink",
                "metal_gong",
                "paper_flick",
                "paper_rustle",
                "stone_thud",
                "cloth_brush",
                "water_drop",
                "water_splash",
                "crust_crack",
                "spark_zap",
            ],
        },
        SfxCategoryInfo {
            category: "motion",
            presets: &[
                "whoosh_soft",
                "whoosh_fast",
                "whoosh_deep",
                "air_puff",
                "riser",
                "faller",
                "reverse_swell",
                "glitch_burst",
            ],
        },
        SfxCategoryInfo {
            category: "impact",
            presets: &["sub_hit", "boom", "kick", "snare_brush", "rimshot", "pop"],
        },
        SfxCategoryInfo {
            category: "tonal",
            presets: &[
                "chime",
                "marimba",
                "pluck",
                "bell",
                "kalimba",
                "brass_stab",
                "synth_ping",
                "pad_chord",
                "bass_note",
            ],
        },
        SfxCategoryInfo {
            category: "atmosphere",
            presets: &[
                "room_tone",
                "wind",
                "ocean",
                "rain",
                "fire_crackle",
                "vinyl_crackle",
                "tape_hum",
                "drone",
                "pulse_bed",
            ],
        },
    ]
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SynthSpec {
    #[serde(default = "default_synth_wave")]
    pub wave: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq_to: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_index: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutoff: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutoff_to: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub q: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sustain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detune: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

fn default_synth_wave() -> String {
    "sine".to_string()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SfxParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chord: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strum: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damping: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pan_to: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vary: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synth: Option<SynthSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<SfxParams>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SfxSpec {
    Preset(String),
    Detailed(Box<SfxParams>),
}

impl SfxSpec {
    pub fn to_params(&self) -> SfxParams {
        match self {
            SfxSpec::Preset(name) => SfxParams {
                preset: Some(name.clone()),
                ..Default::default()
            },
            SfxSpec::Detailed(p) => (**p).clone(),
        }
    }
}

pub fn canonical_sfx_name(raw: &str) -> Option<&'static str> {
    let key = raw.trim().strip_prefix("sfx:").unwrap_or(raw.trim());
    match key.to_ascii_lowercase().as_str() {
        "click" | "click_soft" => Some("click_soft"),
        "click_hard" => Some("click_hard"),
        "key_tap" | "key" => Some("key_tap"),
        "key_mech" => Some("key_mech"),
        "tick" => Some("tick"),
        "shutter" => Some("shutter"),
        "latch" => Some("latch"),
        "ratchet" => Some("ratchet"),
        "typewriter" => Some("typewriter"),
        "wood_tap" => Some("wood_tap"),
        "wood_thud" => Some("wood_thud"),
        "glass_ping" => Some("glass_ping"),
        "glass_chime" => Some("glass_chime"),
        "ceramic_tap" => Some("ceramic_tap"),
        "metal_clink" => Some("metal_clink"),
        "metal_gong" => Some("metal_gong"),
        "paper_flick" => Some("paper_flick"),
        "paper_rustle" => Some("paper_rustle"),
        "stone_thud" => Some("stone_thud"),
        "cloth_brush" => Some("cloth_brush"),
        "water_drop" => Some("water_drop"),
        "water_splash" => Some("water_splash"),
        "crust_crack" => Some("crust_crack"),
        "spark_zap" => Some("spark_zap"),
        "whoosh" | "whoosh_soft" => Some("whoosh_soft"),
        "whoosh_fast" | "whip" => Some("whoosh_fast"),
        "whoosh_deep" => Some("whoosh_deep"),
        "air_puff" => Some("air_puff"),
        "riser" => Some("riser"),
        "faller" => Some("faller"),
        "reverse_swell" => Some("reverse_swell"),
        "glitch_burst" => Some("glitch_burst"),
        "sub_hit" | "impact" => Some("sub_hit"),
        "boom" => Some("boom"),
        "kick" => Some("kick"),
        "snare_brush" => Some("snare_brush"),
        "rimshot" => Some("rimshot"),
        "pop" => Some("pop"),
        "chime" => Some("chime"),
        "marimba" => Some("marimba"),
        "pluck" => Some("pluck"),
        "bell" => Some("bell"),
        "kalimba" => Some("kalimba"),
        "brass_stab" => Some("brass_stab"),
        "synth_ping" => Some("synth_ping"),
        "pad_chord" => Some("pad_chord"),
        "bass_note" => Some("bass_note"),
        "room_tone" => Some("room_tone"),
        "wind" => Some("wind"),
        "ocean" => Some("ocean"),
        "rain" => Some("rain"),
        "fire_crackle" => Some("fire_crackle"),
        "vinyl_crackle" => Some("vinyl_crackle"),
        "tape_hum" => Some("tape_hum"),
        "drone" => Some("drone"),
        "pulse_bed" => Some("pulse_bed"),
        _ => None,
    }
}

pub fn is_valid_sfx(raw: &str) -> bool {
    canonical_sfx_name(raw).is_some()
}

pub fn is_atmosphere_preset(raw: &str) -> bool {
    matches!(
        canonical_sfx_name(raw),
        Some(
            "room_tone"
                | "wind"
                | "ocean"
                | "rain"
                | "fire_crackle"
                | "vinyl_crackle"
                | "tape_hum"
                | "drone"
                | "pulse_bed"
        )
    )
}

pub fn is_valid_material(raw: &str) -> bool {
    let k = raw.trim().to_ascii_lowercase();
    SFX_MATERIALS.contains(&k.as_str())
}

pub fn parse_note_hz(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(hz) = s.parse::<f64>() {
        if hz.is_finite() && hz > 8.0 && hz < 20_000.0 {
            return Some(hz);
        }
        return None;
    }
    let bytes = s.as_bytes();
    let base: i32 = match bytes[0].to_ascii_uppercase() {
        b'C' => 0,
        b'D' => 2,
        b'E' => 4,
        b'F' => 5,
        b'G' => 7,
        b'A' => 9,
        b'B' => 11,
        _ => return None,
    };
    let mut idx = 1usize;
    let mut acc = 0i32;
    while idx < bytes.len() {
        match bytes[idx] {
            b'#' => {
                acc += 1;
                idx += 1;
            }
            b'b' | b'B' => {
                acc -= 1;
                idx += 1;
            }
            _ => break,
        }
    }
    let oct: i32 = s[idx..].parse().ok()?;
    if !(-1..=9).contains(&oct) {
        return None;
    }
    let midi = (oct + 1) * 12 + base + acc;
    Some(440.0 * 2.0_f64.powf((midi as f64 - 69.0) / 12.0))
}

pub fn validate_sfx_params(params: &SfxParams) -> Result<()> {
    if params.preset.is_none() && params.synth.is_none() && params.layers.is_empty() {
        return Err(anyhow!(
            "sfx specification needs `preset`, `synth`, or non-empty `layers`"
        ));
    }
    if let Some(p) = &params.preset {
        if canonical_sfx_name(p).is_none() {
            return Err(anyhow!(
                "unknown sfx preset `{p}`; run `kino sfx --list` or `kino schema sfx`"
            ));
        }
    }
    if let Some(n) = &params.note {
        if parse_note_hz(n).is_none() {
            return Err(anyhow!(
                "invalid musical note `{n}`; expected e.g. `C4`, `F#3`, `Bb5`"
            ));
        }
    }
    for n in &params.chord {
        if parse_note_hz(n).is_none() {
            return Err(anyhow!(
                "invalid chord note `{n}`; expected e.g. `D3`, `A3`, `F#4`"
            ));
        }
    }
    if let Some(f) = params.freq {
        if !f.is_finite() || f <= 8.0 || f >= 20_000.0 {
            return Err(anyhow!("sfx `freq` ({f}) must be between 8 and 20000 Hz"));
        }
    }
    if let Some(d) = params.duration {
        if !d.is_finite() || d < 0.008 || d > 60.0 {
            return Err(anyhow!("sfx `duration` ({d}) must be between 0.008 and 60.0s"));
        }
    }
    if let Some(m) = &params.material {
        if !is_valid_material(m) {
            return Err(anyhow!(
                "unknown sfx material `{m}`; valid materials: {}",
                SFX_MATERIALS.join(", ")
            ));
        }
    }
    if let Some(syn) = &params.synth {
        let w = syn.wave.trim().to_ascii_lowercase();
        if !SYNTH_WAVES.contains(&w.as_str()) {
            return Err(anyhow!(
                "unknown synth wave `{}`; valid waves: {}",
                syn.wave,
                SYNTH_WAVES.join(", ")
            ));
        }
        if let Some(n) = &syn.note {
            if parse_note_hz(n).is_none() {
                return Err(anyhow!("invalid synth note `{n}`"));
            }
        }
        if let Some(n) = &syn.note_to {
            if parse_note_hz(n).is_none() {
                return Err(anyhow!("invalid synth note_to `{n}`"));
            }
        }
        if let Some(fl) = &syn.filter {
            let fk = fl.trim().to_ascii_lowercase();
            if !SYNTH_FILTERS.contains(&fk.as_str()) {
                return Err(anyhow!(
                    "unknown synth filter `{fl}`; valid filters: {}",
                    SYNTH_FILTERS.join(", ")
                ));
            }
        }
    }
    for layer in &params.layers {
        validate_sfx_params(layer)?;
    }
    Ok(())
}

pub fn sfx_params_slug(params: &SfxParams) -> String {
    let base = params
        .preset
        .as_deref()
        .and_then(canonical_sfx_name)
        .or_else(|| params.synth.as_ref().map(|s| s.wave.as_str()))
        .unwrap_or("layered");
    let clean: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let json = serde_json::to_string(params).unwrap_or_default();
    let hash = fnv1a_64(json.as_bytes());
    format!("kino_sfx_{clean}_{hash:016x}.wav")
}

pub fn materialize_sfx_wav(raw: &str, dir: &Path) -> Result<PathBuf> {
    let name = canonical_sfx_name(raw).ok_or_else(|| {
        anyhow!(
            "unknown sfx preset `{raw}`; run `kino sfx --list` or `kino schema sfx`"
        )
    })?;
    let params = SfxParams {
        preset: Some(name.to_string()),
        ..Default::default()
    };
    materialize_sfx_params_wav(&params, dir)
}

pub fn materialize_sfx_params_wav(params: &SfxParams, dir: &Path) -> Result<PathBuf> {
    validate_sfx_params(params)?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(sfx_params_slug(params));
    if path.is_file()
        && std::fs::metadata(&path)
            .map(|m| m.len() > 44)
            .unwrap_or(false)
    {
        return Ok(path);
    }
    let wav = synthesize_sfx_params_wav(params)?;
    std::fs::write(&path, wav)?;
    Ok(path)
}

pub fn synthesize_sfx_wav(raw: &str) -> Option<Vec<u8>> {
    let name = canonical_sfx_name(raw)?;
    let params = SfxParams {
        preset: Some(name.to_string()),
        ..Default::default()
    };
    synthesize_sfx_params_wav(&params).ok()
}

pub fn synthesize_sfx_params_wav(params: &SfxParams) -> Result<Vec<u8>> {
    validate_sfx_params(params)?;
    let stereo = render_sfx_stereo(params)?;
    Ok(encode_wav_stereo_pcm16(&stereo, SAMPLE_RATE))
}

fn render_sfx_stereo(params: &SfxParams) -> Result<Vec<(f64, f64)>> {
    let base_seed = params.seed.unwrap_or(0x5A17_0001);
    let vary = params.vary.unwrap_or(0.0).clamp(0.0, 1.0);
    let mut vrng = Rng(base_seed ^ 0xA5A5_5A5A_1357_2468);
    let vary_pitch = if vary > 0.0 {
        vrng.next_f64() * 1.4 * vary
    } else {
        0.0
    };
    let vary_bright = if vary > 0.0 {
        vrng.next_f64() * 0.16 * vary
    } else {
        0.0
    };
    let vary_dur = if vary > 0.0 {
        1.0 + vrng.next_f64() * 0.10 * vary
    } else {
        1.0
    };

    let pitch_st = (params.pitch.unwrap_or(0.0) + vary_pitch).clamp(-36.0, 36.0);
    let brightness = (params.brightness.unwrap_or(0.5) + vary_bright).clamp(0.0, 1.0);
    let damping = params.damping.unwrap_or(0.5).clamp(0.0, 1.0);
    let pan_start = params.pan.unwrap_or(0.0).clamp(-1.0, 1.0);
    let pan_end = params.pan_to.unwrap_or(pan_start).clamp(-1.0, 1.0);
    let space = params.space.unwrap_or(0.0).clamp(0.0, 1.0);
    let drive = params.drive.unwrap_or(0.0).clamp(0.0, 1.0);

    let mut mix: Vec<(f64, f64)> = Vec::new();

    if params.preset.is_some() || params.synth.is_some() {
        let mut chord_hz: Vec<Option<f64>> = Vec::new();
        if !params.chord.is_empty() {
            for n in &params.chord {
                chord_hz.push(parse_note_hz(n));
            }
        } else if let Some(n) = &params.note {
            chord_hz.push(parse_note_hz(n));
        } else if let Some(f) = params.freq {
            chord_hz.push(Some(f));
        } else {
            chord_hz.push(None);
        }

        let strum = params.strum.unwrap_or(0.0).clamp(0.0, 2.0);
        let voice_count = chord_hz.len().max(1);
        let voice_gain = 1.0 / (voice_count as f64).sqrt();

        for (vi, hz_opt) in chord_hz.into_iter().enumerate() {
            let v_seed = base_seed.wrapping_add((vi as u64 + 1).wrapping_mul(0x9E37_79B9));
            let mut voice = if let Some(syn) = &params.synth {
                let dur = params
                    .duration
                    .or(syn.duration)
                    .unwrap_or(0.6)
                    .mul_add(vary_dur, 0.0)
                    .clamp(0.008, 60.0);
                render_custom_synth(
                    syn,
                    hz_opt,
                    pitch_st,
                    dur,
                    brightness,
                    damping,
                    pan_start,
                    pan_end,
                    v_seed,
                )
            } else {
                let name = canonical_sfx_name(params.preset.as_deref().unwrap_or("click_soft"))
                    .ok_or_else(|| anyhow!("unknown sfx preset"))?;
                let dur = params
                    .duration
                    .unwrap_or_else(|| default_preset_duration(name))
                    * vary_dur;
                let dur = dur.clamp(0.008, 60.0);
                let pitch_mul = 2.0_f64.powf(pitch_st / 12.0);
                let voice_pan_s = if voice_count > 1 && params.pan.is_none() {
                    let spread = (vi as f64 / (voice_count - 1) as f64) * 2.0 - 1.0;
                    spread * 0.35
                } else {
                    pan_start
                };
                let voice_pan_e = if voice_count > 1 && params.pan_to.is_none() {
                    voice_pan_s
                } else {
                    pan_end
                };
                render_preset(
                    name,
                    dur,
                    hz_opt,
                    pitch_mul,
                    brightness,
                    damping,
                    voice_pan_s,
                    voice_pan_e,
                    params.bpm.unwrap_or(110.0),
                    v_seed,
                )
            };

            let delay_samples = (strum * vi as f64 * SR).round() as usize;
            let needed = delay_samples + voice.len();
            if mix.len() < needed {
                mix.resize(needed, (0.0, 0.0));
            }
            for (i, (l, r)) in voice.drain(..).enumerate() {
                mix[delay_samples + i].0 += l * voice_gain;
                mix[delay_samples + i].1 += r * voice_gain;
            }
        }
    }

    for (li, layer) in params.layers.iter().enumerate() {
        let mut child = layer.clone();
        if child.seed.is_none() {
            child.seed = Some(base_seed.wrapping_add((li as u64 + 17).wrapping_mul(0x517C_C1B7)));
        }
        if child.material.is_none() {
            child.material = params.material.clone();
        }
        let layer_buf = render_sfx_stereo(&child)?;
        let delay_samples = (child.delay.unwrap_or(0.0).max(0.0) * SR).round() as usize;
        let g = child.gain.unwrap_or(1.0).clamp(0.0, 4.0);
        let needed = delay_samples + layer_buf.len();
        if mix.len() < needed {
            mix.resize(needed, (0.0, 0.0));
        }
        for (i, (l, r)) in layer_buf.into_iter().enumerate() {
            mix[delay_samples + i].0 += l * g;
            mix[delay_samples + i].1 += r * g;
        }
    }

    if mix.is_empty() {
        mix.resize(1024, (0.0, 0.0));
    }

    if params.preset.is_none() && params.synth.is_none() {
        mix = apply_stereo_balance(mix, pan_start, pan_end);
    }

    if let Some(mat) = &params.material {
        let pitch_mul = 2.0_f64.powf(pitch_st / 12.0);
        apply_material_body(&mut mix, mat, pitch_mul, brightness, base_seed);
    }

    if (brightness - 0.5).abs() > 0.01 {
        apply_brightness(&mut mix, brightness);
    }

    if drive > 0.005 {
        apply_drive(&mut mix, drive);
    }

    if space > 0.005 {
        apply_stereo_reverb(&mut mix, space, brightness);
    }

    if params.reverse {
        mix.reverse();
        apply_edge_fades(&mut mix, 0.004, 0.008);
    } else {
        apply_edge_fades(&mut mix, 0.0008, 0.005);
    }

    let target_peak = if params
        .preset
        .as_deref()
        .map(is_atmosphere_preset)
        .unwrap_or(false)
    {
        0.55
    } else {
        0.82
    };
    normalize_stereo(&mut mix, target_peak);
    Ok(mix)
}

fn default_preset_duration(name: &str) -> f64 {
    match name {
        "click_soft" => 0.032,
        "click_hard" => 0.038,
        "key_tap" => 0.028,
        "key_mech" => 0.055,
        "tick" => 0.022,
        "shutter" => 0.115,
        "latch" => 0.095,
        "ratchet" => 0.16,
        "typewriter" => 0.085,
        "wood_tap" => 0.095,
        "wood_thud" => 0.19,
        "glass_ping" => 0.42,
        "glass_chime" => 0.95,
        "ceramic_tap" => 0.16,
        "metal_clink" => 0.38,
        "metal_gong" => 1.65,
        "paper_flick" => 0.075,
        "paper_rustle" => 0.34,
        "stone_thud" => 0.26,
        "cloth_brush" => 0.24,
        "water_drop" => 0.14,
        "water_splash" => 0.48,
        "crust_crack" => 0.16,
        "spark_zap" => 0.11,
        "whoosh_soft" => 0.30,
        "whoosh_fast" => 0.15,
        "whoosh_deep" => 0.52,
        "air_puff" => 0.22,
        "riser" => 1.10,
        "faller" => 0.85,
        "reverse_swell" => 0.75,
        "glitch_burst" => 0.18,
        "sub_hit" => 0.45,
        "boom" => 1.45,
        "kick" => 0.24,
        "snare_brush" => 0.20,
        "rimshot" => 0.09,
        "pop" => 0.085,
        "chime" => 0.75,
        "marimba" => 0.55,
        "pluck" => 0.85,
        "bell" => 1.20,
        "kalimba" => 0.65,
        "brass_stab" => 0.48,
        "synth_ping" => 0.55,
        "pad_chord" => 2.20,
        "bass_note" => 1.10,
        "room_tone" => 3.0,
        "wind" => 4.0,
        "ocean" => 4.5,
        "rain" => 4.0,
        "fire_crackle" => 4.0,
        "vinyl_crackle" => 4.0,
        "tape_hum" => 3.5,
        "drone" => 4.0,
        "pulse_bed" => 4.0,
        _ => 0.25,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_preset(
    name: &str,
    dur: f64,
    note_hz: Option<f64>,
    pitch_mul: f64,
    brightness: f64,
    damping: f64,
    pan_s: f64,
    pan_e: f64,
    bpm: f64,
    seed: u64,
) -> Vec<(f64, f64)> {
    let damp_scale = 0.35 + damping * 1.65;
    let tuned = |default_hz: f64| note_hz.unwrap_or(default_hz) * pitch_mul;
    let mono_to_stereo = |m: Vec<f64>| apply_stereo_pan(&m, pan_s, pan_e);

    match name {
        "click_soft" => mono_to_stereo(synth_click(dur, 1850.0 * pitch_mul, 220.0 * pitch_mul, 0.45, damp_scale, seed)),
        "click_hard" => mono_to_stereo(synth_click(dur, 3200.0 * pitch_mul, 310.0 * pitch_mul, 0.85, damp_scale, seed)),
        "key_tap" => mono_to_stereo(synth_click(dur, 2500.0 * pitch_mul, 360.0 * pitch_mul, 0.58, damp_scale, seed)),
        "key_mech" => mono_to_stereo(synth_key_mech(dur, pitch_mul, damp_scale, seed)),
        "tick" => mono_to_stereo(synth_tick(dur, pitch_mul, damp_scale)),
        "shutter" => mono_to_stereo(synth_shutter(dur, pitch_mul, damp_scale, seed)),
        "latch" => mono_to_stereo(synth_latch(dur, pitch_mul, damp_scale, seed)),
        "ratchet" => mono_to_stereo(synth_ratchet(dur, pitch_mul, damp_scale, seed)),
        "typewriter" => mono_to_stereo(synth_typewriter(dur, pitch_mul, damp_scale, seed)),

        "wood_tap" => mono_to_stereo(synth_modal(
            dur,
            tuned(320.0),
            &[(1.0, 1.0, 38.0), (2.38, 0.55, 62.0), (4.12, 0.28, 95.0), (6.3, 0.14, 140.0)],
            0.35,
            1800.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "wood_thud" => mono_to_stereo(synth_modal(
            dur,
            tuned(135.0),
            &[(1.0, 1.0, 18.0), (1.82, 0.65, 28.0), (3.15, 0.30, 48.0), (5.05, 0.12, 85.0)],
            0.55,
            850.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "glass_ping" => mono_to_stereo(synth_modal(
            dur,
            tuned(1480.0),
            &[(1.0, 1.0, 6.5), (2.71, 0.52, 11.5), (5.18, 0.25, 19.0), (7.84, 0.12, 28.0)],
            0.18,
            5200.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "glass_chime" => mono_to_stereo(synth_modal(
            dur,
            tuned(880.0),
            &[(1.0, 1.0, 2.8), (1.004, 0.55, 3.0), (2.32, 0.40, 5.4), (3.94, 0.22, 9.5), (6.11, 0.10, 16.0)],
            0.10,
            4000.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "ceramic_tap" => mono_to_stereo(synth_modal(
            dur,
            tuned(1120.0),
            &[(1.0, 1.0, 26.0), (1.93, 0.68, 38.0), (3.41, 0.42, 58.0), (5.6, 0.20, 95.0)],
            0.30,
            4200.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "metal_clink" => mono_to_stereo(synth_modal(
            dur,
            tuned(1650.0),
            &[(1.0, 0.9, 8.0), (1.47, 0.72, 10.5), (2.19, 0.55, 14.0), (3.63, 0.38, 22.0), (5.28, 0.22, 34.0)],
            0.25,
            6000.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "metal_gong" => synth_metal_gong(dur, tuned(146.83), damp_scale, pan_s, pan_e, seed),
        "paper_flick" => mono_to_stereo(synth_paper_flick(dur, pitch_mul, damp_scale, seed)),
        "paper_rustle" => synth_paper_rustle(dur, pitch_mul, pan_s, pan_e, seed),
        "stone_thud" => mono_to_stereo(synth_stone_thud(dur, tuned(92.0), damp_scale, seed)),
        "cloth_brush" => synth_cloth_brush(dur, pitch_mul, pan_s, pan_e, seed),
        "water_drop" => mono_to_stereo(synth_water_drop(dur, tuned(420.0), damp_scale, seed)),
        "water_splash" => synth_water_splash(dur, pitch_mul, pan_s, pan_e, seed),
        "crust_crack" => mono_to_stereo(synth_crust_crack(dur, pitch_mul, damp_scale, seed)),
        "spark_zap" => mono_to_stereo(synth_spark_zap(dur, pitch_mul, damp_scale, seed)),

        "whoosh_soft" => synth_whoosh(dur, 240.0 * pitch_mul, 1700.0 * pitch_mul, pan_s, pan_e, seed),
        "whoosh_fast" => synth_whoosh(dur, 440.0 * pitch_mul, 3400.0 * pitch_mul, pan_s, pan_e, seed),
        "whoosh_deep" => synth_whoosh(dur, 90.0 * pitch_mul, 760.0 * pitch_mul, pan_s, pan_e, seed),
        "air_puff" => mono_to_stereo(synth_air_puff(dur, pitch_mul, damp_scale, seed)),
        "riser" => synth_riser(dur, tuned(110.0), pan_s, pan_e, seed),
        "faller" => synth_faller(dur, tuned(440.0), pan_s, pan_e, seed),
        "reverse_swell" => synth_reverse_swell(dur, tuned(523.25), pan_s, pan_e, seed),
        "glitch_burst" => mono_to_stereo(synth_glitch_burst(dur, pitch_mul, seed)),

        "sub_hit" => mono_to_stereo(synth_sub_hit(dur, tuned(44.0), damp_scale, seed)),
        "boom" => synth_boom(dur, tuned(32.0), damp_scale, pan_s, pan_e, seed),
        "kick" => mono_to_stereo(synth_kick(dur, tuned(52.0), damp_scale, seed)),
        "snare_brush" => mono_to_stereo(synth_snare_brush(dur, pitch_mul, damp_scale, seed)),
        "rimshot" => mono_to_stereo(synth_rimshot(dur, tuned(460.0), damp_scale, seed)),
        "pop" => mono_to_stereo(synth_pop(dur, tuned(230.0), damp_scale)),

        "chime" => mono_to_stereo(synth_chime(dur, tuned(587.33), damp_scale)),
        "marimba" => mono_to_stereo(synth_modal(
            dur,
            tuned(261.63),
            &[(1.0, 1.0, 5.2), (3.98, 0.34, 14.0), (9.8, 0.12, 34.0)],
            0.22,
            1400.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "pluck" => mono_to_stereo(synth_karplus_strong(dur, tuned(220.0), brightness, damping, seed)),
        "bell" => mono_to_stereo(synth_fm_bell(dur, tuned(659.25), 2.756, 3.8, damp_scale)),
        "kalimba" => mono_to_stereo(synth_kalimba(dur, tuned(392.0), damp_scale, seed)),
        "brass_stab" => synth_brass_stab(dur, tuned(130.81), brightness, damp_scale, pan_s, pan_e),
        "synth_ping" => mono_to_stereo(synth_ping(dur, tuned(440.0), damp_scale)),
        "pad_chord" => synth_pad_chord(dur, tuned(130.81), note_hz.is_some(), brightness, pan_s, pan_e),
        "bass_note" => mono_to_stereo(synth_bass_note(dur, tuned(65.41), brightness, damp_scale)),

        "room_tone" => apply_stereo_balance(synth_room_tone(dur, pitch_mul, seed), pan_s, pan_e),
        "wind" => apply_stereo_balance(synth_wind(dur, pitch_mul, seed), pan_s, pan_e),
        "ocean" => apply_stereo_balance(synth_ocean(dur, pitch_mul, seed), pan_s, pan_e),
        "rain" => apply_stereo_balance(synth_rain(dur, pitch_mul, seed), pan_s, pan_e),
        "fire_crackle" => apply_stereo_balance(synth_fire_crackle(dur, pitch_mul, seed), pan_s, pan_e),
        "vinyl_crackle" => apply_stereo_balance(synth_vinyl_crackle(dur, pitch_mul, seed), pan_s, pan_e),
        "tape_hum" => apply_stereo_balance(synth_tape_hum(dur, pitch_mul, seed), pan_s, pan_e),
        "drone" => apply_stereo_balance(synth_drone(dur, tuned(73.42), brightness, seed), pan_s, pan_e),
        "pulse_bed" => apply_stereo_balance(synth_pulse_bed(dur, tuned(110.0), bpm, brightness, seed), pan_s, pan_e),
        _ => mono_to_stereo(synth_click(dur, 1850.0, 220.0, 0.45, damp_scale, seed)),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_custom_synth(
    syn: &SynthSpec,
    override_hz: Option<f64>,
    pitch_st: f64,
    dur: f64,
    brightness: f64,
    damping: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(64.0) as usize;
    let pitch_mul = 2.0_f64.powf(pitch_st / 12.0);
    let f0 = override_hz
        .or_else(|| syn.note.as_deref().and_then(parse_note_hz))
        .or(syn.freq)
        .unwrap_or(220.0)
        * pitch_mul;
    let f1 = syn
        .note_to
        .as_deref()
        .and_then(parse_note_hz)
        .or(syn.freq_to)
        .map(|f| f * pitch_mul)
        .unwrap_or(f0);

    let wave = syn.wave.trim().to_ascii_lowercase();
    if wave == "pluck" {
        let m = synth_karplus_strong(dur, f0, brightness, damping, seed);
        return apply_stereo_pan(&m, pan_s, pan_e);
    }
    if wave == "modal" {
        let modes: Vec<(f64, f64, f64)> = if syn.modes.is_empty() {
            vec![(1.0, 1.0, 6.0), (2.4, 0.5, 12.0), (4.3, 0.25, 22.0)]
        } else {
            syn.modes.iter().map(|m| (m[0], m[1], m[2])).collect()
        };
        let m = synth_modal(dur, f0, &modes, 0.25, f0 * 4.0, 0.35 + damping * 1.65, seed);
        return apply_stereo_pan(&m, pan_s, pan_e);
    }

    let att = syn.attack.unwrap_or(0.006).clamp(0.0004, dur * 0.8);
    let rel = syn.release.unwrap_or((dur * 0.25).min(0.25)).clamp(0.002, dur * 0.9);
    let dec = syn.decay.unwrap_or((dur * 0.3).min(0.3)).clamp(0.002, dur);
    let sus = syn.sustain.unwrap_or(0.65).clamp(0.0, 1.0);
    let detune_cents = syn.detune.unwrap_or(0.0).clamp(0.0, 50.0);
    let detune_ratio = 2.0_f64.powf(detune_cents / 1200.0);

    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xD1B5_4A32_D192_ED03);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut brown_l = 0.0;
    let mut brown_r = 0.0;
    let mut phase_l = 0.0;
    let mut phase_r = 0.0;
    let mut mod_phase = 0.0;
    let mod_ratio = syn.mod_ratio.unwrap_or(2.0);
    let mod_index = syn.mod_index.unwrap_or(2.5);

    let filter_kind = syn.filter.as_deref().map(|s| s.trim().to_ascii_lowercase());
    let cut0 = syn.cutoff.unwrap_or(2400.0).clamp(30.0, 18_000.0);
    let cut1 = syn.cutoff_to.unwrap_or(cut0).clamp(30.0, 18_000.0);
    let q = syn.q.unwrap_or(0.8).clamp(0.5, 16.0);
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();

    let mut out = Vec::with_capacity(n);
    let release_start = (dur - rel).max(att);

    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = f0 * (f1 / f0.max(1.0)).powf(u);
        let dt_l = (freq / detune_ratio) / SR;
        let dt_r = (freq * detune_ratio) / SR;

        let env = if t < att {
            t / att
        } else if t < release_start {
            let td = (t - att) / dec;
            sus + (1.0 - sus) * (-td * 3.0).exp()
        } else {
            let sus_at_rel = sus + (1.0 - sus) * (-((release_start - att) / dec) * 3.0).exp();
            let tr = ((t - release_start) / rel).clamp(0.0, 1.0);
            sus_at_rel * (1.0 - tr)
        };

        let (mut sl, mut sr) = match wave.as_str() {
            "sine" => {
                phase_l = (phase_l + dt_l) % 1.0;
                phase_r = (phase_r + dt_r) % 1.0;
                ((2.0 * PI * phase_l).sin(), (2.0 * PI * phase_r).sin())
            }
            "triangle" => {
                phase_l = (phase_l + dt_l) % 1.0;
                phase_r = (phase_r + dt_r) % 1.0;
                (
                    4.0 * (phase_l - 0.5).abs() - 1.0,
                    4.0 * (phase_r - 0.5).abs() - 1.0,
                )
            }
            "saw" => {
                phase_l = (phase_l + dt_l) % 1.0;
                phase_r = (phase_r + dt_r) % 1.0;
                (polyblep_saw(phase_l, dt_l), polyblep_saw(phase_r, dt_r))
            }
            "square" => {
                phase_l = (phase_l + dt_l) % 1.0;
                phase_r = (phase_r + dt_r) % 1.0;
                (polyblep_square(phase_l, dt_l), polyblep_square(phase_r, dt_r))
            }
            "fm" => {
                phase_l = (phase_l + dt_l) % 1.0;
                phase_r = (phase_r + dt_r) % 1.0;
                mod_phase = (mod_phase + freq * mod_ratio / SR) % 1.0;
                let mi = mod_index * (-t * (2.0 + damping * 8.0)).exp();
                let m = (2.0 * PI * mod_phase).sin() * mi;
                (
                    (2.0 * PI * phase_l + m).sin(),
                    (2.0 * PI * phase_r + m).sin(),
                )
            }
            "noise_white" => (rng_l.next_f64(), rng_r.next_f64()),
            "noise_pink" => (pink_l.next(rng_l.next_f64()), pink_r.next(rng_r.next_f64())),
            "noise_brown" => {
                brown_l = (brown_l * 0.992 + rng_l.next_f64() * 0.08).clamp(-1.0, 1.0);
                brown_r = (brown_r * 0.992 + rng_r.next_f64() * 0.08).clamp(-1.0, 1.0);
                (brown_l * 3.0, brown_r * 3.0)
            }
            _ => {
                phase_l = (phase_l + dt_l) % 1.0;
                ((2.0 * PI * phase_l).sin(), (2.0 * PI * phase_l).sin())
            }
        };

        if let Some(fk) = &filter_kind {
            let cut = cut0 * (cut1 / cut0.max(1.0)).powf(u);
            sl = svf_l.process(sl, cut, q, fk);
            sr = svf_r.process(sr, cut, q, fk);
        }

        let pan = pan_s + (pan_e - pan_s) * u;
        let angle = (pan + 1.0) * 0.25 * PI;
        let gl = angle.cos() * 1.4142;
        let gr = angle.sin() * 1.4142;
        out.push((sl * env * gl, sr * env * gr));
    }
    out
}

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        u * 2.0 - 1.0
    }

    fn next_unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }
}

#[derive(Default)]
struct PinkNoise {
    b0: f64,
    b1: f64,
    b2: f64,
    b3: f64,
    b4: f64,
    b5: f64,
    b6: f64,
}

impl PinkNoise {
    fn next(&mut self, white: f64) -> f64 {
        self.b0 = 0.99886 * self.b0 + white * 0.0555179;
        self.b1 = 0.99332 * self.b1 + white * 0.0750759;
        self.b2 = 0.96900 * self.b2 + white * 0.1538520;
        self.b3 = 0.86650 * self.b3 + white * 0.3104856;
        self.b4 = 0.55000 * self.b4 + white * 0.5329522;
        self.b5 = -0.7616 * self.b5 - white * 0.0168980;
        let out = self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + white * 0.5362;
        self.b6 = white * 0.115926;
        out * 0.14
    }
}

#[derive(Default)]
struct Svf {
    ic1eq: f64,
    ic2eq: f64,
}

impl Svf {
    fn process(&mut self, v0: f64, cutoff: f64, q: f64, mode: &str) -> f64 {
        let fc = cutoff.clamp(20.0, SR * 0.42);
        let g = (PI * fc / SR).tan();
        let k = 1.0 / q.clamp(0.5, 20.0);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        let v3 = v0 - self.ic2eq;
        let v1 = a1 * self.ic1eq + a2 * v3;
        let v2 = self.ic2eq + a2 * self.ic1eq + a3 * v3;
        self.ic1eq = 2.0 * v1 - self.ic1eq;
        self.ic2eq = 2.0 * v2 - self.ic2eq;
        match mode {
            "highpass" => v0 - k * v1 - v2,
            "bandpass" => v1,
            _ => v2,
        }
    }
}

fn polyblep(t: f64, dt: f64) -> f64 {
    if dt <= 1e-9 {
        return 0.0;
    }
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

fn polyblep_saw(phase: f64, dt: f64) -> f64 {
    2.0 * phase - 1.0 - polyblep(phase, dt)
}

fn polyblep_square(phase: f64, dt: f64) -> f64 {
    let raw = if phase < 0.5 { 1.0 } else { -1.0 };
    raw + polyblep(phase, dt) - polyblep((phase + 0.5) % 1.0, dt)
}

fn synth_click(dur: f64, hi_hz: f64, body_hz: f64, crisp: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = 0.0;
    let mut hp_prev_x = 0.0;
    let mut hp_prev_y = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.0005).min(1.0);
        let noise = rng.next_f64();
        hp_prev_y = 0.72 * (hp_prev_y + noise - hp_prev_x);
        hp_prev_x = noise;
        lp += 0.35 * (hp_prev_y - lp);
        let burst = lp * (-t * 280.0 * damp).exp() * crisp;
        let ping = (2.0 * PI * hi_hz * t * (1.0 - 0.25 * (t / dur))).sin() * (-t * 190.0 * damp).exp() * 0.45;
        let body = (2.0 * PI * body_hz * t).sin() * (-t * 120.0 * damp).exp() * 0.55;
        let tail = ((dur - t) / 0.004).clamp(0.0, 1.0);
        out.push((burst + ping + body) * att * tail);
    }
    out
}

fn synth_key_mech(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf_hi = Svf::default();
    let mut svf_lo = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let stem = svf_hi.process(w, 4200.0 * pitch_mul, 1.8, "bandpass") * (-t * 320.0 * damp).exp() * 0.8;
        let t2 = (t - 0.007).max(0.0);
        let bottom_active = if t >= 0.007 { 1.0 } else { 0.0 };
        let thock = ((2.0 * PI * 245.0 * pitch_mul * t2).sin() * 0.6
            + (2.0 * PI * 540.0 * pitch_mul * t2).sin() * 0.25
            + svf_lo.process(w, 680.0 * pitch_mul, 1.4, "lowpass") * 0.5)
            * (-t2 * 95.0 * damp).exp()
            * bottom_active;
        let tail = ((dur - t) / 0.006).clamp(0.0, 1.0);
        out.push((stem + thock) * tail);
    }
    out
}

fn synth_tick(dur: f64, pitch_mul: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.0004).min(1.0);
        let env = (-t * 260.0 * damp).exp() * ((dur - t) / 0.003).clamp(0.0, 1.0);
        let sig = (2.0 * PI * 3600.0 * pitch_mul * t).sin() + 0.4 * (2.0 * PI * 1400.0 * pitch_mul * t).sin();
        out.push(sig * att * env);
    }
    out
}

fn synth_shutter(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let split = (dur * 0.46).min(0.055);
    let a = synth_click(split, 2800.0 * pitch_mul, 380.0 * pitch_mul, 0.85, damp, seed);
    let b = synth_click((dur - split).max(0.025), 3500.0 * pitch_mul, 520.0 * pitch_mul, 0.72, damp, seed ^ 0x91);
    let off = (split * SR).round() as usize;
    for (i, v) in a.into_iter().enumerate() {
        if i < n {
            out[i] += v;
        }
    }
    for (i, v) in b.into_iter().enumerate() {
        if off + i < n {
            out[off + i] += v * 0.82;
        }
    }
    out
}

fn synth_latch(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let catch_t = dur * 0.34;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let slide = svf.process(w, (900.0 + 1800.0 * (t / dur)) * pitch_mul, 2.2, "bandpass")
            * (1.0 - (t / catch_t).clamp(0.0, 1.0))
            * 0.35;
        let tc = t - catch_t;
        let snap = if tc >= 0.0 {
            let e = (-tc * 75.0 * damp).exp();
            let ring = (2.0 * PI * 920.0 * pitch_mul * tc).sin() * 0.5
                + (2.0 * PI * 2140.0 * pitch_mul * tc).sin() * 0.35
                + (2.0 * PI * 210.0 * pitch_mul * tc).sin() * 0.65;
            (ring + w * (-tc * 220.0).exp() * 0.5) * e
        } else {
            0.0
        };
        let tail = ((dur - t) / 0.008).clamp(0.0, 1.0);
        out.push((slide + snap) * tail);
    }
    out
}

fn synth_ratchet(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let clicks = ((dur / 0.042).round() as usize).clamp(2, 12);
    for c in 0..clicks {
        let pos = ((c as f64 / clicks as f64) * dur * 0.82 * SR).round() as usize;
        let f_shift = 1.0 + (c as f64 / clicks as f64) * 0.14;
        let tooth = synth_click(
            0.028,
            2900.0 * pitch_mul * f_shift,
            420.0 * pitch_mul * f_shift,
            0.7,
            damp,
            seed.wrapping_add(c as u64 * 31),
        );
        let gain = 0.72 + 0.28 * (c as f64 / clicks as f64);
        for (i, v) in tooth.into_iter().enumerate() {
            if pos + i < n {
                out[pos + i] += v * gain;
            }
        }
    }
    out
}

fn synth_typewriter(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let mut out = synth_modal(
        dur,
        540.0 * pitch_mul,
        &[
            (1.0, 0.7, 36.0),
            (2.9, 0.55, 52.0),
            (5.4, 0.45, 78.0),
            (8.2, 0.25, 110.0),
        ],
        0.65,
        3800.0 * pitch_mul,
        damp,
        seed,
    );
    let impact = synth_click(dur.min(0.03), 4200.0 * pitch_mul, 280.0 * pitch_mul, 0.9, damp, seed ^ 0x55);
    for (i, v) in impact.into_iter().enumerate() {
        if i < out.len() {
            out[i] += v * 0.75;
        }
    }
    out
}

fn synth_modal(
    dur: f64,
    base_hz: f64,
    modes: &[(f64, f64, f64)],
    exciter_mix: f64,
    exciter_hz: f64,
    damp_scale: f64,
    seed: u64,
) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let phases: Vec<f64> = (0..modes.len()).map(|_| rng.next_unit() * 0.4).collect();
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.0012).min(1.0);
        let mut s = 0.0;
        for (mi, &(ratio, amp, dec)) in modes.iter().enumerate() {
            let f = (base_hz * ratio).clamp(24.0, 18_500.0);
            let e = (-t * dec * damp_scale).exp();
            s += (2.0 * PI * f * t + phases[mi]).sin() * amp * e;
        }
        let ex = svf.process(rng.next_f64(), exciter_hz.clamp(120.0, 14_000.0), 1.4, "bandpass")
            * (-t * 165.0 * damp_scale).exp()
            * exciter_mix;
        let tail = ((dur - t) / (dur * 0.12).clamp(0.005, 0.05)).clamp(0.0, 1.0);
        out.push((s + ex) * att * tail);
    }
    out
}

fn synth_metal_gong(
    dur: f64,
    base_hz: f64,
    damp_scale: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let partials = [
        (1.0, 1.0, 1.1),
        (1.41, 0.72, 1.4),
        (1.73, 0.62, 1.7),
        (2.24, 0.48, 2.2),
        (2.91, 0.35, 2.9),
        (3.76, 0.24, 3.8),
        (4.85, 0.16, 4.9),
        (6.18, 0.10, 6.2),
    ];
    let det_l: Vec<f64> = (0..partials.len()).map(|_| 1.0 + rng.next_f64() * 0.004).collect();
    let det_r: Vec<f64> = (0..partials.len()).map(|_| 1.0 + rng.next_f64() * 0.004).collect();
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let pitch_sag = 1.0 + 0.018 * (-t * 7.0).exp();
        let bloom = (1.0 - (-t * 14.0).exp()) * 0.75 + 0.25;
        let strike = svf.process(rng.next_f64(), 900.0, 1.2, "bandpass") * (-t * 55.0).exp() * 0.45;
        let mut sl = strike;
        let mut sr = strike;
        for (pi, &(ratio, amp, dec)) in partials.iter().enumerate() {
            let env = (-t * dec * damp_scale * 0.85).exp() * bloom;
            let fl = (base_hz * ratio * det_l[pi] * pitch_sag).min(17_000.0);
            let fr = (base_hz * ratio * det_r[pi] * pitch_sag).min(17_000.0);
            sl += (2.0 * PI * fl * t).sin() * amp * env;
            sr += (2.0 * PI * fr * t).sin() * amp * env;
        }
        let tail = ((dur - t) / (dur * 0.15).clamp(0.02, 0.15)).clamp(0.0, 1.0);
        let pan = pan_s + (pan_e - pan_s) * u;
        let (gl, gr) = pan_gains(pan);
        out.push((sl * tail * gl, sr * tail * gr));
    }
    out
}

fn synth_paper_flick(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let snap_env = (t / 0.002).min(1.0) * (-t * 58.0 * damp).exp();
        let p = pink.next(rng.next_f64());
        let cut = (1600.0 + 3400.0 * (1.0 - u)) * pitch_mul;
        let crisp = svf.process(p, cut, 1.4, "bandpass") * snap_env;
        let flex = (2.0 * PI * (190.0 * pitch_mul) * t).sin() * (-t * 85.0 * damp).exp() * 0.32;
        let tail = ((dur - t) / 0.008).clamp(0.0, 1.0);
        out.push((crisp * 1.8 + flex) * tail);
    }
    out
}

fn synth_paper_rustle(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x4444);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (PI * u).sin().powf(0.85) * (0.65 + 0.35 * (2.0 * PI * 9.0 * t).sin());
        let cut = (1900.0 + 2600.0 * (PI * u).sin()) * pitch_mul;
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 1.1, "bandpass") * env;
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.07, 1.1, "bandpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_stone_thud(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf_lo = Svf::default();
    let mut svf_grit = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let freq = base_hz + base_hz * 0.9 * (-t * 28.0).exp();
        phase += 2.0 * PI * freq / SR;
        let body = phase.sin() * (-t * 14.0 * damp).exp();
        let p = pink.next(rng.next_f64());
        let thump = svf_lo.process(p, 260.0, 0.9, "lowpass") * (-t * 26.0 * damp).exp() * 1.4;
        let grit = svf_grit.process(p, 2200.0, 1.2, "bandpass") * (-t * 95.0 * damp).exp() * 0.7;
        let tail = ((dur - t) / 0.015).clamp(0.0, 1.0);
        out.push((body * 0.8 + thump + grit) * (t / 0.002).min(1.0) * tail);
    }
    out
}

fn synth_cloth_brush(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x99);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let env = (PI * u).sin().powf(1.2);
        let cut = (420.0 + 780.0 * (PI * u).sin()) * pitch_mul;
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 0.85, "bandpass") * env;
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.05, 0.85, "bandpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_water_drop(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = (base_hz * (1.0 + 2.4 * u.powf(1.25))).min(12_000.0);
        phase += 2.0 * PI * freq / SR;
        let bubble = phase.sin() * (t / 0.0025).min(1.0) * (-t * 28.0 * damp).exp();
        let entry = svf.process(rng.next_f64(), 1900.0, 1.5, "bandpass") * (-t * 180.0).exp() * 0.25;
        let tail = ((dur - t) / 0.008).clamp(0.0, 1.0);
        out.push((bubble + entry) * tail);
    }
    out
}

fn synth_water_splash(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xBEEF);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();

    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (t / 0.008).min(1.0) * (-t * (4.5 / dur.max(0.2))).exp();
        let cut = (550.0 + 2800.0 * (1.0 - u * 0.65)) * pitch_mul;
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 0.9, "bandpass") * env;
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.08, 0.9, "bandpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out[i].0 += sl * gl;
        out[i].1 += sr * gr;
    }

    let drops = 7usize;
    for d in 0..drops {
        let start_s = (0.015 + rng_l.next_unit() * dur * 0.55) * SR;
        let start = start_s.round() as usize;
        let f = (450.0 + rng_l.next_unit() * 900.0) * pitch_mul;
        let drop_buf = synth_water_drop(0.075, f, 1.2, seed.wrapping_add(d as u64 * 17));
        let dp = rng_r.next_f64() * 0.65;
        let (gl, gr) = pan_gains((pan_s + dp).clamp(-1.0, 1.0));
        for (i, v) in drop_buf.into_iter().enumerate() {
            if start + i < n {
                out[start + i].0 += v * 0.28 * gl;
                out[start + i].1 += v * 0.28 * gr;
            }
        }
    }
    out
}

fn synth_crust_crack(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let mut rng = Rng(seed);
    let fractures = ((dur / 0.022).round() as usize).clamp(3, 14);
    for f in 0..fractures {
        let off = (rng.next_unit().powf(1.4) * dur * 0.72 * SR).round() as usize;
        let amp = 0.45 + 0.55 * rng.next_unit();
        let hi = (2200.0 + rng.next_unit() * 3600.0) * pitch_mul;
        let lo = (340.0 + rng.next_unit() * 480.0) * pitch_mul;
        let grain = synth_click(0.024, hi, lo, 0.9, damp * 1.15, seed.wrapping_add(f as u64 * 53));
        for (i, v) in grain.into_iter().enumerate() {
            if off + i < n {
                out[off + i] += v * amp;
            }
        }
    }
    out
}

fn synth_spark_zap(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = (4800.0 * (1.0 - 0.78 * u) + 320.0) * pitch_mul;
        phase = (phase + freq / SR) % 1.0;
        let buzz = polyblep_saw(phase, freq / SR) * 0.5;
        let arc = svf.process(rng.next_f64(), 5600.0 * pitch_mul, 2.5, "highpass") * 0.85;
        let gate = if (i / 180) % 2 == 0 || u < 0.25 { 1.0 } else { 0.35 };
        let env = (-t * 28.0 * damp).exp() * ((dur - t) / 0.008).clamp(0.0, 1.0);
        out.push((buzz + arc) * gate * env);
    }
    out
}

fn synth_whoosh(
    dur: f64,
    f_min: f64,
    f_max: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x200F);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let env = (PI * u).sin().powf(1.3);
        let sweep = (PI * u).sin().powf(1.55);
        let cut = (f_min + (f_max - f_min) * sweep).clamp(40.0, 16_000.0);
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 1.35, "bandpass") * env;
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.04, 1.35, "bandpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_air_puff(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let att = (t / 0.006).min(1.0);
        let env = att * (-t * (10.0 * damp / dur.max(0.15))).exp() * ((dur - t) / 0.015).clamp(0.0, 1.0);
        let cut = (2600.0 - 1500.0 * u).max(300.0) * pitch_mul;
        out.push(svf.process(pink.next(rng.next_f64()), cut, 0.85, "highpass") * env);
    }
    out
}

fn synth_riser(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x400F);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = u.powf(2.1) * ((dur - t) / 0.02).clamp(0.0, 1.0);
        let cut = (160.0 + 4800.0 * u.powf(2.1)).clamp(80.0, 16_000.0);
        let nl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 2.2, "bandpass");
        let nr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.03, 2.2, "bandpass");
        let freq = base_hz * (1.0 + 3.0 * u.powf(1.8));
        phase += 2.0 * PI * freq / SR;
        let tone = (phase.sin() + 0.3 * (2.0 * phase).sin()) * 0.35;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((nl * 0.9 + tone) * env * gl, (nr * 0.9 + tone) * env * gr));
    }
    out
}

fn synth_faller(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x410F);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (t / 0.012).min(1.0) * (1.0 - u).powf(1.5);
        let cut = (3800.0 * (1.0 - u).powf(1.8) + 140.0).clamp(80.0, 16_000.0);
        let nl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 1.8, "bandpass");
        let nr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.03, 1.8, "bandpass");
        let freq = base_hz * (0.25 + 0.75 * (1.0 - u).powf(1.6));
        phase += 2.0 * PI * freq / SR;
        let tone = phase.sin() * 0.38;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((nl * 0.8 + tone) * env * gl, (nr * 0.8 + tone) * env * gr));
    }
    out
}

fn synth_reverse_swell(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let mut buf = synth_metal_gong(dur, base_hz, 1.0, pan_e, pan_s, seed);
    let mut rng = Rng(seed ^ 0x777);
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    for (i, (l, r)) in buf.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let shimmer = svf.process(pink.next(rng.next_f64()), 3200.0, 1.5, "highpass")
            * (-t * (3.8 / dur.max(0.2))).exp()
            * 0.35;
        *l += shimmer;
        *r -= shimmer;
    }
    buf.reverse();
    apply_edge_fades(&mut buf, 0.015, 0.006);
    buf
}

fn synth_glitch_burst(dur: f64, pitch_mul: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hold = 0.0;
    let mut step = 12usize;
    let mut phase = 0.0;
    for i in 0..n {
        if i % 960 == 0 {
            step = (6 + (rng.next_unit() * 44.0) as usize).max(4);
        }
        let freq = (240.0 + (step as f64) * 32.0) * pitch_mul;
        phase = (phase + freq / SR) % 1.0;
        let raw = if rng.next_unit() > 0.35 {
            polyblep_square(phase, freq / SR)
        } else {
            rng.next_f64()
        };
        if i % step == 0 {
            hold = (raw * 6.0).round() / 6.0;
        }
        let u = i as f64 / n as f64;
        let env = (1.0 - u * 0.35) * ((n - i) as f64 / 240.0).clamp(0.0, 1.0);
        out.push(hold * env);
    }
    out
}

fn synth_sub_hit(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut phase = 0.0;
    let mut lp = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let freq = base_hz + base_hz * 1.85 * (-t * 17.0).exp();
        phase += 2.0 * PI * freq / SR;
        let att = (t / 0.004).min(1.0);
        let decay = (-t * 6.8 * damp).exp();
        let sub = phase.sin() * decay + 0.16 * (2.0 * phase).sin() * (-t * 15.0 * damp).exp();
        let noise = rng.next_f64();
        lp += 0.12 * (noise - lp);
        let punch = lp * (-t * 80.0 * damp).exp() * 0.52;
        let tail = ((dur - t) / 0.03).clamp(0.0, 1.0);
        out.push((sub + punch) * att * tail);
    }
    out
}

fn synth_boom(
    dur: f64,
    base_hz: f64,
    damp: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xB00B);
    let mut brown_l = 0.0;
    let mut brown_r = 0.0;
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = base_hz + base_hz * 2.1 * (-t * 9.5).exp();
        phase += 2.0 * PI * freq / SR;
        let att = (t / 0.005).min(1.0);
        let sub = (phase.sin() + 0.28 * (2.0 * phase).sin() * (-t * 4.5).exp())
            * (-t * 2.1 * damp).exp();
        brown_l = (brown_l * 0.992 + rng_l.next_f64() * 0.09).clamp(-1.0, 1.0);
        brown_r = (brown_r * 0.992 + rng_r.next_f64() * 0.09).clamp(-1.0, 1.0);
        let cut = 520.0 * (-t * 2.4).exp() + 95.0;
        let rl = svf_l.process(brown_l * 2.8, cut, 0.9, "lowpass") * (-t * 2.4 * damp).exp();
        let rr = svf_r.process(brown_r * 2.8, cut * 1.05, 0.9, "lowpass") * (-t * 2.4 * damp).exp();
        let crack = rng_l.next_f64() * (-t * 110.0).exp() * 0.35;
        let tail = ((dur - t) / (dur * 0.18).clamp(0.03, 0.25)).clamp(0.0, 1.0);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let sl = (sub * 0.95 + rl * 0.85 + crack).tanh() * att * tail;
        let sr = (sub * 0.95 + rr * 0.85 + crack).tanh() * att * tail;
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_kick(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let freq = base_hz + base_hz * 2.4 * (-t * 36.0).exp();
        phase += 2.0 * PI * freq / SR;
        let body = phase.sin() * (-t * 14.5 * damp).exp();
        let beater = svf.process(rng.next_f64(), 1900.0, 1.2, "bandpass") * (-t * 240.0).exp() * 0.45;
        let tail = ((dur - t) / 0.012).clamp(0.0, 1.0);
        out.push((body + beater) * (t / 0.0015).min(1.0) * tail);
    }
    out
}

fn synth_snare_brush(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let shell = (2.0 * PI * 195.0 * pitch_mul * t).sin() * (-t * 28.0 * damp).exp() * 0.48;
        let wires = svf.process(pink.next(rng.next_f64()), 2900.0 * pitch_mul, 0.9, "highpass")
            * (-t * 18.0 * damp).exp()
            * 1.4;
        let tail = ((dur - t) / 0.015).clamp(0.0, 1.0);
        out.push((shell + wires) * (t / 0.001).min(1.0) * tail);
    }
    out
}

fn synth_rimshot(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    synth_modal(
        dur,
        base_hz,
        &[(1.0, 0.9, 42.0), (1.74, 0.72, 58.0), (3.12, 0.45, 92.0)],
        0.55,
        2400.0,
        damp,
        seed,
    )
}

fn synth_pop(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = base_hz + base_hz * 1.45 * (1.0 - (1.0 - u).powi(3));
        phase += 2.0 * PI * freq / SR;
        let att = (t / 0.003).min(1.0);
        let env = (-t * 34.0 * damp).exp() * ((dur - t) / 0.012).clamp(0.0, 1.0);
        out.push((phase.sin() + 0.2 * (2.0 * phase).sin()) * att * env);
    }
    out
}

fn synth_chime(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.004).min(1.0);
        let p1 = (2.0 * PI * base_hz * t).sin() * (-t * 4.4 * damp).exp();
        let p2 = (2.0 * PI * (base_hz * 1.5) * t).sin() * (-t * 6.8 * damp).exp() * 0.35;
        let p3 = (2.0 * PI * (base_hz * 2.0) * t).sin() * (-t * 9.8 * damp).exp() * 0.22;
        let p4 = (2.0 * PI * (base_hz * 3.0) * t).sin() * (-t * 14.0 * damp).exp() * 0.10;
        let tail = ((dur - t) / (dur * 0.12).clamp(0.02, 0.08)).clamp(0.0, 1.0);
        out.push((p1 + p2 + p3 + p4) * att * tail);
    }
    out
}

fn synth_karplus_strong(
    dur: f64,
    base_hz: f64,
    brightness: f64,
    damping: f64,
    seed: u64,
) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let freq = base_hz.clamp(40.0, 4200.0);
    let period = (SR / freq).max(4.0);
    let buf_len = period.floor() as usize;
    let frac = period - buf_len as f64;
    let mut buf = vec![0.0_f64; buf_len.max(4)];
    let mut rng = Rng(seed);
    let mut prev = 0.0;
    let pick_alpha = 0.25 + brightness * 0.65;
    for s in buf.iter_mut() {
        let w = rng.next_f64();
        prev += pick_alpha * (w - prev);
        *s = prev;
    }
    let mean: f64 = buf.iter().sum::<f64>() / buf.len() as f64;
    for s in buf.iter_mut() {
        *s -= mean;
    }

    let decay = 0.9985 - damping * 0.014;
    let lp_mix = 0.25 + (1.0 - brightness) * 0.45;
    let mut out = Vec::with_capacity(n);
    let mut idx = 0usize;
    let mut lp_state = 0.0;
    for i in 0..n {
        let next_idx = (idx + 1) % buf.len();
        let sample = buf[idx] * (1.0 - frac) + buf[next_idx] * frac;
        let avg = 0.5 * (buf[idx] + buf[next_idx]);
        lp_state = lp_state * lp_mix + avg * (1.0 - lp_mix);
        buf[idx] = lp_state * decay;
        idx = next_idx;
        let t = i as f64 / SR;
        let tail = ((dur - t) / (dur * 0.1).clamp(0.015, 0.06)).clamp(0.0, 1.0);
        out.push(sample * tail);
    }
    out
}

fn synth_fm_bell(dur: f64, base_hz: f64, mod_ratio: f64, mod_index: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.002).min(1.0);
        let env = (-t * 2.8 * damp).exp();
        let mod_env = mod_index * (-t * 5.8 * damp).exp();
        let m = (2.0 * PI * base_hz * mod_ratio * t).sin() * mod_env;
        let sig = (2.0 * PI * base_hz * t + m).sin()
            + 0.22 * (2.0 * PI * base_hz * 2.0 * t + m * 0.5).sin() * (-t * 6.5 * damp).exp();
        let tail = ((dur - t) / (dur * 0.14).clamp(0.02, 0.1)).clamp(0.0, 1.0);
        out.push(sig * att * env * tail);
    }
    out
}

fn synth_kalimba(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let mut body = synth_modal(
        dur,
        base_hz,
        &[
            (1.0, 1.0, 4.8),
            (2.92, 0.28, 12.0),
            (6.27, 0.14, 26.0),
        ],
        0.18,
        2800.0,
        damp,
        seed,
    );
    for (i, s) in body.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let thumb = (2.0 * PI * (base_hz * 0.5) * t).sin() * (-t * 55.0).exp() * 0.25;
        *s += thumb;
    }
    body
}

fn synth_brass_stab(
    dur: f64,
    base_hz: f64,
    brightness: f64,
    damp: f64,
    pan_s: f64,
    pan_e: f64,
) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0;
    let mut p2 = 0.17;
    let mut p3 = 0.43;
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let pitch_bend = 1.0 - 0.015 * (-t * 28.0).exp();
        let d1 = base_hz * pitch_bend / SR;
        let d2 = base_hz * 1.006 * pitch_bend / SR;
        let d3 = base_hz * 0.994 * pitch_bend / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        p3 = (p3 + d3) % 1.0;
        let sl_raw = polyblep_saw(p1, d1) * 0.45 + polyblep_saw(p2, d2) * 0.4;
        let sr_raw = polyblep_saw(p1, d1) * 0.45 + polyblep_saw(p3, d3) * 0.4;
        let cut = (base_hz * 2.0 + (1800.0 + 3600.0 * brightness) * (t / 0.035).min(1.0) * (-t * 4.0 * damp).exp())
            .clamp(120.0, 14_000.0);
        let env = (t / 0.018).min(1.0) * (-t * 3.8 * damp).exp() * ((dur - t) / 0.04).clamp(0.0, 1.0);
        let sl = svf_l.process(sl_raw, cut, 1.3, "lowpass") * env;
        let sr = svf_r.process(sr_raw, cut, 1.3, "lowpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_ping(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.003).min(1.0);
        let env = (-t * 5.2 * damp).exp() * ((dur - t) / 0.03).clamp(0.0, 1.0);
        let sig = (2.0 * PI * base_hz * t).sin()
            + 0.14 * (2.0 * PI * base_hz * 2.0 * t).sin() * (-t * 14.0).exp();
        out.push(sig * att * env);
    }
    out
}

fn synth_pad_chord(
    dur: f64,
    base_hz: f64,
    single_voice: bool,
    brightness: f64,
    pan_s: f64,
    pan_e: f64,
) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let ratios: &[f64] = if single_voice {
        &[1.0, 2.0]
    } else {
        &[1.0, 1.498, 1.888, 2.245]
    };
    let mut ph_l = vec![0.0_f64; ratios.len()];
    let mut ph_r = vec![0.31_f64; ratios.len()];
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let att = (dur * 0.28).clamp(0.08, 0.9);
    let rel = (dur * 0.32).clamp(0.1, 1.1);
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (t / att).min(1.0).powf(1.3) * ((dur - t) / rel).clamp(0.0, 1.0).powf(1.3);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (ri, &r) in ratios.iter().enumerate() {
            let dl = base_hz * r * 0.996 / SR;
            let dr = base_hz * r * 1.004 / SR;
            ph_l[ri] = (ph_l[ri] + dl) % 1.0;
            ph_r[ri] = (ph_r[ri] + dr) % 1.0;
            sl += polyblep_saw(ph_l[ri], dl) * 0.55 + (2.0 * PI * ph_l[ri]).sin() * 0.45;
            sr += polyblep_saw(ph_r[ri], dr) * 0.55 + (2.0 * PI * ph_r[ri]).sin() * 0.45;
        }
        let norm = 1.0 / ratios.len() as f64;
        let lfo = 0.5 + 0.5 * (2.0 * PI * 0.35 * t).sin();
        let cut = (420.0 + (1800.0 + 2600.0 * brightness) * (0.45 + 0.55 * lfo)).clamp(150.0, 12_000.0);
        let fl = svf_l.process(sl * norm, cut, 0.85, "lowpass") * env;
        let fr = svf_r.process(sr * norm, cut * 1.04, 0.85, "lowpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((fl * gl, fr * gr));
    }
    out
}

fn synth_bass_note(dur: f64, base_hz: f64, brightness: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0;
    let mut p2 = 0.2;
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let d1 = base_hz / SR;
        let d2 = base_hz * 1.003 / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let osc = (2.0 * PI * p1).sin() * 0.55 + polyblep_saw(p2, d2) * 0.45;
        let cut = (base_hz * 2.2 + (450.0 + 1800.0 * brightness) * (-t * 4.5 * damp).exp())
            .clamp(90.0, 8000.0);
        let env = (t / 0.008).min(1.0) * (-t * 1.9 * damp).exp() * ((dur - t) / 0.045).clamp(0.0, 1.0);
        out.push(svf.process(osc, cut, 1.15, "lowpass") * env);
    }
    out
}

fn bed_envelope(t: f64, dur: f64) -> f64 {
    let fade = (dur * 0.08).clamp(0.04, 0.35);
    (t / fade).min(1.0) * ((dur - t) / fade).clamp(0.0, 1.0)
}

fn synth_room_tone(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x1111);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let cut = (650.0 * pitch_mul).clamp(180.0, 4000.0);
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut, 0.7, "lowpass");
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut * 1.03, 0.7, "lowpass");
        out.push((sl * env, sr * env));
    }
    out
}

fn synth_wind(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x2222);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let gust_l = 0.5 + 0.5 * (2.0 * PI * 0.23 * t + 0.4).sin() * (0.7 + 0.3 * (2.0 * PI * 0.51 * t).cos());
        let gust_r = 0.5 + 0.5 * (2.0 * PI * 0.19 * t + 1.9).sin() * (0.7 + 0.3 * (2.0 * PI * 0.43 * t).cos());
        let cut_l = (260.0 + 780.0 * gust_l) * pitch_mul;
        let cut_r = (280.0 + 820.0 * gust_r) * pitch_mul;
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut_l, 2.6, "bandpass") * (0.4 + 0.6 * gust_l);
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut_r, 2.6, "bandpass") * (0.4 + 0.6 * gust_r);
        out.push((sl * env, sr * env));
    }
    out
}

fn synth_ocean(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x3333);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let mut foam_l = Svf::default();
    let mut foam_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let swell_l = (0.5 - 0.5 * (2.0 * PI * 0.22 * t + 0.2).cos()).powf(1.4);
        let swell_r = (0.5 - 0.5 * (2.0 * PI * 0.22 * t + 0.75).cos()).powf(1.4);
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let body_l = lp_l.process(pl, (180.0 + 420.0 * swell_l) * pitch_mul, 0.8, "lowpass") * (0.45 + 0.55 * swell_l);
        let body_r = lp_r.process(pr, (180.0 + 420.0 * swell_r) * pitch_mul, 0.8, "lowpass") * (0.45 + 0.55 * swell_r);
        let spray_l = foam_l.process(pl, (1400.0 + 2200.0 * swell_l) * pitch_mul, 0.9, "bandpass") * swell_l.powf(2.0) * 0.55;
        let spray_r = foam_r.process(pr, (1500.0 + 2200.0 * swell_r) * pitch_mul, 0.9, "bandpass") * swell_r.powf(2.0) * 0.55;
        out.push(((body_l + spray_l) * env, (body_r + spray_r) * env));
    }
    out
}

fn synth_rain(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x4444);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut drop_l = 0.0;
    let mut drop_r = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let bed_l = svf_l.process(pink_l.next(rng_l.next_f64()), 2200.0 * pitch_mul, 0.75, "bandpass");
        let bed_r = svf_r.process(pink_r.next(rng_r.next_f64()), 2400.0 * pitch_mul, 0.75, "bandpass");
        if rng_l.next_unit() < 0.0016 {
            drop_l = 0.4 + 0.6 * rng_l.next_unit();
        }
        if rng_r.next_unit() < 0.0016 {
            drop_r = 0.4 + 0.6 * rng_r.next_unit();
        }
        drop_l *= 0.978;
        drop_r *= 0.978;
        let tick_l = drop_l * (2.0 * PI * 3200.0 * pitch_mul * t).sin() * 0.45;
        let tick_r = drop_r * (2.0 * PI * 3500.0 * pitch_mul * t).sin() * 0.45;
        out.push(((bed_l + tick_l) * env, (bed_r + tick_r) * env));
    }
    out
}

fn synth_fire_crackle(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x5555);
    let mut brown_l = 0.0;
    let mut brown_r = 0.0;
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut pop_l = 0.0;
    let mut pop_r = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        brown_l = (brown_l * 0.994 + rng_l.next_f64() * 0.07).clamp(-1.0, 1.0);
        brown_r = (brown_r * 0.994 + rng_r.next_f64() * 0.07).clamp(-1.0, 1.0);
        let flame_l = svf_l.process(brown_l * 2.5, 220.0 * pitch_mul, 0.8, "lowpass");
        let flame_r = svf_r.process(brown_r * 2.5, 235.0 * pitch_mul, 0.8, "lowpass");
        if rng_l.next_unit() < 0.00055 {
            pop_l = (0.5 + 0.5 * rng_l.next_unit()) * if rng_l.next_f64() > 0.0 { 1.0 } else { -1.0 };
        }
        if rng_r.next_unit() < 0.00055 {
            pop_r = (0.5 + 0.5 * rng_r.next_unit()) * if rng_r.next_f64() > 0.0 { 1.0 } else { -1.0 };
        }
        pop_l *= 0.91;
        pop_r *= 0.91;
        out.push(((flame_l * 0.7 + pop_l * 0.9) * env, (flame_r * 0.7 + pop_r * 0.9) * env));
    }
    out
}

fn synth_vinyl_crackle(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x6666);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let hiss_l = svf_l.process(pink_l.next(rng_l.next_f64()), 3400.0 * pitch_mul, 0.7, "highpass") * 0.32;
        let hiss_r = svf_r.process(pink_r.next(rng_r.next_f64()), 3600.0 * pitch_mul, 0.7, "highpass") * 0.32;
        let dust_l = if rng_l.next_unit() < 0.00045 { rng_l.next_f64() * 0.95 } else { 0.0 };
        let dust_r = if rng_r.next_unit() < 0.00045 { rng_r.next_f64() * 0.95 } else { 0.0 };
        let rumble = (2.0 * PI * 55.0 * t).sin() * 0.06;
        out.push(((hiss_l + dust_l + rumble) * env, (hiss_r + dust_r + rumble) * env));
    }
    out
}

fn synth_tape_hum(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x7777);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let wow = 1.0 + 0.003 * (2.0 * PI * 0.65 * t).sin();
        let mains = (2.0 * PI * 60.0 * pitch_mul * wow * t).sin() * 0.22
            + (2.0 * PI * 120.0 * pitch_mul * wow * t).sin() * 0.14
            + (2.0 * PI * 180.0 * pitch_mul * wow * t).sin() * 0.06;
        let hiss_l = svf_l.process(pink_l.next(rng_l.next_f64()), 2600.0 * pitch_mul, 0.7, "bandpass") * 0.55;
        let hiss_r = svf_r.process(pink_r.next(rng_r.next_f64()), 2750.0 * pitch_mul, 0.7, "bandpass") * 0.55;
        out.push(((mains + hiss_l) * env, (mains + hiss_r) * env));
    }
    out
}

fn synth_drone(dur: f64, base_hz: f64, brightness: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut ph_l = [0.0_f64; 4];
    let mut ph_r = [0.21, 0.47, 0.63, 0.89];
    let ratios = [1.0, 1.5, 2.0, 3.0];
    let amps = [0.55, 0.28, 0.20, 0.10];
    let mut pink = PinkNoise::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for k in 0..4 {
            let drift = 1.0 + 0.002 * (2.0 * PI * (0.11 + k as f64 * 0.07) * t).sin();
            let dl = base_hz * ratios[k] * 0.997 * drift / SR;
            let dr = base_hz * ratios[k] * 1.003 * drift / SR;
            ph_l[k] = (ph_l[k] + dl) % 1.0;
            ph_r[k] = (ph_r[k] + dr) % 1.0;
            sl += (polyblep_saw(ph_l[k], dl) * 0.45 + (2.0 * PI * ph_l[k]).sin() * 0.55) * amps[k];
            sr += (polyblep_saw(ph_r[k], dr) * 0.45 + (2.0 * PI * ph_r[k]).sin() * 0.55) * amps[k];
        }
        let air = pink.next(rng.next_f64()) * 0.06;
        let breathe = 0.5 + 0.5 * (2.0 * PI * 0.18 * t).sin();
        let cut = (260.0 + (700.0 + 1800.0 * brightness) * (0.4 + 0.6 * breathe)).clamp(120.0, 9000.0);
        let fl = svf_l.process(sl + air, cut, 1.05, "lowpass") * env;
        let fr = svf_r.process(sr - air, cut * 1.04, 1.05, "lowpass") * env;
        out.push((fl, fr));
    }
    out
}

fn synth_pulse_bed(dur: f64, base_hz: f64, bpm: f64, brightness: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let pulse_hz = (bpm.clamp(40.0, 220.0) / 60.0) * 2.0;
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.35;
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let beat_phase = (t * pulse_hz) % 1.0;
        let pulse = (-beat_phase * 5.5).exp();
        let d1 = base_hz / SR;
        let d2 = base_hz * 1.5 / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let raw_l = polyblep_saw(p1, d1) * 0.55 + (2.0 * PI * p2).sin() * 0.35 + pink.next(rng.next_f64()) * 0.12;
        let raw_r = polyblep_saw(p1, d1) * 0.5 + (2.0 * PI * p2 + 0.7).sin() * 0.35 + pink.next(rng.next_f64()) * 0.12;
        let cut = (240.0 + (1200.0 + 2400.0 * brightness) * pulse).clamp(120.0, 12_000.0);
        let fl = svf_l.process(raw_l, cut, 1.4, "lowpass") * (0.28 + 0.72 * pulse) * env;
        let fr = svf_r.process(raw_r, cut * 1.06, 1.4, "lowpass") * (0.28 + 0.72 * pulse) * env;
        out.push((fl, fr));
    }
    out
}

fn pan_gains(pan: f64) -> (f64, f64) {
    let p = pan.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * 0.25 * PI;
    (angle.cos() * 1.41421356, angle.sin() * 1.41421356)
}

fn apply_stereo_pan(mono: &[f64], pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = mono.len().max(1);
    let mut out = Vec::with_capacity(mono.len());
    for (i, &s) in mono.iter().enumerate() {
        let u = i as f64 / n as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((s * gl, s * gr));
    }
    out
}

fn apply_stereo_balance(mut buf: Vec<(f64, f64)>, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    if pan_s.abs() <= 1e-4 && pan_e.abs() <= 1e-4 {
        return buf;
    }
    let n = buf.len().max(1);
    for (i, (l, r)) in buf.iter_mut().enumerate() {
        let u = i as f64 / n as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        *l *= gl;
        *r *= gr;
    }
    buf
}

fn apply_material_body(
    samples: &mut [(f64, f64)],
    material: &str,
    pitch_mul: f64,
    brightness: f64,
    seed: u64,
) {
    let key = material.trim().to_ascii_lowercase();
    match key.as_str() {
        "wood" => apply_resonator_color(samples, &[260.0 * pitch_mul, 610.0 * pitch_mul, 1240.0 * pitch_mul], 4.5, 0.42),
        "glass" => apply_resonator_color(samples, &[1680.0 * pitch_mul, 3420.0 * pitch_mul, 5800.0 * pitch_mul], 8.5, 0.36),
        "metal" => apply_resonator_color(samples, &[940.0 * pitch_mul, 1790.0 * pitch_mul, 3170.0 * pitch_mul, 4910.0 * pitch_mul], 10.5, 0.42),
        "paper" => {
            let mut svf_l = Svf::default();
            let mut svf_r = Svf::default();
            let mut rng = Rng(seed ^ 0xCAFE);
            for (l, r) in samples.iter_mut() {
                let env = l.abs().max(r.abs());
                let crinkle = rng.next_f64() * env * 0.14;
                let bl = svf_l.process(*l + crinkle, 2600.0 * pitch_mul, 1.1, "bandpass");
                let br = svf_r.process(*r - crinkle, 2750.0 * pitch_mul, 1.1, "bandpass");
                *l = *l * 0.55 + bl * 0.75;
                *r = *r * 0.55 + br * 0.75;
            }
        }
        "stone" => {
            let mut lp_l = Svf::default();
            let mut lp_r = Svf::default();
            let mut res_l = Svf::default();
            let mut res_r = Svf::default();
            for (l, r) in samples.iter_mut() {
                let dl = lp_l.process(*l, 1250.0 * (0.6 + brightness), 0.8, "lowpass");
                let dr = lp_r.process(*r, 1250.0 * (0.6 + brightness), 0.8, "lowpass");
                let bl = res_l.process(*l, 175.0 * pitch_mul, 3.2, "bandpass");
                let br = res_r.process(*r, 175.0 * pitch_mul, 3.2, "bandpass");
                *l = dl * 0.8 + bl * 0.45;
                *r = dr * 0.8 + br * 0.45;
            }
        }
        "water" => {
            let mut svf_l = Svf::default();
            let mut svf_r = Svf::default();
            for (i, (l, r)) in samples.iter_mut().enumerate() {
                let t = i as f64 / SR;
                let cut = (650.0 + 480.0 * (2.0 * PI * 14.0 * t).sin()) * pitch_mul;
                let wl = svf_l.process(*l, cut, 2.8, "bandpass");
                let wr = svf_r.process(*r, cut * 1.08, 2.8, "bandpass");
                *l = *l * 0.55 + wl * 0.65;
                *r = *r * 0.55 + wr * 0.65;
            }
        }
        "air" => {
            let mut hp_l = Svf::default();
            let mut hp_r = Svf::default();
            for (l, r) in samples.iter_mut() {
                let al = hp_l.process(*l, 2400.0, 0.7, "highpass");
                let ar = hp_r.process(*r, 2400.0, 0.7, "highpass");
                *l = *l * 0.75 + al * 0.48;
                *r = *r * 0.75 + ar * 0.48;
            }
        }
        "tape" => {
            let mut lp_l = Svf::default();
            let mut lp_r = Svf::default();
            let mut rng = Rng(seed ^ 0x7A9E);
            for (l, r) in samples.iter_mut() {
                let hiss = rng.next_f64() * 0.008;
                let tl = lp_l.process((*l * 1.45).tanh() + hiss, 6200.0, 0.75, "lowpass");
                let tr = lp_r.process((*r * 1.45).tanh() - hiss, 6200.0, 0.75, "lowpass");
                *l = tl;
                *r = tr;
            }
        }
        "digital" => {
            let mut hold_l = 0.0;
            let mut hold_r = 0.0;
            for (i, (l, r)) in samples.iter_mut().enumerate() {
                if i % 4 == 0 {
                    hold_l = (*l * 14.0).round() / 14.0;
                    hold_r = (*r * 14.0).round() / 14.0;
                }
                *l = *l * 0.4 + hold_l * 0.6;
                *r = *r * 0.4 + hold_r * 0.6;
            }
        }
        _ => {}
    }
}

fn apply_resonator_color(samples: &mut [(f64, f64)], freqs: &[f64], q: f64, wet: f64) {
    let mut banks_l: Vec<Svf> = (0..freqs.len()).map(|_| Svf::default()).collect();
    let mut banks_r: Vec<Svf> = (0..freqs.len()).map(|_| Svf::default()).collect();
    let norm = 1.0 / (freqs.len().max(1) as f64).sqrt();
    for (l, r) in samples.iter_mut() {
        let mut rl = 0.0;
        let mut rr = 0.0;
        for (fi, &f) in freqs.iter().enumerate() {
            rl += banks_l[fi].process(*l, f, q, "bandpass");
            rr += banks_r[fi].process(*r, f * 1.012, q, "bandpass");
        }
        *l = *l * (1.0 - wet * 0.5) + rl * norm * wet;
        *r = *r * (1.0 - wet * 0.5) + rr * norm * wet;
    }
}

fn apply_brightness(samples: &mut [(f64, f64)], brightness: f64) {
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    if brightness < 0.5 {
        let u = (brightness * 2.0).clamp(0.0, 1.0);
        let cutoff = 480.0 * (12_000.0 / 480.0_f64).powf(u);
        for (l, r) in samples.iter_mut() {
            *l = lp_l.process(*l, cutoff, 0.72, "lowpass");
            *r = lp_r.process(*r, cutoff, 0.72, "lowpass");
        }
    } else {
        let boost = ((brightness - 0.5) * 2.0).clamp(0.0, 1.0) * 0.85;
        for (l, r) in samples.iter_mut() {
            let hl = lp_l.process(*l, 2600.0, 0.7, "highpass");
            let hr = lp_r.process(*r, 2600.0, 0.7, "highpass");
            *l += hl * boost;
            *r += hr * boost;
        }
    }
}

fn apply_drive(samples: &mut [(f64, f64)], drive: f64) {
    let g = 1.0 + drive.clamp(0.0, 1.0) * 7.0;
    let inv = 1.0 / g.tanh().max(0.1);
    for (l, r) in samples.iter_mut() {
        *l = (*l * g).tanh() * inv;
        *r = (*r * g).tanh() * inv;
    }
}

struct CombFilter {
    buf: Vec<f64>,
    idx: usize,
    lp: f64,
    feedback: f64,
    damp: f64,
}

impl CombFilter {
    fn new(delay: usize, feedback: f64, damp: f64) -> Self {
        Self {
            buf: vec![0.0; delay.max(8)],
            idx: 0,
            lp: 0.0,
            feedback,
            damp,
        }
    }

    fn process(&mut self, input: f64) -> f64 {
        let y = self.buf[self.idx];
        self.lp = y * (1.0 - self.damp) + self.lp * self.damp;
        self.buf[self.idx] = input + self.lp * self.feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        y
    }
}

struct AllpassFilter {
    buf: Vec<f64>,
    idx: usize,
    gain: f64,
}

impl AllpassFilter {
    fn new(delay: usize, gain: f64) -> Self {
        Self {
            buf: vec![0.0; delay.max(8)],
            idx: 0,
            gain,
        }
    }

    fn process(&mut self, input: f64) -> f64 {
        let d = self.buf[self.idx];
        let v = input + d * self.gain;
        self.buf[self.idx] = v;
        self.idx = (self.idx + 1) % self.buf.len();
        d - v * self.gain
    }
}

fn apply_stereo_reverb(samples: &mut Vec<(f64, f64)>, space: f64, brightness: f64) {
    let sp = space.clamp(0.0, 1.0);
    let tail_samples = ((0.25 + sp * 1.45) * SR).round() as usize;
    samples.resize(samples.len() + tail_samples, (0.0, 0.0));

    let fb = 0.56 + sp * 0.30;
    let damp = 0.62 - brightness * 0.42;
    let wet = 0.14 + sp * 0.52;
    let dry = 1.0 - sp * 0.28;

    let mut combs_l = [
        CombFilter::new(1553, fb, damp),
        CombFilter::new(1789, fb, damp),
        CombFilter::new(2063, fb, damp),
        CombFilter::new(2371, fb, damp),
    ];
    let mut combs_r = [
        CombFilter::new(1597, fb, damp),
        CombFilter::new(1823, fb, damp),
        CombFilter::new(2111, fb, damp),
        CombFilter::new(2417, fb, damp),
    ];
    let mut ap_l = [AllpassFilter::new(241, 0.5), AllpassFilter::new(557, 0.5)];
    let mut ap_r = [AllpassFilter::new(263, 0.5), AllpassFilter::new(587, 0.5)];

    let total = samples.len();
    let fade_len = (0.08 * SR).round() as usize;
    for (i, (l, r)) in samples.iter_mut().enumerate() {
        let mono_in = (*l + *r) * 0.5;
        let mut wl = 0.0;
        let mut wr = 0.0;
        for c in combs_l.iter_mut() {
            wl += c.process(mono_in);
        }
        for c in combs_r.iter_mut() {
            wr += c.process(mono_in);
        }
        wl *= 0.25;
        wr *= 0.25;
        for a in ap_l.iter_mut() {
            wl = a.process(wl);
        }
        for a in ap_r.iter_mut() {
            wr = a.process(wr);
        }
        let fade = if total - i < fade_len {
            (total - i) as f64 / fade_len.max(1) as f64
        } else {
            1.0
        };
        *l = (*l * dry + wl * wet) * fade;
        *r = (*r * dry + wr * wet) * fade;
    }
}

fn apply_edge_fades(samples: &mut [(f64, f64)], fade_in_s: f64, fade_out_s: f64) {
    let n = samples.len();
    if n < 4 {
        return;
    }
    let fi = ((fade_in_s * SR).round() as usize).min(n / 3);
    let fo = ((fade_out_s * SR).round() as usize).min(n / 3);
    for (i, s) in samples.iter_mut().take(fi).enumerate() {
        let g = i as f64 / fi.max(1) as f64;
        s.0 *= g;
        s.1 *= g;
    }
    for i in 0..fo {
        let g = i as f64 / fo.max(1) as f64;
        let idx = n - 1 - i;
        samples[idx].0 *= g;
        samples[idx].1 *= g;
    }
}

fn normalize_stereo(samples: &mut [(f64, f64)], target_peak: f64) {
    let peak = samples
        .iter()
        .map(|(l, r)| l.abs().max(r.abs()))
        .fold(0.0_f64, f64::max);
    if peak > 1e-9 {
        let gain = target_peak / peak;
        for (l, r) in samples.iter_mut() {
            *l = (*l * gain).clamp(-0.98, 0.98);
            *r = (*r * gain).clamp(-0.98, 0.98);
        }
    }
}

fn encode_wav_stereo_pcm16(samples: &[(f64, f64)], sample_rate: u32) -> Vec<u8> {
    let num_channels = 2u16;
    let block_align = num_channels * 2;
    let byte_rate = sample_rate * block_align as u32;
    let data_len = (samples.len() * block_align as usize) as u32;
    let riff_len = 36 + data_len;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_len.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&num_channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &(l, r) in samples {
        let pl = (l.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let pr = (r.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        buf.extend_from_slice(&pl.to_le_bytes());
        buf.extend_from_slice(&pr.to_le_bytes());
    }
    buf
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
