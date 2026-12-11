use super::dsp::{
    apply_stereo_pan, pan_gains, polyblep_saw, polyblep_square, synth_formant_bank, synth_modal,
    PinkNoise, Rng, Svf, SR,
};
use std::f64::consts::PI;

#[allow(clippy::too_many_arguments)]
pub fn render_ui_mech(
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
        "btn_pill" => m2s(synth_btn_pill(dur, tuned(215.0), damp_scale, seed)),
        "btn_glass" => m2s(synth_btn_glass(dur, tuned(5200.0), damp_scale, seed)),
        "btn_rubber" => m2s(synth_btn_rubber(dur, pitch_mul, damp_scale, seed)),
        "btn_crisp" => m2s(synth_btn_crisp(dur, pitch_mul, damp_scale, seed)),
        "btn_bubble" => m2s(synth_btn_bubble(dur, tuned(420.0), damp_scale)),
        "btn_wood" => m2s(synth_btn_wood(dur, tuned(320.0), damp_scale, seed)),

        "toggle_on" => m2s(synth_toggle_on(dur, tuned(660.0), damp_scale, seed)),
        "toggle_off" => m2s(synth_toggle_off(dur, tuned(340.0), damp_scale, seed)),
        "switch_flip" => m2s(synth_switch_flip(dur, pitch_mul, damp_scale, seed)),
        "switch_heavy" => m2s(synth_switch_heavy(dur, pitch_mul, damp_scale, seed)),
        "checkbox_pop" => m2s(synth_checkbox_pop(dur, tuned(480.0), damp_scale, seed)),

        "ui_hover" => m2s(synth_ui_hover(dur, pitch_mul, damp_scale, seed)),
        "ui_focus" => synth_ui_focus(dur, tuned(880.0), damp_scale, pan_s, pan_e, seed),
        "tab_switch" => synth_tab_switch(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        "menu_open" => synth_menu_open(dur, tuned(3135.96), damp_scale, pan_s, pan_e),
        "modal_in" => synth_modal_in(dur, tuned(220.0), pan_s, pan_e, seed),
        "modal_out" => synth_modal_out(dur, tuned(587.33), damp_scale, pan_s, pan_e, seed),

        "ui_confirm" => synth_ui_confirm(dur, tuned(392.0), damp_scale, pan_s, pan_e),
        "ui_success" => synth_ui_success(dur, tuned(523.25), damp_scale, pan_s, pan_e),
        "ui_notify" => synth_ui_notify(dur, tuned(1567.98), damp_scale, pan_s, pan_e),
        "ui_badge" => m2s(synth_ui_badge(dur, tuned(880.0), damp_scale)),
        "ui_copy" => m2s(synth_ui_copy(dur, pitch_mul, damp_scale, seed)),
        "ui_send" => synth_ui_send(dur, tuned(520.0), pan_s, pan_e, seed),

        "ui_error" => m2s(synth_ui_error(dur, tuned(220.0), damp_scale)),
        "ui_warn" => m2s(synth_ui_warn(dur, tuned(622.25), damp_scale)),
        "ui_cancel" => m2s(synth_ui_cancel(dur, tuned(680.0), damp_scale)),
        "ui_delete" => m2s(synth_ui_delete(dur, tuned(1600.0), damp_scale, seed)),
        "ui_undo" => synth_ui_undo(dur, tuned(1480.0), pan_s, pan_e),

        "click_soft" => m2s(synth_click_soft(dur, pitch_mul, damp_scale, seed)),
        "click_hard" => m2s(synth_click_hard(dur, pitch_mul, damp_scale, seed)),
        "mouse_double" => m2s(synth_mouse_double(dur, pitch_mul, damp_scale, seed)),
        "trackpad_tap" => m2s(synth_trackpad_tap(dur, pitch_mul, damp_scale, seed)),
        "pen_click" => m2s(synth_pen_click(dur, pitch_mul, damp_scale, seed)),

        "key_tap" => m2s(synth_key_tap(dur, pitch_mul, damp_scale, seed)),
        "key_mech" => m2s(synth_key_mech(dur, pitch_mul, damp_scale, seed)),
        "typewriter" => m2s(synth_typewriter(dur, pitch_mul, damp_scale, seed)),
        "key_thock" => m2s(synth_key_thock(dur, pitch_mul, brightness, damp_scale, seed)),
        "spacebar_thud" => synth_spacebar_thud(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),

        "tick" => m2s(synth_tick(dur, pitch_mul, damp_scale)),
        "ratchet" => m2s(synth_ratchet(dur, pitch_mul, damp_scale, seed)),
        "dial_detent" => m2s(synth_dial_detent(dur, pitch_mul, damp_scale, seed)),
        "scroll_wheel" => m2s(synth_scroll_wheel(dur, pitch_mul, damp_scale, seed)),
        "clock_tock" => m2s(synth_clock_tock(dur, pitch_mul, damp_scale, seed)),

        "shutter" => m2s(synth_shutter(dur, pitch_mul, damp_scale, seed)),
        "latch" => m2s(synth_latch(dur, pitch_mul, damp_scale, seed)),
        "relay_click" => m2s(synth_relay_click(dur, pitch_mul, damp_scale, seed)),
        "lens_focus" => m2s(synth_lens_focus(dur, pitch_mul, damp_scale, seed)),
        "coin_drop" => synth_coin_drop(dur, pitch_mul, damp_scale, pan_s, pan_e, seed),
        _ => return None,
    };
    Some(out)
}

fn synth_btn_pill(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let f = base_hz * (0.55 + 0.45 * (-t * 165.0).exp());
        ph += 2.0 * PI * f / SR;
        let body = (ph.sin() + 0.4 * (2.0 * ph).sin() * (-t * 160.0).exp()) * (-t * 95.0 * damp).exp();
        let tap = bp.process(rng.next_f64(), 3850.0, 2.8, "bandpass") * (-t * 340.0 * damp).exp() * 0.42;
        out.push((body + tap) * (t / 0.001).min(1.0));
    }
    out
}

fn synth_btn_glass(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    synth_modal(
        dur,
        base_hz,
        &[(1.0, 0.95, 62.0), (1.51, 0.58, 88.0), (2.26, 0.25, 130.0)],
        0.14,
        9200.0,
        damp,
        seed,
    )
}

fn synth_btn_rubber(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        ph += 2.0 * PI * (88.0 * pitch_mul * (1.0 - 0.35 * u)) / SR;
        let thump = ph.sin() * (PI * u).sin() * (-t * 48.0 * damp).exp();
        let squish = bp.process(rng.next_f64(), 1450.0 * pitch_mul, 2.6, "bandpass") * (PI * u).sin() * 0.25;
        out.push(thump + squish);
    }
    out
}

fn synth_btn_crisp(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let edge = hp.process(w, 7600.0 * pitch_mul, 0.9, "highpass") * (-t * 520.0 * damp).exp();
        out.push(edge * (t / 0.0002).min(1.0));
    }
    out
}

fn synth_btn_bubble(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f = base_hz * (1.0 - 0.54 * (PI * u).sin());
        ph += 2.0 * PI * f / SR;
        let env = (PI * u).sin().powf(0.85) * (-t * 28.0 * damp).exp();
        out.push((ph.sin() + 0.42 * (0.5 * ph).sin()) * env);
    }
    out
}

fn synth_btn_wood(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    synth_modal(
        dur,
        base_hz,
        &[(1.0, 1.0, 115.0), (2.75, 0.55, 160.0), (5.2, 0.28, 220.0)],
        0.38,
        1750.0,
        damp,
        seed,
    )
}

fn synth_toggle_on(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let step_t = dur * 0.36;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let snap = bp.process(w, 4600.0, 2.0, "bandpass") * (-t * 240.0 * damp).exp() * 1.15;
        let n1 = (2.0 * PI * base_hz * t).sin() * (-t * 110.0 * damp).exp() * 0.6
            + (2.0 * PI * base_hz * 3.98 * t).sin() * (-t * 190.0 * damp).exp() * 0.35;
        let tone = if t >= step_t {
            let t2 = t - step_t;
            let f2 = base_hz * 2.0;
            let m = (2.0 * PI * f2 * 3.0 * t2).sin() * 1.1 * (-t2 * 120.0).exp();
            ((2.0 * PI * f2 * t2 + m).sin()
                + 0.42 * (2.0 * PI * f2 * 2.5 * t2).sin() * (-t2 * 140.0).exp())
                * (t2 / 0.001).min(1.0)
                * (-t2 * 76.0 * damp).exp()
        } else {
            0.0
        };
        out.push(snap + n1 + tone);
    }
    out
}

fn synth_toggle_off(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let mut ph = 0.0;
    let stop_t = dur * 0.38;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f = base_hz * (1.0 - 0.62 * u.powf(0.7));
        ph += 2.0 * PI * f / SR;
        let blip = (ph.sin() + 0.32 * (2.0 * ph).sin()) * (t / 0.002).min(1.0) * (-t * 48.0 * damp).exp();
        let stop = if t >= stop_t {
            let t2 = t - stop_t;
            svf.process(rng.next_f64(), 520.0, 2.2, "lowpass") * (-t2 * 165.0 * damp).exp() * 0.95
                + (2.0 * PI * 140.0 * t2).sin() * (-t2 * 90.0 * damp).exp() * 0.55
        } else {
            0.0
        };
        out.push(blip + stop);
    }
    out
}

fn synth_switch_flip(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut s1 = Svf::default();
    let mut s2 = Svf::default();
    let snap_t = dur * 0.25;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let slide = if t < snap_t {
            s1.process(w, 2200.0 * pitch_mul, 2.5, "bandpass") * (t / snap_t) * 0.35
        } else {
            0.0
        };
        let snap = if t >= snap_t {
            let t2 = t - snap_t;
            let plastic = (2.0 * PI * 1450.0 * pitch_mul * t2).sin() * (-t2 * 130.0 * damp).exp() * 0.65
                + (2.0 * PI * 380.0 * pitch_mul * t2).sin() * (-t2 * 95.0 * damp).exp() * 0.45;
            let burst = s2.process(w, 4600.0 * pitch_mul, 1.6, "highpass") * (-t2 * 240.0 * damp).exp() * 0.7;
            plastic + burst
        } else {
            0.0
        };
        out.push(slide + snap);
    }
    out
}

fn synth_switch_heavy(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let catch_t = dur * 0.28;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let lever = (2.0 * PI * 195.0 * pitch_mul * t).sin() * (-t * 58.0 * damp).exp() * 0.65;
        let clunk = if t >= catch_t {
            let t2 = t - catch_t;
            let spring = (2.0 * PI * 760.0 * pitch_mul * t2).sin() * (-t2 * 45.0 * damp).exp() * 0.5
                + (2.0 * PI * 1890.0 * pitch_mul * t2).sin() * (-t2 * 72.0 * damp).exp() * 0.38
                + (2.0 * PI * 140.0 * pitch_mul * t2).sin() * (-t2 * 42.0 * damp).exp() * 0.8;
            let grit = svf.process(w, 2600.0 * pitch_mul, 1.8, "bandpass") * (-t2 * 145.0 * damp).exp() * 0.6;
            spring + grit
        } else {
            0.0
        };
        out.push(lever + clunk);
    }
    out
}

fn synth_checkbox_pop(dur: f64, base_hz: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let pop_t = dur * 0.30;
    for i in 0..n {
        let t = i as f64 / SR;
        let tick = hp.process(rng.next_f64(), 5200.0, 1.8, "highpass") * (-t * 440.0 * damp).exp() * 0.85;
        let pop = if t >= pop_t {
            let t2 = t - pop_t;
            ((2.0 * PI * base_hz * t2).sin()
                + 0.52 * (2.0 * PI * (base_hz * 2.45) * t2).sin() * (-t2 * 180.0).exp())
                * (t2 / 0.0008).min(1.0)
                * (-t2 * 125.0 * damp).exp()
        } else {
            0.0
        };
        out.push(tick + pop);
    }
    out
}

fn synth_ui_hover(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = (PI * u).sin().powf(1.5) * (-t * 28.0 * damp).exp();
        let silk = hp.process(rng.next_f64(), (8200.0 + 2400.0 * u) * pitch_mul, 2.4, "highpass");
        let ping = (2.0 * PI * 6450.0 * pitch_mul * t).sin() * env * 0.55
            + (2.0 * PI * 9680.0 * pitch_mul * t).sin() * env * 0.32;
        out.push(silk * env * 0.85 + ping);
    }
    out
}

fn synth_ui_focus(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let ratios = [1.0, 1.4983, 2.0, 3.0, 4.0];
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = u.powf(1.9) * (1.0 - u).powf(0.45) * (-t * 2.5 * damp).exp();
        let mut sl = 0.0;
        let mut sr = 0.0;
        for (k, &r) in ratios.iter().enumerate() {
            let f = base_hz * r;
            let w = 1.0 / (1.0 + k as f64 * 0.55);
            sl += (2.0 * PI * f * 0.997 * t).sin() * w;
            sr += (2.0 * PI * f * 1.003 * t + 0.5).sin() * w;
        }
        let air = hp.process(rng.next_f64(), 4800.0, 1.6, "highpass") * env * 0.16;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((sl * env + air) * gl, (sr * env - air) * gr));
    }
    out
}

fn synth_tab_switch(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    let detent_t = dur * 0.56;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let brush = svf.process(
            pink.next(rng.next_f64()),
            (720.0 + 780.0 * u) * pitch_mul,
            2.6,
            "bandpass",
        ) * (PI * u).sin()
            * 0.9;
        let detent = if t >= detent_t {
            let t2 = t - detent_t;
            (2.0 * PI * 320.0 * pitch_mul * t2).sin() * (-t2 * 145.0 * damp).exp() * 0.95
        } else {
            0.0
        };
        let auto_pan = if (pan_e - pan_s).abs() < 1e-4 {
            (pan_s - 0.4 + 0.8 * u).clamp(-1.0, 1.0)
        } else {
            pan_s + (pan_e - pan_s) * u
        };
        let (gl, gr) = pan_gains(auto_pan);
        let sig = brush + detent;
        out.push((sig * gl, sig * gr));
    }
    out
}

fn synth_menu_open(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let notes = [
        (0.00, 1.0, -0.55),
        (0.16, 0.7492, -0.25),
        (0.32, 0.5612, 0.0),
        (0.48, 0.3746, 0.25),
        (0.64, 0.25, 0.55),
    ];
    for &(off_frac, ratio, sp) in &notes {
        let start = (off_frac * dur * SR).round() as usize;
        let f = (base_hz * ratio).min(14_000.0);
        let (gl, gr) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for i in start..n {
            let t = (i - start) as f64 / SR;
            let env = (t / 0.0008).min(1.0) * (-t * 68.0 * damp).exp();
            let s = (2.0 * PI * f * t).sin() + 0.18 * (2.0 * PI * (f * 2.0).min(17_000.0) * t).sin() * (-t * 140.0).exp();
            let u = i as f64 / n as f64;
            let (pgl, pgr) = pan_gains(pan_s + (pan_e - pan_s) * u);
            out[i].0 += s * env * gl * pgl * 0.55;
            out[i].1 += s * env * gr * pgr * 0.55;
        }
    }
    out
}

fn synth_modal_in(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x3A1);
    let mut pink_l = PinkNoise::default();
    let mut pink_r = PinkNoise::default();
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let env = u.powf(2.0) * (1.0 - u).powf(0.45);
        let cut = 620.0 + 1850.0 * u;
        let air_l = bp_l.process(pink_l.next(rng_l.next_f64()), cut, 2.4, "bandpass") * 0.55;
        let air_r = bp_r.process(pink_r.next(rng_r.next_f64()), cut * 1.06, 2.4, "bandpass") * 0.55;
        let pad_l = (2.0 * PI * base_hz * 0.996 * t).sin() * 0.55
            + (2.0 * PI * base_hz * 1.4983 * t).sin() * 0.42
            + (2.0 * PI * base_hz * 2.0 * 1.004 * t).sin() * 0.32;
        let pad_r = (2.0 * PI * base_hz * 1.004 * t + 0.5).sin() * 0.55
            + (2.0 * PI * base_hz * 1.4983 * t + 0.8).sin() * 0.42
            + (2.0 * PI * base_hz * 2.0 * 0.996 * t).sin() * 0.32;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((pad_l + air_l) * env * gl, (pad_r + air_r) * env * gr));
    }
    out
}

fn synth_modal_out(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64, _seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0;
    let tuck_t = dur * 0.68;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let f = base_hz * (1.0 - 0.52 * u.powf(0.8));
        ph = (ph + f / SR) % 1.0;
        let tri = 4.0 * (ph - 0.5).abs() - 1.0;
        let tone = tri * (t / 0.005).min(1.0) * (1.0 - u).powf(1.2) * 0.72;
        let dock = if t >= tuck_t {
            let t2 = t - tuck_t;
            (2.0 * PI * 175.0 * t2).sin() * (-t2 * 95.0 * damp).exp() * 0.8
        } else {
            0.0
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = tone + dock;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_ui_confirm(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let split = (dur * 0.42 * SR).round() as usize;
    for i in 0..n {
        let t = i as f64 / SR;
        let a = if t < dur * 0.34 {
            let m1 = (2.0 * PI * base_hz * 3.98 * t).sin() * 1.1 * (-t * 75.0).exp();
            ((2.0 * PI * base_hz * t + m1).sin() + 0.25 * (2.0 * PI * base_hz * 2.0 * t).sin())
                * (t / 0.001).min(1.0)
                * (-t * 48.0 * damp).exp()
        } else {
            0.0
        };
        let b = if i >= split {
            let t2 = (i - split) as f64 / SR;
            let f2 = base_hz * 1.4983;
            let m2 = (2.0 * PI * f2 * 3.98 * t2).sin() * 0.9 * (-t2 * 60.0).exp();
            ((2.0 * PI * f2 * t2 + m2).sin() + 0.3 * (2.0 * PI * f2 * 2.0 * t2).sin())
                * (t2 / 0.001).min(1.0)
                * (-t2 * 34.0 * damp).exp()
        } else {
            0.0
        };
        let u = i as f64 / n as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out[i] = ((a * 0.8 + b) * gl, (a * 0.72 + b) * gr);
    }
    out
}

fn synth_ui_success(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let notes = [
        (0.00, 1.0, -0.45, 28.0),
        (0.22, 1.2599, 0.0, 26.0),
        (0.44, 1.4983, 0.35, 11.0),
        (0.44, 2.0, -0.25, 10.0),
        (0.44, 2.5198, 0.55, 13.0),
    ];
    for &(off, ratio, sp, dec) in &notes {
        let st = (off * dur * SR).round() as usize;
        let f = (base_hz * ratio).min(14_000.0);
        let (sl_g, sr_g) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for i in st..n {
            let t = (i - st) as f64 / SR;
            let env = (t / 0.0012).min(1.0) * (-t * dec * damp).exp();
            let tine = (2.0 * PI * (f * 7.0).min(16_500.0) * t).sin() * 1.1 * (-t * 65.0).exp();
            let s = (2.0 * PI * f * t + tine).sin() * 0.85 + 0.25 * (2.0 * PI * (f * 2.0).min(16_500.0) * t).sin();
            let u = i as f64 / n as f64;
            let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
            out[i].0 += s * env * sl_g * gl * 0.45;
            out[i].1 += s * env * sr_g * gr * 0.45;
        }
    }
    out
}

fn synth_ui_notify(dur: f64, base_hz: f64, damp: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let gap = (dur * 0.44 * SR).round() as usize;
    let cut1 = (dur * 0.34 * SR).round() as usize;
    for i in 0..n {
        let t = i as f64 / SR;
        let a = if i < cut1 {
            let m = (2.0 * PI * (base_hz * 5.0).min(16_000.0) * t).sin() * 1.1 * (-t * 70.0).exp();
            (2.0 * PI * base_hz * t + m).sin() * (t / 0.0012).min(1.0) * (-t * 32.0 * damp).exp()
        } else {
            0.0
        };
        let b = if i >= gap {
            let t2 = (i - gap) as f64 / SR;
            let f2 = (base_hz * 1.3348).min(14_000.0);
            let m = (2.0 * PI * (f2 * 5.0).min(16_500.0) * t2).sin() * 0.85 * (-t2 * 55.0).exp();
            (2.0 * PI * f2 * t2 + m).sin() * (t2 / 0.0012).min(1.0) * (-t2 * 22.0 * damp).exp()
        } else {
            0.0
        };
        let u = i as f64 / n as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out[i] = ((a * 0.82 + b) * gl, (a * 0.72 + b) * gr);
    }
    out
}

fn synth_ui_badge(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let split = dur * 0.34;
    for i in 0..n {
        let t = i as f64 / SR;
        let a = ((2.0 * PI * base_hz * t).sin() + 0.45 * (2.0 * PI * (base_hz * 0.5) * t).sin())
            * (t / 0.0008).min(1.0)
            * (-t * 110.0 * damp).exp();
        let b = if t >= split {
            let t2 = t - split;
            let f2 = (base_hz * 2.9966).min(14_000.0);
            ((2.0 * PI * f2 * t2).sin() + 0.32 * (2.0 * PI * (f2 * 2.0).min(16_500.0) * t2).sin() * (-t2 * 95.0).exp())
                * (t2 / 0.0008).min(1.0)
                * (-t2 * 52.0 * damp).exp()
        } else {
            0.0
        };
        out.push(a * 0.65 + b);
    }
    out
}

fn synth_ui_copy(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let mut hp = Svf::default();
    let split = dur * 0.42;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let a = bp.process(w, 1950.0 * pitch_mul, 2.4, "bandpass") * (-t * 280.0 * damp).exp() * 0.9
            + (2.0 * PI * 860.0 * pitch_mul * t).sin() * (-t * 190.0 * damp).exp() * 0.45;
        let b = if t >= split {
            let t2 = t - split;
            hp.process(w, 5600.0 * pitch_mul, 1.5, "highpass") * (-t2 * 310.0 * damp).exp() * 0.95
                + (2.0 * PI * 3200.0 * pitch_mul * t2).sin() * (-t2 * 180.0 * damp).exp() * 0.55
        } else {
            0.0
        };
        out.push((a + b) * (t / 0.0004).min(1.0));
    }
    out
}

fn synth_ui_send(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut pink = PinkNoise::default();
    let mut svf = Svf::default();
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let air = svf.process(
            pink.next(rng.next_f64()),
            1200.0 + 4800.0 * u.powf(1.3),
            1.9,
            "bandpass",
        ) * (PI * u).sin()
            * 0.55;
        let f = base_hz * (1.0 + 1.25 * u.powf(1.4));
        ph += 2.0 * PI * f / SR;
        let whistle = ph.sin() * (t / 0.015).min(1.0) * (1.0 - u).powf(0.75) * 0.75;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        let s = air + whistle;
        out.push((s * gl, s * gr));
    }
    out
}

fn synth_ui_error(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut svf = Svf::default();
    let mut p1 = 0.0;
    let mut p2 = 0.0;
    let split = dur * 0.54;
    for i in 0..n {
        let t = i as f64 / SR;
        let (f, loc_t, active) = if t < split * 0.56 {
            (base_hz, t, true)
        } else if t >= split {
            (base_hz * 0.7492, t - split, true)
        } else {
            (base_hz, 0.0, false)
        };
        if !active {
            out.push(0.0);
            continue;
        }
        let d1 = f / SR;
        let d2 = (f * 1.0595) / SR;
        p1 = (p1 + d1) % 1.0;
        p2 = (p2 + d2) % 1.0;
        let raw = polyblep_square(p1, d1) * 0.65 + polyblep_square(p2, d2) * 0.55;
        let env = (loc_t / 0.0012).min(1.0) * (-loc_t * 20.0 * damp).exp();
        let sig = svf.process(raw, 2850.0, 2.2, "bandpass") * env + raw * 0.25 * env;
        out.push(sig);
    }
    out
}

fn synth_ui_warn(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let pips = [(0.00, 1.0), (0.35, 1.0), (0.70, 0.8909)];
    for &(off, r) in &pips {
        let st = (off * dur * SR).round() as usize;
        let len = (dur * 0.21 * SR).round() as usize;
        let f1 = base_hz * r;
        let f2 = f1 * 1.4142;
        let mut p1 = 0.0;
        let mut p2 = 0.0;
        let mut lp = Svf::default();
        for i in 0..len {
            if st + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let d1 = f1 / SR;
            let d2 = f2 / SR;
            p1 = (p1 + d1) % 1.0;
            p2 = (p2 + d2) % 1.0;
            let raw = polyblep_square(p1, d1) * 0.55 + polyblep_saw(p2, d2) * 0.45;
            let e = (lt / 0.0012).min(1.0) * (-lt * 32.0 * damp).exp();
            out[st + i] += lp.process(raw, 4800.0, 1.8, "lowpass") * e;
        }
    }
    out
}

fn synth_ui_cancel(dur: f64, base_hz: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let split = dur * 0.44;
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let (f, lt, active) = if t < split * 0.78 {
            (base_hz, t, true)
        } else if t >= split {
            (base_hz * 0.5, t - split, true)
        } else {
            (base_hz, 0.0, false)
        };
        if !active {
            out.push(0.0);
            continue;
        }
        let dt = f / SR;
        ph = (ph + dt) % 1.0;
        let tri = 4.0 * (ph - 0.5).abs() - 1.0;
        let e = (lt / 0.001).min(1.0) * (-lt * 68.0 * damp).exp();
        out.push((tri * 0.75 + polyblep_square(ph, dt) * 0.25) * e);
    }
    out
}

fn synth_ui_delete(dur: f64, base_hz: f64, damp: f64, _seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut ph = 0.0;
    let mut hold = 0.0;
    let bin_t = dur * 0.62;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let swipe = if t < bin_t {
            let us = t / bin_t;
            let f = (base_hz * (1.0 - 0.85 * us.powf(0.75))).max(180.0);
            ph = (ph + f / SR) % 1.0;
            let tri = 4.0 * (ph - 0.5).abs() - 1.0;
            let step = 3 + (us * 12.0) as usize;
            if i % step == 0 {
                hold = (tri * 6.0).round() / 6.0;
            }
            hold * (PI * us).sin().powf(0.45) * 0.75
        } else {
            0.0
        };
        let thud = if t >= bin_t {
            let t2 = t - bin_t;
            (2.0 * PI * 145.0 * t2).sin() * (-t2 * 48.0 * damp).exp() * 0.95
                + (2.0 * PI * 320.0 * t2).sin() * (-t2 * 95.0 * damp).exp() * 0.5
        } else {
            0.0
        };
        out.push(swipe + thud * (1.0 - u * 0.15));
    }
    out
}

fn synth_ui_undo(dur: f64, base_hz: f64, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut mono = vec![0.0; n];
    let mut ph = 0.0;
    for (i, slot) in mono.iter_mut().enumerate() {
        let u = i as f64 / n.max(1) as f64;
        let step_glide = 1.0 - 0.58 * u.powf(0.85) - 0.08 * (2.0 * PI * 3.0 * u).sin();
        let f = (base_hz * step_glide).max(160.0);
        ph += 2.0 * PI * f / SR;
        let env = u.powf(1.35) * (1.0 - u.powi(10));
        *slot = (ph.sin() + 0.28 * (2.0 * ph).sin() * (1.0 - u)) * env;
    }
    apply_stereo_pan(&mono, pan_s, pan_e)
}

fn synth_click_soft(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut fmts = [Svf::default(), Svf::default(), Svf::default()];
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.0008).min(1.0);
        let imp = rng.next_f64() * (-t * 340.0 * damp).exp();
        let membrane = synth_formant_bank(
            imp,
            &mut fmts,
            [260.0 * pitch_mul, 820.0 * pitch_mul, 1650.0 * pitch_mul],
            [2.2, 2.8, 1.8],
            [0.85, 0.55, 0.25],
        );
        let thump = (2.0 * PI * 210.0 * pitch_mul * t).sin() * (-t * 190.0 * damp).exp() * 0.45;
        out.push((membrane + thump) * att);
    }
    out
}

fn synth_click_hard(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.00025).min(1.0);
        let dome = (2.0 * PI * 4750.0 * pitch_mul * t).sin() * (-t * 210.0 * damp).exp() * 0.65
            + (2.0 * PI * 7420.0 * pitch_mul * t).sin() * (-t * 310.0 * damp).exp() * 0.42
            + (2.0 * PI * 640.0 * pitch_mul * t).sin() * (-t * 240.0 * damp).exp() * 0.28;
        let snap = hp.process(rng.next_f64(), 6800.0 * pitch_mul, 1.4, "highpass")
            * (-t * 380.0 * damp).exp()
            * 0.95;
        out.push((dome + snap) * att);
    }
    out
}

fn synth_mouse_double(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let gap = (dur * 0.48 * SR).round() as usize;
    let c1 = synth_click_hard(0.032, pitch_mul * 0.96, damp, seed);
    let c2 = synth_click_hard(0.032, pitch_mul * 1.07, damp, seed ^ 0x515);
    for (i, v) in c1.into_iter().enumerate() {
        if i < n {
            out[i] += v * 0.92;
        }
    }
    for (i, v) in c2.into_iter().enumerate() {
        if gap + i < n {
            out[gap + i] += v;
        }
    }
    out
}

fn synth_trackpad_tap(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    for i in 0..n {
        let t = i as f64 / SR;
        let haptic = (2.0 * PI * 165.0 * pitch_mul * t).sin() * (PI * (t / 0.014).min(1.0)).sin() * (-t * 130.0 * damp).exp();
        let glass = bp.process(rng.next_f64(), 2350.0 * pitch_mul, 4.0, "bandpass") * (-t * 420.0 * damp).exp() * 0.35;
        out.push(haptic + glass);
    }
    out
}

fn synth_pen_click(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let catch = dur * 0.38;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let spring_pre = if t < catch {
            svf.process(w, 3400.0 * pitch_mul, 4.5, "bandpass") * (t / catch) * 0.25
        } else {
            0.0
        };
        let click = if t >= catch {
            let t2 = t - catch;
            let plastic = (2.0 * PI * 2180.0 * pitch_mul * t2).sin() * (-t2 * 140.0 * damp).exp() * 0.65
                + (2.0 * PI * 4900.0 * pitch_mul * t2).sin() * (-t2 * 180.0 * damp).exp() * 0.55
                + (2.0 * PI * 1120.0 * pitch_mul * t2).sin() * (-t2 * 95.0 * damp).exp() * 0.4;
            plastic + w * (-t2 * 360.0 * damp).exp() * 0.45
        } else {
            0.0
        };
        out.push(spring_pre + click);
    }
    out
}

fn synth_key_tap(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut fmts = [Svf::default(), Svf::default(), Svf::default()];
    let up_t = dur * 0.45;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let down = synth_formant_bank(
            w * (-t * 230.0 * damp).exp(),
            &mut fmts,
            [940.0 * pitch_mul, 2450.0 * pitch_mul, 4150.0 * pitch_mul],
            [4.2, 3.8, 2.6],
            [0.85, 0.75, 0.35],
        );
        let up = if t >= up_t {
            let t2 = t - up_t;
            (2.0 * PI * 3100.0 * pitch_mul * t2).sin() * (-t2 * 260.0 * damp).exp() * 0.28
        } else {
            0.0
        };
        out.push((down + up) * (t / 0.0005).min(1.0));
    }
    out
}

fn synth_key_mech(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut hp = Svf::default();
    let mut bp = Svf::default();
    let bottom_t = 0.013;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let jacket = hp.process(w, 6400.0 * pitch_mul, 1.5, "highpass") * (-t * 420.0 * damp).exp() * 0.95
            + (2.0 * PI * 5450.0 * pitch_mul * t).sin() * (-t * 320.0 * damp).exp() * 0.65;
        let bottom = if t >= bottom_t {
            let t2 = t - bottom_t;
            (2.0 * PI * 485.0 * pitch_mul * t2).sin() * (-t2 * 115.0 * damp).exp() * 0.72
                + bp.process(w, 1520.0 * pitch_mul, 2.4, "bandpass") * (-t2 * 185.0 * damp).exp() * 0.85
        } else {
            0.0
        };
        out.push(jacket + bottom);
    }
    out
}

fn synth_typewriter(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = Svf::default();
    let mut hp = Svf::default();
    let hit_t = 0.014;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let lever = hp.process(w, 3200.0 * pitch_mul, 2.0, "bandpass") * (-t * 340.0 * damp).exp() * 0.65;
        let strike = if t >= hit_t {
            let t2 = t - hit_t;
            let platen = lp.process(w, 380.0 * pitch_mul, 1.4, "lowpass") * (-t2 * 95.0 * damp).exp() * 1.1
                + (2.0 * PI * 290.0 * pitch_mul * t2).sin() * (-t2 * 78.0 * damp).exp() * 0.68;
            let bar = (2.0 * PI * 4850.0 * pitch_mul * t2).sin() * (-t2 * 72.0 * damp).exp() * 0.55
                + (2.0 * PI * 7620.0 * pitch_mul * t2).sin() * (-t2 * 110.0 * damp).exp() * 0.35;
            platen + bar
        } else {
            0.0
        };
        out.push((lever + strike) * (t / 0.0005).min(1.0));
    }
    out
}

fn synth_key_thock(dur: f64, pitch_mul: f64, brightness: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = Svf::default();
    let mut hp = Svf::default();
    let up_t = dur * 0.50;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let cut = (340.0 + 240.0 * brightness) * pitch_mul;
        let down = lp.process(w, cut, 3.0, "lowpass") * (-t * 115.0 * damp).exp() * 1.4
            + (2.0 * PI * 195.0 * pitch_mul * t).sin() * (-t * 120.0 * damp).exp() * 0.85
            + (2.0 * PI * 540.0 * pitch_mul * t).sin() * (-t * 170.0 * damp).exp() * 0.45;
        let up = if t >= up_t {
            let t2 = t - up_t;
            hp.process(w, 3600.0 * pitch_mul, 2.4, "bandpass") * (-t2 * 320.0 * damp).exp() * 0.85
                + (2.0 * PI * 860.0 * pitch_mul * t2).sin() * (-t2 * 180.0 * damp).exp() * 0.4
        } else {
            0.0
        };
        out.push((down + up) * (t / 0.0005).min(1.0));
    }
    out
}

fn synth_spacebar_thud(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng_l = Rng(seed);
    let mut rng_r = Rng(seed ^ 0x5B4);
    let mut bp_l = Svf::default();
    let mut bp_r = Svf::default();
    let mut stab_l = Svf::default();
    let mut stab_r = Svf::default();
    let up_t = dur * 0.58;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / dur).clamp(0.0, 1.0);
        let thump = (2.0 * PI * 240.0 * pitch_mul * t).sin() * (-t * 88.0 * damp).exp() * 0.65
            + (2.0 * PI * 920.0 * pitch_mul * t).sin() * (-t * 140.0 * damp).exp() * 0.45;
        let wl = rng_l.next_f64();
        let wr = rng_r.next_f64();
        let wire_l = stab_l.process(wl, 4450.0 * pitch_mul, 4.2, "bandpass") * (-t * 195.0 * damp).exp() * 0.78;
        let wire_r = stab_r.process(wr, 4750.0 * pitch_mul, 4.2, "bandpass") * (-t * 195.0 * damp).exp() * 0.78;
        let (up_l, up_r) = if t >= up_t {
            let t2 = t - up_t;
            (
                bp_l.process(wl, 2650.0 * pitch_mul, 3.0, "bandpass") * (-t2 * 240.0 * damp).exp() * 0.85,
                bp_r.process(wr, 2900.0 * pitch_mul, 3.0, "bandpass") * (-t2 * 240.0 * damp).exp() * 0.85,
            )
        } else {
            (0.0, 0.0)
        };
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push(((thump + wire_l + up_l) * gl, (thump + wire_r + up_r) * gr));
    }
    out
}

fn synth_tick(dur: f64, pitch_mul: f64, damp: f64) -> Vec<f64> {
    let n = (dur * SR).round().max(64.0) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f64 / SR;
        let att = (t / 0.0004).min(1.0);
        let env = (-t * 260.0 * damp).exp();
        let sig = (2.0 * PI * 3600.0 * pitch_mul * t).sin() + 0.4 * (2.0 * PI * 1400.0 * pitch_mul * t).sin();
        out.push(sig * att * env);
    }
    out
}

fn synth_ratchet(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let teeth = ((dur / 0.028).round() as usize).clamp(4, 14);
    for c in 0..teeth {
        let frac = c as f64 / teeth as f64;
        let pos = ((frac.powf(0.86)) * dur * 0.84 * SR).round() as usize;
        let f_shift = 1.0 + frac * 0.24;
        let tooth = synth_modal(
            0.024,
            3950.0 * pitch_mul * f_shift,
            &[(1.0, 1.0, 190.0), (1.62, 0.72, 240.0), (2.41, 0.42, 310.0)],
            0.22,
            6800.0 * pitch_mul,
            damp,
            seed.wrapping_add(c as u64 * 41),
        );
        let gain = 0.62 + 0.38 * frac;
        for (i, v) in tooth.into_iter().enumerate() {
            if pos + i < n {
                out[pos + i] += v * gain;
            }
        }
    }
    out
}

fn synth_dial_detent(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    synth_modal(
        dur,
        2420.0 * pitch_mul,
        &[(1.0, 0.9, 145.0), (1.72, 0.55, 195.0), (0.18, 0.72, 95.0)],
        0.22,
        4800.0 * pitch_mul,
        damp,
        seed,
    )
}

fn synth_scroll_wheel(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let steps = 6usize;
    for s in 0..steps {
        let off = ((s as f64 / steps as f64) * dur * 0.80 * SR).round() as usize;
        let f = (1650.0 + s as f64 * 110.0) * pitch_mul;
        let mut rng = Rng(seed.wrapping_add(s as u64 * 23));
        let mut bp = Svf::default();
        let len = (0.018 * SR) as usize;
        for i in 0..len {
            if off + i >= n {
                break;
            }
            let lt = i as f64 / SR;
            let e = (-lt * 240.0 * damp).exp();
            let v = (bp.process(rng.next_f64(), f, 3.8, "bandpass") * 0.85
                + (2.0 * PI * (310.0 * pitch_mul) * lt).sin() * 0.35)
                * e;
            out[off + i] += v;
        }
    }
    out
}

fn synth_clock_tock(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = vec![0.0; n];
    let a = synth_modal(
        dur * 0.55,
        4550.0 * pitch_mul,
        &[(1.0, 0.85, 220.0), (1.72, 0.5, 290.0)],
        0.35,
        7400.0 * pitch_mul,
        damp,
        seed,
    );
    let b = synth_modal(
        dur * 0.72,
        680.0 * pitch_mul,
        &[(1.0, 1.0, 95.0), (2.08, 0.55, 135.0)],
        0.25,
        1800.0 * pitch_mul,
        damp,
        seed ^ 0x70C,
    );
    let off = (0.018 * SR) as usize;
    for (i, v) in a.into_iter().enumerate() {
        if i < n {
            out[i] += v * 0.8;
        }
    }
    for (i, v) in b.into_iter().enumerate() {
        if off + i < n {
            out[off + i] += v;
        }
    }
    out
}

fn synth_shutter(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut lp = Svf::default();
    let mut bp = Svf::default();
    let mut hp = Svf::default();
    let curtain2 = (dur * 0.45).min(0.052);
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let mirror = (2.0 * PI * 145.0 * pitch_mul * t).sin() * (-t * 68.0 * damp).exp() * 0.9
            + lp.process(w, 340.0 * pitch_mul, 1.3, "lowpass") * (-t * 105.0 * damp).exp() * 0.75;
        let foil_env = if t < curtain2 {
            (t / curtain2) * 0.42
        } else {
            (-(t - curtain2) * 140.0 * damp).exp() * 0.2
        };
        let foil = bp.process(w, (2400.0 + 2600.0 * (t / dur)) * pitch_mul, 2.2, "bandpass") * foil_env;
        let arrest = if t >= curtain2 {
            let t2 = t - curtain2;
            hp.process(w, 4200.0 * pitch_mul, 1.5, "highpass") * (-t2 * 190.0 * damp).exp() * 0.85
                + (2.0 * PI * 980.0 * pitch_mul * t2).sin() * (-t2 * 125.0 * damp).exp() * 0.55
        } else {
            0.0
        };
        out.push(mirror + foil + arrest);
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
        out.push(slide + snap);
    }
    out
}

fn synth_relay_click(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut svf = Svf::default();
    let bounce_t = 0.026;
    for i in 0..n {
        let t = i as f64 / SR;
        let w = rng.next_f64();
        let coil = (2.0 * PI * 120.0 * pitch_mul * t).sin() * (-t * 65.0 * damp).exp() * 0.65;
        let arm = (2.0 * PI * 960.0 * pitch_mul * t).sin() * (-t * 135.0 * damp).exp() * 0.7
            + svf.process(w, 4200.0 * pitch_mul, 2.5, "bandpass") * (-t * 280.0 * damp).exp() * 0.85;
        let seat = if t >= bounce_t {
            let t2 = t - bounce_t;
            (2.0 * PI * 2950.0 * pitch_mul * t2).sin() * (-t2 * 145.0 * damp).exp() * 0.8
                + (2.0 * PI * 720.0 * pitch_mul * t2).sin() * (-t2 * 110.0 * damp).exp() * 0.55
        } else {
            0.0
        };
        out.push(coil + arm + seat);
    }
    out
}

fn synth_lens_focus(dur: f64, pitch_mul: f64, damp: f64, seed: u64) -> Vec<f64> {
    let n = (dur * SR).round().max(128.0) as usize;
    let mut out = Vec::with_capacity(n);
    let mut rng = Rng(seed);
    let mut bp = Svf::default();
    let lock_t = dur * 0.72;
    let mut ph = 0.0;
    for i in 0..n {
        let t = i as f64 / SR;
        let u = (t / lock_t).clamp(0.0, 1.0);
        let motor = if t < lock_t {
            let f = (260.0 + 180.0 * (PI * u).sin()) * pitch_mul;
            let dt = f / SR;
            ph = (ph + dt) % 1.0;
            let step_mod = if (2.0 * PI * 92.0 * t).sin() > 0.0 { 1.0 } else { 0.12 };
            let raw = polyblep_saw(ph, dt) * 0.75 + rng.next_f64() * 0.25;
            bp.process(raw, 920.0 * pitch_mul, 2.8, "bandpass") * step_mod * (PI * u).sin()
        } else {
            0.0
        };
        let lock = if t >= lock_t {
            let t2 = t - lock_t;
            (2.0 * PI * 4420.0 * pitch_mul * t2).sin() * (-t2 * 145.0 * damp).exp() * 0.9
                + rng.next_f64() * (-t2 * 380.0 * damp).exp() * 0.45
        } else {
            0.0
        };
        out.push(motor + lock);
    }
    out
}

fn synth_coin_drop(dur: f64, pitch_mul: f64, damp: f64, pan_s: f64, pan_e: f64, seed: u64) -> Vec<(f64, f64)> {
    let n = (dur * SR).round().max(256.0) as usize;
    let mut out = vec![(0.0, 0.0); n];
    let bounces = [
        (0.00, 1.00, -0.18),
        (0.24, 0.82, 0.16),
        (0.42, 0.68, -0.14),
        (0.55, 0.58, 0.12),
        (0.65, 0.50, -0.10),
        (0.73, 0.44, 0.08),
        (0.79, 0.38, -0.06),
        (0.84, 0.34, 0.05),
        (0.88, 0.30, -0.04),
        (0.91, 0.26, 0.03),
        (0.94, 0.22, -0.02),
    ];
    for (bi, &(off_frac, amp, sp)) in bounces.iter().enumerate() {
        let off = (off_frac * dur * SR).round() as usize;
        let ring = synth_modal(
            (dur * (1.0 - off_frac)).min(0.11).max(0.03),
            6250.0 * pitch_mul * (1.0 + 0.022 * bi as f64),
            &[(1.0, 0.85, 36.0), (1.51, 0.72, 48.0), (2.06, 0.48, 62.0), (0.19, 0.55, 110.0)],
            0.34,
            9600.0 * pitch_mul,
            damp,
            seed.wrapping_add(bi as u64 * 29),
        );
        let (bgl, bgr) = pan_gains((pan_s + sp).clamp(-1.0, 1.0));
        for (i, v) in ring.into_iter().enumerate() {
            if off + i < n {
                let u = (off + i) as f64 / n as f64;
                let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
                out[off + i].0 += v * amp * bgl * gl * 0.62;
                out[off + i].1 += v * amp * bgr * gr * 0.62;
            }
        }
    }
    out
}
