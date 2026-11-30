//! The events of the Sculpt tab. A change of the steps puts the new list into the state key `set_steps`: the
//! host gives it to the app, which writes it into the object and builds the object again.

use crate::panel::{TAB, root, selected, steps};
use crate::presets;
use crate::profile::from_text;
use cgeocad_plugin_api::{Event, EventKind, Failure, Panel};
use serde_json::{Map, Value, json};

/// The answer of `panel`.
pub fn panel(id: &str, state: &Value) -> Result<Value, Failure> {
    need_tab(id)?;
    Ok(answer(state.clone()))
}

fn need_tab(id: &str) -> Result<(), Failure> {
    if id == TAB {
        Ok(())
    } else {
        Err(Failure::new("unknown-panel", format!("This plugin has no panel `{id}`.")))
    }
}

fn answer(state: Value) -> Value {
    let root = root(&state);
    Panel { state, root }.to_value()
}

/// A number, or a text that is an expression.
fn number_or_text(v: &Value) -> Value {
    match v {
        Value::String(s) => match s.trim().parse::<f64>() {
            Ok(x) if x.is_finite() => json!(x),
            _ => json!(s.trim()),
        },
        other => other.clone(),
    }
}

/// `x, y, z` or one value.
fn by_value(v: &Value) -> Value {
    let Some(t) = v.as_str() else { return v.clone() };
    let cells: Vec<Value> = t.split(',').map(|c| number_or_text(&json!(c))).collect();
    if cells.len() == 1 { cells[0].clone() } else { Value::Array(cells) }
}

fn object(v: &mut Value) -> &mut Map<String, Value> {
    if !v.is_object() {
        *v = Value::Object(Map::new());
    }
    match v.as_object_mut() {
        Some(m) => m,
        None => unreachable!("the value is an object"),
    }
}

/// Changes one value of a step. Gives `false` for an unknown id.
fn set_value(step: &mut Value, id: &str, value: &Value) -> Result<bool, String> {
    let s = object(step);
    match id {
        "on" => {
            if value.as_bool() == Some(false) {
                s.insert("off".into(), json!(true));
            } else {
                s.remove("off");
            }
        }
        "name" => {
            s.insert("name".into(), json!(value.as_str().unwrap_or("").trim()));
        }
        "part" | "soft" => {
            let on = object(s.entry("on").or_insert_with(|| json!({})));
            let v = if id == "soft" { number_or_text(value) } else { value.clone() };
            if v.as_str() == Some("") {
                on.remove(id);
            } else {
                on.insert(id.into(), v);
            }
        }
        "detail" => {
            s.insert("detail".into(), number_or_text(value));
        }
        _ => {
            let Some(rest) = id.strip_prefix("op.") else { return Ok(false) };
            let Some((k, key)) = rest.split_once('.') else { return Ok(false) };
            let Ok(k) = k.parse::<usize>() else { return Ok(false) };
            let Some(op) = s.get_mut("ops").and_then(Value::as_array_mut).and_then(|l| l.get_mut(k)) else {
                return Ok(false);
            };
            let v = match key {
                "profile" => from_text(value.as_str().unwrap_or(""))?,
                "by" => by_value(value),
                "shape" | "axis" | "toward" => value.clone(),
                _ => number_or_text(value),
            };
            object(op).insert(key.into(), v);
        }
    }
    Ok(true)
}

/// The steps without the key `index` of the host.
fn clean(list: &[Value]) -> Vec<Value> {
    list.iter()
        .map(|s| {
            let mut o = s.as_object().cloned().unwrap_or_default();
            o.remove("index");
            Value::Object(o)
        })
        .collect()
}

fn put(state: &mut Value, list: Vec<Value>, sel: Option<usize>) {
    let s = object(state);
    s.insert("set_steps".into(), json!(clean(&list)));
    s.insert("steps".into(), json!(list));
    match sel {
        Some(i) => s.insert("selected".into(), json!(i)),
        None => s.remove("selected"),
    };
}

/// The answer of `event`.
pub fn event(id: &str, event: &Value, state: &Value) -> Result<Value, Failure> {
    need_tab(id)?;
    let e = Event::from_value(event)
        .map_err(|e| Failure::new("bad-event", format!("The event does not read: {e}")))?;
    let mut state = state.clone();
    object(&mut state).remove("message");
    object(&mut state).remove("set_steps");
    let mut list = steps(&state);
    let sel = selected(&state, list.len());
    match (&e.kind, e.id.as_str()) {
        (EventKind::Select { row }, "steps") => {
            let s = object(&mut state);
            if sel == Some(*row) {
                s.remove("selected");
            } else {
                s.insert("selected".into(), json!(row));
            }
        }
        (EventKind::Click, "toggle") => {
            if let Some(i) = sel {
                let off = list[i].get("off").and_then(Value::as_bool).unwrap_or(false);
                let _ = set_value(&mut list[i], "on", &json!(off));
                put(&mut state, list, Some(i));
            }
        }
        (EventKind::Click, "remove") => {
            if let Some(i) = sel {
                list.remove(i);
                put(&mut state, list, None);
            }
        }
        (EventKind::Click, "up") => {
            if let Some(i) = sel.filter(|&i| i > 0) {
                list.swap(i, i - 1);
                put(&mut state, list, Some(i - 1));
            }
        }
        (EventKind::Click, "down") => {
            if let Some(i) = sel.filter(|&i| i + 1 < list.len()) {
                list.swap(i, i + 1);
                put(&mut state, list, Some(i + 1));
            }
        }
        (EventKind::Click, "add") => {
            let preset = state.get("preset").and_then(Value::as_str).unwrap_or("mushroom").to_string();
            let part = state.get("preset_part").and_then(Value::as_str).map(String::from);
            if let Some(step) = presets::step(&preset, part.as_deref()) {
                list.push(step);
                let at = list.len() - 1;
                put(&mut state, list, Some(at));
            }
        }
        (EventKind::Change { value }, "preset" | "preset_part") => {
            object(&mut state).insert(e.id.clone(), value.clone());
        }
        (EventKind::Change { value }, field) => {
            if let Some(i) = sel {
                match set_value(&mut list[i], field, value) {
                    Ok(true) => put(&mut state, list, Some(i)),
                    Ok(false) => {}
                    Err(text) => {
                        object(&mut state).insert("message".into(), json!(text));
                    }
                }
            }
        }
        _ => {}
    }
    Ok(answer(state))
}
