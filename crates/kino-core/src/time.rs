use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TimeSpec {
    Seconds(f64),
    Expr(String),
}

impl Default for TimeSpec {
    fn default() -> Self {
        Self::Seconds(0.0)
    }
}

#[derive(Debug, Error, Clone, PartialEq)]
pub enum TimeError {
    #[error("unknown marker `@{0}`")]
    UnknownMarker(String),
    #[error("cyclic marker dependency involving `@{0}`")]
    CyclicMarker(String),
    #[error("invalid time expression `{0}`")]
    InvalidExpr(String),
}

#[derive(Debug, Clone, Default)]
pub struct MarkerTable {
    resolved: BTreeMap<String, f64>,
}

impl MarkerTable {
    pub fn resolve_all(raw: &BTreeMap<String, TimeSpec>) -> Result<Self, (String, TimeError)> {
        let mut resolved = BTreeMap::new();
        for name in raw.keys() {
            let mut visiting = HashSet::new();
            resolve_marker(name, raw, &mut visiting, &mut resolved)?;
        }
        Ok(Self { resolved })
    }

    pub fn values(&self) -> &BTreeMap<String, f64> {
        &self.resolved
    }

    pub fn get(&self, name: &str) -> Option<f64> {
        self.resolved.get(name).copied()
    }

    pub fn eval(&self, spec: &TimeSpec) -> Result<f64, TimeError> {
        match spec {
            TimeSpec::Seconds(s) => Ok(*s),
            TimeSpec::Expr(expr) => eval_expr(expr, &self.resolved),
        }
    }

    pub fn with_local_markers(&self, time_in: f64, time_out: f64) -> Self {
        let mut resolved = self.resolved.clone();
        resolved.insert("in".to_string(), time_in);
        resolved.insert("out".to_string(), time_out);
        Self { resolved }
    }

    pub fn eval_shifted(&self, spec: &TimeSpec, delta: f64) -> Result<f64, TimeError> {
        Ok(self.eval(spec)? + delta)
    }
}

fn resolve_marker(
    name: &str,
    raw: &BTreeMap<String, TimeSpec>,
    visiting: &mut HashSet<String>,
    resolved: &mut BTreeMap<String, f64>,
) -> Result<f64, (String, TimeError)> {
    if let Some(&v) = resolved.get(name) {
        return Ok(v);
    }
    if !visiting.insert(name.to_string()) {
        return Err((name.to_string(), TimeError::CyclicMarker(name.to_string())));
    }
    let spec = raw
        .get(name)
        .ok_or_else(|| (name.to_string(), TimeError::UnknownMarker(name.to_string())))?;
    let val = match spec {
        TimeSpec::Seconds(s) => *s,
        TimeSpec::Expr(expr) => {
            let tokens = parse_terms(expr).map_err(|e| (name.to_string(), e))?;
            let mut sum = 0.0;
            for (sign, term) in tokens {
                let v = match term {
                    Term::Number(n) => n,
                    Term::Marker(ref m) if !raw.contains_key(m) => {
                        return Err((name.to_string(), TimeError::UnknownMarker(m.clone())));
                    }
                    Term::Marker(ref m) => resolve_marker(m, raw, visiting, resolved)?,
                };
                sum += sign * v;
            }
            sum
        }
    };
    visiting.remove(name);
    resolved.insert(name.to_string(), val);
    Ok(val)
}

enum Term {
    Number(f64),
    Marker(String),
}

fn eval_expr(expr: &str, markers: &BTreeMap<String, f64>) -> Result<f64, TimeError> {
    let terms = parse_terms(expr)?;
    let mut sum = 0.0;
    for (sign, term) in terms {
        let v = match term {
            Term::Number(n) => n,
            Term::Marker(m) => *markers
                .get(&m)
                .ok_or_else(|| TimeError::UnknownMarker(m))?,
        };
        sum += sign * v;
    }
    Ok(sum)
}

fn parse_terms(input: &str) -> Result<Vec<(f64, Term)>, TimeError> {
    let s = input.trim();
    if s.is_empty() {
        return Err(TimeError::InvalidExpr(input.to_string()));
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    let mut sign = 1.0;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if !out.is_empty() {
            if bytes[i] == b'+' {
                sign = 1.0;
                i += 1;
            } else if bytes[i] == b'-' {
                sign = -1.0;
                i += 1;
            } else {
                return Err(TimeError::InvalidExpr(input.to_string()));
            }
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        } else if bytes[i] == b'-' {
            sign = -1.0;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        } else if bytes[i] == b'+' {
            sign = 1.0;
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
        }

        if i >= bytes.len() {
            return Err(TimeError::InvalidExpr(input.to_string()));
        }

        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'+'
            && bytes[i] != b'-'
        {
            i += 1;
        }
        let token = &s[start..i];
        if let Some(marker) = token.strip_prefix('@') {
            if marker.is_empty()
                || !marker
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
            {
                return Err(TimeError::InvalidExpr(input.to_string()));
            }
            out.push((sign, Term::Marker(marker.to_string())));
        } else if let Some(ms) = token.strip_suffix("ms") {
            let n: f64 = ms
                .parse()
                .map_err(|_| TimeError::InvalidExpr(input.to_string()))?;
            out.push((sign, Term::Number(n / 1000.0)));
        } else if let Some(sec) = token.strip_suffix('s') {
            let n: f64 = sec
                .parse()
                .map_err(|_| TimeError::InvalidExpr(input.to_string()))?;
            out.push((sign, Term::Number(n)));
        } else {
            let n: f64 = token
                .parse()
                .map_err(|_| TimeError::InvalidExpr(input.to_string()))?;
            out.push((sign, Term::Number(n)));
        }
    }

    if out.is_empty() {
        return Err(TimeError::InvalidExpr(input.to_string()));
    }
    Ok(out)
}
