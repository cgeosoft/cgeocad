//! The operations of a step. Each one moves the points of the region by their weight.
//!
//! The frame of an operation is the bounds of the points of the region before it. A profile or an angle goes
//! from the bottom (`t = 0`) to the top (`t = 1`) of the region along the axis of the operation.
//!
//! | Op | Values | What it does |
//! |---|---|---|
//! | `smooth` | `times` (3), `amount` (0.5) | Rounds edges and corners (Taubin smoothing: keeps the size) |
//! | `inflate` | `amount` mm (`rsize / 20`) | Moves the surface out along its normals (in for a negative amount) |
//! | `cast` | `shape` (`sphere`, `dome`, `cylinder`), `amount` (1), `axis` (`z`), `fit` (`inside`) | Moves the region to the round shape that fits in its box (`inside`) or that goes through the corners of the box (`outside`) |
//! | `flare` | `profile` `[[t, scale], ...]`, `axis` | Scales across the axis by the profile of the height |
//! | `lift` | `profile` `[[r, mm], ...]`, `axis` | Moves along the axis by the profile of the distance from the axis (0 at the axis, 1 at the edge) |
//! | `twist` | `angle` degrees (90), `axis` | Turns each height by its part of the angle |
//! | `bend` | `angle` degrees (45), `axis` (`z`), `toward` (`x`) | Bends the region along the axis into an arc |
//! | `noise` | `amount` mm (`rsize / 60`), `size` mm (`rsize / 10`), `seed` (1), `octaves` (3) | A rough surface |
//! | `move` | `by` `[x, y, z]` mm | Moves the region |
//! | `scale` | `by` number or `[x, y, z]` | Scales the region about its middle |

use crate::expr::{Vars, num, num_or};
use crate::math::{V3, add, len, lerp, mul, radians, sin_cos, sub};
use crate::mesh::{Bounds, Work};
use crate::noise::Noise;
use crate::profile::Profile;
use serde_json::Value;

/// The names of the operations.
pub const NAMES: [&str; 10] = [
    "smooth", "inflate", "cast", "flare", "lift", "twist", "bend", "noise", "move", "scale",
];

/// The title of an operation for the user.
pub fn title(op: &str) -> &'static str {
    match op {
        "smooth" => "Smooth",
        "inflate" => "Inflate",
        "cast" => "Round shape",
        "flare" => "Flare",
        "lift" => "Lift",
        "twist" => "Twist",
        "bend" => "Bend",
        "noise" => "Rough surface",
        "move" => "Move",
        "scale" => "Scale",
        _ => "Unknown",
    }
}

/// What an operation gets besides the mesh.
pub struct Ctx<'a> {
    /// The weight of each point.
    pub w: &'a [f64],
    /// The points of the region (also those with the weight 0).
    pub points: &'a [u32],
    /// The names for the expressions.
    pub vars: &'a Vars,
}

/// An axis with its direction, and the two other axes.
#[derive(Clone, Copy)]
struct Axis {
    k: usize,
    a: usize,
    b: usize,
    sign: f64,
}

fn axis(v: Option<&Value>, default: &str) -> Result<Axis, String> {
    let text = v.and_then(Value::as_str).unwrap_or(default).trim();
    let (sign, name) = match text.strip_prefix('-') {
        Some(n) => (-1.0, n),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let k = match name {
        "x" | "X" => 0,
        "y" | "Y" => 1,
        "z" | "Z" => 2,
        _ => return Err(format!("the axis `{text}` is not x, y or z")),
    };
    Ok(Axis {
        k,
        a: (k + 1) % 3,
        b: (k + 2) % 3,
        sign,
    })
}

impl Axis {
    /// The place of `q` along the axis in the bounds, from 0 to 1 in the direction of the axis.
    fn t(&self, b: &Bounds, q: V3) -> f64 {
        let size = b.max[self.k] - b.min[self.k];
        if size <= 0.0 {
            return 0.0;
        }
        let t = (q[self.k] - b.min[self.k]) / size;
        if self.sign < 0.0 { 1.0 - t } else { t }
    }
}

/// Runs one operation.
pub fn apply(op: &Value, work: &mut Work, ctx: &Ctx) -> Result<(), String> {
    let name = op.get("op").and_then(Value::as_str).unwrap_or("");
    let Some(frame) = Bounds::of(ctx.points.iter().map(|&v| work.p[v as usize])) else {
        return Ok(());
    };
    let rsize = frame.largest();
    let vars = ctx.vars;
    let get = |key: &str| op.get(key);
    let moving: Vec<usize> = (ctx.points.iter())
        .map(|&v| v as usize)
        .filter(|&v| ctx.w[v] > 0.0)
        .collect();
    match name {
        "smooth" => {
            let times = num_or(get("times"), 3.0, vars)?.clamp(0.0, 200.0) as usize;
            let lambda = num_or(get("amount"), 0.5, vars)?.clamp(0.0, 1.0);
            let nb = work.neighbors();
            for _ in 0..times {
                for k in [lambda, -1.06 * lambda] {
                    let moves: Vec<(usize, V3)> = (moving.iter())
                        .map(|&v| {
                            let list = nb.of(v);
                            if list.is_empty() {
                                return (v, work.p[v]);
                            }
                            let mut s = [0.0; 3];
                            for &u in list {
                                s = add(s, work.p[u as usize]);
                            }
                            let avg = mul(s, 1.0 / list.len() as f64);
                            (v, add(work.p[v], mul(sub(avg, work.p[v]), k * ctx.w[v])))
                        })
                        .collect();
                    for (v, q) in moves {
                        work.p[v] = q;
                    }
                }
            }
        }
        "inflate" => {
            let amount = num_or(get("amount"), rsize / 20.0, vars)?;
            for _ in 0..4 {
                let n = work.normals();
                for &v in &moving {
                    work.p[v] = add(work.p[v], mul(n[v], amount / 4.0 * ctx.w[v]));
                }
            }
        }
        "cast" => {
            let amount = num_or(get("amount"), 1.0, vars)?;
            let shape = get("shape").and_then(Value::as_str).unwrap_or("sphere");
            let ax = axis(get("axis"), "z")?;
            let mut c = frame.center();
            let mut h = mul(frame.size(), 0.5);
            let round: Vec<usize> = match shape {
                "sphere" => vec![0, 1, 2],
                "cylinder" => vec![ax.a, ax.b],
                "dome" => {
                    // The base of the dome is the face of the box at the start of the axis.
                    c[ax.k] = if ax.sign > 0.0 { frame.min[ax.k] } else { frame.max[ax.k] };
                    h[ax.k] = frame.size()[ax.k];
                    vec![0, 1, 2]
                }
                other => return Err(format!("the shape `{other}` is not sphere, dome or cylinder")),
            };
            // `outside`: the round shape that fits in the box, made larger across the axis so that it goes
            // through the corners of the box. No corner moves in.
            let mut grow = [1.0; 3];
            match get("fit").and_then(Value::as_str).unwrap_or("inside") {
                "inside" => {}
                "outside" => {
                    let across: Vec<usize> = if shape == "dome" { vec![ax.a, ax.b] } else { round.clone() };
                    let k = (across.len() as f64).sqrt();
                    for &i in &across {
                        grow[i] = k;
                    }
                }
                other => return Err(format!("the fit `{other}` is not inside or outside")),
            }
            for &v in &moving {
                let q = work.p[v];
                let mut u = [0.0; 3];
                for &k in &round {
                    if h[k] > 0.0 {
                        u[k] = (q[k] - c[k]) / h[k];
                    }
                }
                if shape == "dome" {
                    u[ax.k] = (u[ax.k] * ax.sign).max(0.0) * ax.sign;
                }
                let l2 = len(u);
                if l2 <= 0.0 {
                    continue;
                }
                let linf = u.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
                let mut target = q;
                for &k in &round {
                    target[k] = c[k] + h[k] * u[k] * (linf / l2) * grow[k];
                }
                work.p[v] = lerp(q, target, amount * ctx.w[v]);
            }
        }
        "flare" => {
            let ax = axis(get("axis"), "z")?;
            let profile = Profile::read(get("profile").ok_or("flare needs a profile")?, vars)?;
            let c = frame.center();
            for &v in &moving {
                let q = work.p[v];
                let s = 1.0 + (profile.at(ax.t(&frame, q)) - 1.0) * ctx.w[v];
                let mut out = q;
                out[ax.a] = c[ax.a] + (q[ax.a] - c[ax.a]) * s;
                out[ax.b] = c[ax.b] + (q[ax.b] - c[ax.b]) * s;
                work.p[v] = out;
            }
        }
        "lift" => {
            let ax = axis(get("axis"), "z")?;
            let profile = Profile::read(get("profile").ok_or("lift needs a profile")?, vars)?;
            let c = frame.center();
            let r = |q: V3| {
                let (x, y) = (q[ax.a] - c[ax.a], q[ax.b] - c[ax.b]);
                (x * x + y * y).sqrt()
            };
            let rmax = (ctx.points.iter())
                .map(|&v| r(work.p[v as usize]))
                .fold(0.0_f64, f64::max);
            if rmax > 0.0 {
                for &v in &moving {
                    let q = work.p[v];
                    work.p[v][ax.k] = q[ax.k] + ax.sign * profile.at(r(q) / rmax) * ctx.w[v];
                }
            }
        }
        "twist" => {
            let ax = axis(get("axis"), "z")?;
            let angle = radians(num_or(get("angle"), 90.0, vars)?);
            let c = frame.center();
            for &v in &moving {
                let q = work.p[v];
                let (s, co) = sin_cos(angle * ax.t(&frame, q) * ax.sign * ctx.w[v]);
                let (x, y) = (q[ax.a] - c[ax.a], q[ax.b] - c[ax.b]);
                work.p[v][ax.a] = c[ax.a] + x * co - y * s;
                work.p[v][ax.b] = c[ax.b] + x * s + y * co;
            }
        }
        "bend" => {
            let ax = axis(get("axis"), "z")?;
            let to = axis(get("toward"), "x")?;
            if to.k == ax.k {
                return Err("bend needs a `toward` axis that is not its axis".into());
            }
            let angle = radians(num_or(get("angle"), 45.0, vars)?) * to.sign;
            let length = frame.size()[ax.k];
            if angle.abs() < 1e-9 || length <= 0.0 {
                return Ok(());
            }
            let radius = length / angle;
            let c = frame.center();
            for &v in &moving {
                let q = work.p[v];
                let s = ax.t(&frame, q) * length;
                let d = q[to.k] - c[to.k];
                let (sn, cs) = sin_cos(s / radius);
                let mut out = q;
                out[to.k] = c[to.k] + radius - (radius - d) * cs;
                let start = if ax.sign > 0.0 { frame.min[ax.k] } else { frame.max[ax.k] };
                out[ax.k] = start + ax.sign * (radius - d) * sn;
                work.p[v] = lerp(q, out, ctx.w[v]);
            }
        }
        "noise" => {
            let amount = num_or(get("amount"), rsize / 60.0, vars)?;
            let size = num_or(get("size"), rsize / 10.0, vars)?;
            if size <= 0.0 {
                return Err("the size of noise must be more than 0".into());
            }
            let seed = num_or(get("seed"), 1.0, vars)?;
            let octaves = num_or(get("octaves"), 3.0, vars)?.clamp(1.0, 8.0) as u32;
            let noise = Noise::new(seed as i64 as u64);
            let n = work.normals();
            for &v in &moving {
                let q = work.p[v];
                let h = noise.octaves(mul(q, 1.0 / size), octaves);
                work.p[v] = add(q, mul(n[v], amount * h * ctx.w[v]));
            }
        }
        "move" => {
            let by = triple(get("by").ok_or("move needs `by: [x, y, z]`")?, vars)?;
            for &v in &moving {
                work.p[v] = add(work.p[v], mul(by, ctx.w[v]));
            }
        }
        "scale" => {
            let by = triple(get("by").ok_or("scale needs `by`")?, vars)?;
            let c = frame.center();
            for &v in &moving {
                let q = work.p[v];
                let mut out = q;
                for k in 0..3 {
                    out[k] = c[k] + (q[k] - c[k]) * (1.0 + (by[k] - 1.0) * ctx.w[v]);
                }
                work.p[v] = out;
            }
        }
        "" => return Err("an operation needs `op`".into()),
        other => {
            return Err(format!(
                "the operation `{other}` is not known. Use one of: {}",
                NAMES.join(", ")
            ));
        }
    }
    Ok(())
}

/// Three numbers from `[x, y, z]`, or one number for all three.
fn triple(v: &Value, vars: &Vars) -> Result<V3, String> {
    match v.as_array() {
        Some(a) if a.len() == 3 => Ok([num(&a[0], vars)?, num(&a[1], vars)?, num(&a[2], vars)?]),
        Some(_) => Err("give three values [x, y, z]".into()),
        None => {
            let x = num(v, vars)?;
            Ok([x, x, x])
        }
    }
}
