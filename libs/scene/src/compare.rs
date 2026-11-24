//! Compares the parts of two scenes of one object (O35). One `.scad` file
//! with a mode value can show two forms, for example a bench and a bed. The
//! two forms must use the same material, so CoCAD warns when their parts
//! are different.

use std::fmt;

/// A part key that has a different quantity in the two scenes.
#[derive(Debug, Clone, PartialEq)]
pub struct PartDiff {
    /// The key of the part, for example its kind and size.
    pub key: String,
    /// The quantity in the first scene. 0 when it is not there.
    pub a: f64,
    /// The quantity in the second scene. 0 when it is not there.
    pub b: f64,
}

impl fmt::Display for PartDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} and {}", self.key, self.a, self.b)
    }
}

fn totals(parts: &[(String, f64)]) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for (k, q) in parts {
        match out.iter_mut().find(|(o, _)| o == k) {
            Some((_, t)) => *t += q,
            None => out.push((k.clone(), *q)),
        }
    }
    out
}

/// The parts with a different quantity, sorted by key. The same key can
/// occur more than one time in a list: its quantities are added. Two
/// quantities that differ by 1e-9 or less are the same. An empty result
/// means that the scenes use the same parts.
pub fn compare_parts(a: &[(String, f64)], b: &[(String, f64)]) -> Vec<PartDiff> {
    let ta = totals(a);
    let tb = totals(b);
    let mut keys: Vec<&String> = ta.iter().chain(&tb).map(|(k, _)| k).collect();
    keys.sort();
    keys.dedup();
    let get =
        |t: &[(String, f64)], k: &str| t.iter().find(|(o, _)| o == k).map_or(0.0, |(_, q)| *q);
    keys.into_iter()
        .map(|k| PartDiff {
            key: k.clone(),
            a: get(&ta, k),
            b: get(&tb, k),
        })
        .filter(|d| (d.a - d.b).abs() > 1e-9)
        .collect()
}

/// The text of the warning for the differences between the scenes `a` and
/// `b`. `None` when there are no differences.
pub fn warning(scene_a: &str, scene_b: &str, diffs: &[PartDiff]) -> Option<String> {
    if diffs.is_empty() {
        return None;
    }
    let list: Vec<String> = diffs.iter().map(|d| d.to_string()).collect();
    Some(format!(
        "the scenes `{scene_a}` and `{scene_b}` use different parts ({}): {}",
        diffs.len(),
        list.join("; ")
    ))
}
