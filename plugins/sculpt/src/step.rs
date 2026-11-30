//! One step: its region, its detail and its operations, run on the mesh of the object.
//!
//! ```yaml
//! - plugin: sculpt
//!   name: Mushroom roof
//!   on: { part: Roof, soft: "rsize / 8" }
//!   detail: "rsize / 40"
//!   ops:
//!     - { op: cast, shape: dome }
//!     - { op: flare, profile: [[0, 1.35], [0.5, 1.15], [1, 1]] }
//! ```
//!
//! | Key | Value |
//! |---|---|
//! | `on.part` | A part name or a list of part names (`cgeocad_part`, sheets, the parts of plugins). Default: all |
//! | `on.box` | `{ x: [min, max], y: [...], z: [...] }`. Each limit is a number, an expression or `null` |
//! | `on.soft` | The blend at the border of the region in mm. Default `rsize / 8` |
//! | `on.pin` | `false` lets the border move too. Default `true` |
//! | `detail` | The longest edge in the region in mm. Default `rsize / 48`. `0`: no new triangles |
//! | `ops` | The operations in their order (see [`crate::ops`]) |
//!
//! The names of the expressions: the parameters of the object, the bounds of the object before the step (`xmin`,
//! `xmax`, `ymin`, `ymax`, `zmin`, `zmax`), the bounds of the region (`rxmin` to `rzmax`, the sizes `rx`, `ry`,
//! `rz` and the largest size `rsize`).

use crate::expr::{Vars, num, num_or};
use crate::mesh::{Bounds, Refined, Work};
use crate::ops::{Ctx, apply, title};
use crate::region::{Limits, Part, on_parts, weights};
use serde_json::Value;

/// Gives the meshes of the parts with the names, in the frame of the object.
pub type PartsFn<'a> = dyn FnMut(&[String]) -> Result<Vec<Part>, String> + 'a;

/// What a step did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    /// The triangles of the region after the refinement.
    pub triangles: usize,
    /// The points that moved (weight above 0).
    pub points: usize,
    /// What the refinement did.
    pub refined: Refined,
}

/// The part names of the region of a step: one text or a list of texts.
pub fn part_names(step: &Value) -> Vec<String> {
    match step.get("on").and_then(|o| o.get("part")) {
        Some(Value::String(s)) if !s.trim().is_empty() => vec![s.trim().to_string()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// The text of the region of a step for the user, for example `Part Roof` or `Box`.
pub fn where_text(step: &Value) -> String {
    let parts = part_names(step);
    let has_box = step.get("on").and_then(|o| o.get("box")).is_some_and(Value::is_object);
    match (parts.is_empty(), has_box) {
        (true, false) => "All".into(),
        (true, true) => "Box".into(),
        (false, b) => {
            let mut t = parts.join(", ");
            if b {
                t += " in a box";
            }
            t
        }
    }
}

/// The text of the operations of a step, for example `Round shape, Flare, Smooth`.
pub fn ops_text(step: &Value) -> String {
    let list: Vec<&str> = (step.get("ops").and_then(Value::as_array).into_iter().flatten())
        .map(|o| title(o.get("op").and_then(Value::as_str).unwrap_or("")))
        .collect();
    if list.is_empty() { "No operations".into() } else { list.join(", ") }
}

fn limits(on: &Value, vars: &Vars) -> Result<Option<Limits>, String> {
    let Some(b) = on.get("box") else { return Ok(None) };
    let Some(b) = b.as_object() else {
        return Err("`box` must be { x: [min, max], y: [...], z: [...] }".into());
    };
    let mut l = Limits::default();
    for (k, name) in ["x", "y", "z"].iter().enumerate() {
        let Some(v) = b.get(*name) else { continue };
        let pair = v
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or_else(|| format!("`box.{name}` must be [min, max]"))?;
        let one = |v: &Value| -> Result<Option<f64>, String> {
            if v.is_null() { Ok(None) } else { num(v, vars).map(Some) }
        };
        l.axes[k] = (one(&pair[0])?, one(&pair[1])?);
    }
    Ok(Some(l))
}

/// Adds the bounds with the names `<p>xmin` to `<p>zmax` and the sizes.
fn add_bounds(vars: &mut Vars, p: &str, b: &Bounds) {
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        vars.insert(format!("{p}{axis}min"), b.min[k]);
        vars.insert(format!("{p}{axis}max"), b.max[k]);
        if !p.is_empty() {
            vars.insert(format!("{p}{axis}"), b.max[k] - b.min[k]);
        }
    }
    if !p.is_empty() {
        vars.insert(format!("{p}size"), b.largest());
    }
}

/// Runs one step on `work`. `parts` gives the meshes of the named parts in the frame of the object. On an error
/// the mesh stays as it was.
pub fn run(
    step: &Value,
    work: &mut Work,
    parts: &mut PartsFn<'_>,
    base: &Vars,
    max_triangles: usize,
) -> Result<Outcome, String> {
    let null = Value::Null;
    let on = step.get("on").unwrap_or(&null);
    if !(on.is_null() || on.is_object()) {
        return Err("`on` must be { part, box, soft }".into());
    }
    let ops = match step.get("ops") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(a)) => a.as_slice(),
        Some(_) => return Err("`ops` must be a list of operations".into()),
    };
    let mut vars = base.clone();
    if let Some(b) = Bounds::of(work.p.iter().copied()) {
        add_bounds(&mut vars, "", &b);
    }
    let names = part_names(step);
    let mut region = if names.is_empty() {
        vec![true; work.t.len()]
    } else {
        on_parts(work, &parts(&names)?)
    };
    let limits = limits(on, &vars)?;
    if let Some(l) = &limits {
        for (i, flag) in region.iter_mut().enumerate() {
            *flag = *flag && l.touches(work.corners(i));
        }
    }
    let points_of = |w: &Work, region: &[bool]| {
        let mut list: Vec<u32> = (w.t.iter().zip(region))
            .filter(|(_, r)| **r)
            .flat_map(|(t, _)| *t)
            .collect();
        list.sort_unstable();
        list.dedup();
        list
    };
    let first = points_of(work, &region);
    let Some(mut rb) = Bounds::of(first.iter().map(|&v| work.p[v as usize])) else {
        return Ok(Outcome::default());
    };
    if let Some(l) = &limits {
        rb = l.clip(rb);
    }
    add_bounds(&mut vars, "r", &rb);
    let rsize = rb.largest();
    let detail = num_or(step.get("detail"), rsize / 48.0, &vars)?;
    let soft = num_or(on.get("soft"), rsize / 8.0, &vars)?.max(0.0);
    let pin = on.get("pin").and_then(Value::as_bool).unwrap_or(true);
    let before = work.clone();
    let refined = work.refine(&mut region, detail, max_triangles);
    if let Some(l) = &limits {
        for (i, flag) in region.iter_mut().enumerate() {
            *flag = *flag && l.holds(work.centroid(i));
        }
    }
    let points = points_of(work, &region);
    let w = weights(work, &region, soft, pin);
    let ctx = Ctx {
        w: &w,
        points: &points,
        vars: &vars,
    };
    for (k, op) in ops.iter().enumerate() {
        if let Err(e) = apply(op, work, &ctx) {
            *work = before;
            let name = op.get("op").and_then(Value::as_str).unwrap_or("?");
            return Err(format!("operation {} ({name}): {e}", k + 1));
        }
    }
    Ok(Outcome {
        triangles: region.iter().filter(|r| **r).count(),
        points: w.iter().filter(|x| **x > 0.0).count(),
        refined,
    })
}
