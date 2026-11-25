//! How the plugin reads its marks. All mark kinds and keys of the data are here, in one place.

use cgeocad_plugin_api::Fact;
use serde_json::Value;

/// The mark kind of one angle (`cgeocad_slotted_angle`).
pub const ANGLE: &str = "slotted-angle/angle";

/// The mark kind of a box that must pass under or between the frames (`cgeocad_slotted_angle_clearance`).
pub const CLEARANCE: &str = "slotted-angle/clearance";

/// The key of the length of an angle in units. The library writes `units` and `length` (mm, cut to cut).
pub const UNITS_KEYS: [&str; 1] = ["units"];

/// The key of the cut length of an angle in mm.
pub const LENGTH_KEY: &str = "length";

/// The profile values that the library reads with `cgeocad_setting("slotted-angle", key, default)`. They have
/// the names of the fields of [`crate::Profile`]. The host gives the chosen profile with these keys in
/// `$cgeocad_settings`. An angle mark has no profile key: all angles of a model have the profile of the settings.
pub const PROFILE_SETTINGS: [&str; 9] = [
    "flange",
    "thickness",
    "hole_line",
    "step",
    "pattern",
    "round",
    "along",
    "across",
    "share",
];

/// One angle, read from a fact of the kind [`ANGLE`].
#[derive(Clone, Debug, PartialEq)]
pub struct Angle {
    /// The fact id.
    pub id: u32,
    /// The length in units.
    pub units: u32,
    /// 16 values in column order: the frame of the angle in the model.
    pub matrix: [f64; 16],
    /// `true` when a boolean of the user cuts the angle.
    pub cut: bool,
    /// The object of the project.
    pub object: String,
}

/// The identity matrix.
pub const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Reads a whole number from a JSON number or a text. Gives `None` for other values and for numbers that are not
/// whole.
fn whole(v: &Value) -> Option<u32> {
    let x = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().trim_end_matches('u').trim().parse::<f64>().ok()?,
        _ => return None,
    };
    (x >= 0.0 && x.fract().abs() < 1e-9 && x <= u32::MAX as f64).then_some(x as u32)
}

/// The units of the data of a mark, from the first key of [`UNITS_KEYS`] that has a whole number.
pub fn units_of(data: &Value) -> Option<u32> {
    UNITS_KEYS.iter().find_map(|k| data.get(*k).and_then(whole))
}

/// The angle of a fact. Gives `None` when the fact is not an angle. Gives `Err` with the fact id when the fact is
/// an angle without units, or with 0 units.
pub fn angle_of(fact: &Fact) -> Option<Result<Angle, u32>> {
    if fact.kind != ANGLE {
        return None;
    }
    let Some(units) = units_of(&fact.data).filter(|&n| n > 0) else {
        return Some(Err(fact.id));
    };
    let mut matrix = IDENTITY;
    if fact.matrix.len() == 16 {
        for (m, &v) in matrix.iter_mut().zip(&fact.matrix) {
            *m = v as f64;
        }
    }
    Some(Ok(Angle {
        id: fact.id,
        units,
        matrix,
        cut: fact.cut,
        object: fact.object.clone(),
    }))
}

/// The angles of the facts and the ids of the angle facts without units.
pub fn angles(facts: &[Fact]) -> (Vec<Angle>, Vec<u32>) {
    let mut good = Vec::new();
    let mut bad = Vec::new();
    for f in facts {
        match angle_of(f) {
            Some(Ok(a)) => good.push(a),
            Some(Err(id)) => bad.push(id),
            None => {}
        }
    }
    (good, bad)
}

/// The demand of angles as `(units, quantity)` with the fact ids of each units value, longest first.
pub fn demand(angles: &[Angle]) -> Vec<(u32, Vec<u32>)> {
    let mut out: Vec<(u32, Vec<u32>)> = Vec::new();
    for a in angles {
        match out.iter_mut().find(|(n, _)| *n == a.units) {
            Some(e) => e.1.push(a.id),
            None => out.push((a.units, vec![a.id])),
        }
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out
}
