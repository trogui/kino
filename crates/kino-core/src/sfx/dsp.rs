use std::f64::consts::PI;

pub const SAMPLE_RATE: u32 = 48_000;
pub const SR: f64 = 48_000.0;

pub struct Rng(pub u64);

impl Rng {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_f64(&mut self) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        u * 2.0 - 1.0
    }

    pub fn next_unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }
}

pub fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[derive(Default)]
pub struct PinkNoise {
    b0: f64,
    b1: f64,
    b2: f64,
    b3: f64,
    b4: f64,
    b5: f64,
    b6: f64,
}

impl PinkNoise {
    pub fn next(&mut self, white: f64) -> f64 {
        self.b0 = 0.99886 * self.b0 + white * 0.0555179;
        self.b1 = 0.99332 * self.b1 + white * 0.0750759;
        self.b2 = 0.96900 * self.b2 + white * 0.1538520;
        self.b3 = 0.86650 * self.b3 + white * 0.3104856;
        self.b4 = 0.55000 * self.b4 + white * 0.5329522;
        self.b5 = -0.7616 * self.b5 - white * 0.0168980;
        let out = self.b0
            + self.b1
            + self.b2
            + self.b3
            + self.b4
            + self.b5
            + self.b6
            + white * 0.5362;
        self.b6 = white * 0.115926;
        out * 0.14
    }
}

#[derive(Default)]
pub struct Svf {
    ic1eq: f64,
    ic2eq: f64,
}

impl Svf {
    pub fn process(&mut self, v0: f64, cutoff: f64, q: f64, mode: &str) -> f64 {
        let fc = cutoff.clamp(20.0, SR * 0.42);
        let g = (PI * fc / SR).tan();
        let k = 1.0 / q.clamp(0.5, 24.0);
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
            "notch" => v0 - k * v1,
            _ => v2,
        }
    }
}

pub fn polyblep(t: f64, dt: f64) -> f64 {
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

pub fn polyblep_saw(phase: f64, dt: f64) -> f64 {
    2.0 * phase - 1.0 - polyblep(phase, dt)
}

pub fn polyblep_square(phase: f64, dt: f64) -> f64 {
    let raw = if phase < 0.5 { 1.0 } else { -1.0 };
    raw + polyblep(phase, dt) - polyblep((phase + 0.5) % 1.0, dt)
}

pub fn pan_gains(pan: f64) -> (f64, f64) {
    let p = pan.clamp(-1.0, 1.0);
    let angle = (p + 1.0) * 0.25 * PI;
    (angle.cos() * 1.41421356, angle.sin() * 1.41421356)
}

pub fn apply_stereo_pan(mono: &[f64], pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
    let n = mono.len().max(1);
    let mut out = Vec::with_capacity(mono.len());
    for (i, &s) in mono.iter().enumerate() {
        let u = i as f64 / n as f64;
        let (gl, gr) = pan_gains(pan_s + (pan_e - pan_s) * u);
        out.push((s * gl, s * gr));
    }
    out
}

pub fn apply_stereo_balance(mut buf: Vec<(f64, f64)>, pan_s: f64, pan_e: f64) -> Vec<(f64, f64)> {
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

pub fn bed_envelope(t: f64, dur: f64) -> f64 {
    let fade = (dur * 0.08).clamp(0.04, 0.35);
    let fi = (t / fade).clamp(0.0, 1.0);
    let fo = ((dur - t) / fade).clamp(0.0, 1.0);
    0.5 * (1.0 - (PI * fi).cos()) * 0.5 * (1.0 - (PI * fo).cos())
}

pub fn synth_modal(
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
        let ex = svf.process(
            rng.next_f64(),
            exciter_hz.clamp(120.0, 14_000.0),
            1.4,
            "bandpass",
        ) * (-t * 165.0 * damp_scale).exp()
            * exciter_mix;
        let tail = ((dur - t) / (dur * 0.12).clamp(0.005, 0.05)).clamp(0.0, 1.0);
        out.push((s + ex) * att * tail);
    }
    out
}

pub fn synth_karplus_strong(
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

pub fn synth_fm_bell(
    dur: f64,
    base_hz: f64,
    mod_ratio: f64,
    mod_index: f64,
    damp: f64,
) -> Vec<f64> {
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

pub fn synth_formant_bank(
    input: f64,
    filters: &mut [Svf; 3],
    freqs: [f64; 3],
    qs: [f64; 3],
    gains: [f64; 3],
) -> f64 {
    filters[0].process(input, freqs[0], qs[0], "bandpass") * gains[0]
        + filters[1].process(input, freqs[1], qs[1], "bandpass") * gains[1]
        + filters[2].process(input, freqs[2], qs[2], "bandpass") * gains[2]
}

pub fn apply_material_body(
    samples: &mut [(f64, f64)],
    material: &str,
    pitch_mul: f64,
    brightness: f64,
    seed: u64,
) {
    let key = material.trim().to_ascii_lowercase();
    match key.as_str() {
        "wood" => apply_resonator_color(
            samples,
            &[260.0 * pitch_mul, 610.0 * pitch_mul, 1240.0 * pitch_mul],
            4.5,
            0.42,
        ),
        "glass" => apply_resonator_color(
            samples,
            &[1680.0 * pitch_mul, 3420.0 * pitch_mul, 5800.0 * pitch_mul],
            8.5,
            0.36,
        ),
        "metal" => apply_resonator_color(
            samples,
            &[
                940.0 * pitch_mul,
                1790.0 * pitch_mul,
                3170.0 * pitch_mul,
                4910.0 * pitch_mul,
            ],
            10.5,
            0.42,
        ),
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

pub fn apply_resonator_color(samples: &mut [(f64, f64)], freqs: &[f64], q: f64, wet: f64) {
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

pub fn apply_brightness(samples: &mut [(f64, f64)], brightness: f64) {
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

pub fn apply_drive(samples: &mut [(f64, f64)], drive: f64) {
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

pub fn apply_stereo_reverb(samples: &mut Vec<(f64, f64)>, space: f64, brightness: f64) {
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

pub fn apply_dc_block(samples: &mut [(f64, f64)]) {
    if samples.is_empty() {
        return;
    }
    let mut x1_l = 0.0;
    let mut y1_l = 0.0;
    let mut x1_r = 0.0;
    let mut y1_r = 0.0;
    let r = 0.9985;
    for (l, r_s) in samples.iter_mut() {
        let nl = *l - x1_l + r * y1_l;
        x1_l = *l;
        y1_l = nl;
        *l = nl;
        let nr = *r_s - x1_r + r * y1_r;
        x1_r = *r_s;
        y1_r = nr;
        *r_s = nr;
    }
    let inv = 1.0 / samples.len() as f64;
    let mean_l = samples.iter().map(|s| s.0).sum::<f64>() * inv;
    let mean_r = samples.iter().map(|s| s.1).sum::<f64>() * inv;
    for (l, r_s) in samples.iter_mut() {
        *l -= mean_l;
        *r_s -= mean_r;
    }
}

pub fn apply_edge_fades(samples: &mut [(f64, f64)], fade_in_s: f64, fade_out_s: f64) {
    let n = samples.len();
    if n < 4 {
        return;
    }
    let fi = ((fade_in_s * SR).round() as usize).clamp(4, n / 3);
    let fo = ((fade_out_s * SR).round() as usize).clamp(8, n / 3);
    for (i, s) in samples.iter_mut().take(fi).enumerate() {
        let u = i as f64 / fi as f64;
        let g = 0.5 * (1.0 - (PI * u).cos());
        s.0 *= g;
        s.1 *= g;
    }
    for i in 0..fo {
        let u = i as f64 / fo as f64;
        let g = 0.5 * (1.0 - (PI * u).cos());
        let idx = n - 1 - i;
        samples[idx].0 *= g;
        samples[idx].1 *= g;
    }
}

pub fn normalize_stereo_balanced(
    samples: &mut [(f64, f64)],
    target_peak: f64,
    max_rms: f64,
) {
    for (l, r) in samples.iter_mut() {
        if !l.is_finite() {
            *l = 0.0;
        }
        if !r.is_finite() {
            *r = 0.0;
        }
    }
    let peak = samples
        .iter()
        .map(|(l, r)| l.abs().max(r.abs()))
        .fold(0.0_f64, f64::max);
    if peak <= 1e-9 {
        return;
    }
    let mut gain = target_peak / peak;
    let rms = (samples
        .iter()
        .map(|(l, r)| 0.5 * (l * l + r * r))
        .sum::<f64>()
        / samples.len().max(1) as f64)
        .sqrt();
    if rms * gain > max_rms && rms > 1e-9 {
        gain = max_rms / rms;
    }
    for (l, r) in samples.iter_mut() {
        let sl = *l * gain;
        let sr = *r * gain;
        *l = soft_clip(sl, 0.92);
        *r = soft_clip(sr, 0.92);
    }
}

fn soft_clip(x: f64, knee: f64) -> f64 {
    let a = x.abs();
    if a <= knee {
        x
    } else {
        let over = (a - knee) / (1.0 - knee);
        x.signum() * (knee + (1.0 - knee) * over.tanh()).min(0.96)
    }
}

pub fn encode_wav_stereo_pcm16(samples: &[(f64, f64)], sample_rate: u32) -> Vec<u8> {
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
