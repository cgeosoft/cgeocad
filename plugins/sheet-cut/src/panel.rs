//! The widget trees of the Sheets tab and of the sheet plan window.
//!
//! The state of both is `{ "settings": {...}, "facts": [...], "selected": row }`. The host puts the facts (all
//! facts, or only those of the kind `sheet`) and the settings of the plugin in. `selected` is the selected row of
//! the parts table. The events `kerf`, `trim` (change, a number) and `grain` (change, a bool) write into
//! `settings`. `select` on `parts` and `pick` of a fact set `selected`.

use crate::analysis::{Report, run};
use crate::drawing::plan_pages;
use crate::facts::Settings;
use crate::plan::fmt;
use cgeocad_plugin_api::quantity::{self, TIMES};
use cgeocad_plugin_api::{Event, EventKind, Failure, Level, Panel, Widget};
use serde_json::{Value, json};

/// The id of the Sheets tab.
pub const SHEETS: &str = "sheets";

/// The id of the sheet plan window.
pub const PLAN: &str = "plan";

/// The facts of an input object: `{ "facts": [...] }`. Facts that do not read are left out.
pub fn facts_of(input: &Value) -> Vec<cgeocad_plugin_api::Fact> {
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

/// The label of the grain setting. The Sheets tab and the settings page use the same text.
pub const GRAIN: &str = "Keep the grain along the length";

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

fn number(id: &str, value: f64, max: f64, step: f64) -> Widget {
    Widget::Number {
        id: id.into(),
        value,
        min: Some(0.0),
        max: Some(max),
        step: Some(step),
        unit: Some("mm".into()),
        style: None,
    }
}

fn button(id: &str, label: &str, action: Option<&str>) -> Widget {
    Widget::Button {
        id: id.into(),
        label: label.into(),
        action: action.map(String::from),
        off: None,
    }
}

/// The widget tree of the Sheets tab.
pub fn sheets(r: &Report, selected: Option<usize>) -> Widget {
    let stock = r.settings.stock().unwrap_or_default();
    let mut card = vec![
        row("Saw kerf", number("kerf", stock.kerf, 10.0, 0.1)),
        row("Trim edge", number("trim", stock.trim, 50.0, 1.0)),
        Widget::Toggle {
            id: "grain".into(),
            value: r.settings.grain,
            label: Some(GRAIN.into()),
        },
    ];
    for t in &r.plan.totals {
        let offcuts = if t.offcuts_used > 0 {
            format!(", {} offcuts", t.offcuts_used)
        } else {
            String::new()
        };
        card.push(row(
            &format!("{} {} mm", t.material, fmt(t.thickness)),
            shown(format!(
                "{} {TIMES} {} {TIMES} {}{offcuts}, waste {:.1} %",
                t.sheets,
                fmt(t.sheet_size[0]),
                fmt(t.sheet_size[1]),
                t.waste_percent
            )),
        ));
    }
    // A plan without sheets has no waste: not a negative zero.
    let positive = |v: f64, least: f64| if v.abs() < least { 0.0 } else { v };
    card.push(row(
        "Waste",
        shown(format!(
            "{} ({:.1} %)",
            quantity::area(positive(r.plan.waste_area / 1e6, 0.005)),
            positive(r.plan.waste_percent, 0.05)
        )),
    ));
    card.push(row("Cuts", shown(r.plan.cut_count.to_string())));
    card.push(button("open-plan", "Sheet plan", None));
    card.push(button("sheet-plan", "Save PDF", Some("sheet-plan")));
    card.push(button("panels", "Panel drawings", Some("panels")));
    let mut rows = Vec::new();
    let mut facts = Vec::new();
    for p in &r.parts {
        let s = &p.part;
        rows.push(vec![
            s.label.clone(),
            format!(
                "{} {TIMES} {} {TIMES} {}",
                fmt(s.length),
                fmt(s.width),
                fmt(s.thickness)
            ),
            s.material.clone(),
            s.quantity.to_string(),
        ]);
        facts.push(s.facts.clone());
    }
    let count: u32 = r.parts.iter().map(|p| p.part.quantity).sum();
    let mut items = vec![
        Widget::Card {
            title: "Sheets".into(),
            note: Some(r.new_sheets().to_string()),
            items: card,
        },
        Widget::Card {
            title: "Parts".into(),
            note: Some(count.to_string()),
            items: vec![Widget::Table {
                id: "parts".into(),
                columns: vec![
                    "Part".into(),
                    "Size".into(),
                    "Material".into(),
                    "Qty".into(),
                ],
                align: vec!["l".into(), "r".into(), "l".into(), "r".into()],
                rows,
                facts,
                selected,
            }],
        },
    ];
    for f in &r.findings {
        items.push(Widget::Notice {
            level: f.level,
            text: f.text.clone(),
        });
    }
    if r.parts.is_empty() {
        items.push(Widget::Notice {
            level: Level::Note,
            text: "The model has no sheet parts.".into(),
        });
    }
    Widget::Column { items }
}

/// The widget tree of the sheet plan window: one drawing for each sheet.
pub fn plan_window(r: &Report) -> Widget {
    let mut items: Vec<Widget> = plan_pages(&r.plan)
        .into_iter()
        .enumerate()
        .map(|(i, page)| Widget::Drawing {
            id: format!("sheet-{}", i + 1),
            page,
        })
        .collect();
    if items.is_empty() {
        items.push(Widget::Notice {
            level: Level::Note,
            text: "The model has no sheet parts.".into(),
        });
    }
    items.push(button("sheet-plan", "Save PDF", Some("sheet-plan")));
    Widget::Column {
        items: vec![Widget::Card {
            title: "Sheet plan".into(),
            note: Some(format!("{} sheets", r.plan.sheets.len())),
            items,
        }],
    }
}

fn error_tree(text: String) -> Widget {
    Widget::Column {
        items: vec![Widget::Notice {
            level: Level::Warning,
            text,
        }],
    }
}

/// The answer of `panel`.
pub fn panel(id: &str, state: &Value) -> Result<Value, Failure> {
    let report = run(&facts_of(state), &settings_of(state));
    let selected = state
        .get("selected")
        .and_then(Value::as_u64)
        .map(|x| x as usize);
    let root = match (id, report) {
        (SHEETS, Ok(r)) => sheets(&r, selected),
        (PLAN, Ok(r)) => plan_window(&r),
        (SHEETS | PLAN, Err(e)) => error_tree(format!("The sheet data does not read: {e}")),
        _ => {
            return Err(Failure::new(
                "unknown-panel",
                format!("This plugin has no panel `{id}`."),
            ));
        }
    };
    Ok(Panel {
        state: state.clone(),
        root,
    }
    .to_value())
}

/// The answer of `event`: a change of a setting, the select of a row, or the pick of a part.
pub fn event(id: &str, event: &Value, state: &Value) -> Result<Value, Failure> {
    let event = Event::from_value(event).map_err(|e| Failure::new("bad-event", e.to_string()))?;
    let mut state = if state.is_object() {
        state.clone()
    } else {
        json!({})
    };
    if !state.get("settings").is_some_and(Value::is_object) {
        state["settings"] = json!({});
    }
    match &event.kind {
        EventKind::Change { value } => {
            if ["kerf", "trim", "grain"].contains(&event.id.as_str()) {
                state["settings"][event.id.as_str()] = value.clone();
            }
        }
        EventKind::Select { row } => state["selected"] = json!(row),
        EventKind::Pick { fact } => {
            let found = run(&facts_of(&state), &settings_of(&state))
                .ok()
                .and_then(|r| r.parts.iter().position(|p| p.part.facts.contains(fact)));
            state["selected"] = found.map_or(Value::Null, |i| json!(i));
        }
        EventKind::Click => {}
    }
    panel(id, &state)
}
