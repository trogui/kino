mod atmosphere;
pub mod catalog;
mod dsp;
mod impact_tonal;
mod material;
mod motion;
pub mod similarity;
mod ui_mech;

use anyhow::{anyhow, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

pub use catalog::{
    canonical_sfx_name, default_preset_duration, is_atmosphere_preset, is_valid_material,
    is_valid_sfx, lookup_preset, preset_peak_fraction, round3, sfx_catalog_by_category,
    sfx_catalog_by_use, sfx_catalog_info, PresetMeta, SfxCategoryInfo, SfxPresetInfo,
    SfxUseGroupInfo, BASIC_SFX, PRESET_CATALOG, SFX_MATERIALS, SFX_PRESETS, SYNTH_FILTERS,
    SYNTH_WAVES,
};
pub use dsp::{fnv1a_64, mix64};

use dsp::{
    apply_brightness, apply_dc_block, apply_drive, apply_edge_fades, apply_material_body,
    apply_stereo_balance, apply_stereo_pan, apply_stereo_reverb, encode_wav_stereo_pcm16,
    normalize_stereo_balanced, polyblep_saw, polyblep_square, synth_karplus_strong, synth_modal,
    PinkNoise, Rng, Svf, SAMPLE_RATE, SR,
};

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
    #[schemars(skip)]
    pub video_seed: Option<u64>,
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

impl SfxParams {
    pub fn is_explicitly_pitched(&self) -> bool {
        self.note.is_some()
            || !self.chord.is_empty()
            || self.freq.is_some()
            || self
                .synth
                .as_ref()
                .is_some_and(|s| s.note.is_some() || s.freq.is_some())
    }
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
    let hash = fnv1a_64(format!("{}:{json}", env!("CARGO_PKG_VERSION")).as_bytes());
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

pub fn render_sfx_stereo(params: &SfxParams) -> Result<Vec<(f64, f64)>> {
    let base_seed = params.seed.unwrap_or(0x5A17_0001);
    let vary = params.vary.unwrap_or(0.0).clamp(0.0, 1.0);
    let is_pitched = params.is_explicitly_pitched();
    let is_atmo = params
        .preset
        .as_deref()
        .map(is_atmosphere_preset)
        .unwrap_or(false);

    let is_tonal = params
        .preset
        .as_deref()
        .and_then(canonical_sfx_name)
        .and_then(lookup_preset)
        .is_some_and(|m| m.pitched || m.use_group == "confirm & notify");

    let mut v_pitch = 0.0;
    let mut v_bright = 0.0;
    let mut v_damp = 0.0;
    if let Some(vs) = params.video_seed {
        let mut crng = Rng(mix64(vs ^ 0x4B1D_0001_5EED_CAFE));
        let cp = crng.next_f64();
        let cb = crng.next_f64();
        let cd = crng.next_f64();
        if !is_pitched {
            v_pitch = if is_atmo {
                cp * 0.75
            } else if is_tonal {
                (cp * 3.0).round()
            } else {
                cp.signum() * (0.8 + 2.4 * cp.abs())
            };
        }
        v_bright = cb * 0.28;
        if !is_atmo {
            v_damp = cd * 0.30;
        }
    }

    let mut vrng = Rng(base_seed ^ 0xA5A5_5A5A_1357_2468);
    let r_pitch = vrng.next_f64();
    let r_bright = vrng.next_f64();
    let r_damp = vrng.next_f64();
    let r_dur = vrng.next_f64();

    let vary_pitch = if vary > 0.0 && !is_pitched && !is_tonal {
        if is_atmo {
            r_pitch * 0.8 * vary
        } else {
            r_pitch * 2.2 * vary
        }
    } else {
        0.0
    };
    let vary_bright = if vary > 0.0 {
        r_bright * if is_pitched { 0.26 } else { 0.22 } * vary
    } else {
        0.0
    };
    let vary_damp = if vary > 0.0 {
        r_damp * if is_pitched { 0.28 } else { 0.22 } * vary
    } else {
        0.0
    };
    let vary_dur = if vary > 0.0 && !is_atmo && params.duration.is_none() {
        1.0 + r_dur * 0.12 * vary
    } else {
        1.0
    };

    let pitch_st = (params.pitch.unwrap_or(0.0) + v_pitch + vary_pitch).clamp(-36.0, 36.0);
    let brightness = (params.brightness.unwrap_or(0.5) + v_bright + vary_bright).clamp(0.04, 0.96);
    let damping = (params.damping.unwrap_or(0.5) + v_damp + vary_damp).clamp(0.04, 0.96);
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
                let dur = (params
                    .duration
                    .unwrap_or_else(|| default_preset_duration(name))
                    * vary_dur)
                    .clamp(0.008, 60.0);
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
        if params.preset.is_none() && params.synth.is_none() && !child.is_explicitly_pitched() {
            if let Some(p) = params.pitch {
                child.pitch = Some(child.pitch.unwrap_or(0.0) + p);
            }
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
    }

    apply_dc_block(&mut mix);

    if params.reverse {
        apply_edge_fades(&mut mix, 0.004, 0.008);
    } else if is_atmo {
        apply_edge_fades(&mut mix, 0.025, 0.045);
    } else {
        apply_edge_fades(&mut mix, 0.0008, 0.006);
    }

    let (target_peak, max_rms) = if is_atmo {
        (0.50, 0.11)
    } else if mix.len() < (0.14 * SR) as usize {
        (0.82, 0.26)
    } else {
        (0.80, 0.21)
    };
    normalize_stereo_balanced(&mut mix, target_peak, max_rms);
    Ok(mix)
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
    if let Some(buf) = ui_mech::render_ui_mech(
        name, dur, note_hz, pitch_mul, brightness, damp_scale, pan_s, pan_e, seed,
    ) {
        return buf;
    }
    if let Some(buf) = motion::render_motion(
        name, dur, note_hz, pitch_mul, brightness, damp_scale, pan_s, pan_e, seed,
    ) {
        return buf;
    }
    if let Some(buf) = material::render_material(
        name, dur, note_hz, pitch_mul, damp_scale, pan_s, pan_e, seed,
    ) {
        return buf;
    }
    if let Some(buf) = impact_tonal::render_impact_tonal(
        name, dur, note_hz, pitch_mul, brightness, damping, damp_scale, pan_s, pan_e, seed,
    ) {
        return buf;
    }
    if let Some(buf) = atmosphere::render_atmosphere(
        name, dur, note_hz, pitch_mul, brightness, pan_s, pan_e, bpm, seed,
    ) {
        return buf;
    }
    ui_mech::render_ui_mech(
        "click_soft",
        dur,
        note_hz,
        pitch_mul,
        brightness,
        damp_scale,
        pan_s,
        pan_e,
        seed,
    )
    .unwrap_or_default()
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
                (4.0 * (phase_l - 0.5).abs() - 1.0, 4.0 * (phase_r - 0.5).abs() - 1.0)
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
                ((2.0 * PI * phase_l + m).sin(), (2.0 * PI * phase_r + m).sin())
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
