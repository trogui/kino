use super::dsp::{
    apply_stereo_pan, pan_gains, polyblep_saw, synth_formant_bank, synth_modal, PinkNoise, Rng,
    Svf, SR,
};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub fn render_material(
    name: &str,
    dur: f64,
    note_hz: Option<f64>,
    pitch_mul: f64,
    damp_scale: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Option<Vec<(f64, f64)>> {
    let tuned = |default_hz: f64| note_hz.unwrap_or(default_hz) * pitch_mul;
    let m2s = |m: Vec<f64>| apply_stereo_pan(&m, pan_s, pan_e);

    let out = match name {
        "wood_tap" => m2s(synth_modal(
            dur,
            tuned(430.0),
            &[(1.0, 0.85, 44.0), (2.54, 0.72, 62.0), (5.58, 0.42, 96.0), (9.4, 0.20, 145.0)],
            0.42,
            2450.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "wood_thud" => m2s(synth_wood_thud(dur, tuned(165.0), damp_scale, seed)),
        "ceramic_tap" => m2s(synth_modal(
            dur,
            tuned(1480.0),
            &[(1.0, 1.0, 26.0), (1.97, 0.72, 38.0), (0.21, 0.55, 55.0), (3.42, 0.35, 68.0)],
            0.30,
            4600.0 * pitch_mul,
            damp_scale,
            seed,
        )),
        "stone_thud" => m2s(synth_stone_thud(dur, tuned(108.0), damp_scale, seed)),
        "bamboo_clack" => m2s(synth_bamboo_clack(dur, tuned(1680.0), damp_scale, seed)),
        "wood_creak" => m2s(synth_wood_creak(dur, tuned(18.0), damp_scale, seed)),
        "gravel_crunch" => synth_gravel_crunch(dur, pitch_mul, pan_s, pan_e, seed),
        "pebble_clink" => m2s(synth_pebble_clink(dur, pitch_mul, damp_scale, seed)),
        "clay_pot" => m2s(synth_clay_pot(dur, tuned(220.0), damp_scale, seed)),

        "glass_ping" => synth_glass_ping(dur, tuned(2793.83), damp_scale, pan_s, pan_e, seed),
        "glass_chime" => synth_glass_chime(dur, tuned(2349.32), damp_scale, pan_s, pan_e, seed),
        "metal_clink" => m2s(synth_metal_clink(dur, tuned(2750.0), damp_scale, seed)),
        "metal_gong" => synth_metal_gong(dur, tuned(146.83), damp_scale, pan_s, pan_e, seed),
        "crystal_sparkle" => synth_crystal_sparkle(dur, tuned(3136.0), damp_scale, pan_s, pan_e, seed),
        "bottle_pop" => m2s(synth_bottle_pop(dur, tuned(390.0), damp_scale, seed)),
        "tin_tap" => m2s(synth_tin_tap(dur, tuned(820.0), damp_scale, seed)),
        "anvil_ring" => m2s(synth_anvil_ring(dur, tuned(2080.0), damp_scale, seed)),
        "chain_rattle" => synth_chain_rattle(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),

        "paper_flick" => m2s(synth_paper_flick(dur, pitch_mul, damp_scale, seed)),
        "paper_rustle" => synth_paper_rustle(dur, pitch_mul, pan_s, pan_e, seed),
        "cloth_brush" => synth_cloth_brush(dur, pitch_mul, pan_s, pan_e, seed),
        "crust_crack" => m2s(synth_crust_crack(dur, pitch_mul, damp_scale, seed)),
        "ice_crack" => synth_ice_crack(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),

        "water_drop" => m2s(synth_water_drop(dur, tuned(780.0), damp_scale, seed)),
        "water_splash" => synth_water_splash(dur, pitch_mul, pan_s, pan_e, seed),
        "bubble_pop" => m2s(synth_bubble_pop(dur, tuned(140.0), damp_scale)),
        "spark_zap" => m2s(synth_spark_zap(dur, pitch_mul, damp_scale, seed)),
        "static_snap" => m2s(synth_static_snap(dur, pitch_mul, damp_scale, seed)),
        _ => return None,
    };
    Some(out)
}

fn synth_wood_thud(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let knock2 = dur * 0.46;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let k1 = (2.0 * PI * base_hz * t).sin() * (-t * 58.0 * damp).exp() * 0.75
            + (2.0 * PI * (base_hz * 2.18) * t).sin() * (-t * 88.0 * damp).exp() * 0.45
            + bp.process(w, 880.0, 1.4, "bandpass") * (-t * 95.0 * damp).exp() * 1.25;
        let k2 = if t >= knock2 {
            let t2 = t - knock2;
            (2.0 * PI * (base_hz * 0.94) * t2).sin() * (-t2 * 60.0 * damp).exp() * 0.72
                + bp.process(w, 960.0, 1.4, "bandpass") * (-t2 * 105.0 * damp).exp() * 1.1
        } else {
            0.0
        };
        out.push((k1 + k2) * (t / 0.0012).min(1.0));
    }
    out
}

fn synth_stone_thud(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut lp = Svf::default();
    let mut bp = Svf::default();
    let mut ph = 0.0;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let f = base_hz + base_hz * 0.65 * (-t * 34.0).exp();
        ph += 2.0 * PI * f / SR;
        let body = ph.sin() * (-t * 15.0 * damp).exp() * 0.6;
        let p = pink.next(rng.next_f64());
        let mass = lp.process(p, 290.0, 1.1, "lowpass") * (-t * 20.0 * damp).exp() * 1.3;
        let grit = bp.process(p, 1950.0, 1.6, "bandpass") * (-t * 55.0 * damp).exp() * 0.95;
        *slot = (body + mass + grit) * (t / 0.002).min(1.0);
    }
    for _ in 0..7 {
        let off = ((0.008 + rng.next_unit() * dur * 0.35) * SR).round() as usize;
        let f = 1400.0 + rng.next_unit() * 2600.0;
        let amp = 0.22 + 0.32 * rng.next_unit();
        for i in 0..420 {
            if off + i < n {
                let lt = i as f64 / SR;
                out[off + i] += (2.0 * PI * f * lt).sin() * (-lt * 290.0).exp() * amp;
            }
        }
    }
    out
}

fn synth_bamboo_clack(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let hits = [(0.00, 1.0, 1.0), (0.42, 0.84, 0.88)];
    for (hi, &(off_frac, mult, amp)) in hits.iter().enumerate() {
        let off = (off_frac * dur * SR).round() as usize;
        let k = synth_modal(
            (dur * 0.50).max(0.03),
            base_hz * mult,
            &[(1.0, 1.0, 145.0), (1.76, 0.72, 185.0)],
            0.38,
            4600.0,
            damp,
            seed.wrapping_add(hi as u64 * 113),
        );
        for (i, v) in k.into_iter().enumerate() {
            if off + i < n {
                out[off + i] += v * amp;
            }
        }
    }
    out
}

fn synth_tin_tap(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let bounce_t = 0.024;
    for i in 0..n {
        let t = i as f64 / SR;
        let flex = 0.45 + 0.55 * (2.0 * PI * 86.0 * t).sin().abs();
        let can = ((2.0 * PI * base_hz * t).sin() * 0.72
            + (2.0 * PI * (base_hz * 1.72) * t).sin() * 0.68
            + (2.0 * PI * (base_hz * 2.85) * t).sin() * 0.62
            + (2.0 * PI * (base_hz * 4.74) * t).sin() * 0.48
            + (2.0 * PI * (base_hz * 7.46).min(16_500.0) * t).sin() * 0.32)
            * (-t * 10.5 * damp).exp()
            * flex;
        let rattle = if t >= bounce_t {
            let t2 = t - bounce_t;
            ((2.0 * PI * (base_hz * 1.18) * t2).sin() + 0.7 * (2.0 * PI * (base_hz * 3.12) * t2).sin())
                * (-t2 * 18.0 * damp).exp()
                * 0.55
        } else {
            0.0
        };
        let slap = hp.process(rng.next_f64(), 5600.0, 1.4, "highpass") * (-t * 240.0 * damp).exp() * 0.5;
        out.push((can + rattle + slap) * (t / 0.0005).min(1.0));
    }
    out
}

fn synth_wood_creak(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut fmts = [Svf::default(), Svf::default(), Svf::default()];
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let rate = base_hz * (0.45 + 1.85 * (PI * u).sin().powi(2));
        ph = (ph + rate / SR) % 1.0;
        let stick_slip = if ph < 0.02 { 1.0 } else { 0.0 };
        let body = synth_formant_bank(
            stick_slip + rng.next_f64() * 0.12 * stick_slip,
            &mut fmts,
            [1620.0 + 480.0 * u, 2950.0 + 620.0 * u, 4850.0],
            [12.0, 10.5, 7.5],
            [0.95, 1.0, 0.55],
        );
        let pause = if u > 0.42 && u < 0.58 { 0.04 } else { 1.0 };
        let env = (PI * u).sin().powf(0.5) * pause * (-u * 0.35 * damp).exp();
        out.push(body * env);
    }
    out
}

fn synth_gravel_crunch(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng = Rng(seed);
    let grains = 62usize;
    for g in 0..grains {
        let cluster = if g % 2 == 0 { 0.22 } else { 0.68 };
        let u = (cluster + rng.next_f64() * 0.20).clamp(0.0, 0.94);
        let off = (u * dur * SR).round() as usize;
        let glen = ((0.002 + rng.next_unit() * 0.006) * SR).round() as usize;
        let f = (1600.0 + rng.next_unit() * 4800.0) * pitch_mul;
        let amp = (0.35 + 0.65 * rng.next_unit()) * (PI * u).sin().powf(0.4);
        let sp = rng.next_f64() * 0.6;
        let (gl, gr) = pan_gains((pan_s + (pan_e - pan_s) * u + sp).clamp(-1.0, 1.0));
        let mut bp = Svf::default();
        for i in 0..glen {
            if off + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let e = (-lt * 640.0).exp();
            let s = bp.process(rng.next_f64(), f, 1.8, "bandpass") * e * amp;
            out[off + i].0 += s * gl;
            out[off + i].1 += s * gr;
        }
    }
    let mut lp = Svf::default();
    for (i, (l, r)) in out.iter_mut().enumerate() {
        let u = i as f64 / n.max(1) as f64;
        let heel = (-((u - 0.22) / 0.14).powi(2)).exp() + (-((u - 0.68) / 0.14).powi(2)).exp() * 0.85;
        let crush = lp.process(rng.next_f64(), 420.0 * pitch_mul, 1.2, "lowpass") * heel * 0.42;
        *l += crush;
        *r += crush * 0.9;
    }
    out
}

fn synth_pebble_clink(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let hit1 = synth_modal(
        dur,
        3450.0 * pitch_mul,
        &[(1.0, 0.9, 105.0), (1.76, 0.62, 140.0), (2.94, 0.35, 195.0)],
        0.48,
        6400.0 * pitch_mul,
        damp,
        seed,
    );
    let hit2 = synth_modal(
        dur * 0.65,
        4220.0 * pitch_mul,
        &[(1.0, 0.8, 120.0), (1.81, 0.5, 160.0)],
        0.42,
        7200.0 * pitch_mul,
        damp,
        seed ^ 0x9EB,
    );
    let off = (dur * 0.24 * SR).round() as usize;
    for (i, v) in hit1.into_iter().enumerate() {
        if i < n {
            out[i] += v;
        }
    }
    for (i, v) in hit2.into_iter().enumerate() {
        if off + i < n {
            out[off + i] += v * 0.72;
        }
    }
    out
}

fn synth_clay_pot(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let tap2 = (dur * 0.36 * SR).round() as usize;
    let mut ph1 = 0.0;
    for (i, slot) in out.iter_mut().enumerate() {
        let t = i as f64 / SR;
        let f1 = base_hz * (0.9 + 0.35 * (1.0 - (-t * 45.0).exp()));
        ph1 += 2.0 * PI * f1 / SR;
        let open = ph1.sin() * (-t * 22.0 * damp).exp();
        let slap = if i >= tap2 {
            let t2 = (i - tap2) as f64 / SR;
            (2.0 * PI * (base_hz * 3.15) * t2).sin() * (-t2 * 45.0 * damp).exp() * 0.78
                + bp.process(rng.next_f64(), 2100.0, 2.2, "bandpass") * (-t2 * 130.0 * damp).exp() * 0.65
        } else {
            0.0
        };
        *slot = (open + slap) * (t / 0.002).min(1.0);
    }
    out
}

fn synth_glass_chime(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let tubes = [(0.0, 1.0, -0.35), (0.14, 1.2599, 0.35), (0.31, 1.4983, -0.15)];
    for (ti, &(off_frac, r, sp)) in tubes.iter().enumerate() {
        let off = (off_frac * dur * SR).round() as usize;
        let m = synth_modal(
            dur * (1.0 - off_frac),
            base_hz * r,
            &[(1.0, 1.0, 2.8), (1.003, 0.55, 3.0), (2.76, 0.38, 6.0), (5.40, 0.16, 12.0)],
            0.08,
            6200.0,
            damp,
            seed.wrapping_add(ti as u64 * 37),
        );
        let (pgl, pgr) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for (i, v) in m.into_iter().enumerate() {
            if off + i < n {
                let u = (off + i) as f64 / n as f64;
                let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
                out[off + i].0 += v * pgl * gl * 0.55;
                out[off + i].1 += v * pgr * gr * 0.55;
            }
        }
    }
    out
}

fn synth_glass_ping(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let beat_l = (2.0 * PI * base_hz * t).sin() + 0.72 * (2.0 * PI * (base_hz * 1.0016) * t).sin();
        let beat_r = (2.0 * PI * base_hz * t + 0.5).sin() + 0.72 * (2.0 * PI * (base_hz * 0.9984) * t).sin();
        let over = (2.0 * PI * (base_hz * 2.318).min(16_500.0) * t).sin() * (-t * 9.0 * damp).exp() * 0.35;
        let env = (t / 0.0012).min(1.0) * (-t * 2.6 * damp).exp();
        let tink = hp.process(rng.next_f64(), 8200.0, 1.8, "highpass") * (-t * 320.0 * damp).exp() * 0.2;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((((beat_l * 0.55 + over) * env + tink) * gl, ((beat_r * 0.55 + over) * env + tink) * gr));
    }
    out
}

fn synth_metal_clink(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let modes = [
        (1.0, 0.85, 8.5),
        (1.57, 0.78, 10.2),
        (2.61, 0.65, 13.0),
        (4.22, 0.48, 18.5),
        (5.88, 0.34, 26.0),
        (7.91, 0.20, 38.0),
    ];
    let hit1 = synth_modal(dur, base_hz, &modes, 0.32, 6400.0, damp, seed);
    let hit2 = synth_modal(dur * 0.85, base_hz * 1.13, &modes, 0.26, 7200.0, damp, seed ^ 0x109);
    let off = (0.019 * SR) as usize;
    for (i, v) in hit1.into_iter().enumerate() {
        if i < n {
            out[i] += v;
        }
    }
    for (i, v) in hit2.into_iter().enumerate() {
        if off + i < n {
            out[off + i] += v * 0.65;
        }
    }
    out
}

fn synth_metal_gong(dur: f64, base_hz: f64, damp_scale: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let partials = [
        (1.0, 0.82, 1.1),
        (1.41, 0.78, 1.3),
        (1.73, 0.72, 1.6),
        (2.24, 0.65, 2.0),
        (2.91, 0.58, 2.5),
        (3.76, 0.48, 3.2),
        (4.85, 0.36, 4.0),
        (6.18, 0.26, 5.0),
        (8.42, 0.18, 6.2),
    ];
    let det_l: Vec<f64> = (0..partials.len()).map(|_| 1.0 + rng.next_f64() * 0.004).collect();
    let det_r: Vec<f64> = (0..partials.len()).map(|_| 1.0 + rng.next_f64() * 0.004).collect();
    let mut svf = Svf::default();
    let mut wash_l = Svf::default();
    let mut wash_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let pitch_sag = 1.0 + 0.018 * (-t * 7.0).exp();
        let bloom = (1.0 - (-t * 8.0).exp()) * 0.85 + 0.15;
        let strike = svf.process(rng.next_f64(), 1200.0, 1.2, "bandpass") * (-t * 55.0).exp() * 0.55;
        let w_env = (t / 0.22).min(1.0) * (-t * 1.35 * damp_scale).exp();
        let sh_l = wash_l.process(rng.next_f64(), 3600.0, 1.4, "bandpass") * w_env * 0.72;
        let sh_r = wash_r.process(rng.next_f64(), 4100.0, 1.4, "bandpass") * w_env * 0.72;
        let mut sl = strike + sh_l;
        let mut sr = strike + sh_r;
        for (pi, &(ratio, amp, dec)) in partials.iter().enumerate() {
            let env = (-t * dec * damp_scale * 0.85).exp() * bloom;
            let fl = (base_hz * ratio * det_l[pi] * pitch_sag).min(17_000.0);
            let fr = (base_hz * ratio * det_r[pi] * pitch_sag).min(17_000.0);
            sl += (2.0 * PI * fl * t).sin() * amp * env;
            sr += (2.0 * PI * fr * t).sin() * amp * env;
        }
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_crystal_sparkle(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng = Rng(seed);
    let pings = [(0.0, 1.0, -0.5), (0.14, 1.2599, 0.35), (0.28, 1.4983, -0.25), (0.42, 2.0, 0.55), (0.55, 1.8877, 0.0)];
    for &(off_frac, r, sp) in &pings {
        let off = (off_frac * dur * SR).round() as usize;
        let f = (base_hz * r * (1.0 + rng.next_f64() * 0.008)).min(15_000.0);
        let (pgl, pgr) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for i in off..n {
            let t = (i - off) as f64 / SR;
            let e = (t / 0.0015).min(1.0) * (-t * 11.5 * damp).exp();
            let s = (2.0 * PI * f * t).sin() + 0.35 * (2.0 * PI * (f * 2.71).min(17_500.0) * t).sin() * (-t * 22.0).exp();
            let u = i as f64 / n as f64;
            let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
            out[i].0 += s * e * pgl * gl * 0.45;
            out[i].1 += s * e * pgr * gr * 0.45;
        }
    }
    out
}

fn synth_bottle_pop(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut ph = 0.0;
    let pop_t = dur * 0.24;
    for i in 0..n {
        let t = i as f64 / SR;
        if t < pop_t {
            let u = t / pop_t;
            let squeak = (2.0 * PI * (1200.0 + 1800.0 * u) * t).sin() * u * 0.28;
            out.push(squeak);
        } else {
            let t2 = t - pop_t;
            let f = base_hz * (0.68 + 0.32 * (1.0 - (-t2 * 120.0).exp()));
            ph += 2.0 * PI * f / SR;
            let tube = ph.sin() * (-t2 * 22.0 * damp).exp()
                + 0.35 * (2.0 * PI * (base_hz * 6.4) * t2).sin() * (-t2 * 52.0 * damp).exp();
            let air = hp.process(rng.next_f64(), 4200.0, 1.4, "highpass") * (-t2 * 180.0 * damp).exp() * 0.65;
            out.push((tube + air) * (t2 / 0.0015).min(1.0));
        }
    }
    out
}

fn synth_anvil_ring(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let m1 = (2.0 * PI * base_hz * 1.414 * t).sin() * 3.2 * (-t * 12.0 * damp).exp();
        let steel = (2.0 * PI * base_hz * t + m1).sin() * (-t * 4.2 * damp).exp()
            + 0.72 * (2.0 * PI * base_hz * 1.82 * t).sin() * (-t * 5.8 * damp).exp()
            + 0.45 * (2.0 * PI * (base_hz * 2.86).min(16_000.0) * t).sin() * (-t * 8.4 * damp).exp();
        let strike = hp.process(rng.next_f64(), 4200.0, 1.2, "highpass") * (-t * 180.0 * damp).exp() * 0.75;
        out.push((steel + strike) * (t / 0.0005).min(1.0));
    }
    out
}

fn synth_chain_rattle(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng = Rng(seed);
    let links = 22usize;
    for k in 0..links {
        let u = (k as f64 / links as f64).powf(1.25) * 0.84 + rng.next_unit() * 0.04;
        let u = u.clamp(0.0, 0.92);
        let off = (u * dur * SR).round() as usize;
        let f = (4600.0 + rng.next_unit() * 5200.0) * pitch_mul;
        let amp = (0.35 + 0.65 * rng.next_unit()) * (1.0 - u * 0.45);
        let sp = rng.next_f64() * 0.7;
        let (gl, gr) = pan_gains((pan_s + (pan_e - pan_s) * u + sp).clamp(-1.0, 1.0));
        let len = (0.028 * SR) as usize;
        for i in 0..len {
            if off + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let e = (-lt * 135.0 * damp).exp();
            let s = ((2.0 * PI * f.min(16_500.0) * lt).sin()
                + 0.72 * (2.0 * PI * (f * 1.48).min(17_200.0) * lt).sin()
                + 0.55 * rng.next_f64() * (-lt * 520.0).exp())
                * e
                * amp;
            out[off + i].0 += s * gl * 0.35;
            out[off + i].1 += s * gr * 0.35;
        }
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
        out.push(crisp * 1.8 + flex);
    }
    out
}

fn synth_paper_rustle(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng = Rng(seed);
    let crinkles = 46usize;
    for k in 0..crinkles {
        let u = ((k as f64 / crinkles as f64) * 0.86 + rng.next_unit() * 0.08).clamp(0.0, 0.94);
        let off = (u * dur * SR).round() as usize;
        let glen = ((0.0015 + rng.next_unit() * 0.0038) * SR).round() as usize;
        let f = (5800.0 + rng.next_unit() * 5800.0) * pitch_mul;
        let wave = (-((u - 0.22) / 0.14).powi(2)).exp() + (-((u - 0.74) / 0.15).powi(2)).exp() * 0.92;
        let amp = (0.3 + 0.7 * rng.next_unit()) * wave;
        let sp = rng.next_f64() * 0.65;
        let (gl, gr) = pan_gains((pan_s + (pan_e - pan_s) * u + sp).clamp(-1.0, 1.0));
        let mut hp = Svf::default();
        for i in 0..glen {
            if off + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let e = (-lt * 840.0).exp();
            let s = hp.process(rng.next_f64(), f, 3.0, "bandpass") * e * amp;
            out[off + i].0 += s * gl;
            out[off + i].1 += s * gr;
        }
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
    let mut fl = [Svf::default(), Svf::default(), Svf::default()];
    let mut fr = [Svf::default(), Svf::default(), Svf::default()];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let stroke1 = (-((u - 0.26) / 0.17).powi(2)).exp();
        let stroke2 = (-((u - 0.74) / 0.16).powi(2)).exp() * 0.82;
        let env = stroke1 + stroke2;
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let f1 = (240.0 + 110.0 * stroke2) * pitch_mul;
        let f2 = (620.0 + 240.0 * stroke1) * pitch_mul;
        let f3 = (1180.0 + 280.0 * stroke2) * pitch_mul;
        let sl = synth_formant_bank(pl, &mut fl, [f1, f2, f3], [2.2, 2.4, 1.8], [1.0, 0.75, 0.25]) * env;
        let sr = synth_formant_bank(pr, &mut fr, [f1 * 1.05, f2 * 0.95, f3 * 1.04], [2.2, 2.4, 1.8], [1.0, 0.75, 0.25]) * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_crust_crack(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let mut rng = Rng(seed);
    let fractures = ((dur / 0.020).round() as usize).clamp(4, 14);
    for _ in 0..fractures {
        let off = (rng.next_unit().powf(1.35) * dur * 0.74 * SR).round() as usize;
        let amp = 0.45 + 0.55 * rng.next_unit();
        let hi = (2400.0 + rng.next_unit() * 3800.0) * pitch_mul;
        let lo = (380.0 + rng.next_unit() * 440.0) * pitch_mul;
        let glen = (0.022 * SR) as usize;
        let mut bp = Svf::default();
        for i in 0..glen {
            if off + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let e = (-lt * 240.0 * damp).exp();
            let s = (bp.process(rng.next_f64(), hi, 2.0, "bandpass") * 0.9
                + (2.0 * PI * lo * lt).sin() * 0.35)
                * e
                * amp;
            out[off + i] += s;
        }
    }
    out
}

fn synth_ice_crack(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng = Rng(seed);
    let fractures = [(0.02, 0.55, -0.55), (0.31, 1.0, 0.45), (0.58, 0.82, -0.25), (0.81, 0.65, 0.6)];
    for &(u_start, amp, sp) in &fractures {
        let off = (u_start * dur * SR).round() as usize;
        let len = (0.045 * SR) as usize;
        let f0 = (7200.0 + rng.next_unit() * 3400.0) * pitch_mul;
        let (gl, gr) = pan_gains((pan_s + (pan_e - pan_s) * u_start + sp).clamp(-1.0, 1.0));
        let mut ph = 0.0;
        let mut hp = Svf::default();
        for i in 0..len {
            if off + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let f = (f0 * (1.0 - 0.62 * (lt / 0.032).min(1.0))).clamp(1800.0, 16_000.0);
            ph += 2.0 * PI * f / SR;
            let e = (-lt * 95.0 * damp).exp();
            let snap = hp.process(rng.next_f64(), 3800.0 * pitch_mul, 1.2, "highpass") * (-lt * 340.0).exp() * 1.1;
            let stress = (2.0 * PI * 320.0 * pitch_mul * lt).sin() * (-lt * 75.0).exp() * 0.45;
            let s = (ph.sin() * 0.72 * e + snap + stress) * amp;
            out[off + i].0 += s * gl;
            out[off + i].1 += s * gr;
        }
    }
    out
}

fn synth_water_drop(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut phase = 0.0;
    let bubble_t = 0.012;
    for i in 0..n {
        let t = i as f64 / SR;
        let plop = bp.process(rng.next_f64(), 780.0, 3.0, "bandpass") * (-t * 280.0).exp() * 0.35;
        let bubble = if t >= bubble_t {
            let t2 = t - bubble_t;
            let u2 = (t2 / (dur - bubble_t).max(0.02)).clamp(0.0, 1.0);
            let freq = (base_hz * (4.4_f64).powf(u2.powf(0.55))).min(11_000.0);
            phase += 2.0 * PI * freq / SR;
            phase.sin() * (t2 / 0.002).min(1.0) * (-t2 * 34.0 * damp).exp()
        } else {
            0.0
        };
        out.push(plop + bubble);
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
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut ph_plunge = 0.0;

    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f_plunge = (240.0 * (1.0 - 0.55 * u) + 85.0) * pitch_mul;
        ph_plunge += 2.0 * PI * f_plunge / SR;
        let plunge = ph_plunge.sin() * (-t * 16.0).exp() * 0.95;
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let swell = (t / 0.015).min(1.0) * (-t * (4.2 / dur.max(0.2))).exp();
        let body_l = lp_l.process(pl, (520.0 * (1.0 - 0.4 * u)) * pitch_mul, 1.2, "lowpass") * swell * 1.1;
        let body_r = lp_r.process(pr, (560.0 * (1.0 - 0.4 * u)) * pitch_mul, 1.2, "lowpass") * swell * 1.1;
        let spray_l = bp_l.process(pl, (2600.0 * (1.0 - 0.5 * u) + 600.0) * pitch_mul, 1.1, "bandpass") * swell * 0.75;
        let spray_r = bp_r.process(pr, (2850.0 * (1.0 - 0.5 * u) + 600.0) * pitch_mul, 1.1, "bandpass") * swell * 0.75;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out[i].0 += (plunge + body_l + spray_l) * gl;
        out[i].1 += (plunge + body_r + spray_r) * gr;
    }

    for d in 0..10usize {
        let start = ((0.025 + rng_l.next_unit() * dur * 0.62) * SR).round() as usize;
        let f = (480.0 + rng_l.next_unit() * 1100.0) * pitch_mul;
        let drop_buf = synth_water_drop(0.065, f, 1.3, seed.wrapping_add(d as u64 * 17));
        let dp = rng_r.next_f64() * 0.75;
        let (gl, gr) = pan_gains((pan_s + dp).clamp(-1.0, 1.0));
        for (i, v) in drop_buf.into_iter().enumerate() {
            if start + i < n {
                out[start + i].0 += v * 0.36 * gl;
                out[start + i].1 += v * 0.36 * gr;
            }
        }
    }
    out
}

fn synth_bubble_pop(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = vec![0.0; n];
    let glugs = [(0.0, 1.0), (0.24, 1.75), (0.50, 2.85), (0.74, 4.4)];
    for &(off_frac, mult) in &glugs {
        let st = (off_frac * dur * SR).round() as usize;
        let len = (dur * 0.19 * SR).round() as usize;
        let mut ph = 0.0;
        for i in 0..len {
            if st + i >= n {
                break;
            }
            let u = i as f64 / len as f64;
            let f = (base_hz * mult * (2.8_f64).powf(u.powf(0.55))).min(12_000.0);
            ph += 2.0 * PI * f / SR;
            let lt = i as f64 / SR;
            out[st + i] += ph.sin() * (PI * u).sin() * (-lt * 22.0 * damp).exp();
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
        let env = (-t * 28.0 * damp).exp();
        out.push((buzz + arc) * gate * env);
    }
    out
}

fn synth_static_snap(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let bursts = [0.0, 0.018, 0.036, 0.052];
    for i in 0..n {
        let t = i as f64 / SR;
        let mut env = 0.0;
        for &bt in &bursts {
            if t >= bt {
                let dt = t - bt;
                env += (-dt * 420.0 * damp).exp();
            }
        }
        let sig = hp.process(rng.next_f64(), 6800.0 * pitch_mul, 1.4, "highpass") * env;
        out.push(sig);
    }
    out
}
