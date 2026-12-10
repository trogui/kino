use anyhow::{anyhow, Result};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

const SAMPLE_RATE: u32 = 48_000;

pub const SFX_PRESETS: &[&str] = &[
    "click",
    "click_soft",
    "click_hard",
    "key_tap",
    "whoosh",
    "whoosh_soft",
    "whoosh_fast",
    "sub_hit",
    "boom",
    "pop",
    "chime",
    "riser",
    "tick",
];

pub fn canonical_sfx_name(raw: &str) -> Option<&'static str> {
    let key = raw.trim().strip_prefix("sfx:").unwrap_or(raw.trim());
    match key.to_ascii_lowercase().as_str() {
        "click" | "click_soft" => Some("click_soft"),
        "click_hard" => Some("click_hard"),
        "key_tap" | "key" => Some("key_tap"),
        "whoosh" | "whoosh_soft" => Some("whoosh_soft"),
        "whoosh_fast" | "whip" => Some("whoosh_fast"),
        "sub_hit" | "boom" | "impact" => Some("sub_hit"),
        "pop" => Some("pop"),
        "chime" => Some("chime"),
        "riser" => Some("riser"),
        "tick" => Some("tick"),
        _ => None,
    }
}

pub fn is_valid_sfx(raw: &str) -> bool {
    canonical_sfx_name(raw).is_some()
}

pub fn materialize_sfx_wav(raw: &str, dir: &Path) -> Result<PathBuf> {
    let name = canonical_sfx_name(raw).ok_or_else(|| {
        anyhow!(
            "unknown sfx preset `{raw}`; valid presets: {}",
            SFX_PRESETS.join(", ")
        )
    })?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("kino_sfx_{name}.wav"));
    if path.is_file()
        && std::fs::metadata(&path)
            .map(|m| m.len() > 44)
            .unwrap_or(false)
    {
        return Ok(path);
    }
    let wav = synthesize_sfx_wav(name)
        .ok_or_else(|| anyhow!("failed to synthesize sfx `{name}`"))?;
    std::fs::write(&path, wav)?;
    Ok(path)
}

pub fn synthesize_sfx_wav(raw: &str) -> Option<Vec<u8>> {
    let name = canonical_sfx_name(raw)?;
    let samples = match name {
        "click_soft" => synth_click(0.028, 1850.0, 220.0, 0.45, 0x1001),
        "click_hard" => synth_click(0.034, 3100.0, 290.0, 0.75, 0x1002),
        "key_tap" => synth_click(0.024, 2600.0, 340.0, 0.55, 0x1003),
        "whoosh_soft" => synth_whoosh(0.28, 260.0, 1650.0, 0x2001),
        "whoosh_fast" => synth_whoosh(0.145, 420.0, 2800.0, 0x2002),
        "sub_hit" => synth_sub_hit(0.46, 0x3001),
        "pop" => synth_pop(0.085),
        "chime" => synth_chime(0.65),
        "riser" => synth_riser(0.90, 0x4001),
        "tick" => synth_tick(0.018),
        _ => return None,
    };
    Some(encode_wav_pcm16(&samples, SAMPLE_RATE))
}

struct Rng(u64);

impl Rng {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let u = (z >> 11) as f64 / ((1u64 << 53) as f64);
        u * 2.0 - 1.0
    }
}

fn synth_click(dur: f64, hi_hz: f64, body_hz: f64, crisp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = 0.0;
    let mut hp_prev_x = 0.0;
    let mut hp_prev_y = 0.0;
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let att = (t / 0.0006).min(1.0);
        let noise = rng.next_f64();
        hp_prev_y = 0.72 * (hp_prev_y + noise - hp_prev_x);
        hp_prev_x = noise;
        lp += 0.35 * (hp_prev_y - lp);
        let burst = lp * (-t * 280.0).exp() * crisp;
        let ping = (2.0 * PI * hi_hz * t * (1.0 - 0.25 * (t / dur))).sin() * (-t * 190.0).exp() * 0.45;
        let body = (2.0 * PI * body_hz * t).sin() * (-t * 120.0).exp() * 0.55;
        let tail = ((dur - t) / 0.004).clamp(0.0, 1.0);
        out.push((burst + ping + body) * att * tail);
    }
    normalize(&mut out, 0.78);
    out
}

fn synth_whoosh(dur: f64, f_min: f64, f_max: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp1 = 0.0;
    let mut lp2 = 0.0;
    let mut bp_prev = 0.0;
    for i in 0..n {
        let u = i as f64 / (n.max(1) as f64);
        let env = (PI * u).sin().powf(1.35);
        let sweep = (PI * u).sin().powf(1.6);
        let cutoff = f_min + (f_max - f_min) * sweep;
        let alpha = (2.0 * PI * cutoff / SAMPLE_RATE as f64).clamp(0.002, 0.75);
        let white = rng.next_f64();
        lp1 += alpha * (white - lp1);
        lp2 += alpha * (lp1 - lp2);
        let band = lp2 - bp_prev * 0.65;
        bp_prev = lp2;
        out.push(band * env);
    }
    normalize(&mut out, 0.65);
    out
}

fn synth_sub_hit(dur: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut phase = 0.0;
    let mut lp = 0.0;
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let freq = 42.0 + 78.0 * (-t * 16.0).exp();
        phase += 2.0 * PI * freq / SAMPLE_RATE as f64;
        let att = (t / 0.004).min(1.0);
        let decay = (-t * 6.5).exp();
        let sub = phase.sin() * decay + 0.18 * (2.0 * phase).sin() * (-t * 14.0).exp();
        let noise = rng.next_f64();
        lp += 0.12 * (noise - lp);
        let punch = lp * (-t * 75.0).exp() * 0.55;
        let tail = ((dur - t) / 0.03).clamp(0.0, 1.0);
        out.push((sub + punch) * att * tail);
    }
    normalize(&mut out, 0.85);
    out
}

fn synth_pop(dur: f64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = 230.0 + 330.0 * (1.0 - (1.0 - u).powi(3));
        phase += 2.0 * PI * freq / SAMPLE_RATE as f64;
        let att = (t / 0.003).min(1.0);
        let env = (-t * 36.0).exp() * ((dur - t) / 0.012).clamp(0.0, 1.0);
        out.push((phase.sin() + 0.2 * (2.0 * phase).sin()) * att * env);
    }
    normalize(&mut out, 0.72);
    out
}

fn synth_chime(dur: f64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let att = (t / 0.005).min(1.0);
        let p1 = (2.0 * PI * 587.33 * t).sin() * (-t * 4.8).exp();
        let p2 = (2.0 * PI * 880.0 * t).sin() * (-t * 7.2).exp() * 0.35;
        let p3 = (2.0 * PI * 1174.66 * t).sin() * (-t * 10.5).exp() * 0.22;
        let tail = ((dur - t) / 0.05).clamp(0.0, 1.0);
        out.push((p1 + p2 + p3) * att * tail);
    }
    normalize(&mut out, 0.68);
    out
}

fn synth_riser(dur: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = 0.0;
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = u.powf(2.2) * ((dur - t) / 0.025).clamp(0.0, 1.0);
        let cutoff = 180.0 + 3600.0 * u.powf(2.0);
        let alpha = (2.0 * PI * cutoff / SAMPLE_RATE as f64).clamp(0.002, 0.7);
        lp += alpha * (rng.next_f64() - lp);
        let freq = 110.0 + 330.0 * u.powf(1.8);
        phase += 2.0 * PI * freq / SAMPLE_RATE as f64;
        out.push((lp * 0.75 + phase.sin() * 0.25) * env);
    }
    normalize(&mut out, 0.70);
    out
}

fn synth_tick(dur: f64) -> Vec<f64> {
    let n = (dur * SAMPLE_RATE as f64).round() as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SAMPLE_RATE as f64;
        let att = (t / 0.0004).min(1.0);
        let env = (-t * 260.0).exp() * ((dur - t) / 0.003).clamp(0.0, 1.0);
        let sig = (2.0 * PI * 3600.0 * t).sin() + 0.4 * (2.0 * PI * 1400.0 * t).sin();
        out.push(sig * att * env);
    }
    normalize(&mut out, 0.62);
    out
}

fn normalize(samples: &mut [f64], target_peak: f64) {
    let peak = samples
        .iter()
        .map(|s| s.abs())
        .fold(0.0_f64, f64::max);
    if peak > 1e-9 {
        let gain = target_peak / peak;
        for s in samples.iter_mut() {
            *s = (*s * gain).clamp(-0.98, 0.98);
        }
    }
}

fn encode_wav_pcm16(samples: &[f64], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let riff_len = 36 + data_len;
    let mut buf = Vec::with_capacity(44 + data_len as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_len.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let pcm = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }
    buf
}
