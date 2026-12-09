use crate::time::{MarkerTable, TimeError, TimeSpec};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Ease {
    Named(NamedEase),
    Bezier { bezier: [f64; 4] },
    Spring { spring: [f64; 2] },
    Steps { steps: u32 },
}

impl Default for Ease {
    fn default() -> Self {
        Self::Named(NamedEase::Linear)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NamedEase {
    Linear,
    Hold,
    InQuad,
    OutQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    InSine,
    OutSine,
    InOutSine,
    InExpo,
    OutExpo,
    InOutExpo,
    InBack,
    OutBack,
    InOutBack,
    OutElastic,
    OutBounce,
    Spring,
    Whip,
    WhipIn,
    Snappy,
    SnapOvershoot,
    HeavySettle,
    OnTwos,
    OnThrees,
}

impl Ease {
    pub fn label(&self) -> String {
        match self {
            Ease::Named(n) => serde_json::to_value(n)
                .ok()
                .and_then(|v| v.as_str().map(str::to_string))
                .unwrap_or_else(|| "named".to_string()),
            Ease::Bezier { bezier } => format!(
                "bezier({:.2},{:.2},{:.2},{:.2})",
                bezier[0], bezier[1], bezier[2], bezier[3]
            ),
            Ease::Spring { spring } => format!("spring({:.2},{:.1})", spring[0], spring[1]),
            Ease::Steps { steps } => format!("steps({steps})"),
        }
    }

    pub fn family(&self) -> &'static str {
        match self {
            Ease::Named(n) => match n {
                NamedEase::Linear => "linear",
                NamedEase::Hold | NamedEase::OnTwos | NamedEase::OnThrees => "stepped",
                NamedEase::InQuad
                | NamedEase::OutQuad
                | NamedEase::InOutQuad
                | NamedEase::InCubic
                | NamedEase::OutCubic
                | NamedEase::InOutCubic
                | NamedEase::InSine
                | NamedEase::OutSine
                | NamedEase::InOutSine => "smooth",
                NamedEase::InExpo
                | NamedEase::OutExpo
                | NamedEase::InOutExpo
                | NamedEase::Whip
                | NamedEase::WhipIn
                | NamedEase::Snappy
                | NamedEase::HeavySettle => "punch",
                NamedEase::InBack
                | NamedEase::OutBack
                | NamedEase::InOutBack
                | NamedEase::OutElastic
                | NamedEase::OutBounce
                | NamedEase::Spring
                | NamedEase::SnapOvershoot => "elastic",
            },
            Ease::Bezier { bezier } => {
                if bezier[1] > 1.0 || bezier[3] > 1.0 || bezier[1] < 0.0 || bezier[3] < 0.0 {
                    "elastic"
                } else if bezier[0] >= 0.7 || bezier[2] <= 0.25 {
                    "punch"
                } else {
                    "smooth"
                }
            }
            Ease::Spring { .. } => "elastic",
            Ease::Steps { .. } => "stepped",
        }
    }

    pub fn global_cadence_hz(&self) -> Option<f64> {
        match self {
            Ease::Named(NamedEase::OnTwos) => Some(12.0),
            Ease::Named(NamedEase::OnThrees) => Some(8.0),
            _ => None,
        }
    }

    pub fn is_stepped(&self) -> bool {
        matches!(
            self,
            Ease::Named(NamedEase::Hold | NamedEase::OnTwos | NamedEase::OnThrees)
                | Ease::Steps { .. }
        )
    }

    pub fn apply(&self, u: f64) -> f64 {
        let u = u.clamp(0.0, 1.0);
        match self {
            Ease::Named(n) => match n {
                NamedEase::Linear | NamedEase::OnTwos | NamedEase::OnThrees => u,
                NamedEase::Hold => {
                    if u < 1.0 {
                        0.0
                    } else {
                        1.0
                    }
                }
                NamedEase::InQuad => u * u,
                NamedEase::OutQuad => 1.0 - (1.0 - u) * (1.0 - u),
                NamedEase::InOutQuad => {
                    if u < 0.5 {
                        2.0 * u * u
                    } else {
                        1.0 - (-2.0 * u + 2.0).powi(2) / 2.0
                    }
                }
                NamedEase::InCubic => u * u * u,
                NamedEase::OutCubic => 1.0 - (1.0 - u).powi(3),
                NamedEase::InOutCubic => {
                    if u < 0.5 {
                        4.0 * u * u * u
                    } else {
                        1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
                    }
                }
                NamedEase::InSine => 1.0 - (u * PI / 2.0).cos(),
                NamedEase::OutSine => (u * PI / 2.0).sin(),
                NamedEase::InOutSine => -((PI * u).cos() - 1.0) / 2.0,
                NamedEase::InExpo => {
                    if u == 0.0 {
                        0.0
                    } else {
                        2.0_f64.powf(10.0 * u - 10.0)
                    }
                }
                NamedEase::OutExpo => {
                    if u == 1.0 {
                        1.0
                    } else {
                        1.0 - 2.0_f64.powf(-10.0 * u)
                    }
                }
                NamedEase::InOutExpo => {
                    if u == 0.0 {
                        0.0
                    } else if u == 1.0 {
                        1.0
                    } else if u < 0.5 {
                        2.0_f64.powf(20.0 * u - 10.0) / 2.0
                    } else {
                        (2.0 - 2.0_f64.powf(-20.0 * u + 10.0)) / 2.0
                    }
                }
                NamedEase::InBack => {
                    let c1 = 1.70158;
                    let c3 = c1 + 1.0;
                    c3 * u * u * u - c1 * u * u
                }
                NamedEase::OutBack => {
                    let c1 = 1.70158;
                    let c3 = c1 + 1.0;
                    1.0 + c3 * (u - 1.0).powi(3) + c1 * (u - 1.0).powi(2)
                }
                NamedEase::InOutBack => {
                    let c1 = 1.70158;
                    let c2 = c1 * 1.525;
                    if u < 0.5 {
                        ((2.0 * u).powi(2) * ((c2 + 1.0) * 2.0 * u - c2)) / 2.0
                    } else {
                        ((2.0 * u - 2.0).powi(2) * ((c2 + 1.0) * (u * 2.0 - 2.0) + c2) + 2.0) / 2.0
                    }
                }
                NamedEase::OutElastic => {
                    if u == 0.0 || u == 1.0 {
                        u
                    } else {
                        let c4 = (2.0 * PI) / 3.0;
                        2.0_f64.powf(-10.0 * u) * ((u * 10.0 - 0.75) * c4).sin() + 1.0
                    }
                }
                NamedEase::OutBounce => bounce_out(u),
                NamedEase::Spring => damped_spring(u, 0.72, 2.0),
                NamedEase::Whip => cubic_bezier(u, 0.85, 0.0, 0.15, 1.0),
                NamedEase::WhipIn => cubic_bezier(u, 0.7, 0.0, 0.84, 0.0),
                NamedEase::Snappy => cubic_bezier(u, 0.16, 1.0, 0.3, 1.0),
                NamedEase::SnapOvershoot => cubic_bezier(u, 0.2, 0.8, 0.2, 1.15),
                NamedEase::HeavySettle => cubic_bezier(u, 0.45, 0.0, 0.0, 1.0),
            },
            Ease::Bezier { bezier } => cubic_bezier(u, bezier[0], bezier[1], bezier[2], bezier[3]),
            Ease::Spring { spring } => damped_spring(u, spring[0], spring[1]),
            Ease::Steps { steps } => stepped(u, (*steps).max(1)),
        }
    }
}

fn eval_segment_u(t: f64, t0: f64, t1: f64, ease: &Ease) -> f64 {
    let span = t1 - t0;
    if span <= 1e-9 {
        return 1.0;
    }
    if let Some(hz) = ease.global_cadence_hz() {
        if t >= t1 - 1e-9 {
            return 1.0;
        }
        let t_quant = ((t * hz).floor() / hz).clamp(t0, t1);
        return ((t_quant - t0) / span).clamp(0.0, 1.0);
    }
    ease.apply((t - t0) / span)
}

fn stepped(u: f64, steps: u32) -> f64 {
    if u >= 1.0 {
        return 1.0;
    }
    let s = steps.max(1) as f64;
    (u * s).floor() / s
}

fn bounce_out(mut x: f64) -> f64 {
    let n1 = 7.5625;
    let d1 = 2.75;
    if x < 1.0 / d1 {
        n1 * x * x
    } else if x < 2.0 / d1 {
        x -= 1.5 / d1;
        n1 * x * x + 0.75
    } else if x < 2.5 / d1 {
        x -= 2.25 / d1;
        n1 * x * x + 0.9375
    } else {
        x -= 2.625 / d1;
        n1 * x * x + 0.984375
    }
}

fn damped_spring(u: f64, zeta: f64, cycles: f64) -> f64 {
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    let zeta = zeta.max(0.05);
    let omega = 2.0 * PI * cycles.max(0.25);
    let raw = |t: f64| -> f64 {
        if zeta < 1.0 {
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            1.0 - (-zeta * omega * t).exp()
                * ((wd * t).cos() + (zeta * omega / wd) * (wd * t).sin())
        } else {
            1.0 - (-omega * t).exp() * (1.0 + omega * t)
        }
    };
    let end = raw(1.0);
    if end.abs() < 1e-9 {
        u
    } else {
        raw(u) / end
    }
}

pub fn cubic_bezier(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let sample = |t: f64, a1: f64, a2: f64| -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * t * a1 + 3.0 * u * t * t * a2 + t * t * t
    };
    let slope = |t: f64, a1: f64, a2: f64| -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * a1 + 6.0 * u * t * (a2 - a1) + 3.0 * t * t * (1.0 - a2)
    };
    let mut t = x;
    let mut converged = false;
    for _ in 0..8 {
        let err = sample(t, x1, x2) - x;
        if err.abs() < 1e-6 {
            converged = true;
            break;
        }
        let d = slope(t, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        t = (t - err / d).clamp(0.0, 1.0);
    }
    if !converged {
        let mut lo = 0.0;
        let mut hi = 1.0;
        t = x;
        for _ in 0..24 {
            let err = sample(t, x1, x2) - x;
            if err.abs() < 1e-7 {
                break;
            }
            if err < 0.0 {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
    }
    sample(t, y1, y2)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Keyframe<T> {
    pub t: TimeSpec,
    pub v: T,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ease: Option<Ease>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Anim<T> {
    Static(T),
    Keys(Vec<Keyframe<T>>),
}

impl<T: Default> Default for Anim<T> {
    fn default() -> Self {
        Self::Static(T::default())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedKeyframe<T> {
    pub t: f64,
    pub v: T,
    pub ease: Ease,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ResolvedAnim<T> {
    Static(T),
    Keys(Vec<ResolvedKeyframe<T>>),
}

impl<T: Clone> Anim<T> {
    pub fn resolve(
        &self,
        markers: &MarkerTable,
        time_offset: f64,
    ) -> Result<ResolvedAnim<T>, TimeError> {
        match self {
            Anim::Static(v) => Ok(ResolvedAnim::Static(v.clone())),
            Anim::Keys(keys) => {
                let mut out = Vec::with_capacity(keys.len());
                for k in keys {
                    out.push(ResolvedKeyframe {
                        t: markers.eval_shifted(&k.t, time_offset)?,
                        v: k.v.clone(),
                        ease: k.ease.clone().unwrap_or_default(),
                    });
                }
                Ok(ResolvedAnim::Keys(out))
            }
        }
    }
}

impl ResolvedAnim<f64> {
    pub fn eval(&self, t: f64) -> f64 {
        match self {
            ResolvedAnim::Static(v) => *v,
            ResolvedAnim::Keys(keys) => {
                if keys.is_empty() {
                    return 0.0;
                }
                if t <= keys[0].t {
                    return keys[0].v;
                }
                for w in keys.windows(2) {
                    let a = &w[0];
                    let b = &w[1];
                    if t <= b.t {
                        let u = eval_segment_u(t, a.t, b.t, &a.ease);
                        return a.v + (b.v - a.v) * u;
                    }
                }
                keys.last().map(|k| k.v).unwrap_or(0.0)
            }
        }
    }
}

impl ResolvedAnim<[f64; 2]> {
    pub fn eval(&self, t: f64) -> [f64; 2] {
        match self {
            ResolvedAnim::Static(v) => *v,
            ResolvedAnim::Keys(keys) => {
                if keys.is_empty() {
                    return [0.0, 0.0];
                }
                if t <= keys[0].t {
                    return keys[0].v;
                }
                for w in keys.windows(2) {
                    let a = &w[0];
                    let b = &w[1];
                    if t <= b.t {
                        let u = eval_segment_u(t, a.t, b.t, &a.ease);
                        return [
                            a.v[0] + (b.v[0] - a.v[0]) * u,
                            a.v[1] + (b.v[1] - a.v[1]) * u,
                        ];
                    }
                }
                keys.last().map(|k| k.v).unwrap_or([0.0, 0.0])
            }
        }
    }
}
