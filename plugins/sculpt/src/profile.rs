//! A profile: a curve through points `[[t, value], ...]`, for example the scale of each height of a region.
//!
//! The curve goes through each point. Between the points it is a monotone cubic (Fritsch and Carlson), so it
//! does not go above or below its points. Before the first point and after the last point it keeps their value.
//! Each `t` and each value can be an expression.

use crate::expr::{Vars, num};
use serde_json::{Value, json};

/// A curve through points, with `t` from small to large.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    t: Vec<f64>,
    v: Vec<f64>,
    m: Vec<f64>,
}

impl Profile {
    /// Reads a profile from `[[t, value], ...]`. Two points with the same `t` keep the last one.
    pub fn read(v: &Value, vars: &Vars) -> Result<Profile, String> {
        let list = v
            .as_array()
            .filter(|l| !l.is_empty())
            .ok_or("a profile is a list of points [t, value]")?;
        let mut pts: Vec<(f64, f64)> = Vec::new();
        for p in list {
            let pair = p
                .as_array()
                .filter(|a| a.len() == 2)
                .ok_or("each point of a profile is [t, value]")?;
            pts.push((num(&pair[0], vars)?, num(&pair[1], vars)?));
        }
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut t: Vec<f64> = Vec::new();
        let mut val: Vec<f64> = Vec::new();
        for (a, b) in pts {
            if t.last() == Some(&a) {
                if let Some(last) = val.last_mut() {
                    *last = b;
                }
            } else {
                t.push(a);
                val.push(b);
            }
        }
        let m = slopes(&t, &val);
        Ok(Profile { t, v: val, m })
    }

    /// The value of the curve at `x`.
    pub fn at(&self, x: f64) -> f64 {
        let n = self.t.len();
        if n == 1 || x <= self.t[0] {
            return self.v[0];
        }
        if x >= self.t[n - 1] {
            return self.v[n - 1];
        }
        let i = self.t.partition_point(|&t| t <= x) - 1;
        let h = self.t[i + 1] - self.t[i];
        let s = (x - self.t[i]) / h;
        let (s2, s3) = (s * s, s * s * s);
        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
        let h10 = s3 - 2.0 * s2 + s;
        let h01 = -2.0 * s3 + 3.0 * s2;
        let h11 = s3 - s2;
        h00 * self.v[i] + h10 * h * self.m[i] + h01 * self.v[i + 1] + h11 * h * self.m[i + 1]
    }
}

/// The slopes at the points for a monotone cubic.
fn slopes(t: &[f64], v: &[f64]) -> Vec<f64> {
    let n = t.len();
    if n < 2 {
        return vec![0.0; n];
    }
    let d: Vec<f64> = (0..n - 1).map(|i| (v[i + 1] - v[i]) / (t[i + 1] - t[i])).collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { (d[i - 1] + d[i]) / 2.0 };
    }
    for i in 0..n - 1 {
        if d[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        let a = m[i] / d[i];
        let b = m[i + 1] / d[i];
        let r = a * a + b * b;
        if r > 9.0 {
            let k = 3.0 / r.sqrt();
            m[i] = k * a * d[i];
            m[i + 1] = k * b * d[i];
        }
    }
    m
}

/// The text of a profile for a field: `0: 1.35, 0.5: 1.15, 1: 1`. An expression stays as its text.
pub fn to_text(v: &Value) -> String {
    let cell = |c: &Value| match c {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    (v.as_array().into_iter().flatten())
        .filter_map(|p| p.as_array().filter(|a| a.len() == 2))
        .map(|a| format!("{}: {}", cell(&a[0]), cell(&a[1])))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reads the text of [`to_text`]. A cell that is not a number stays as an expression text.
pub fn from_text(text: &str) -> Result<Value, String> {
    let mut out = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = part
            .split_once(':')
            .ok_or_else(|| format!("`{part}` is not `t: value`"))?;
        let cell = |c: &str| -> Value {
            let c = c.trim();
            match c.parse::<f64>() {
                Ok(x) if x.is_finite() => json!(x),
                _ => json!(c),
            }
        };
        out.push(json!([cell(a), cell(b)]));
    }
    if out.is_empty() {
        return Err("a profile needs one point or more".into());
    }
    Ok(Value::Array(out))
}
