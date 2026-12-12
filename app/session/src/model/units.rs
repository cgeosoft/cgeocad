//! The values of the units.
//!
//! - `cgeocad_unit(id, fields)` in the model says what can change.
//! - The values are in `units` of the data of the model. They go to OpenSCAD as
//!   `$cgeocad_values`. The `.scad` file keeps its defaults and never changes.
//! - A value for a unit that no longer exists stays in the file and gives a
//!   note. A value of a wrong type or out of the limits is not used and
//!   gives a note.
//! - `settings` of the data go to OpenSCAD as `$cgeocad_settings`.

use anyhow::{Result, bail};
use cgeocad_model_tree::{FieldType, Finding, Level, Unit, Value, settings_define, values_define};
use cgeocad_params::definition::Definition;
use cgeocad_store::DefPlace;
use serde_json::{Value as Json, json};

/// A value from the data of the model as a value for OpenSCAD.
pub fn scad_value(v: &Json) -> Option<Value> {
    match v {
        Json::Number(n) => n.as_f64().map(Value::Number),
        Json::Bool(b) => Some(Value::Bool(*b)),
        Json::String(s) => Some(Value::Text(s.clone())),
        _ => None,
    }
}

/// Checks a value against the type of a field. Gives the value for OpenSCAD,
/// or the reason why it is not used.
pub fn check_value(kind: &FieldType, v: &Json) -> Result<Value, String> {
    match kind {
        FieldType::Range { min, max, .. } => {
            let n = match v {
                Json::Number(n) => n.as_f64(),
                Json::String(s) => s.trim().parse::<f64>().ok(),
                _ => None,
            }
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("{v} is not a number"))?;
            let eps = 1e-9 * (1.0 + min.abs().max(max.abs()));
            if n < min - eps || n > max + eps {
                return Err(format!("{n} is out of the limits {min} to {max}"));
            }
            Ok(Value::Number(n))
        }
        FieldType::Choice(list) => {
            let t = match v {
                Json::String(s) => s.clone(),
                Json::Number(_) | Json::Bool(_) => v.to_string(),
                _ => return Err(format!("{v} is not one of {}", list.join(", "))),
            };
            if !list.contains(&t) {
                return Err(format!("{t:?} is not one of {}", list.join(", ")));
            }
            // A choice of numbers stays a number, so that the model can
            // compare it with a number.
            Ok(match v {
                Json::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
                _ => Value::Text(t),
            })
        }
        FieldType::Bool => match v {
            Json::Bool(b) => Ok(Value::Bool(*b)),
            _ => Err(format!("{v} is not true or false")),
        },
        FieldType::Text => match v {
            Json::String(s) => Ok(Value::Text(s.clone())),
            _ => Err(format!("{v} is not a text")),
        },
        FieldType::Other(_) => scad_value(v).ok_or_else(|| format!("{v} is not a value")),
    }
}

/// The values of `def` for OpenSCAD, and the notes about the values that
/// are not used. With `units` (the units that the tree of the model has),
/// each value is checked. Without them, all values go to OpenSCAD.
pub fn values(
    def: &Definition,
    units: Option<&[Unit]>,
) -> (Vec<(String, String, Value)>, Vec<Finding>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let note = |code: &str, text: String| Finding {
        level: Level::Note,
        code: code.to_string(),
        text,
        facts: Vec::new(),
    };
    for u in &def.units {
        let found = units.map(|list| list.iter().find(|x| x.id == u.id));
        if let Some(None) = found {
            notes.push(note(
                "unit-gone",
                format!(
                    "The model has no unit \"{}\". Its values stay in the data of the model, but they have no effect",
                    u.id
                ),
            ));
            continue;
        }
        for (key, v) in &u.values {
            let checked = match found.flatten() {
                None => scad_value(v).ok_or_else(|| format!("{v} is not a value")),
                Some(unit) => match unit.fields.iter().find(|f| f.key == *key) {
                    None => Err(format!("the unit has no field \"{key}\"")),
                    Some(f) => check_value(&f.field_type(), v),
                },
            };
            match checked {
                Ok(value) => out.push((u.id.clone(), key.clone(), value)),
                Err(e) => {
                    let mut n = note(
                        "unit-value",
                        format!("The value {key} of the unit \"{}\" is not used: {e}", u.id),
                    );
                    if let Some(unit) = found.flatten() {
                        n.facts.push(unit.fact);
                    }
                    notes.push(n);
                }
            }
        }
    }
    (out, notes)
}

/// The `-D` arguments of the units and the settings of `def`. Empty when
/// the data has no unit values and no settings, so that a model without
/// them runs with the same arguments as in version 0.8.
pub fn defines(def: &Definition, units: Option<&[Unit]>) -> (Vec<String>, Vec<Finding>) {
    let (vals, notes) = values(def, units);
    let mut out = Vec::new();
    if !def.units.is_empty() {
        let e: Vec<(&str, &str, Value)> = (vals.iter())
            .map(|(a, b, v)| (a.as_str(), b.as_str(), v.clone()))
            .collect();
        out.push(values_define(&e));
    }
    let settings: Vec<(&str, &str, Value)> = (def.settings.iter())
        .flat_map(|s| {
            (s.values.iter())
                .filter_map(move |(k, v)| Some((s.id.as_str(), k.as_str(), scad_value(v)?)))
        })
        .collect();
    if !settings.is_empty() {
        out.push(settings_define(&settings));
    }
    (out, notes)
}

/// A value for the data of the model from the text of a field: a number for a range,
/// a bool for `bool`, else the text. A choice of numbers keeps a number.
pub fn json_value(kind: &FieldType, text: &str) -> Json {
    let t = text.trim();
    match kind {
        FieldType::Range { .. } => t
            .parse::<f64>()
            .ok()
            .map(|n| {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    json!(n as i64)
                } else {
                    json!(n)
                }
            })
            .unwrap_or_else(|| json!(t)),
        FieldType::Bool => json!(t == "true"),
        FieldType::Choice(_) | FieldType::Other(_) => match t.parse::<i64>() {
            Ok(n) if n.to_string() == t => json!(n),
            _ => json!(t),
        },
        FieldType::Text => json!(text),
    }
}

/// Sets a value of a unit in the data of the model at `place` and writes
/// only its `units` block again. `units` are the units of the model: the
/// value is checked against its field. `None` as value removes the key, so
/// that the model takes its default. Gives the new definition.
pub fn set_unit(
    place: &DefPlace,
    units: &[Unit],
    id: &str,
    key: &str,
    value: Option<Json>,
) -> Result<Definition> {
    let Some(unit) = units.iter().find(|u| u.id == id) else {
        bail!("the model has no unit \"{id}\"");
    };
    let Some(field) = unit.fields.iter().find(|f| f.key == key) else {
        bail!("the unit \"{id}\" has no field \"{key}\"");
    };
    if let Some(v) = &value
        && let Err(e) = check_value(&field.field_type(), v)
    {
        bail!("{key}: {e}");
    }
    let mut def = cgeocad_store::definition::load(place)?;
    def.set_unit_value(id, key, value);
    cgeocad_store::definition::write_units(place, &def)?;
    Ok(def)
}
