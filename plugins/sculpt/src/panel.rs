//! The widget tree of the Sculpt tab.
//!
//! The host gives the state keys `steps` (the steps of this plugin on the selected object, each with `index`),
//! `parts` (the part names of the object) and `report` (the result of the last build, see
//! [`crate::plugin::reshape`]). The tab keeps `selected` (the place of the selected step in `steps`), `preset`,
//! `preset_part` and `message`.

use crate::ops::title;
use crate::presets::PRESETS;
use crate::profile::to_text;
use crate::step::{ops_text, where_text};
use cgeocad_plugin_api::widget::NumberStyle;
use cgeocad_plugin_api::{Level, Widget};
use serde_json::{Value, json};

/// The id of the tab.
pub const TAB: &str = "sculpt";

/// The steps of the state.
pub fn steps(state: &Value) -> Vec<Value> {
    state.get("steps").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// The part names of the state.
pub fn parts(state: &Value) -> Vec<String> {
    (state.get("parts").and_then(Value::as_array).into_iter().flatten())
        .filter_map(Value::as_str)
        .map(String::from)
        .collect()
}

/// The selected step, if there is one.
pub fn selected(state: &Value, count: usize) -> Option<usize> {
    let i = state.get("selected").and_then(Value::as_u64)? as usize;
    (i < count).then_some(i)
}

/// The result of a step in the report of the last build: `(ok, text)`.
fn result(state: &Value, step: &Value) -> Option<(bool, String)> {
    let index = step.get("index")?;
    let list = state.get("report")?.get("steps")?.as_array()?;
    let r = list.iter().find(|r| r.get("index") == Some(index))?;
    let ok = r.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let text = r.get("text").and_then(Value::as_str).unwrap_or("").to_string();
    Some((ok, text))
}

/// The short result of a step for the table.
fn short(state: &Value, step: &Value) -> &'static str {
    if step.get("off").and_then(Value::as_bool) == Some(true) {
        return "Off";
    }
    match result(state, step) {
        None => "Waits",
        Some((true, _)) => "Done",
        Some((false, _)) => "Problem",
    }
}

fn row(label: &str, item: Widget) -> Widget {
    Widget::Row {
        label: label.into(),
        item: Box::new(item),
    }
}

fn button(id: &str, label: &str, off: Option<&str>) -> Widget {
    Widget::Button {
        id: id.into(),
        label: label.into(),
        action: None,
        off: off.map(String::from),
    }
}

fn choice(id: &str, value: &str, options: Vec<(String, String)>) -> Widget {
    Widget::Choice {
        id: id.into(),
        value: value.into(),
        options,
    }
}

fn text(id: &str, value: String) -> Widget {
    Widget::Text {
        id: Some(id.into()),
        value,
        multiline: false,
    }
}

/// A number field, or a text field for an expression.
fn value_field(id: &str, v: &Value, unit: Option<&str>, step: f64) -> Widget {
    match v {
        Value::Number(n) => Widget::Number {
            id: id.into(),
            value: n.as_f64().unwrap_or(0.0),
            min: None,
            max: None,
            step: Some(step),
            unit: unit.map(String::from),
            style: Some(NumberStyle::Drag),
        },
        Value::String(s) => text(id, s.clone()),
        other => text(id, other.to_string()),
    }
}

fn part_options(parts: &[String]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), "All".to_string())];
    o.extend(parts.iter().map(|p| (p.clone(), p.clone())));
    o
}

/// The default of a value of an operation, as the guide tells it.
pub fn default_of(op: &str, key: &str) -> Value {
    match (op, key) {
        ("smooth", "times") => json!(3),
        ("smooth", "amount") => json!(0.5),
        ("inflate", "amount") => json!("rsize / 20"),
        ("cast", "amount") => json!(1),
        ("twist", "angle") => json!(90),
        ("bend", "angle") => json!(45),
        ("noise", "amount") => json!("rsize / 60"),
        ("noise", "size") => json!("rsize / 10"),
        ("noise", "seed") => json!(1),
        ("noise", "octaves") => json!(3),
        ("move", "by") => json!([0, 0, 0]),
        ("scale", "by") => json!(1),
        _ => Value::Null,
    }
}

/// The values of an operation that the tab shows: key, label, unit, step.
fn fields(op: &str) -> &'static [(&'static str, &'static str, Option<&'static str>, f64)] {
    match op {
        "smooth" => &[("times", "Times", None, 1.0), ("amount", "Amount", None, 0.05)],
        "inflate" => &[("amount", "Amount", Some("mm"), 1.0)],
        "cast" => &[("amount", "Amount", None, 0.05)],
        "twist" => &[("angle", "Angle", Some("°"), 1.0)],
        "bend" => &[("angle", "Angle", Some("°"), 1.0)],
        "noise" => &[
            ("amount", "Height", Some("mm"), 0.5),
            ("size", "Size", Some("mm"), 1.0),
            ("seed", "Seed", None, 1.0),
        ],
        _ => &[],
    }
}

fn axis_options() -> Vec<(String, String)> {
    ["z", "x", "y", "-z", "-x", "-y"]
        .iter()
        .map(|a| (a.to_string(), a.to_uppercase()))
        .collect()
}

/// The widgets of one operation of the selected step.
fn op_widgets(k: usize, op: &Value, out: &mut Vec<Widget>) {
    let name = op.get("op").and_then(Value::as_str).unwrap_or("");
    let id = |key: &str| format!("op.{k}.{key}");
    let head = Widget::Text {
        id: None,
        value: title(name).into(),
        multiline: false,
    };
    out.push(row(&format!("Operation {}", k + 1), head));
    if name == "cast" {
        let shape = op.get("shape").and_then(Value::as_str).unwrap_or("sphere");
        let options = [("sphere", "Sphere"), ("dome", "Dome"), ("cylinder", "Cylinder")];
        let options = options.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        out.push(row("Shape", choice(&id("shape"), shape, options)));
    }
    for &(key, label, unit, step) in fields(name) {
        let v = op.get(key).cloned().unwrap_or_else(|| default_of(name, key));
        out.push(row(label, value_field(&id(key), &v, unit, step)));
    }
    if matches!(name, "flare" | "lift") {
        let p = op.get("profile").map(to_text).unwrap_or_default();
        out.push(row("Profile", text(&id("profile"), p)));
    }
    if matches!(name, "move" | "scale") {
        let v = op.get("by").cloned().unwrap_or_else(|| default_of(name, "by"));
        let t = match &v {
            Value::Array(a) => a
                .iter()
                .map(|c| c.as_str().map_or_else(|| c.to_string(), String::from))
                .collect::<Vec<_>>()
                .join(", "),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        out.push(row("By", text(&id("by"), t)));
    }
    if matches!(name, "flare" | "lift" | "twist" | "bend")
        || (name == "cast" && op.get("shape").and_then(Value::as_str) != Some("sphere"))
    {
        let a = op.get("axis").and_then(Value::as_str).unwrap_or("z");
        out.push(row("Axis", choice(&id("axis"), a, axis_options())));
    }
}

fn steps_card(state: &Value, list: &[Value], sel: Option<usize>) -> Widget {
    let mut items = Vec::new();
    if list.is_empty() {
        items.push(Widget::Notice {
            level: Level::Note,
            text: "This object has no sculpt steps. Ask the AI assistant, for example: \"Give the roof a mushroom shape.\" Or add a ready step below.".into(),
        });
    } else {
        let rows = list
            .iter()
            .map(|s| {
                vec![
                    s.get("name").and_then(Value::as_str).unwrap_or("Step").to_string(),
                    where_text(s),
                    short(state, s).to_string(),
                ]
            })
            .collect();
        items.push(Widget::Table {
            id: "steps".into(),
            columns: vec!["Step".into(), "Where".into(), "Result".into()],
            align: vec!["l".into(), "l".into(), "l".into()],
            rows,
            facts: Vec::new(),
            selected: sel,
        });
        let none = sel.is_none().then_some("Select a step in the list.");
        let off = sel.and_then(|i| list[i].get("off")).and_then(Value::as_bool).unwrap_or(false);
        let first = sel == Some(0);
        let last = sel == Some(list.len() - 1);
        items.push(button("toggle", if off { "Switch on" } else { "Switch off" }, none));
        items.push(button("remove", "Remove", none));
        items.push(button("up", "Move up", none.or(first.then_some("The step is the first."))));
        items.push(button("down", "Move down", none.or(last.then_some("The step is the last."))));
    }
    for (ok, text) in list.iter().filter_map(|s| result(state, s)) {
        if !ok {
            items.push(Widget::Notice {
                level: Level::Warning,
                text,
            });
        }
    }
    Widget::Card {
        title: "Steps".into(),
        note: (!list.is_empty()).then(|| list.len().to_string()),
        items,
    }
}

fn step_card(state: &Value, step: &Value, parts: &[String]) -> Widget {
    let mut items = Vec::new();
    if let Some((true, text)) = result(state, step).filter(|r| !r.1.is_empty()) {
        items.push(Widget::Text {
            id: None,
            value: text,
            multiline: true,
        });
    }
    let off = step.get("off").and_then(Value::as_bool).unwrap_or(false);
    items.push(Widget::Toggle {
        id: "on".into(),
        value: !off,
        label: Some("The step changes the object".into()),
    });
    let name = step.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    items.push(row("Name", text("name", name)));
    let names = crate::step::part_names(step);
    let part = names.first().cloned().unwrap_or_default();
    let mut options = part_options(parts);
    if !part.is_empty() && !parts.contains(&part) {
        options.push((part.clone(), format!("{part} (not found)")));
    }
    if names.len() <= 1 {
        items.push(row("Part", choice("part", &part, options)));
    } else {
        items.push(row("Parts", Widget::Text { id: None, value: names.join(", "), multiline: false }));
    }
    let on = step.get("on");
    let soft = on.and_then(|o| o.get("soft")).cloned().unwrap_or(json!("rsize / 8"));
    items.push(row("Blend", value_field("soft", &soft, Some("mm"), 1.0)));
    let detail = step.get("detail").cloned().unwrap_or(json!("rsize / 48"));
    items.push(row("Detail", value_field("detail", &detail, Some("mm"), 1.0)));
    for (k, op) in (step.get("ops").and_then(Value::as_array).into_iter().flatten()).enumerate() {
        op_widgets(k, op, &mut items);
    }
    Widget::Card {
        title: "Step".into(),
        note: Some(ops_text(step)),
        items,
    }
}

fn add_card(state: &Value, parts: &[String]) -> Widget {
    let preset = state.get("preset").and_then(Value::as_str).unwrap_or("mushroom");
    let part = state.get("preset_part").and_then(Value::as_str).unwrap_or("");
    let options = PRESETS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    Widget::Card {
        title: "Add a ready step".into(),
        note: None,
        items: vec![
            row("Shape", choice("preset", preset, options)),
            row("Part", choice("preset_part", part, part_options(parts))),
            button("add", "Add step", None),
        ],
    }
}

/// The widget tree of the tab for a state.
pub fn root(state: &Value) -> Widget {
    let list = steps(state);
    let parts = parts(state);
    let sel = selected(state, list.len());
    let mut items = Vec::new();
    if let Some(m) = state.get("message").and_then(Value::as_str).filter(|m| !m.is_empty()) {
        items.push(Widget::Notice {
            level: Level::Note,
            text: m.to_string(),
        });
    }
    items.push(steps_card(state, &list, sel));
    if let Some(i) = sel {
        items.push(step_card(state, &list[i], &parts));
    }
    items.push(add_card(state, &parts));
    Widget::Column { items }
}
