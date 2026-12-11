use super::dsp::{
    apply_stereo_balance, bed_envelope, polyblep_saw, synth_formant_bank, PinkNoise, Rng, Svf, SR,
};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub fn render_atmosphere(
    name: &str,
    dur: f64,
    note_hz: Option<f64>,
    pitch_mul: f64,
    brightness: f64,
    pan_s: f64,
    pan_e: f64,
    bpm: f64,
    seed: u64,
) -> Option<Vec<(f64, f64)>> {
    let tuned = |default_hz: f64| note_hz.unwrap_or(default_hz) * pitch_mul;
    let raw = match name {
        "room_tone" => synth_room_tone(dur, pitch_mul, seed),
        "vinyl_crackle" => synth_vinyl_crackle(dur, pitch_mul, seed),
        "tape_hum" => synth_tape_hum(dur, pitch_mul, seed),
        "server_hum" => synth_server_hum(dur, pitch_mul, seed),
        "fluorescent_buzz" => synth_fluorescent_buzz(dur, pitch_mul, seed),
        "cafe_murmur" => synth_cafe_murmur(dur, pitch_mul, seed),

        "wind" => synth_wind(dur, pitch_mul, seed),
        "ocean" => synth_ocean(dur, pitch_mul, seed),
        "rain" => synth_rain(dur, pitch_mul, seed),
        "fire_crackle" => synth_fire_crackle(dur, pitch_mul, seed),
        "underwater_bed" => synth_underwater_bed(dur, pitch_mul, seed),
        "night_crickets" => synth_night_crickets(dur, pitch_mul, seed),

        "drone" => synth_drone(dur, tuned(55.0), brightness, seed),
        "pulse_bed" => synth_pulse_bed(dur, tuned(110.0), bpm, brightness, seed),
        "shimmer_bed" => synth_shimmer_bed(dur, tuned(523.25), brightness),
        "sub_rumble_bed" => synth_sub_rumble_bed(dur, pitch_mul, seed),
        _ => return None,
    };
    Some(apply_stereo_balance(raw, pan_s, pan_e))
}

fn synth_room_tone(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x1111);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let cut = (780.0 * pitch_mul).clamp(240.0, 4000.0);
        let sl = bp_l.process(pink_l.next(rng_l.next_f64()), cut, 0.55, "bandpass");
        let sr = bp_r.process(pink_r.next(rng_r.next_f64()), cut * 1.04, 0.55, "bandpass");
        out.push((sl * env, sr * env));
    }
    out
}

fn synth_vinyl_crackle(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x6666);
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let rev = 0.65 + 0.35 * (2.0 * PI * 1.8 * t).sin();
        let hiss_l = hp_l.process(rng_l.next_f64(), 5600.0 * pitch_mul, 0.9, "highpass") * 0.24 * rev;
        let hiss_r = hp_r.process(rng_r.next_f64(), 6000.0 * pitch_mul, 0.9, "highpass") * 0.24 * rev;
        let dust_l = if rng_l.next_unit() < 0.00075 { rng_l.next_f64() * 1.35 } else { 0.0 };
        let dust_r = if rng_r.next_unit() < 0.00075 { rng_r.next_f64() * 1.35 } else { 0.0 };
        out.push(((hiss_l + dust_l) * env, (hiss_r + dust_r) * env));
    }
    out
}

fn synth_tape_hum(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x7777);
    let mut hp_l = Svf::default();
    let mut hp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let wow = 1.0 + 0.004 * (2.0 * PI * 0.85 * t).sin();
        let mains = (2.0 * PI * 60.0 * pitch_mul * wow * t).sin() * 0.38
            + (2.0 * PI * 120.0 * pitch_mul * wow * t).sin() * 0.28
            + (2.0 * PI * 180.0 * pitch_mul * wow * t).sin() * 0.22
            + (2.0 * PI * 300.0 * pitch_mul * wow * t).sin() * 0.14;
        let hiss_l = hp_l.process(rng_l.next_f64(), 3400.0 * pitch_mul, 0.75, "highpass") * 0.58;
        let hiss_r = hp_r.process(rng_r.next_f64(), 3600.0 * pitch_mul, 0.75, "highpass") * 0.58;
        out.push(((mains + hiss_l) * env, (mains + hiss_r) * env));
    }
    out
}

fn synth_server_hum(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x5E4E);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let fan_l = (2.0 * PI * 192.0 * pitch_mul * t).sin() * 0.42
            + (2.0 * PI * 384.0 * pitch_mul * t).sin() * 0.32
            + (2.0 * PI * 576.0 * pitch_mul * t).sin() * 0.22
            + (2.0 * PI * 1152.0 * pitch_mul * t).sin() * 0.18;
        let fan_r = (2.0 * PI * 196.0 * pitch_mul * t).sin() * 0.42
            + (2.0 * PI * 392.0 * pitch_mul * t).sin() * 0.32
            + (2.0 * PI * 588.0 * pitch_mul * t).sin() * 0.22
            + (2.0 * PI * 1176.0 * pitch_mul * t).sin() * 0.18;
        let air_l = bp_l.process(pink_l.next(rng_l.next_f64()), 3200.0 * pitch_mul, 1.3, "bandpass") * 0.62;
        let air_r = bp_r.process(pink_r.next(rng_r.next_f64()), 3450.0 * pitch_mul, 1.3, "bandpass") * 0.62;
        out.push(((fan_l + air_l) * env, (fan_r + air_r) * env));
    }
    out
}

fn synth_fluorescent_buzz(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let flicker = 0.85 + 0.15 * (2.0 * PI * 11.0 * t).sin() + if rng.next_unit() < 0.0008 { 0.4 } else { 0.0 };
        let mut buzz = 0.0;
        for h in [1, 2, 3, 5, 7, 9, 13] {
            let f = 120.0 * h as f64 * pitch_mul;
            buzz += (2.0 * PI * f * t).sin() * (0.5 / (h as f64).powf(0.65));
        }
        let s = bp.process(buzz, 960.0 * pitch_mul, 0.9, "bandpass") * flicker * env;
        out.push((s, s * 0.96));
    }
    out
}

fn synth_cafe_murmur(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0xCAFE);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut fl = [Svf::default(), Svf::default(), Svf::default()];
    let mut fr = [Svf::default(), Svf::default(), Svf::default()];
    let mut cup = 0.0;
    let mut cup_t = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let cad_l = (0.5 + 0.5 * (2.0 * PI * 5.2 * t + 0.4).sin()).powf(2.2);
        let cad_r = (0.5 + 0.5 * (2.0 * PI * 4.4 * t + 1.9).sin()).powf(2.2);
        let pl = pink_l.next(rng_l.next_f64());
        let pr = pink_r.next(rng_r.next_f64());
        let ml = synth_formant_bank(
            pl,
            &mut fl,
            [(460.0 + 280.0 * cad_l) * pitch_mul, (1320.0 + 640.0 * cad_l) * pitch_mul, 2550.0 * pitch_mul],
            [5.0, 5.2, 3.2],
            [0.9, 0.95, 0.45],
        ) * (0.18 + 0.82 * cad_l);
        let mr = synth_formant_bank(
            pr,
            &mut fr,
            [(510.0 + 260.0 * cad_r) * pitch_mul, (1420.0 + 580.0 * cad_r) * pitch_mul, 2720.0 * pitch_mul],
            [5.0, 5.2, 3.2],
            [0.9, 0.95, 0.45],
        ) * (0.18 + 0.82 * cad_r);
        if rng_l.next_unit() < 0.00022 {
            cup = 0.85;
            cup_t = 0.0;
        }
        let clink = if cup > 0.001 {
            cup_t += 1.0 / SR;
            cup *= 0.998;
            (2.0 * PI * 4250.0 * cup_t).sin() * cup * 0.62
        } else {
            0.0
        };
        out.push(((ml + clink) * env, (mr + clink * 0.5) * env));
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
        let gust_l = 0.5 + 0.5 * (2.0 * PI * 0.27 * t + 0.4).sin() * (0.7 + 0.3 * (2.0 * PI * 0.58 * t).cos());
        let gust_r = 0.5 + 0.5 * (2.0 * PI * 0.21 * t + 1.9).sin() * (0.7 + 0.3 * (2.0 * PI * 0.49 * t).cos());
        let cut_l = (520.0 + 950.0 * gust_l) * pitch_mul;
        let cut_r = (560.0 + 1020.0 * gust_r) * pitch_mul;
        let sl = svf_l.process(pink_l.next(rng_l.next_f64()), cut_l, 11.0, "bandpass") * (0.2 + 0.8 * gust_l);
        let sr = svf_r.process(pink_r.next(rng_r.next_f64()), cut_r, 11.0, "bandpass") * (0.2 + 0.8 * gust_r);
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
        let bed_l = svf_l.process(pink_l.next(rng_l.next_f64()), 2600.0 * pitch_mul, 0.55, "bandpass");
        let bed_r = svf_r.process(pink_r.next(rng_r.next_f64()), 2900.0 * pitch_mul, 0.55, "bandpass");
        if rng_l.next_unit() < 0.0028 {
            drop_l = 0.45 + 0.55 * rng_l.next_unit();
        }
        if rng_r.next_unit() < 0.0028 {
            drop_r = 0.45 + 0.55 * rng_r.next_unit();
        }
        drop_l *= 0.972;
        drop_r *= 0.972;
        let tick_l = drop_l * (2.0 * PI * 3800.0 * pitch_mul * t).sin() * 0.42;
        let tick_r = drop_r * (2.0 * PI * 4200.0 * pitch_mul * t).sin() * 0.42;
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
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut pop_l = 0.0;
    let mut pop_r = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let flicker = 0.45 + 0.55 * (2.0 * PI * 4.5 * t).sin().abs();
        brown_l = (brown_l * 0.992 + rng_l.next_f64() * 0.08).clamp(-1.0, 1.0);
        brown_r = (brown_r * 0.992 + rng_r.next_f64() * 0.08).clamp(-1.0, 1.0);
        let flame_l = svf_l.process(brown_l * 1.4, 220.0 * pitch_mul, 1.1, "lowpass") * flicker;
        let flame_r = svf_r.process(brown_r * 1.4, 240.0 * pitch_mul, 1.1, "lowpass") * flicker;
        if rng_l.next_unit() < 0.00065 {
            pop_l = (0.75 + 0.25 * rng_l.next_unit()) * if rng_l.next_f64() > 0.0 { 1.0 } else { -1.0 };
        }
        if rng_r.next_unit() < 0.00065 {
            pop_r = (0.75 + 0.25 * rng_r.next_unit()) * if rng_r.next_f64() > 0.0 { 1.0 } else { -1.0 };
        }
        pop_l *= 0.84;
        pop_r *= 0.84;
        let cr_l = bp_l.process(pop_l, 3400.0 * pitch_mul, 2.2, "bandpass") * 3.2;
        let cr_r = bp_r.process(pop_r, 3850.0 * pitch_mul, 2.2, "bandpass") * 3.2;
        out.push(((flame_l * 0.28 + cr_l) * env, (flame_r * 0.28 + cr_r) * env));
    }
    out
}

fn synth_underwater_bed(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x0A7E);
    let mut brown_l = 0.0;
    let mut brown_r = 0.0;
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    let mut bub_l_amp = 0.0;
    let mut bub_l_f = 320.0;
    let mut bub_l_ph = 0.0;
    let mut bub_r_amp = 0.0;
    let mut bub_r_f = 380.0;
    let mut bub_r_ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        brown_l = (brown_l * 0.996 + rng_l.next_f64() * 0.055).clamp(-1.0, 1.0);
        brown_r = (brown_r * 0.996 + rng_r.next_f64() * 0.055).clamp(-1.0, 1.0);
        let sway = 0.5 + 0.5 * (2.0 * PI * 0.37 * t).sin();
        let cut = (95.0 + 130.0 * sway) * pitch_mul;
        let dl = lp_l.process(brown_l * 2.8, cut, 1.8, "lowpass") * 0.65;
        let dr = lp_r.process(brown_r * 2.8, cut * 1.08, 1.8, "lowpass") * 0.65;
        if rng_l.next_unit() < 0.00042 {
            bub_l_amp = 0.65;
            bub_l_f = (260.0 + rng_l.next_unit() * 420.0) * pitch_mul;
        }
        if rng_r.next_unit() < 0.00042 {
            bub_r_amp = 0.65;
            bub_r_f = (280.0 + rng_r.next_unit() * 440.0) * pitch_mul;
        }
        let bl = if bub_l_amp > 0.002 {
            bub_l_f *= 1.00048;
            bub_l_ph += 2.0 * PI * bub_l_f.min(2400.0) / SR;
            bub_l_amp *= 0.9975;
            bub_l_ph.sin() * bub_l_amp * 0.85
        } else {
            0.0
        };
        let br = if bub_r_amp > 0.002 {
            bub_r_f *= 1.00048;
            bub_r_ph += 2.0 * PI * bub_r_f.min(2400.0) / SR;
            bub_r_amp *= 0.9975;
            bub_r_ph.sin() * bub_r_amp * 0.85
        } else {
            0.0
        };
        out.push(((dl + bl + br * 0.35) * env, (dr + br + bl * 0.35) * env));
    }
    out
}

fn synth_night_crickets(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let air = lp.process(rng.next_f64(), 420.0, 0.7, "lowpass") * 0.08;
        let chirp_l = ((2.0 * PI * 2.4 * t).sin() > 0.15) as i32 as f64
            * (0.5 + 0.5 * (2.0 * PI * 32.0 * t).sin()).powf(2.0);
        let chirp_r = ((2.0 * PI * 2.1 * t + 1.4).sin() > 0.20) as i32 as f64
            * (0.5 + 0.5 * (2.0 * PI * 29.0 * t).sin()).powf(2.0);
        let fl = 4350.0 * pitch_mul;
        let fr = 4680.0 * pitch_mul;
        let cl = ((2.0 * PI * fl * t).sin() + 0.35 * (2.0 * PI * fl * 2.0 * t).sin()) * chirp_l * 0.48;
        let cr = ((2.0 * PI * fr * t).sin() + 0.35 * (2.0 * PI * fr * 2.0 * t).sin()) * chirp_r * 0.48;
        out.push(((air + cl + cr * 0.25) * env, (air + cr + cl * 0.25) * env));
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
    let ratios = [1.0, 1.498, 2.0, 3.0];
    let amps = [0.55, 0.32, 0.24, 0.12];
    let mut pink = PinkNoise::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for k in 0..4 {
            let drift = 1.0 + 0.0025 * (2.0 * PI * (0.14 + k as f64 * 0.08) * t).sin();
            let dl = base_hz * ratios[k] * 0.9965 * drift / SR;
            let dr = base_hz * ratios[k] * 1.0035 * drift / SR;
            ph_l[k] = (ph_l[k] + dl) % 1.0;
            ph_r[k] = (ph_r[k] + dr) % 1.0;
            sl += (polyblep_saw(ph_l[k], dl) * 0.55 + (2.0 * PI * ph_l[k]).sin() * 0.45) * amps[k];
            sr += (polyblep_saw(ph_r[k], dr) * 0.55 + (2.0 * PI * ph_r[k]).sin() * 0.45) * amps[k];
        }
        let air = pink.next(rng.next_f64()) * 0.03;
        let breathe = 0.5 + 0.5 * (2.0 * PI * 0.22 * t).sin();
        let cut = (210.0 + (340.0 + 750.0 * brightness) * (0.35 + 0.65 * breathe)).clamp(120.0, 4500.0);
        let fl = svf_l.process(sl + air, cut, 1.5, "lowpass") * env;
        let fr = svf_r.process(sr - air, cut * 1.05, 1.5, "lowpass") * env;
        out.push((fl, fr));
    }
    out
}

fn synth_pulse_bed(dur: f64, base_hz: f64, bpm: f64, brightness: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let pulse_hz = (bpm.clamp(40.0, 220.0) / 60.0) * 4.0;
    let mut rng = Rng(seed);
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.35;
    let seq = [1.0, 1.0, 1.5, 1.25, 1.0, 2.0, 1.5, 1.333];
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let step_f = t * pulse_hz;
        let step_idx = (step_f.floor() as usize) % seq.len();
        let beat_phase = step_f % 1.0;
        let gate = (-beat_phase * 18.0).exp();
        let f = base_hz * seq[step_idx];
        let d1 = f / SR;
        let d2 = (f * 2.0) / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let raw_l = polyblep_saw(p1, d1) * 0.68 + (2.0 * PI * p2).sin() * 0.32 + rng.next_f64() * 0.03;
        let raw_r = polyblep_saw((p1 + 0.14) % 1.0, d1) * 0.68 + (2.0 * PI * p2 + 0.6).sin() * 0.32;
        let cut = (340.0 + (3400.0 + 4200.0 * brightness) * gate).clamp(180.0, 13_000.0);
        let fl = svf_l.process(raw_l, cut, 3.2, "lowpass") * (0.03 + 0.97 * gate) * env;
        let fr = svf_r.process(raw_r, cut * 1.08, 3.2, "lowpass") * (0.03 + 0.97 * gate) * env;
        out.push((fl, fr));
    }
    out
}

fn synth_shimmer_bed(dur: f64, base_hz: f64, brightness: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let ratios = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0];
    let mut svf_l = Svf::default();
    let mut svf_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (k, &r) in ratios.iter().enumerate() {
            let sw = 0.5 + 0.5 * (2.0 * PI * (0.18 + k as f64 * 0.09) * t + k as f64).sin();
            let fl = base_hz * r * (1.0 - 0.002 * (k as f64 + 1.0));
            let fr = base_hz * r * (1.0 + 0.002 * (k as f64 + 1.0));
            let w = sw / (1.0 + k as f64 * 0.5);
            sl += (2.0 * PI * fl * t).sin() * w;
            sr += (2.0 * PI * fr * t + 0.5).sin() * w;
        }
        let cut = 1800.0 + 4600.0 * brightness;
        let fl = svf_l.process(sl, cut, 0.85, "lowpass") * env;
        let fr = svf_r.process(sr, cut * 1.05, 0.85, "lowpass") * env;
        out.push((fl, fr));
    }
    out
}

fn synth_sub_rumble_bed(dur: f64, pitch_mul: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x50B5);
    let mut brown_l = 0.0;
    let mut brown_r = 0.0;
    let mut lp_l = Svf::default();
    let mut lp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let env = bed_envelope(t, dur);
        let tremor = 0.55 + 0.45 * (2.0 * PI * 0.45 * t).sin() * (0.7 + 0.3 * (2.0 * PI * 1.3 * t).cos());
        brown_l = (brown_l * 0.996 + rng_l.next_f64() * 0.05).clamp(-1.0, 1.0);
        brown_r = (brown_r * 0.996 + rng_r.next_f64() * 0.05).clamp(-1.0, 1.0);
        let sub = (2.0 * PI * 36.0 * pitch_mul * t).sin() * 0.42
            + (2.0 * PI * 54.0 * pitch_mul * t).sin() * 0.25 * tremor;
        let nl = lp_l.process(brown_l * 3.5, 92.0 * pitch_mul, 1.2, "lowpass") * tremor;
        let nr = lp_r.process(brown_r * 3.5, 98.0 * pitch_mul, 1.2, "lowpass") * tremor;
        out.push(((sub + nl) * env, (sub + nr) * env));
    }
    out
}
