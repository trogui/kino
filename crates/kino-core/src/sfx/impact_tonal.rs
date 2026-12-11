use super::dsp::{
    apply_stereo_pan, pan_gains, polyblep_saw, polyblep_square, synth_fm_bell,
    synth_formant_bank, synth_karplus_strong, synth_modal, PinkNoise, Rng, Svf, SR,
};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub fn render_impact_tonal(
    name: &str,
    dur: f64,
    note_hz: Option<f64>,
    pitch_mul: f64,
    brightness: f64,
    damping: f64,
    damp_scale: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Option<Vec<(f64, f64)>> {
    let tuned = |default_hz: f64| note_hz.unwrap_or(default_hz) * pitch_mul;
    let m2s = |m: Vec<f64>| apply_stereo_pan(&m, pan_s, pan_e);

    let out = match name {
        "sub_hit" => m2s(synth_sub_hit(dur, tuned(36.0), damp_scale, seed)),
        "boom" => synth_boom(dur, tuned(30.0), damp_scale, pan_s, pan_e, seed),
        "sub_drop" => m2s(synth_sub_drop(dur, tuned(340.0), damp_scale)),
        "cine_hit" => synth_cine_hit(dur, tuned(52.0), damp_scale, pan_s, pan_e, seed),
        "chest_thump" => m2s(synth_chest_thump(dur, tuned(72.0), damp_scale, seed)),
        "door_slam" => synth_door_slam(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "metal_slam" => synth_metal_slam(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "cardboard_thump" => m2s(synth_cardboard_thump(dur, tuned(115.0), damp_scale, seed)),

        "kick" => m2s(synth_kick(dur, tuned(54.0), damp_scale, seed)),
        "snare_brush" => m2s(synth_snare_brush(dur, pitch_mul, damp_scale, seed)),
        "rimshot" => m2s(synth_rimshot(dur, tuned(460.0), damp_scale, seed)),
        "pop" => m2s(synth_pop(dur, tuned(142.0), damp_scale, seed)),
        "finger_snap" => m2s(synth_finger_snap(dur, pitch_mul, damp_scale, seed)),
        "hand_clap" => synth_hand_clap(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "woodblock" => m2s(synth_modal(
            dur,
            tuned(2480.0),
            &[(1.0, 1.0, 48.0), (2.24, 0.46, 82.0), (3.85, 0.16, 130.0)],
            0.14,
            5200.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "tambourine" => synth_tambourine(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),

        "chime" => synth_chime(dur, tuned(1046.50), damp_scale, pan_s, pan_e, seed),
        "marimba" => m2s(synth_modal(
            dur,
            tuned(261.63),
            &[(1.0, 1.0, 5.2), (3.98, 0.34, 14.0), (9.8, 0.12, 34.0)],
            0.22,
            1400.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "kalimba" => m2s(synth_kalimba(dur, tuned(329.63), damp_scale, seed)),
        "bell" => m2s(synth_fm_bell(dur, tuned(659.25), 2.756, 3.8, damp_scale)),
        "vibraphone" => synth_vibraphone(dur, tuned(392.0), damp_scale, pan_s, pan_e),
        "glockenspiel" => m2s(synth_modal(
            dur,
            tuned(4186.01),
            &[(1.0, 1.0, 4.2), (2.756, 0.52, 7.5), (3.95, 0.24, 14.0)],
            0.22,
            12_200.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "steel_drum" => m2s(synth_steel_drum(dur, tuned(554.37), damp_scale, seed)),

        "pluck" => m2s(synth_karplus_strong(dur, tuned(220.0), brightness, damping, seed)),
        "harp_pluck" => synth_harp_pluck(dur, tuned(261.63), brightness, damping, pan_s, pan_e, seed),
        "pizzicato" => m2s(synth_pizzicato(dur, tuned(493.88), brightness, damping, damp_scale, seed)),
        "koto_pluck" => m2s(synth_koto_pluck(dur, tuned(246.94), brightness, damp_scale, seed)),
        "muted_guitar" => m2s(synth_muted_guitar(dur, tuned(82.41), brightness, damp_scale, seed)),

        "synth_ping" => synth_ping(dur, tuned(987.77), damp_scale, pan_s, pan_e),
        "brass_stab" => synth_brass_stab(dur, tuned(146.83), brightness, damp_scale, pan_s, pan_e),
        "pad_chord" => synth_pad_chord(dur, tuned(261.63), note_hz.is_some(), brightness, pan_s, pan_e),
        "bass_note" => m2s(synth_bass_note(dur, tuned(82.41), brightness, damp_scale)),
        "epiano_tone" => synth_epiano_tone(dur, tuned(293.66), damp_scale, pan_s, pan_e),
        "flute_breath" => synth_flute_breath(dur, tuned(783.99), damp_scale, pan_s, pan_e, seed),
        "synth_arp" => synth_arp(dur, tuned(220.0), damp_scale, pan_s, pan_e),
        "glass_harp" => synth_glass_harp(dur, tuned(1174.66), pan_s, pan_e),
        _ => return None,
    };
    Some(out)
}

fn synth_sub_hit(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let freq = base_hz + base_hz * 1.4 * (-t * 36.0).exp();
        phase += 2.0 * PI * freq / SR;
        let att = (t / 0.001).min(1.0);
        let decay = (-t * 8.8 * damp).exp();
        let sub = (phase.sin() * 1.45).tanh() * decay;
        let click = hp.process(rng.next_f64(), 1200.0, 1.4, "bandpass") * (-t * 320.0 * damp).exp() * 0.45;
        out.push((sub + click) * att);
    }
    out
}

fn synth_boom(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xB00B);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut phase = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = base_hz + base_hz * 2.2 * (-t * 9.5).exp();
        phase += 2.0 * PI * freq / SR;
        let att = (t / 0.002).min(1.0);
        let sub = phase.sin() * (-t * 1.7 * damp).exp() * 0.65;
        let cut = 2600.0 * (-t * 2.8).exp() + 240.0;
        let rl = svf_l.process(pink_l.next(rng_l.next_f64()) * 2.8, cut, 1.1, "lowpass") * (-t * 1.8 * damp).exp();
        let rr = svf_r.process(pink_r.next(rng_r.next_f64()) * 2.8, cut * 1.1, 1.1, "lowpass") * (-t * 1.8 * damp).exp();
        let crack = rng_l.next_f64() * (-t * 58.0).exp() * 1.15;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let sl = (sub + rl * 1.35 + crack).tanh() * att;
        let sr = (sub + rr * 1.35 - crack * 0.8).tanh() * att;
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_sub_drop(dur: f64, start_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f = (start_hz * (0.095_f64).powf(u.powf(0.45))).max(30.0);
        ph += 2.0 * PI * f / SR;
        let env = (t / 0.002).min(1.0) * (-t * 1.4 * damp).exp();
        let sig = ((ph.sin() + 0.55 * (2.0 * ph).sin() * (1.0 - u).powi(2) + 0.28 * (3.0 * ph).sin() * (1.0 - u).powi(3)) * 1.35).tanh();
        out.push(sig * env);
    }
    out
}

fn synth_cine_hit(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xC1AE);
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let mut p_sub = 0.0;
    let mut p_saw = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f_sub = base_hz + base_hz * 1.9 * (-t * 20.0).exp();
        p_sub += 2.0 * PI * f_sub / SR;
        let d_saw = (base_hz * 3.0) / SR;
        p_saw = (p_saw + d_saw) % 1.0;
        let sub = p_sub.sin() * (-t * 3.5 * damp).exp() * 0.72;
        let brass = lp_l.process(polyblep_saw(p_saw, d_saw), 2800.0 * (-t * 3.8).exp() + 420.0, 1.8, "lowpass")
            * (-t * 3.8 * damp).exp()
            * 0.85;
        let brass_r = lp_r.process(polyblep_saw((p_saw + 0.19) % 1.0, d_saw), 3000.0 * (-t * 3.8).exp() + 420.0, 1.8, "lowpass")
            * (-t * 3.8 * damp).exp()
            * 0.85;
        let metal_l = hp_l.process(rng_l.next_f64(), 2600.0, 1.1, "highpass") * (-t * 14.0 * damp).exp() * 0.95;
        let metal_r = hp_r.process(rng_r.next_f64(), 2900.0, 1.1, "highpass") * (-t * 14.0 * damp).exp() * 0.95;
        let anvil = (2.0 * PI * 1680.0 * t).sin() * (-t * 9.5 * damp).exp() * 0.35;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((sub + brass + metal_l + anvil).tanh() * gl, (sub + brass_r + metal_r - anvil) * gr));
    }
    out
}

fn synth_chest_thump(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let dub_off = (dur * 0.56 * SR).round() as usize;
    let mut ph1 = 0.0;
    let mut ph2 = 0.0;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let f1 = base_hz * (0.7 + 0.55 * (-t * 44.0).exp());
        ph1 += 2.0 * PI * f1 / SR;
        let lub = ph1.sin() * (t / 0.004).min(1.0) * (-t * 42.0 * damp).exp()
            + bp.process(w, 380.0, 2.0, "bandpass") * (-t * 120.0 * damp).exp() * 0.55;
        let dub = if i >= dub_off {
            let t2 = (i - dub_off) as f64 / SR;
            let f2 = base_hz * 1.62 * (0.72 + 0.45 * (-t2 * 48.0).exp());
            ph2 += 2.0 * PI * f2 / SR;
            ph2.sin() * (t2 / 0.004).min(1.0) * (-t2 * 44.0 * damp).exp() * 0.95
        } else {
            0.0
        };
        *slot = lub + dub;
    }
    out
}

fn synth_door_slam(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xD008);
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut hp = Svf::default();
    let mut ph = 0.0;
    let rattle_t = 0.032;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f = (88.0 + 75.0 * (-t * 34.0).exp()) * pitch_mul;
        ph += 2.0 * PI * f / SR;
        let thud = ph.sin() * (-t * 14.0 * damp).exp() * 0.72;
        let slab_l = bp_l.process(rng_l.next_f64(), 680.0 * pitch_mul, 1.1, "bandpass") * (-t * 28.0 * damp).exp() * 1.35;
        let slab_r = bp_r.process(rng_r.next_f64(), 760.0 * pitch_mul, 1.1, "bandpass") * (-t * 28.0 * damp).exp() * 1.35;
        let latch = hp.process(rng_l.next_f64(), 2800.0 * pitch_mul, 1.5, "highpass") * (-t * 110.0 * damp).exp() * 0.8;
        let rattle = if t >= rattle_t {
            let t2 = t - rattle_t;
            (2.0 * PI * 420.0 * pitch_mul * t2).sin()
                * (-t2 * 38.0 * damp).exp()
                * (0.4 + 0.6 * (2.0 * PI * 48.0 * t2).sin())
                * 0.55
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((thud + slab_l + latch + rattle) * gl, (thud + slab_r + latch - rattle * 0.6) * gr));
    }
    out
}

fn synth_metal_slam(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x51A3);
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let modes = [1180.0, 2240.0, 3680.0, 5420.0, 7640.0];
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f_sub = (85.0 + 115.0 * (-t * 28.0).exp()) * pitch_mul;
        ph += 2.0 * PI * f_sub / SR;
        let mut clang_l = 0.0;
        let mut clang_r = 0.0;
        for (mi, &mf) in modes.iter().enumerate() {
            let e = (-t * (7.5 + mi as f64 * 3.8) * damp).exp() * (0.75 / (1.0 + mi as f64 * 0.25));
            clang_l += (2.0 * PI * mf * pitch_mul * t).sin() * e;
            clang_r += (2.0 * PI * mf * 1.013 * pitch_mul * t).sin() * e;
        }
        let burst_l = hp_l.process(rng_l.next_f64(), 3200.0 * pitch_mul, 1.0, "highpass") * (-t * 32.0 * damp).exp() * 0.95;
        let burst_r = hp_r.process(rng_r.next_f64(), 3500.0 * pitch_mul, 1.0, "highpass") * (-t * 32.0 * damp).exp() * 0.95;
        let sub = ph.sin() * (-t * 18.0 * damp).exp() * 0.45;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((sub + clang_l + burst_l).tanh() * gl, (sub + clang_r + burst_r).tanh() * gr));
    }
    out
}

fn synth_cardboard_thump(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut fmts = [Svf::default(), Svf::default(), Svf::default()];
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let p = pink.next(rng.next_f64());
        let hollow = synth_formant_bank(
            p * (-t * 24.0 * damp).exp(),
            &mut fmts,
            [base_hz, base_hz * 3.1, base_hz * 8.4],
            [2.4, 2.2, 1.6],
            [1.0, 0.85, 0.55],
        );
        let flap = hp.process(p, 1650.0, 1.1, "bandpass") * (-t * 68.0 * damp).exp() * 0.9;
        out.push((hollow + flap) * (t / 0.002).min(1.0));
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
        let freq = base_hz + base_hz * 3.4 * (-t * 58.0).exp();
        phase += 2.0 * PI * freq / SR;
        let body = phase.sin() * (-t * 19.5 * damp).exp();
        let beater = svf.process(rng.next_f64(), 4800.0, 1.8, "bandpass") * (-t * 360.0 * damp).exp() * 1.05;
        out.push((body + beater) * (t / 0.0006).min(1.0));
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
        out.push((shell + wires) * (t / 0.001).min(1.0));
    }
    out
}

fn synth_rimshot(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut bp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let rim = (2.0 * PI * (base_hz * 3.6) * t).sin() * (-t * 68.0 * damp).exp() * 0.72
            + (2.0 * PI * (base_hz * 6.9) * t).sin() * (-t * 95.0 * damp).exp() * 0.55;
        let shell = (2.0 * PI * (base_hz * 0.42) * t).sin() * (-t * 52.0 * damp).exp() * 0.58;
        let crack = bp.process(w, 2950.0, 1.8, "bandpass") * (-t * 135.0 * damp).exp() * 0.95
            + hp.process(w, 5800.0, 1.0, "highpass") * (-t * 190.0 * damp).exp() * 0.6;
        out.push((rim + shell + crack) * (t / 0.0004).min(1.0));
    }
    out
}

fn synth_pop(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut phase = 0.0;
    let mut shape = Rng(seed ^ 0x90F0_5A1E_7731_0B0B);
    let rise = 3.8 * (1.0 + 0.45 * shape.next_f64());
    let curve = 0.45 * 2.0_f64.powf(0.8 * shape.next_f64());
    let decay = 24.0 * 2.0_f64.powf(0.9 * shape.next_f64());
    let lip_mix = 0.55 * (1.0 + 0.6 * shape.next_f64());
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let freq = base_hz * (1.0 + rise * u.powf(curve));
        phase += 2.0 * PI * freq / SR;
        let att = (t / 0.003).min(1.0);
        let env = (PI * u.powf(0.65)).sin() * (-t * decay * damp).exp();
        let lip = hp.process(rng.next_f64(), 2800.0, 2.0, "bandpass") * (-t * 240.0 * damp).exp() * lip_mix;
        out.push((phase.sin() * att * env) + lip);
    }
    out
}

fn synth_finger_snap(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp1 = Svf::default();
    let mut bp2 = Svf::default();
    let slap_t = 0.009;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let slide = bp1.process(w, 3400.0 * pitch_mul, 2.2, "bandpass") * (-t * 240.0 * damp).exp() * 0.48;
        let slap = if t >= slap_t {
            let t2 = t - slap_t;
            bp2.process(w, 1920.0 * pitch_mul, 3.4, "bandpass") * (-t2 * 115.0 * damp).exp() * 1.4
                + (2.0 * PI * 1480.0 * pitch_mul * t2).sin() * (-t2 * 145.0 * damp).exp() * 0.48
        } else {
            0.0
        };
        out.push(slide + slap);
    }
    out
}

fn synth_hand_clap(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xC1A9);
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut cup_l = Svf::default();
    let mut cup_r = Svf::default();
    let bursts = [0.0, 0.011, 0.022];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let mut env = 0.0;
        for (bi, &bt) in bursts.iter().enumerate() {
            if t >= bt {
                let dt = t - bt;
                let dec = if bi == bursts.len() - 1 { 36.0 } else { 260.0 };
                env += (-dt * dec * damp).exp() * if bi == bursts.len() - 1 { 1.0 } else { 0.88 };
            }
        }
        let wl = rng_l.next_f64();
        let wr = rng_r.next_f64();
        let sl = (cup_l.process(wl, 960.0 * pitch_mul, 2.2, "bandpass") * 0.95
            + bp_l.process(wl, 2250.0 * pitch_mul, 1.5, "bandpass") * 0.85)
            * env;
        let sr = (cup_r.process(wr, 1020.0 * pitch_mul, 2.2, "bandpass") * 0.95
            + bp_r.process(wr, 2400.0 * pitch_mul, 1.5, "bandpass") * 0.85)
            * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_tambourine(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x7A3B);
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let jingles = [5420.0, 6810.0, 8290.0, 9940.0, 11850.0];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let shimmer = 0.45 + 0.55 * (2.0 * PI * 36.0 * t).sin().abs();
        let env = (t / 0.002).min(1.0) * (-t * 10.5 * damp).exp() * shimmer;
        let head = (2.0 * PI * 275.0 * pitch_mul * t).sin() * (-t * 36.0 * damp).exp() * 0.75
            + (2.0 * PI * 640.0 * pitch_mul * t).sin() * (-t * 68.0 * damp).exp() * 0.4;
        let mut jl = 0.0;
        let mut jr = 0.0;
        for (ki, &jf) in jingles.iter().enumerate() {
            let f = (jf * pitch_mul).min(17_500.0);
            jl += (2.0 * PI * f * t + ki as f64).sin() * 0.28;
            jr += (2.0 * PI * (f * 1.007).min(17_800.0) * t + ki as f64 * 1.3).sin() * 0.28;
        }
        let air_l = hp_l.process(rng_l.next_f64(), 7200.0 * pitch_mul, 1.2, "highpass") * 0.6;
        let air_r = hp_r.process(rng_r.next_f64(), 7500.0 * pitch_mul, 1.2, "highpass") * 0.6;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((head + (jl + air_l) * env) * gl, (head + (jr + air_r) * env) * gr));
    }
    out
}

fn synth_chime(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let att = (t / 0.002).min(1.0);
        let p1l = (2.0 * PI * base_hz * 0.9985 * t).sin() * (-t * 2.8 * damp).exp();
        let p1r = (2.0 * PI * base_hz * 1.0015 * t).sin() * (-t * 2.8 * damp).exp();
        let over = (2.0 * PI * (base_hz * 2.756).min(16_000.0) * t).sin() * (-t * 6.5 * damp).exp() * 0.48
            + (2.0 * PI * (base_hz * 5.404).min(17_500.0) * t).sin() * (-t * 14.0 * damp).exp() * 0.24;
        let mallet = bp.process(rng.next_f64(), 4200.0, 2.0, "bandpass") * (-t * 210.0 * damp).exp() * 0.28;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((((p1l + over) * att + mallet) * gl, ((p1r + over) * att + mallet) * gr));
    }
    out
}

fn synth_kalimba(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let m = (2.0 * PI * base_hz * 2.93 * t).sin() * 2.4 * (-t * 18.0 * damp).exp();
        let tine = (2.0 * PI * base_hz * t + m).sin() * (-t * 5.2 * damp).exp()
            + 0.42 * (2.0 * PI * base_hz * 2.93 * t).sin() * (-t * 11.0 * damp).exp()
            + 0.28 * (2.0 * PI * (base_hz * 6.24).min(16_000.0) * t).sin() * (-t * 18.0 * damp).exp();
        let sizzle = hp.process(rng.next_f64(), 5200.0, 2.0, "highpass")
            * (0.5 + 0.5 * (2.0 * PI * 38.0 * t).sin())
            * (-t * 9.5 * damp).exp()
            * 0.28;
        let gourd = (2.0 * PI * (base_hz * 0.5) * t).sin() * (-t * 22.0 * damp).exp() * 0.45;
        out.push((tine + gourd + sizzle) * (t / 0.0012).min(1.0));
    }
    out
}

fn synth_vibraphone(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let trem_l = 0.22 + 0.78 * (0.5 + 0.5 * (2.0 * PI * 5.8 * t).sin());
        let trem_r = 0.22 + 0.78 * (0.5 + 0.5 * (2.0 * PI * 5.8 * t + 1.8).sin());
        let att = (t / 0.012).min(1.0);
        let f1 = (2.0 * PI * base_hz * t).sin() * (-t * 1.35 * damp).exp();
        let f4 = (2.0 * PI * base_hz * 4.0 * t).sin() * (-t * 10.5 * damp).exp() * 0.16;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((((f1 + f4) * att * trem_l) * gl, ((f1 + f4) * att * trem_r) * gr));
    }
    out
}

fn synth_steel_drum(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.0;
    let mut p3 = 0.0;
    let mut p4 = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let bloom = 1.0 - 0.032 * (-t * 26.0).exp();
        p1 += 2.0 * PI * base_hz * bloom / SR;
        p2 += 2.0 * PI * base_hz * 2.004 * bloom / SR;
        p3 += 2.0 * PI * base_hz * 3.008 * bloom / SR;
        p4 += 2.0 * PI * base_hz * 4.015 * bloom / SR;
        let body = p1.sin() * (-t * 4.4 * damp).exp() * 0.75
            + 0.92 * p2.sin() * (-t * 5.2 * damp).exp()
            + 0.58 * p3.sin() * (-t * 7.0 * damp).exp()
            + 0.36 * p4.sin() * (-t * 10.5 * damp).exp();
        let stick = bp.process(rng.next_f64(), 3200.0, 1.8, "bandpass") * (-t * 150.0 * damp).exp() * 0.32;
        out.push((body + stick) * (t / 0.004).min(1.0));
    }
    out
}

fn synth_harp_pluck(
    dur: f64,
    base_hz: f64,
    brightness: f64,
    damping: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Vec<(f64, f64)> {
    let s_l = synth_karplus_strong(dur, base_hz, (brightness + 0.25).min(0.95), damping * 0.45, seed);
    let s_r = synth_karplus_strong(dur, base_hz * 1.0025, (brightness + 0.22).min(0.95), damping * 0.45, seed ^ 0x4A99);
    let n = s_l.len().min(s_r.len());
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let u = i as f64 / n.max(1) as f64;
        let oct = (2.0 * PI * base_hz * 2.0 * t).sin() * (-t * 4.5).exp() * 0.24;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((s_l[i] + oct) * gl, (s_r[i] + oct) * gr));
    }
    out
}

fn synth_pizzicato(dur: f64, base_hz: f64, brightness: f64, damping: f64, damp: f64, seed: u64) -> Vec<f64> {
    let ks = synth_karplus_strong(dur, base_hz, (brightness * 0.5 + 0.45).min(0.95), (damping + 0.25).min(0.9), seed);
    let mut out = Vec::with_capacity(ks.len());
    let mut bp = Svf::default();
    for (i, &s) in ks.iter().enumerate() {
        let t = i as f64 / SR;
        let body = bp.process(s, 1150.0, 3.2, "bandpass") * 0.65;
        let env = (-t * 15.0 * damp).exp();
        out.push((s * 0.78 + body) * env);
    }
    out
}

fn synth_koto_pluck(dur: f64, base_hz: f64, brightness: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let bend = 1.0 + 0.085 * (-t * 11.0).exp();
        let f = base_hz * bend;
        ph += 2.0 * PI * f / SR;
        let mut s = 0.0;
        for h in 1..=7 {
            let hf = h as f64;
            let amp = (1.0 / hf.powf(0.85 - brightness * 0.25)) * (-t * (3.2 + hf * 2.1) * damp).exp();
            s += (ph * hf).sin() * amp;
        }
        let pick = hp.process(rng.next_f64(), 3800.0, 1.6, "highpass") * (-t * 170.0 * damp).exp() * 0.55;
        out.push((s + pick) * (t / 0.001).min(1.0));
    }
    out
}

fn synth_muted_guitar(dur: f64, base_hz: f64, brightness: f64, damp: f64, seed: u64) -> Vec<f64> {
    let ks1 = synth_karplus_strong(dur, base_hz, (brightness * 0.8 + 0.15).min(0.95), 0.88, seed);
    let ks2 = synth_karplus_strong(dur, base_hz * 1.4983, (brightness * 0.8 + 0.15).min(0.95), 0.88, seed ^ 0x6017);
    let n = ks1.len().min(ks2.len());
    let mut out = Vec::with_capacity(n);
    let mut lp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let cut = 520.0 + 2400.0 * (-t * 28.0 * damp).exp();
        let raw = ((ks1[i] + ks2[i] * 0.85) * 4.2).tanh();
        let chug = lp.process(raw, cut, 2.2, "lowpass") * (-t * 16.0 * damp).exp();
        out.push(chug);
    }
    out
}

fn synth_ping(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let echo1 = dur * 0.34;
    let echo2 = dur * 0.66;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let att = (t / 0.002).min(1.0);
        let p1 = (2.0 * PI * base_hz * t).sin() * att * (-t * 12.0 * damp).exp();
        let (e1l, e1r) = if t >= echo1 {
            let t2 = t - echo1;
            let e = (-t2 * 12.0 * damp).exp() * 0.55;
            ((2.0 * PI * base_hz * t2).sin() * e * 0.4, (2.0 * PI * base_hz * t2).sin() * e)
        } else {
            (0.0, 0.0)
        };
        let (e2l, e2r) = if t >= echo2 {
            let t3 = t - echo2;
            let e = (-t3 * 12.0 * damp).exp() * 0.32;
            ((2.0 * PI * base_hz * t3).sin() * e, (2.0 * PI * base_hz * t3).sin() * e * 0.4)
        } else {
            (0.0, 0.0)
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((p1 + e1l + e2l) * gl, (p1 + e1r + e2r) * gr));
    }
    out
}

fn synth_brass_stab(dur: f64, base_hz: f64, brightness: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let ratios = [1.0, 1.4983, 2.0];
    let mut ph_l = [0.0; 3];
    let mut ph_r = [0.23; 3];
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let pitch_bend = 1.0 - 0.025 * (-t * 36.0).exp();
        let mut sl_raw = 0.0;
        let mut sr_raw = 0.0;
        for (k, &r) in ratios.iter().enumerate() {
            let dl = base_hz * r * 0.996 * pitch_bend / SR;
            let dr = base_hz * r * 1.004 * pitch_bend / SR;
            ph_l[k] = (ph_l[k] + dl) % 1.0;
            ph_r[k] = (ph_r[k] + dr) % 1.0;
            sl_raw += polyblep_saw(ph_l[k], dl) * 0.36;
            sr_raw += polyblep_saw(ph_r[k], dr) * 0.36;
        }
        let flare = (t / 0.012).min(1.0) * (-t * 7.8 * damp).exp();
        let cut = (780.0 + (4600.0 + 3600.0 * brightness) * flare).clamp(280.0, 14_500.0);
        let env = (t / 0.008).min(1.0) * (-t * 5.2 * damp).exp();
        let sl = svf_l.process(sl_raw, cut, 2.6, "lowpass") * env;
        let sr = svf_r.process(sr_raw, cut * 1.04, 2.6, "lowpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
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
        &[1.0, 1.2599, 1.4983, 1.8877, 2.2449, 2.9966]
    };
    let att = (dur * 0.30).clamp(0.08, 0.9);
    let rel = (dur * 0.32).clamp(0.1, 1.1);
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (t / att).min(1.0).powf(1.4) * ((dur - t) / rel).clamp(0.0, 1.0).powf(1.4);
        let shim = 0.5 + 0.5 * (2.0 * PI * 0.45 * t).sin();
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (ri, &r) in ratios.iter().enumerate() {
            let fl = base_hz * r * (1.0 - 0.0022 * (ri as f64 + 1.0));
            let fr = base_hz * r * (1.0 + 0.0022 * (ri as f64 + 1.0));
            let h2 = 0.28 + 0.3 * brightness * shim;
            let h3 = 0.14 + 0.2 * brightness * (1.0 - shim);
            sl += (2.0 * PI * fl * t).sin() + h2 * (2.0 * PI * fl * 2.0 * t).sin() + h3 * (2.0 * PI * fl * 3.0 * t).sin();
            sr += (2.0 * PI * fr * t + ri as f64 * 0.5).sin()
                + h2 * (2.0 * PI * fr * 2.0 * t).sin()
                + h3 * (2.0 * PI * fr * 3.0 * t).sin();
        }
        let norm = 1.0 / ratios.len() as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * norm * env * gl, sr * norm * env * gr));
    }
    out
}

fn synth_bass_note(dur: f64, base_hz: f64, brightness: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0;
    let mut p2 = 0.18;
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let d1 = base_hz / SR;
        let d2 = base_hz * 1.005 / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let osc = polyblep_saw(p1, d1) * 0.62 + polyblep_square(p2, d2) * 0.38;
        let cut = (base_hz * 2.5 + (1400.0 + 2800.0 * brightness) * (-t * 6.5 * damp).exp()).clamp(140.0, 9000.0);
        let env = (t / 0.005).min(1.0) * (-t * 2.4 * damp).exp();
        out.push(svf.process(osc, cut, 2.2, "lowpass") * env);
    }
    out
}

fn synth_epiano_tone(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let att = (t / 0.003).min(1.0);
        let bark = (2.0 * PI * base_hz * 14.0 * t).sin() * 0.9 * (-t * 28.0 * damp).exp();
        let tine = (2.0 * PI * base_hz * 7.0 * t).sin() * 0.16 * (-t * 14.0 * damp).exp();
        let warm = (2.0 * PI * base_hz * t + bark).sin() * (-t * 2.9 * damp).exp()
            + 0.28 * (2.0 * PI * base_hz * 2.0 * t).sin() * (-t * 5.2 * damp).exp();
        let pan_lfo = 0.25 * (2.0 * PI * 4.2 * t).sin();
        let (tl, tr) = pan_gains(pan_lfo);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let sig = (warm + tine) * att;
        out.push((sig * tl * gl, sig * tr * gr));
    }
    out
}

fn synth_flute_breath(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut bp = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = u.powf(0.85) * (1.0 - u).powf(1.1) * (-t * 0.4 * damp).exp();
        let vib = 1.0 + 0.014 * u * (2.0 * PI * 6.0 * t).sin();
        ph += 2.0 * PI * (base_hz * vib) / SR;
        let tone = (ph.sin() + 0.18 * (2.0 * ph).sin()) * env;
        let chiff = bp.process(pink.next(rng.next_f64()), (base_hz * 4.2).min(9000.0), 1.6, "bandpass")
            * (0.35 * env + 1.45 * (-t * 28.0).exp());
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = tone + chiff;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_arp(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let steps = [
        (0.00, 1.0, -0.55),
        (0.15, 1.2599, -0.32),
        (0.30, 1.4983, -0.08),
        (0.45, 2.0, 0.16),
        (0.60, 2.5198, 0.38),
        (0.75, 2.9966, 0.58),
    ];
    for &(off_frac, ratio, sp) in &steps {
        let off = (off_frac * dur * SR).round() as usize;
        let f = base_hz * ratio;
        let mut p = 0.0;
        let mut svf = Svf::default();
        let (sgl, sgr) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for i in off..n {
            let t = (i - off) as f64 / SR;
            let d = f / SR;
            p = (p + d) % 1.0;
            let raw = polyblep_saw(p, d) * 0.72 + polyblep_square(p, d) * 0.28;
            let cut = (f * 2.2 + 6400.0 * (-t * 28.0 * damp).exp()).min(14_000.0);
            let s = svf.process(raw, cut, 4.2, "lowpass") * (t / 0.001).min(1.0) * (-t * 20.0 * damp).exp();
            let u = i as f64 / n as f64;
            let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
            out[i].0 += s * sgl * gl * 0.65;
            out[i].1 += s * sgr * gr * 0.65;
        }
    }
    out
}

fn synth_glass_harp(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (PI * u).sin().powf(1.4);
        let sl = (2.0 * PI * base_hz * t).sin() * 0.72
            + (2.0 * PI * base_hz * 1.0018 * t).sin() * 0.35
            + (2.0 * PI * base_hz * 2.998 * t).sin() * 0.14 * env;
        let sr = (2.0 * PI * base_hz * t + 0.4).sin() * 0.72
            + (2.0 * PI * base_hz * 0.9982 * t).sin() * 0.35
            + (2.0 * PI * base_hz * 3.002 * t).sin() * 0.14 * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * env * gl, sr * env * gr));
    }
    out
}
