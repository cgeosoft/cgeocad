//! The Cabinet card: count, slide, front and the open drawers of one cabinet unit.
//!
//! The state is `{ "facts": [...], "settings": {...}, "unit": "<unit id>" }`. The host puts in the facts and the
//! settings. `unit` selects the unit; without it the card shows the first cabinet unit.
//!
//! An event that changes a value of the unit gives the change in the answer state:
//! `"set_unit": { "id": "drawers_1", "key": "pull", "value": "1,3" }`. The host writes the value of the unit (as
//! a change in the unit box of the window), builds the model again, and removes `set_unit` from the state of the
//! next call. The keys are the fields of a cabinet unit: `count` (a number), `front` (a text of the choice) and
//! `pull` (the open drawers as a text such as `"1,3"`, 1 is the lowest).
//!
//! | Widget id | Event | Gives |
//! |---|---|---|
//! | `unit` | `change` | Selects the unit (no `set_unit`) |
//! | `count` | `change` | `count` |
//! | `front` | `change` | `front` |
//! | `open_<n>` | `change` (bool) | `pull` with drawer n open or closed |
//! | `open_all`, `close_all` | `click` | `pull` with all drawers open, or none |

use crate::analysis::{Settings, analyze, mm};
use crate::marks::{self, Fill, Marks, Unit, num, open_list, open_text, text};
use cgeocad_plugin_api::{Event, EventKind, Fact, Failure, Level, Panel, Widget};
use serde_json::{Value, json};

/// The id of the Cabinet card.
pub const CABINET: &str = "cabinet";

/// The facts of an input object: `{ "facts": [...] }`. Facts that do not read are left out.
pub fn facts_of(input: &Value) -> Vec<Fact> {
    match input.get("facts") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|f| serde_json::from_value(f.clone()).ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// The settings of an input object: `{ "settings": {...} }`.
pub fn settings_of(input: &Value) -> Settings {
    Settings::from_value(input.get("settings").unwrap_or(&Value::Null))
}

/// The selected unit of the state and its fill: the unit `unit`, else the first cabinet unit.
pub fn selected<'a>(m: &'a Marks, state: &Value) -> Option<(&'a Unit, Option<&'a Fill>)> {
    let want = state.get("unit").and_then(Value::as_str);
    let u = m
        .units
        .iter()
        .find(|u| Some(u.id.as_str()) == want)
        .or(m.units.first())?;
    Some((u, m.fills.iter().find(|f| f.unit.as_deref() == Some(&u.id))))
}

/// The number of drawers, trays or cases of a unit that can open: the rows that fit, else the `count` value.
pub fn rows_of(u: &Unit, fill: Option<&Fill>) -> u32 {
    match fill {
        Some(f) if f.count > 0 => f.count,
        _ => num(u.value("count")).unwrap_or(0.0).max(0.0) as u32,
    }
}

fn row(label: &str, item: Widget) -> Widget {
    Widget::Row {
        label: label.into(),
        item: Box::new(item),
    }
}

fn shown(value: String) -> Widget {
    Widget::Text {
        id: None,
        value,
        multiline: false,
    }
}

/// `min:step:max` of a field type.
fn range(kind: &str) -> (f64, f64, f64) {
    let p: Vec<f64> = kind
        .split(':')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    match p[..] {
        [a, s, b] => (a, s, b),
        _ => (1.0, 1.0, 12.0),
    }
}

fn thing(fill: Option<&Fill>) -> &'static str {
    match fill.map(|f| f.kind.as_str()) {
        Some(marks::TRAYS) => "Tray",
        Some(marks::CASES) => "Case",
        _ => "Drawer",
    }
}

fn card(m: &Marks, facts: &[Fact], state: &Value, u: &Unit, fill: Option<&Fill>) -> Widget {
    let mut items = Vec::new();
    if m.units.len() > 1 {
        items.push(row(
            "Unit",
            Widget::Choice {
                id: "unit".into(),
                value: u.id.clone(),
                options: m
                    .units
                    .iter()
                    .map(|x| (x.id.clone(), x.id.clone()))
                    .collect(),
            },
        ));
    }
    if let Some(f) = u.fields.iter().find(|f| f.key == "count") {
        let (min, step, max) = range(&f.kind);
        items.push(row(
            "Count",
            Widget::Number {
                id: "count".into(),
                value: num(Some(&f.value)).unwrap_or(min),
                min: Some(min),
                max: Some(max),
                step: Some(step),
                unit: None,
                style: None,
            },
        ));
    }
    if let Some(f) = fill.filter(|f| !f.slide.is_empty()) {
        items.push(row(
            "Slide",
            shown(format!(
                "{}, {} mm, travel {} mm",
                f.slide,
                mm(f.length),
                mm(f.travel)
            )),
        ));
    }
    if let Some(f) = u.fields.iter().find(|f| f.key == "front") {
        let options = f
            .kind
            .split(',')
            .map(|o| (o.trim().to_string(), o.trim().to_string()));
        items.push(row(
            "Pull",
            Widget::Choice {
                id: "front".into(),
                value: text(Some(&f.value)),
                options: options.collect(),
            },
        ));
    }
    let open = open_list(u.value("pull"));
    let n = rows_of(u, fill);
    for i in 1..=n {
        items.push(Widget::Toggle {
            id: format!("open_{i}"),
            value: open.contains(&i),
            label: Some(format!("{} {i} open", thing(fill))),
        });
    }
    if n > 0 {
        items.push(Widget::Button {
            id: "open_all".into(),
            label: "Open all".into(),
            action: None,
            off: None,
        });
        items.push(Widget::Button {
            id: "close_all".into(),
            label: "Close all".into(),
            action: None,
            off: None,
        });
    }
    if let Some(f) = fill {
        let mine: Vec<u32> = std::iter::once(f.fact)
            .chain(f.boxes.iter().map(|b| b.fact))
            .collect();
        let a = analyze(facts, &settings_of(state));
        for x in a
            .findings
            .iter()
            .filter(|x| x.facts.iter().any(|id| mine.contains(id)))
        {
            items.push(Widget::Notice {
                level: x.level,
                text: x.text.clone(),
            });
        }
    }
    Widget::Card {
        title: "Cabinet".into(),
        note: Some(u.id.clone()),
        items,
    }
}

/// The answer of `panel`.
pub fn panel(id: &str, state: &Value) -> Result<Value, Failure> {
    if id != CABINET {
        return Err(Failure::new(
            "unknown-panel",
            format!("This plugin has no panel `{id}`."),
        ));
    }
    let facts = facts_of(state);
    let m = marks::read(&facts);
    let root = match selected(&m, state) {
        Some((u, fill)) => card(&m, &facts, state, u, fill),
        None => Widget::Card {
            title: "Cabinet".into(),
            note: None,
            items: vec![Widget::Notice {
                level: Level::Note,
                text: "The model has no cabinet unit. Give the fill an id to change it here."
                    .into(),
            }],
        },
    };
    Ok(Panel {
        state: state.clone(),
        root,
    }
    .to_value())
}

/// The answer of `event`. See the module text for the events and `set_unit`.
pub fn event(id: &str, event: &Value, state: &Value) -> Result<Value, Failure> {
    let ev = Event::from_value(event).map_err(|e| Failure::new("bad-event", e.to_string()))?;
    let mut state = if state.is_object() {
        state.clone()
    } else {
        json!({})
    };
    if let Some(o) = state.as_object_mut() {
        o.remove("set_unit");
    }
    let facts = facts_of(&state);
    let m = marks::read(&facts);
    let set = |key: &str, value: Value, uid: &str| json!({ "id": uid, "key": key, "value": value });
    let change = match selected(&m, &state) {
        None => None,
        Some((u, fill)) => {
            let open = open_list(u.value("pull"));
            let all: Vec<u32> = (1..=rows_of(u, fill)).collect();
            match (ev.id.as_str(), &ev.kind) {
                ("unit", EventKind::Change { value }) => {
                    state["unit"] = value.clone();
                    None
                }
                ("count", EventKind::Change { value }) => Some(set("count", value.clone(), &u.id)),
                ("front", EventKind::Change { value }) => Some(set("front", value.clone(), &u.id)),
                ("open_all", EventKind::Click) => Some(set("pull", json!(open_text(&all)), &u.id)),
                ("close_all", EventKind::Click) => Some(set("pull", json!(""), &u.id)),
                (t, EventKind::Change { value }) if t.starts_with("open_") => {
                    let n: u32 = t["open_".len()..].parse().unwrap_or(0);
                    let mut list: Vec<u32> = open.into_iter().filter(|x| *x != n).collect();
                    if value.as_bool().unwrap_or(false) && n > 0 {
                        list.push(n);
                        list.sort_unstable();
                    }
                    Some(set("pull", json!(open_text(&list)), &u.id))
                }
                _ => None,
            }
        }
    };
    if let Some(c) = change {
        state["set_unit"] = c;
    }
    panel(id, &state)
}
