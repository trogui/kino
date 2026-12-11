use super::dsp::{
    apply_edge_fades, apply_stereo_pan, pan_gains, polyblep_saw, polyblep_square,
    synth_formant_bank, PinkNoise, Rng, Svf, SR,
};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub fn render_motion(
    name: &str,
    dur: f64,
    note_hz: Option<f64>,
    pitch_mul: f64,
    brightness: f64,
    damp_scale: f64,
    pan_s: f64,
    pan_e: f64,
    seed: u64,
) -> Option<Vec<(f64, f64)>> {
    let tuned = |default_hz: f64| note_hz.unwrap_or(default_hz) * pitch_mul;
    let m2s = |m: Vec<f64>| apply_stereo_pan(&m, pan_s, pan_e);

    let out = match name {
        "whoosh_soft" => synth_whoosh_soft(dur, pitch_mul, pan_s, pan_e, seed),
        "whoosh_fast" => synth_whoosh_fast(dur, pitch_mul, pan_s, pan_e, seed),
        "swipe_clean" => synth_swipe_clean(dur, pitch_mul, pan_s, pan_e, seed),
        "swipe_silky" => synth_swipe_silky(dur, pitch_mul, pan_s, pan_e, seed),
        "card_slide" => synth_card_slide(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "page_turn" => synth_page_turn(dur, pitch_mul, pan_s, pan_e, seed),
        "drawer_slide" => synth_drawer_slide(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "zoom_whoosh" => synth_zoom_whoosh(dur, pitch_mul, pan_s, pan_e, seed),

        "whoosh_deep" => synth_whoosh_deep(dur, pitch_mul, pan_s, pan_e, seed),
        "air_puff" => m2s(synth_air_puff(dur, pitch_mul, damp_scale, seed)),
        "flyby_jet" => synth_flyby_jet(dur, pitch_mul, pan_s, pan_e, seed),
        "blade_slice" => synth_blade_slice(dur, pitch_mul, pan_s, pan_e, seed),
        "whip_crack" => synth_whip_crack(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "wind_gust_pass" => synth_wind_gust_pass(dur, pitch_mul, pan_s, pan_e, seed),
        "vapor_hiss" => synth_vapor_hiss(dur, pitch_mul, pan_s, pan_e, seed),
        "sub_swell_pass" => synth_sub_swell_pass(dur, tuned(56.0), pan_s, pan_e, seed),

        "riser" => synth_riser(dur, tuned(110.0), pan_s, pan_e, seed),
        "reverse_swell" => synth_reverse_swell(dur, tuned(164.81), pan_s, pan_e, seed),
        "riser_tonal" => synth_riser_tonal(dur, tuned(130.81), pan_s, pan_e),
        "riser_analog" => synth_riser_analog(dur, tuned(65.41), brightness, pan_s, pan_e),
        "riser_shimmer" => synth_riser_shimmer(dur, tuned(3520.0), pan_s, pan_e, seed),
        "riser_digital" => synth_riser_digital(dur, tuned(220.0), pan_s, pan_e, seed),
        "reverse_cymbal" => synth_reverse_cymbal(dur, pitch_mul, pan_s, pan_e, seed),
        "tension_pull" => synth_tension_pull(dur, tuned(196.0), pan_s, pan_e, seed),

        "faller" => synth_faller(dur, tuned(440.0), pan_s, pan_e, seed),
        "tape_stop" => synth_tape_stop(dur, tuned(261.63), pan_s, pan_e, seed),
        "vinyl_brake" => synth_vinyl_brake(dur, tuned(185.0), pan_s, pan_e, seed),
        "power_down" => synth_power_down(dur, tuned(320.0), pan_s, pan_e, seed),
        "power_up" => synth_power_up(dur, tuned(75.0), pan_s, pan_e, seed),
        "impact_tail" => synth_impact_tail(dur, tuned(55.0), damp_scale, pan_s, pan_e, seed),
        "sub_dive" => synth_sub_dive(dur, tuned(220.0), damp_scale, pan_s, pan_e, seed),

        "glitch_burst" => m2s(synth_glitch_burst(dur, pitch_mul, seed)),
        "data_zip" => synth_data_zip(dur, tuned(680.0), pan_s, pan_e, seed),
        "bit_wipe" => synth_bit_wipe(dur, pitch_mul, pan_s, pan_e, seed),
        "scan_sweep" => synth_scan_sweep(dur, tuned(1200.0), pan_s, pan_e),
        "warp_phase" => synth_warp_phase(dur, tuned(240.0), pan_s, pan_e, seed),
        "modem_chirp" => m2s(synth_modem_chirp(dur, tuned(960.0), seed)),
        "portal_shift" => synth_portal_shift(dur, tuned(293.66), pan_s, pan_e, seed),

        "fabric_snap" => m2s(synth_fabric_snap(dur, pitch_mul, damp_scale, seed)),
        "zip_fast" => synth_zip_fast(dur, pitch_mul, pan_s, pan_e, seed),
        "velcro_rip" => synth_velcro_rip(dur, pitch_mul, pan_s, pan_e, seed),
        "mech_slide" => synth_mech_slide(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "gear_whir" => synth_gear_whir(dur, pitch_mul, pan_s, pan_e, seed),
        "tonal_swoosh" => synth_tonal_swoosh(dur, tuned(329.63), pan_s, pan_e, seed),
        _ => return None,
    };
    Some(out)
}

fn synth_whoosh_soft(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x200F);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let env = (PI * u).sin().powf(1.8);
        let arc = (PI * u).sin().powf(1.5);
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let cut = (280.0 + 1150.0 * arc) * pitch_mul;
        let sl = bp_l.process(pl, cut, 1.7, "bandpass") * env;
        let sr = bp_r.process(pr, cut * 1.07, 1.7, "bandpass") * env;
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (pan_s - 0.35 + 0.7 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_whoosh_fast(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x201F);
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let peak_u = (u / 0.34).min(1.0);
        let env = peak_u.powf(1.0) * (1.0 - ((u - 0.34).max(0.0) / 0.66)).powf(1.8);
        let doppler = (1.0 - (u - 0.32).abs() * 2.1).clamp(0.0, 1.0).powf(1.4);
        let cut = (260.0 + 2400.0 * doppler) * pitch_mul;
        let f_whoop = (130.0 + 340.0 * doppler) * pitch_mul;
        ph += 2.0 * PI * f_whoop / SR;
        let whoop = ph.sin() * doppler * env * 0.55;
        let sl = svf_l.process(rng_l.next_f64(), cut, 2.2, "bandpass") * env + whoop;
        let sr = svf_r.process(rng_r.next_f64(), cut * 1.08, 2.2, "bandpass") * env + whoop;
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (-0.75 + 1.5 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_swipe_clean(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x812);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let env = (PI * u).sin().powf(1.3);
        let cut = (2400.0 + 4600.0 * u) * pitch_mul;
        let al = hp_l.process(pink_l.next(rng_l.next_f64()), cut, 1.4, "highpass");
        let ar = hp_r.process(pink_r.next(rng_r.next_f64()), cut * 1.05, 1.4, "highpass");
        let f = (720.0 + 960.0 * u) * pitch_mul;
        ph += 2.0 * PI * f / SR;
        let tone = ph.sin() * env * 0.24;
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (pan_s - 0.4 + 0.8 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        out.push(((al * env + tone) * gl, (ar * env + tone) * gr));
    }
    out
}

fn synth_swipe_silky(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x511C);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut b1_l = Svf::default();
    let mut b1_r = Svf::default();
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let env = u.powf(2.2) * (1.0 - u).powf(0.75);
        let f1 = (2800.0 + 3600.0 * u) * pitch_mul;
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let sl = b1_l.process(pl, f1, 7.5, "bandpass") * env;
        let sr = b1_r.process(pr, f1 * 1.06, 7.5, "bandpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_card_slide(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut bp = Svf::default();
    let stop_t = dur * 0.74;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let p = pink.next(rng.next_f64());
        let grain = 0.68 + 0.32 * (2.0 * PI * 42.0 * t).sin();
        let slide = if t < stop_t {
            let us = t / stop_t;
            bp.process(p, (1400.0 + 2100.0 * (1.0 - us)) * pitch_mul, 1.4, "bandpass")
                * (PI * us).sin().powf(0.7)
                * grain
        } else {
            0.0
        };
        let stop = if t >= stop_t {
            let t2 = t - stop_t;
            (2.0 * PI * 340.0 * pitch_mul * t2).sin() * (-t2 * 130.0 * damp).exp() * 0.85
                + p * (-t2 * 220.0 * damp).exp() * 0.65
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = slide + stop;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_page_turn(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xA9E);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let lift = (-((u - 0.14) / 0.08).powi(2)).exp() * 0.7;
        let flip = (-((u - 0.48) / 0.16).powi(2)).exp();
        let settle = (-((u - 0.82) / 0.09).powi(2)).exp() * 0.55;
        let flutter = 0.7 + 0.3 * (2.0 * PI * 24.0 * t).sin();
        let env = (lift + flip + settle) * flutter;
        let cut = (950.0 + 3600.0 * flip + 1800.0 * lift) * pitch_mul;
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let crinkle = if rng_l.next_unit() < 0.03 { rng_l.next_f64() * 0.45 } else { 0.0 };
        let sl = (svf_l.process(pl + crinkle, cut, 1.6, "bandpass") + (2.0 * PI * 185.0 * pitch_mul * t).sin() * flip * 0.15) * env;
        let sr = (svf_r.process(pr - crinkle, cut * 1.08, 1.6, "bandpass") + (2.0 * PI * 185.0 * pitch_mul * t).sin() * flip * 0.15) * env;
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (pan_s + 0.45 - 0.9 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_drawer_slide(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut hp = Svf::default();
    let dock_t = dur * 0.78;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let w = rng.next_f64();
        let glide = if t < dock_t {
            let ug = t / dock_t;
            let vel = (PI * ug).sin().powf(0.7);
            let bearings = 0.45 + 0.55 * (2.0 * PI * (34.0 + 22.0 * vel) * t).sin().abs();
            let rail = bp.process(w, (920.0 + 1450.0 * ug) * pitch_mul, 2.6, "bandpass") * 0.85
                + hp.process(w, 3200.0 * pitch_mul, 1.5, "highpass") * 0.45;
            rail * vel * bearings
        } else {
            0.0
        };
        let dock = if t >= dock_t {
            let t2 = t - dock_t;
            (2.0 * PI * 210.0 * pitch_mul * t2).sin() * (-t2 * 75.0 * damp).exp() * 1.0
                + (2.0 * PI * 1180.0 * pitch_mul * t2).sin() * (-t2 * 140.0 * damp).exp() * 0.6
                + w * (-t2 * 280.0 * damp).exp() * 0.75
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = glide + dock;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_zoom_whoosh(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x2000);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let env = arc.powf(1.4);
        let cut = (280.0 * (12.0_f64).powf(arc)) * pitch_mul;
        let sl = bp_l.process(pink_l.next(rng_l.next_f64()), cut, 5.2, "bandpass");
        let sr = bp_r.process(pink_r.next(rng_r.next_f64()), cut * 1.03, 5.2, "bandpass");
        let sub_f = (70.0 + 90.0 * arc) * pitch_mul;
        ph += 2.0 * PI * sub_f / SR;
        let sub = ph.sin() * arc.powi(2) * 0.45;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((sl * env + sub) * gl, (sr * env + sub) * gr));
    }
    out
}

fn synth_whoosh_deep(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xDEE9);
    let mut brown_l = 0.0;
    let mut brown_r = 0.0;
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let env = arc.powf(1.55);
        brown_l = (brown_l * 0.992 + rng_l.next_f64() * 0.09).clamp(-1.0, 1.0);
        brown_r = (brown_r * 0.992 + rng_r.next_f64() * 0.09).clamp(-1.0, 1.0);
        let cut = (65.0 + 260.0 * arc.powf(1.5)) * pitch_mul;
        let rl = lp_l.process(brown_l * 3.0, cut, 1.4, "lowpass")
            + bp_l.process(rng_l.next_f64(), (380.0 + 720.0 * arc) * pitch_mul, 2.5, "bandpass") * 0.25;
        let rr = lp_r.process(brown_r * 3.0, cut * 1.05, 1.4, "lowpass")
            + bp_r.process(rng_r.next_f64(), (410.0 + 720.0 * arc) * pitch_mul, 2.5, "bandpass") * 0.25;
        let f = (42.0 + 48.0 * arc) * pitch_mul;
        ph += 2.0 * PI * f / SR;
        let sub = ph.sin() * env * 0.55;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((rl * env + sub) * gl, (rr * env + sub) * gr));
    }
    out
}

fn synth_air_puff(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let att = (t / 0.0012).min(1.0);
        let valve = (2.0 * PI * 175.0 * pitch_mul * t).sin() * (-t * 140.0 * damp).exp() * 0.55;
        let cut = (4400.0 * (1.0 - 0.72 * u) + 950.0) * pitch_mul;
        let jet = hp.process(rng.next_f64(), cut, 1.3, "highpass") * (-t * (16.0 * damp / dur.max(0.15))).exp();
        out.push((valve + jet) * att);
    }
    out
}

fn synth_flyby_jet(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xF1B);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let mut p1 = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let dop = 1.0 / (1.0 + 0.65 * ((u - 0.45) * 4.5).tanh());
        let env = (PI * u).sin().powf(1.55);
        let f1 = 420.0 * dop * pitch_mul;
        p1 += 2.0 * PI * f1 / SR;
        let turbine = (p1.sin() * 0.35 + (2.0 * p1).sin() * 0.25) * env;
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let cut = (1200.0 * dop + 1800.0 * env) * pitch_mul;
        let jet_l = (bp_l.process(pl, cut, 1.4, "bandpass") + hp_l.process(pl, 3200.0 * pitch_mul, 0.9, "highpass") * 0.65) * env;
        let jet_r = (bp_r.process(pr, cut * 1.08, 1.4, "bandpass") + hp_r.process(pr, 3400.0 * pitch_mul, 0.9, "highpass") * 0.65) * env;
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (-0.85 + 1.7 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        out.push(((turbine + jet_l) * gl, (turbine + jet_r) * gr));
    }
    out
}

fn synth_blade_slice(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut ph = 0.0;
    let mut mph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let env = (u / 0.16).min(1.0).powf(0.5) * (1.0 - ((u - 0.16).max(0.0) / 0.84)).powf(1.7);
        let f = (4600.0 + 5200.0 * (1.0 - u).powf(1.2)) * pitch_mul;
        ph += 2.0 * PI * f.min(16_000.0) / SR;
        mph += 2.0 * PI * (f * 1.414).min(17_000.0) / SR;
        let steel = (ph + 2.2 * mph.sin() * env).sin() * 0.85
            + (2.0 * PI * (7950.0 * pitch_mul).min(17_000.0) * (i as f64 / SR)).sin() * 0.45 * (1.0 - u);
        let air = hp.process(rng.next_f64(), 8200.0 * pitch_mul, 2.2, "highpass") * 0.35;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = (steel + air) * env;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_whip_crack(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut hp = Svf::default();
    let crack_t = dur * 0.78;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let w = rng.next_f64();
        let sweep = if t < crack_t {
            let us = t / crack_t;
            bp.process(w, (260.0 + 1800.0 * us.powi(2)) * pitch_mul, 3.2, "bandpass") * us.powf(1.4) * 0.75
        } else {
            0.0
        };
        let crack = if t >= crack_t {
            let t2 = t - crack_t;
            hp.process(w, 6200.0 * pitch_mul, 0.9, "highpass") * (-t2 * 185.0 * damp).exp() * 1.6
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = sweep + crack;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_wind_gust_pass(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x9057);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut w_l = Svf::default();
    let mut w_r = Svf::default();
    let mut b_l = Svf::default();
    let mut b_r = Svf::default();
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let env = arc.powf(1.3);
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let f_whistle = (440.0 + 680.0 * arc) * pitch_mul;
        let sl = (w_l.process(pl, f_whistle, 9.5, "bandpass") * 0.9
            + b_l.process(pl, 240.0 * pitch_mul, 1.2, "lowpass") * 0.45)
            * env;
        let sr = (w_r.process(pr, f_whistle * 1.07, 9.5, "bandpass") * 0.9
            + b_r.process(pr, 260.0 * pitch_mul, 1.2, "lowpass") * 0.45)
            * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_vapor_hiss(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x57EA);
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let valve = (2.0 * PI * 310.0 * pitch_mul * t).sin() * (-t * 145.0).exp() * 0.85;
        let env = (t / 0.004).min(1.0) * (-t * 4.5).exp() * (1.0 - u.powi(6));
        let cut = (4200.0 - 1900.0 * u) * pitch_mul;
        let sl = bp_l.process(rng_l.next_f64(), cut, 2.2, "bandpass") * env + valve;
        let sr = bp_r.process(rng_r.next_f64(), cut * 1.07, 2.2, "bandpass") * env + valve;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_sub_swell_pass(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, _seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let mut ph_l = 0.0;
    let mut ph_r = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let env = arc.powf(1.8);
        let f = base_hz * (0.9 + 1.45 * u);
        let dl = f * 0.994 / SR;
        let dr = f * 1.006 / SR;
        ph_l = (ph_l + dl) % 1.0;
        ph_r = (ph_r + dr) % 1.0;
        let raw_l = polyblep_saw(ph_l, dl) * 0.65 + (2.0 * PI * ph_l).sin() * 0.35;
        let raw_r = polyblep_saw(ph_r, dr) * 0.65 + (2.0 * PI * ph_r).sin() * 0.35;
        let cut = 110.0 + 620.0 * u.powf(1.5) * arc;
        let sl = lp_l.process(raw_l, cut, 3.2, "lowpass") * env;
        let sr = lp_r.process(raw_r, cut * 1.06, 3.2, "lowpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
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

fn synth_reverse_swell(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut buf = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let partials = [
        (1.0, 1.0, 1.5),
        (1.41, 0.72, 1.9),
        (1.73, 0.58, 2.3),
        (2.24, 0.42, 3.0),
        (2.91, 0.30, 3.8),
        (4.12, 0.18, 4.8),
    ];
    let det_l: Vec<f64> = (0..partials.len()).map(|_| 1.0 + rng.next_f64() * 0.004).collect();
    let det_r: Vec<f64> = (0..partials.len()).map(|_| 1.0 + rng.next_f64() * 0.004).collect();
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (pi, &(ratio, amp, dec)) in partials.iter().enumerate() {
            let env = (-t * dec).exp();
            let fl = (base_hz * ratio * det_l[pi]).min(16_000.0);
            let fr = (base_hz * ratio * det_r[pi]).min(16_000.0);
            sl += (2.0 * PI * fl * t).sin() * amp * env;
            sr += (2.0 * PI * fr * t).sin() * amp * env;
        }
        let shimmer = svf.process(pink.next(rng.next_f64()), 3200.0, 1.5, "highpass")
            * (-t * (3.8 / dur.max(0.2))).exp()
            * 0.35;
        let (gl, gr) = pan_gains(pan_e + (pan_s - pan_e) * u);
        buf.push(((sl + shimmer) * gl, (sr - shimmer) * gr));
    }
    buf.reverse();
    apply_edge_fades(&mut buf, 0.018, 0.006);
    buf
}

fn synth_riser_tonal(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let ratios = [1.0, 1.4983, 2.0, 3.0];
    let mut ph_l = [0.0; 4];
    let mut ph_r = [0.15; 4];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = u.powf(2.1) * ((dur - t) / 0.018).clamp(0.0, 1.0);
        let sweep = 2.0_f64.powf(u * 3.0);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (k, &r) in ratios.iter().enumerate() {
            let fl = (base_hz * r * sweep * (1.0 - 0.003 * (k as f64 + 1.0))).min(15_000.0);
            let fr = (base_hz * r * sweep * (1.0 + 0.003 * (k as f64 + 1.0))).min(15_000.0);
            ph_l[k] += 2.0 * PI * fl / SR;
            ph_r[k] += 2.0 * PI * fr / SR;
            let w = (1.0 / (1.0 + 0.45 * k as f64)) * (0.4 + 0.6 * u);
            sl += ph_l[k].sin() * w;
            sr += ph_r[k].sin() * w;
        }
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * env * gl, sr * env * gr));
    }
    out
}

fn synth_riser_analog(dur: f64, base_hz: f64, brightness: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut p1 = 0.0;
    let mut p2 = 0.23;
    let mut p3 = 0.61;
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (0.15 + 0.85 * u.powf(1.6)) * ((dur - t) / 0.025).clamp(0.0, 1.0);
        let f = base_hz * (1.0 + 1.5 * u.powf(2.0));
        let d1 = f / SR;
        let d2 = f * 1.008 / SR;
        let d3 = f * 0.992 / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        p3 = (p3 + d3) % 1.0;
        let raw_l = polyblep_saw(p1, d1) * 0.5 + polyblep_saw(p2, d2) * 0.5;
        let raw_r = polyblep_saw(p1, d1) * 0.5 + polyblep_saw(p3, d3) * 0.5;
        let cut = (180.0 + (3200.0 + 5200.0 * brightness) * u.powf(2.4)).clamp(120.0, 14_000.0);
        let q = 1.2 + 5.5 * u.powf(1.8);
        let sl = lp_l.process(raw_l, cut, q, "lowpass") * env;
        let sr = lp_r.process(raw_r, cut * 1.03, q, "lowpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_riser_shimmer(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let mut rng = Rng(seed);
    let grains = 64usize;
    let ratios = [1.0, 1.25, 1.5, 2.0, 2.5, 3.0];
    for g in 0..grains {
        let u = (g as f64 + rng.next_unit() * 0.8) / grains as f64;
        let off = (u.powf(1.25) * dur * 0.85 * SR).round() as usize;
        let glen = ((0.11 + 0.14 * rng.next_unit()) * SR).round() as usize;
        let r = ratios[(rng.next_u64() as usize) % ratios.len()];
        let f = (base_hz * r * (1.0 + 0.45 * u)).min(15_500.0);
        let amp = 0.18 + 0.82 * u.powf(2.0);
        let sp = rng.next_f64() * 0.8;
        let (sgl, sgr) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for i in 0..glen {
            if off + i >= n {
                break;
            }
            let gu = i as f64 / glen as f64;
            let w = 0.5 * (1.0 - (2.0 * PI * gu).cos());
            let s = (2.0 * PI * f * (i as f64 / SR)).sin() * w * amp;
            out[off + i].0 += s * sgl;
            out[off + i].1 += s * sgr;
        }
    }
    for (i, (l, r)) in out.iter_mut().enumerate() {
        let u = i as f64 / n as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        *l *= gl;
        *r *= gr;
    }
    out
}

fn synth_riser_digital(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut ph = 0.0;
    let mut hold = 0.0;
    let notes = [1.0, 1.189, 1.335, 1.498, 1.782, 2.0, 2.378, 2.996, 4.0];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let step_idx = ((u.powf(1.5) * 24.0) as usize) % notes.len();
        let oct = 2.0_f64.powf((u * 2.0).floor());
        let f = (base_hz * notes[step_idx] * oct).min(8000.0);
        ph = (ph + f / SR) % 1.0;
        let dec = (18.0 - 14.0 * u).round().max(2.0) as usize;
        if i % dec == 0 {
            let raw = polyblep_square(ph, f / SR) * 0.75 + rng.next_f64() * 0.15;
            hold = (raw * 10.0).round() / 10.0;
        }
        let env = u.powf(1.4) * ((dur - t) / 0.018).clamp(0.0, 1.0);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((hold * env * gl, hold * env * gr));
    }
    out
}

fn synth_reverse_cymbal(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut buf = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xC1B);
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let metal_freqs = [4120.0, 5870.0, 7490.0, 9240.0, 11100.0];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let decay = (1.0 - u).powf(3.6);
        let wl = rng_l.next_f64();
        let wr = rng_r.next_f64();
        let mut ring = 0.0;
        for (mi, &mf) in metal_freqs.iter().enumerate() {
            ring += (2.0 * PI * mf * pitch_mul * t + mi as f64).sin() * 0.28;
        }
        let wash_l = hp_l.process(wl, (4800.0 + 3600.0 * (1.0 - u)) * pitch_mul, 1.0, "highpass") * 0.9;
        let wash_r = hp_r.process(wr, (5100.0 + 3600.0 * (1.0 - u)) * pitch_mul, 1.0, "highpass") * 0.9;
        let (gl, gr) = pan_gains(pan_e + (pan_s - pan_e) * u);
        buf.push(((wash_l + ring) * decay * gl, (wash_r - ring * 0.8) * decay * gr));
    }
    buf.reverse();
    apply_edge_fades(&mut buf, 0.02, 0.005);
    buf
}

fn synth_tension_pull(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut fl = [Svf::default(), Svf::default(), Svf::default()];
    let mut fr = [Svf::default(), Svf::default(), Svf::default()];
    let mut p1 = 0.0;
    let mut p2 = 0.37;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let vib = 1.0 + 0.02 * u * (2.0 * PI * (6.2 + 3.0 * u) * t).sin();
        let f = base_hz * (1.0 + 1.05 * u.powf(1.8)) * vib;
        let d1 = f / SR;
        let d2 = f * 1.0595 / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let rosin = rng.next_f64() * 0.28 * u;
        let src_l = polyblep_saw(p1, d1) + polyblep_saw(p2, d2) * 0.65 + rosin;
        let src_r = polyblep_saw(p2, d2) + polyblep_saw(p1, d1) * 0.65 - rosin;
        let fmts = [280.0 + 260.0 * u, 740.0 + 860.0 * u, 1850.0 + 1450.0 * u];
        let sl = synth_formant_bank(src_l, &mut fl, fmts, [5.0, 6.0, 4.5], [1.0, 0.9, 0.55]);
        let sr = synth_formant_bank(src_r, &mut fr, [fmts[0] * 1.04, fmts[1] * 0.96, fmts[2] * 1.03], [5.0, 6.0, 4.5], [1.0, 0.9, 0.55]);
        let env = u.powf(2.2) * ((dur - t) / 0.022).clamp(0.0, 1.0);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * env * gl, sr * env * gr));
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

fn synth_tape_stop(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let ratios = [1.0, 1.2599, 1.4983, 2.0];
    let mut ph_l = [0.0; 4];
    let mut ph_r = [0.2; 4];
    let stop_u = 0.88;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let speed = (1.0 - (u / stop_u).min(1.0)).powf(2.1);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (k, &r) in ratios.iter().enumerate() {
            let dl = (base_hz * r * speed * 0.997) / SR;
            let dr = (base_hz * r * speed * 1.003) / SR;
            ph_l[k] = (ph_l[k] + dl) % 1.0;
            ph_r[k] = (ph_r[k] + dr) % 1.0;
            sl += (polyblep_saw(ph_l[k], dl) * 0.45 + (2.0 * PI * ph_l[k]).sin() * 0.55) * 0.3;
            sr += (polyblep_saw(ph_r[k], dr) * 0.45 + (2.0 * PI * ph_r[k]).sin() * 0.55) * 0.3;
        }
        let hiss = rng.next_f64() * 0.04 * speed;
        let cut = (280.0 + 3800.0 * speed).clamp(120.0, 9000.0);
        let fl = lp_l.process((sl + hiss).tanh(), cut, 1.1, "lowpass") * (1.0 - u.powf(4.0));
        let fr = lp_r.process((sr - hiss).tanh(), cut, 1.1, "lowpass") * (1.0 - u.powf(4.0));
        let thump = if u >= stop_u {
            let t2 = (u - stop_u) * dur;
            (2.0 * PI * 92.0 * t2).sin() * (-t2 * 45.0).exp() * 0.45
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((fl + thump) * gl, (fr + thump) * gr));
    }
    out
}

fn synth_vinyl_brake(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let speed = (1.0 - u).powf(2.6);
        let f = base_hz * (0.15 + 2.4 * speed);
        ph += 2.0 * PI * f / SR;
        let groove = (ph.sin() + 0.5 * (2.0 * ph).sin() + 0.25 * (3.0 * ph).sin()).tanh() * speed.powf(0.5);
        let scratch = bp.process(rng.next_f64(), (450.0 + 3600.0 * speed).clamp(180.0, 8000.0), 3.4, "bandpass") * (0.4 + 0.6 * speed);
        let crackle = if rng.next_unit() < 0.008 { rng.next_f64() * 0.65 } else { 0.0 };
        let env = (1.0 - u).powf(0.55);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = (groove * 0.7 + scratch * 0.65 + crackle) * env;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_power_down(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let speed = (1.0 - u).powf(1.9);
        let f = (24.0 + base_hz * speed).max(20.0);
        p1 += 2.0 * PI * f / SR;
        p2 += 2.0 * PI * (f * 2.01) / SR;
        let raw = p1.sin() * 0.65 + p2.sin() * 0.35 + (3.0 * p1).sin() * 0.2 * speed + rng.next_f64() * 0.06 * speed;
        let sig = lp.process(raw, (180.0 + 2600.0 * speed).clamp(100.0, 9000.0), 2.8, "lowpass");
        let env = (1.0 - u).powf(0.75);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sig * env * gl, sig * env * gr));
    }
    out
}

fn synth_power_up(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, _seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut lp = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.0;
    let lock_u = 0.80;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let ramp = (u / lock_u).min(1.0).powf(1.3);
        let f = base_hz * (0.85 + 5.8 * ramp);
        let d1 = f / SR;
        let d2 = (f * 1.5) / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let raw = polyblep_saw(p1, d1) * 0.6 + polyblep_square(p2, d2) * 0.35;
        let hum = lp.process(raw, (420.0 + 4800.0 * ramp).clamp(200.0, 12_000.0), 2.5, "lowpass") * (0.2 + 0.8 * ramp);
        let lock = if u >= lock_u {
            let t2 = (u - lock_u) * dur;
            let fl = base_hz * 8.0;
            (2.0 * PI * fl * t2).sin() * (-t2 * 16.0).exp() * 0.75
        } else {
            0.0
        };
        let env = ((dur - t) / 0.035).clamp(0.0, 1.0);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = (hum + lock) * env;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_impact_tail(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x1A11);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f = base_hz + base_hz * 1.8 * (-t * 24.0).exp();
        ph += 2.0 * PI * f / SR;
        let punch = ph.sin() * (-t * 14.0 * damp).exp() * 0.85;
        let tail_env = (t / 0.025).min(1.0) * (-t * (2.6 * damp / dur.max(0.4))).exp();
        let cut = (4200.0 * (1.0 - u * 0.55) + 1200.0).clamp(500.0, 10_000.0);
        let wl = hp_l.process(pink_l.next(rng_l.next_f64()), cut, 1.4, "highpass") * tail_env * 1.1;
        let wr = hp_r.process(pink_r.next(rng_r.next_f64()), cut * 1.12, 1.4, "highpass") * tail_env * 1.1;
        let shim = (2.0 * PI * 1480.0 * t).sin() * tail_env * 0.16;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((punch + wl + shim) * gl, (punch + wr - shim) * gr));
    }
    out
}

fn synth_sub_dive(dur: f64, start_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xD17E);
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.25;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let arc = (PI * u).sin();
        let f = (start_hz * (0.18_f64).powf(u.powf(1.1))).max(36.0);
        let d1 = f * 0.994 / SR;
        let d2 = f * 1.006 / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let env = arc.powf(1.15) * (-t * 0.6 * damp).exp();
        let sub_l = polyblep_saw(p1, d1) * 0.35 + (2.0 * PI * p1).sin() * 0.65;
        let sub_r = polyblep_saw(p2, d2) * 0.35 + (2.0 * PI * p2).sin() * 0.65;
        let cut = (2100.0 * (1.0 - u).powf(1.8) + 110.0).clamp(90.0, 4200.0);
        let wl = bp_l.process(rng_l.next_f64(), cut, 4.2, "bandpass") * 0.85;
        let wr = bp_r.process(rng_r.next_f64(), cut * 1.06, 4.2, "bandpass") * 0.85;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((sub_l * 0.65 + wl) * env * gl, (sub_r * 0.65 + wr) * env * gr));
    }
    out
}

fn synth_glitch_burst(dur: f64, pitch_mul: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hold = 0.0;
    let mut step = 8usize;
    let mut gate = 1.0;
    let mut phase = 0.0;
    for i in 0..n {
        if i % 540 == 0 {
            step = (3 + (rng.next_unit() * 22.0) as usize).max(2);
            gate = if rng.next_unit() > 0.32 { 1.0 } else { 0.0 };
        }
        let freq = (720.0 + (step as f64) * 185.0) * pitch_mul;
        phase = (phase + freq / SR) % 1.0;
        let raw = if rng.next_unit() > 0.25 {
            polyblep_square(phase, freq / SR)
        } else {
            rng.next_f64()
        };
        if i % step == 0 {
            hold = (raw * 4.0).round() / 4.0;
        }
        let u = i as f64 / n as f64;
        let env = (1.0 - u * 0.25) * ((n - i) as f64 / 180.0).clamp(0.0, 1.0);
        out.push(hold * gate * env);
    }
    out
}

fn synth_data_zip(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut ph = 0.0;
    let mut mph = 0.0;
    let hops = 8usize;
    let mut hop_ratios = [1.0; 8];
    for (k, slot) in hop_ratios.iter_mut().enumerate() {
        *slot = 1.0 + (k as f64) * 0.34 + rng.next_unit() * 0.25;
    }
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let idx = ((u * hops as f64) as usize).min(hops - 1);
        let f = (base_hz * hop_ratios[idx]).min(10_000.0);
        ph += 2.0 * PI * f / SR;
        mph += 2.0 * PI * (f * 1.5) / SR;
        let cell_u = (u * hops as f64) % 1.0;
        let cell_env = (PI * cell_u).sin().powf(0.4);
        let sig = (ph + 1.8 * mph.sin()).sin() * cell_env * (PI * u).sin().powf(0.5);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sig * gl, sig * gr));
    }
    out
}

fn synth_bit_wipe(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, _seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut hold = 0.0;
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let f = (280.0 + 2100.0 * arc.powf(1.3)) * pitch_mul;
        let dt = f / SR;
        ph = (ph + dt) % 1.0;
        let step = (26.0 - 20.0 * arc).round().max(3.0) as usize;
        if i % step == 0 {
            let raw = polyblep_square(ph, dt) * 0.7 + polyblep_saw((ph * 1.5) % 1.0, dt * 1.5) * 0.3;
            hold = (raw * 5.0).round() / 5.0;
        }
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (-0.75 + 1.5 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        let s = hold * arc.powf(0.75);
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_scan_sweep(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut pc = 0.0;
    let mut pm = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let fc = (base_hz * (5.6_f64).powf(u.powf(1.1))).min(13_000.0);
        pc += 2.0 * PI * fc / SR;
        pm += 2.0 * PI * (fc * 1.5) / SR;
        let gate = if (2.0 * PI * 16.0 * t).sin() > 0.12 { 1.0 } else { 0.05 };
        let env = u.powf(0.8) * (1.0 - u).powf(0.45);
        let sig = (pc + 1.4 * u * pm.sin()).sin() * env * gate;
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (-0.85 + 1.7 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        out.push((sig * gl, sig * gr));
    }
    out
}

fn synth_warp_phase(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x9AA5);
    let mut buf_l = vec![0.0_f64; 512];
    let mut buf_r = vec![0.0_f64; 512];
    let mut idx = 0usize;
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        ph += 2.0 * PI * (base_hz * (0.8 + 0.9 * arc)) / SR;
        let in_l = ph.sin() * 0.45 + rng_l.next_f64() * 0.35;
        let in_r = (ph + 0.5).sin() * 0.45 + rng_r.next_f64() * 0.35;
        let d_l = (24.0 + 210.0 * (0.5 + 0.5 * (2.0 * PI * 2.2 * u).sin())) as usize;
        let d_r = (24.0 + 210.0 * (0.5 + 0.5 * (2.0 * PI * 2.2 * u + 1.2).sin())) as usize;
        let yl = in_l + 0.72 * buf_l[(idx + 512 - d_l) % 512];
        let yr = in_r + 0.72 * buf_r[(idx + 512 - d_r) % 512];
        buf_l[idx] = yl.clamp(-2.0, 2.0);
        buf_r[idx] = yr.clamp(-2.0, 2.0);
        idx = (idx + 1) % 512;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((yl * arc * gl, yr * arc * gr));
    }
    out
}

fn synth_modem_chirp(dur: f64, base_hz: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let symbols = 16usize;
    let mut freqs = [0.0; 16];
    for f in freqs.iter_mut() {
        *f = if rng.next_unit() > 0.5 { base_hz * 2.15 } else { base_hz * 1.15 };
    }
    let mut ph = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let idx = ((u * symbols as f64) as usize).min(symbols - 1);
        let f = freqs[idx];
        let dt = f / SR;
        ph = (ph + dt) % 1.0;
        let s = polyblep_square(ph, dt) * (PI * u).sin().powf(0.25);
        out.push(s);
    }
    out
}

fn synth_portal_shift(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut pc = 0.0;
    let mut pm = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let fc = base_hz * (0.7 + 1.8 * u);
        let fm = (38.0 + 260.0 * arc) * (base_hz / 293.66);
        pc += 2.0 * PI * fc / SR;
        pm += 2.0 * PI * fm / SR;
        let ring_l = pc.sin() * pm.sin();
        let ring_r = (pc + 1.1).sin() * (pm + 0.7).cos();
        let air = bp.process(rng.next_f64(), 1200.0 + 2200.0 * arc, 3.0, "bandpass") * 0.35;
        let spiral = (2.0 * PI * 1.5 * u).sin() * 0.55;
        let pan = if (pan_e - pan_s).abs() < 1e-4 {
            spiral
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(pan);
        out.push(((ring_l + air) * arc * gl, (ring_r - air) * arc * gr));
    }
    out
}

fn synth_fabric_snap(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut bp1 = Svf::default();
    let mut bp2 = Svf::default();
    let snap_t = dur * 0.28;
    for i in 0..n {
        let t = i as f64 / SR;
        let p = pink.next(rng.next_f64());
        let pre = if t < snap_t {
            bp1.process(p, 1150.0 * pitch_mul, 1.6, "bandpass") * (t / snap_t) * 0.45
        } else {
            0.0
        };
        let snap = if t >= snap_t {
            let t2 = t - snap_t;
            let pop = (2.0 * PI * (380.0 * pitch_mul) * t2).sin() * (-t2 * 95.0 * damp).exp() * 0.65;
            let whip = bp2.process(p, (3400.0 * (-t2 * 16.0).exp() + 850.0) * pitch_mul, 1.4, "bandpass")
                * (-t2 * 34.0 * damp).exp()
                * (0.6 + 0.4 * (2.0 * PI * 42.0 * t2).sin())
                * 1.65;
            pop + whip
        } else {
            0.0
        };
        out.push(pre + snap);
    }
    out
}

fn synth_zip_fast(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, _seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut bp = Svf::default();
    let mut ph_m = 0.0;
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let rate = (82.0 + 135.0 * u.powf(1.2)) * pitch_mul;
        ph_m = (ph_m + rate / SR) % 1.0;
        let imp = if ph_m < 0.03 { 1.0 } else { 0.0 };
        let cut = (2400.0 + 5400.0 * u.powf(1.4)) * pitch_mul;
        let sig = bp.process(imp, cut, 11.0, "bandpass") * u.powf(0.75) * (1.0 - u).powf(0.35);
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sig * gl, sig * gr));
    }
    out
}

fn synth_velcro_rip(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x7E1C);
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let rip_rate = (38.0 + 22.0 * (2.0 * PI * 9.0 * t).sin()) * pitch_mul;
        ph = (ph + rip_rate / SR) % 1.0;
        let hook_pulse = if ph < 0.25 { 1.0 } else { 0.0 };
        let env = (PI * u).sin().powf(0.35) * hook_pulse;
        let wl = rng_l.next_f64();
        let wr = rng_r.next_f64();
        let cut = (720.0 + 1350.0 * u) * pitch_mul;
        let sl = (bp_l.process(wl, cut, 1.8, "bandpass") + hp_l.process(wl, 4800.0 * pitch_mul, 1.2, "highpass") * 0.55) * env;
        let sr = (bp_r.process(wr, cut * 1.15, 1.8, "bandpass") + hp_r.process(wr, 5100.0 * pitch_mul, 1.2, "highpass") * 0.55) * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}

fn synth_mech_slide(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut buf = vec![0.0_f64; 128];
    let mut idx = 0usize;
    let stop_t = dur * 0.76;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let w = rng.next_f64();
        let rail = if t < stop_t {
            let ur = t / stop_t;
            let delay = (68.0 - 44.0 * ur).clamp(16.0, 100.0) as usize;
            let y = w * 0.35 + 0.84 * buf[(idx + 128 - delay) % 128];
            buf[idx] = y.clamp(-1.8, 1.8);
            idx = (idx + 1) % 128;
            y * (PI * ur).sin().powf(0.7) * 0.6
        } else {
            0.0
        };
        let stop = if t >= stop_t {
            let t2 = t - stop_t;
            ((2.0 * PI * 1640.0 * pitch_mul * t2).sin() * 0.7
                + (2.0 * PI * 3920.0 * pitch_mul * t2).sin() * 0.5
                + (2.0 * PI * 240.0 * pitch_mul * t2).sin() * 0.45)
                * (-t2 * 95.0 * damp).exp()
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = rail + stop;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_gear_whir(dur: f64, pitch_mul: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut click_ph = 0.0;
    let mut pulse = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let speed = (PI * u).sin().powf(0.7);
        let rate = (22.0 + 85.0 * speed) * pitch_mul;
        click_ph += rate / SR;
        if click_ph >= 1.0 {
            click_ph -= 1.0;
            pulse = 1.0;
        }
        pulse *= 0.965;
        let tooth = pulse * ((2.0 * PI * 2100.0 * pitch_mul * t).sin() * 0.55 + rng.next_f64() * 0.45);
        let hum = bp.process(tooth, (1400.0 + 1800.0 * speed) * pitch_mul, 2.4, "bandpass");
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = hum * (0.25 + 0.75 * speed);
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_tonal_swoosh(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let ratios = [0.5, 1.0, 1.4983, 2.0, 2.9966];
    let mut ph = [0.0; 5];
    for i in 0..n {
        let u = i as f64 / n.max(1) as f64;
        let arc = (PI * u).sin();
        let env = arc.powf(1.25);
        let mut chord = 0.0;
        for (k, &r) in ratios.iter().enumerate() {
            let d = (base_hz * r * (0.9 + 0.25 * u)) / SR;
            ph[k] = (ph[k] + d) % 1.0;
            chord += polyblep_saw(ph[k], d) * (0.45 / (1.0 + k as f64 * 0.35));
        }
        let air = pink.next(rng.next_f64()) * 0.6;
        let cut = 380.0 + 4200.0 * arc.powf(1.4);
        let sl = bp_l.process(chord + air, cut, 2.4, "bandpass") * env;
        let sr = bp_r.process(chord - air, cut * 1.09, 2.4, "bandpass") * env;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((sl * gl, sr * gr));
    }
    out
}
