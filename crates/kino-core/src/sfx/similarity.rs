use super::dsp::SR;
use std::f64::consts::PI;

pub const SIMILARITY_THRESHOLD: f64 = 0.85;

const FFT_N: usize = 1024;
const NUM_BANDS: usize = 16;

#[derive(Debug, Clone)]
pub struct AudioFeatures {
    pub spec: [f64; NUM_BANDS],
    pub env: [f64; 4],
    pub t_cen: f64,
    pub crest_db: f64,
    pub mod_idx: f64,
    pub act_s: f64,
    pub flat: f64,
    pub move4: [f64; 4],
    pub c_delta: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct SimilarityBreakdown {
    pub total: f64,
    pub spec_db: f64,
    pub env: f64,
    pub movement: f64,
    pub flatness: f64,
}

pub struct Analyzer {
    hann: [f64; FFT_N],
    band_weights: Vec<Vec<(usize, f64)>>,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let mut hann = [0.0; FFT_N];
        for (i, slot) in hann.iter_mut().enumerate() {
            *slot = 0.5 * (1.0 - (2.0 * PI * i as f64 / (FFT_N - 1) as f64).cos());
        }
        let mut band_weights = Vec::with_capacity(NUM_BANDS);
        for b in 0..NUM_BANDS {
            let fc = 60.0 * 2.0_f64.powf(b as f64 * 0.5);
            let mut w = Vec::new();
            let mut sum = 0.0;
            for k in 1..=(FFT_N / 2) {
                let fk = k as f64 * SR / FFT_N as f64;
                let u = (fk / fc - fc / fk) * 2.2;
                let g = 1.0 / (1.0 + u * u);
                if g > 1e-4 {
                    w.push((k, g));
                    sum += g;
                }
            }
            let inv = if sum > 0.0 { 1.0 / sum } else { 1.0 };
            for (_, g) in &mut w {
                *g *= inv;
            }
            band_weights.push(w);
        }
        Self { hann, band_weights }
    }

    pub fn extract_stereo(&self, samples: &[(f64, f64)]) -> AudioFeatures {
        let mono: Vec<f64> = samples.iter().map(|(l, r)| 0.5 * (l + r)).collect();
        self.extract_mono(&mono)
    }

    pub fn extract_mono(&self, x: &[f64]) -> AudioFeatures {
        let e: Vec<f64> = x.iter().map(|v| v * v).collect();
        let tot = e.iter().sum::<f64>() + 1e-15;
        let mut c = 0.0;
        let mut a = 0usize;
        let mut b = x.len();
        let mut found_a = false;
        for (i, &v) in e.iter().enumerate() {
            c += v;
            if !found_a && c >= 0.02 * tot {
                a = i;
                found_a = true;
            }
            if c >= 0.98 * tot {
                b = (i + 1).max(a + 256).min(x.len());
                break;
            }
        }
        let act = if a < b { &x[a..b] } else { x };
        let ae = if a < b { &e[a..b] } else { &e[..] };
        let act_s = (act.len() as f64 / SR).max(0.004);
        let atot = ae.iter().sum::<f64>() + 1e-15;
        let alen = ae.len().max(1) as f64;
        let t_cen = ae
            .iter()
            .enumerate()
            .map(|(i, &v)| (i as f64 / alen) * v)
            .sum::<f64>()
            / atot;

        let mut env = [0.0; 4];
        for (j, slot) in env.iter_mut().enumerate() {
            let s0 = j * ae.len() / 4;
            let s1 = ((j + 1) * ae.len() / 4).max(s0 + 1).min(ae.len());
            let seg_e: f64 = ae[s0..s1].iter().sum();
            *slot = (seg_e / atot).sqrt();
        }

        let act_rms = (atot / alen).sqrt() + 1e-12;
        let act_peak = act.iter().map(|v| v.abs()).fold(0.0_f64, f64::max) + 1e-12;
        let crest_db = 20.0 * (act_peak / act_rms).log10();

        let win_len = (ae.len() / 8).clamp(16, 480).min(ae.len().max(1));
        let hop = (win_len / 2).max(1);
        let mut w_rms = Vec::new();
        let mut pos = 0usize;
        while pos + win_len <= ae.len() {
            let m = ae[pos..pos + win_len].iter().sum::<f64>() / win_len as f64;
            w_rms.push(m.sqrt());
            pos += hop;
        }
        if w_rms.is_empty() {
            w_rms.push((atot / alen).sqrt());
        }
        let m_mean = w_rms.iter().sum::<f64>() / w_rms.len() as f64 + 1e-12;
        let m_var = w_rms.iter().map(|v| (v - m_mean).powi(2)).sum::<f64>() / w_rms.len() as f64;
        let mod_idx = m_var.sqrt() / m_mean;

        let (spec, _, flat) = self.frame_spec(act);
        let mid = act.len() / 2;
        let (s_e, c_e, _) = self.frame_spec(&act[..mid.max(64).min(act.len())]);
        let (s_l, c_l, _) = self.frame_spec(&act[mid.min(act.len())..]);
        let mut move4 = [0.0; 4];
        for k in 0..4 {
            let ce = (s_e[k * 4] + s_e[k * 4 + 1] + s_e[k * 4 + 2] + s_e[k * 4 + 3]) * 0.25;
            let cl = (s_l[k * 4] + s_l[k * 4 + 1] + s_l[k * 4 + 2] + s_l[k * 4 + 3]) * 0.25;
            move4[k] = cl - ce;
        }
        let c_delta = (c_l - c_e) * 0.5;

        AudioFeatures {
            spec,
            env,
            t_cen,
            crest_db,
            mod_idx,
            act_s,
            flat,
            move4,
            c_delta,
        }
    }

    fn frame_spec(&self, x: &[f64]) -> ([f64; NUM_BANDS], f64, f64) {
        if x.is_empty() {
            return ([-40.0; NUM_BANDS], 0.0, 0.0);
        }
        let starts: Vec<usize> = if x.len() <= FFT_N {
            vec![0]
        } else {
            let nframes = (((x.len() - FFT_N) / (FFT_N / 2)) + 1).clamp(1, 16);
            if nframes == 1 {
                vec![0]
            } else {
                (0..nframes)
                    .map(|i| i * (x.len() - FFT_N) / (nframes - 1))
                    .collect()
            }
        };

        let mut acc = [0.0; NUM_BANDS];
        let mut flat_sum = 0.0;
        let mut w_tot = 0.0;
        let mut re = [0.0; FFT_N];
        let mut im = [0.0; FFT_N];
        let mut power = [0.0; FFT_N / 2 + 1];

        for s in starts {
            let mut e_frame = 1e-15;
            for i in 0..FFT_N {
                let v = if s + i < x.len() { x[s + i] } else { 0.0 };
                e_frame += v * v;
                re[i] = v * self.hann[i];
                im[i] = 0.0;
            }
            fft_radix2(&mut re, &mut im);
            power[0] = 0.0;
            for k in 1..=(FFT_N / 2) {
                power[k] = re[k] * re[k] + im[k] * im[k];
            }
            for (bi, weights) in self.band_weights.iter().enumerate() {
                let mut sum = 0.0;
                for &(k, g) in weights {
                    sum += power[k] * g;
                }
                acc[bi] += sum;
            }
            let bins = &power[2..256];
            let am = bins.iter().sum::<f64>() / bins.len() as f64 + 1e-18;
            let gm = (bins.iter().map(|v| (v + 1e-18).ln()).sum::<f64>() / bins.len() as f64).exp();
            flat_sum += (gm / am) * e_frame;
            w_tot += e_frame;
        }

        let mut db = [0.0; NUM_BANDS];
        let mut mx = f64::NEG_INFINITY;
        for bi in 0..NUM_BANDS {
            let v = 10.0 * (acc[bi] + 1e-18).log10();
            db[bi] = v;
            if v > mx {
                mx = v;
            }
        }
        let mut norm = [0.0; NUM_BANDS];
        let mut wsum = 1e-12;
        let mut csum = 0.0;
        for bi in 0..NUM_BANDS {
            let v = (db[bi] - mx).max(-40.0);
            norm[bi] = v;
            let lin = 10.0_f64.powf(v / 10.0);
            wsum += lin;
            csum += bi as f64 * lin;
        }
        (norm, csum / wsum, flat_sum / (w_tot + 1e-18))
    }
}

pub fn feature_distance(a: &AudioFeatures, b: &AudioFeatures) -> SimilarityBreakdown {
    let spec_db = (a
        .spec
        .iter()
        .zip(b.spec.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        / NUM_BANDS as f64)
        .sqrt();
    let d_spec = spec_db / 5.0;

    let d_env_shape = a
        .env
        .iter()
        .zip(b.env.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        .sqrt()
        * 0.85;
    let d_tc = (a.t_cen - b.t_cen).abs() * 1.15;
    let d_crest = (a.crest_db - b.crest_db).abs() * 0.08;
    let d_mod = (a.mod_idx - b.mod_idx).abs() * 0.50;
    let d_dur = (a.act_s / b.act_s).log2().abs() * 0.34;
    let d_env = (d_env_shape * d_env_shape
        + d_tc * d_tc
        + d_crest * d_crest
        + d_mod * d_mod
        + d_dur * d_dur)
        .sqrt();

    let d_move_band = (a
        .move4
        .iter()
        .zip(b.move4.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f64>()
        / 4.0)
        .sqrt()
        / 10.0;
    let d_cd = (a.c_delta - b.c_delta).abs() * 0.45;
    let d_move = (d_move_band * d_move_band + d_cd * d_cd).sqrt();

    let d_flat = ((a.flat + 1e-4).log10() - (b.flat + 1e-4).log10()).abs() * 0.48;

    let total = (d_spec * d_spec
        + 0.55 * d_env * d_env
        + 0.65 * d_move * d_move
        + 0.65 * d_flat * d_flat)
        .sqrt();

    SimilarityBreakdown {
        total,
        spec_db,
        env: d_env,
        movement: d_move,
        flatness: d_flat,
    }
}

fn fft_radix2(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -2.0 * PI / len as f64;
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut i = 0usize;
        while i < n {
            let mut w_re = 1.0;
            let mut w_im = 0.0;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * w_re - im[i + k + half] * w_im;
                let v_im = re[i + k + half] * w_im + im[i + k + half] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}
