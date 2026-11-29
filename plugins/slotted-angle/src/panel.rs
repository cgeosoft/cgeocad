//! The widget trees of the Beams tab and of the cutting plan window.
//!
//! The state of both is `{ "settings": {...}, "facts": [...], "selected": row }`. The host puts the facts in.

use crate::analysis::{Report, mm, run};
use crate::drawing;
use crate::settings::{Settings, facts_of};
use cgeocad_plugin_api::quantity::{self, TIMES};
use cgeocad_plugin_api::{Event, EventKind, Failure, Level, Panel, Widget};
use serde_json::{Value, json};

/// The id of the Beams tab.
pub const BEAMS: &str = "beams";

/// The id of the cutting plan window.
pub const CUT_PLAN: &str = "cut-plan";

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

fn number(id: &str, value: f64, min: f64, max: f64, step: f64) -> Widget {
    Widget::Number {
        id: id.into(),
        value,
        min: Some(min),
        max: Some(max),
        step: Some(step),
        unit: Some("mm".into()),
        style: None,
    }
}

/// A length in mm as metres. The figures of the plan have one unit, so
/// that the user can compare them.
fn metres(x: f64) -> String {
    format!("{} m", quantity::number(x / 1000.0, 2))
}

fn report_of(state: &Value) -> Report {
    let settings = Settings::from_value(state.get("settings").unwrap_or(&Value::Null));
    run(&facts_of(state), &settings)
}

fn selected_of(state: &Value) -> Option<usize> {
    state
        .get("selected")
        .and_then(Value::as_u64)
        .map(|x| x as usize)
}

/// The widget tree of the Beams tab.
pub fn beams(report: &Report, selected: Option<usize>) -> Widget {
    let s = &report.settings;
    let plan = &report.plan;
    let t = &plan.totals;
    let scope = if s.scope == crate::settings::Scope::Project {
        "project"
    } else {
        "model"
    };
    let waste = if t.steel > 0.0 {
        format!("{} ({:.1} %)", metres(t.waste), 100.0 * t.waste / t.steel)
    } else {
        "-".into()
    };
    let raw = vec![
        row(
            "Length",
            number("raw_length", s.raw.length, 500.0, 6000.0, 0.1),
        ),
        row(
            "First round hole",
            number("first_hole", s.raw.first_hole, 0.0, 100.0, 0.01),
        ),
        row("Saw kerf", number("kerf", s.raw.kerf, 0.0, 5.0, 0.1)),
        row(
            "Plan for",
            Widget::Choice {
                id: "scope".into(),
                value: scope.into(),
                options: vec![
                    ("model".into(), "This model".into()),
                    ("project".into(), "Whole project".into()),
                ],
            },
        ),
        row(
            "To buy",
            shown(format!("{} {TIMES} {}", plan.count, mm(s.raw.length))),
        ),
        row("Steel", shown(metres(t.steel))),
        row(
            "In pieces",
            shown(format!(
                "{} ({:.1} %)",
                metres(t.in_pieces),
                100.0 * t.share
            )),
        ),
        row("Waste", shown(waste)),
        row("Cuts", shown(t.cuts.to_string())),
        Widget::Button {
            id: "open-cut-plan".into(),
            label: "Cutting plan".into(),
            action: None,
        },
        Widget::Button {
            id: "cut-list".into(),
            label: "Save PDF".into(),
            action: Some("cut-list".into()),
        },
    ];
    let mut rows = Vec::new();
    let mut facts = Vec::new();
    for (n, ids) in &report.pieces {
        rows.push(vec![
            format!("{n}u"),
            mm(s.profile.piece_length(*n)),
            ids.len().to_string(),
            if report.plan.too_long.iter().any(|t| t.0 == *n) {
                "too long".into()
            } else {
                String::new()
            },
        ]);
        facts.push(ids.clone());
    }
    let count: usize = report.pieces.iter().map(|p| p.1.len()).sum();
    let mut items = vec![
        Widget::Card {
            title: "Raw beams".into(),
            note: Some(plan.count.to_string()),
            items: raw,
        },
        Widget::Card {
            title: "Pieces".into(),
            note: Some(count.to_string()),
            items: vec![Widget::Table {
                id: "pieces".into(),
                columns: vec!["Angle".into(), "Length".into(), "Qty".into(), "Note".into()],
                align: vec!["l".into(), "r".into(), "r".into(), "l".into()],
                rows,
                facts,
                selected,
            }],
        },
    ];
    for f in &report.findings {
        if f.code == "angle-too-long"
            || f.code == "plan-not-exact"
            || f.code == "profile-not-measured"
            || f.code == "angle-cut"
        {
            items.push(Widget::Notice {
                level: f.level,
                text: f.text.clone(),
            });
        }
    }
    if report.angles.is_empty() {
        items.push(Widget::Notice {
            level: Level::Note,
            text: "The model has no slotted angles.".into(),
        });
    }
    Widget::Column { items }
}

/// The widget tree of the cutting plan window: one drawing with all groups of equal beams.
pub fn cut_plan(report: &Report) -> Widget {
    let page = drawing::pages(&report.plan, &report.settings.profile, false)
        .into_iter()
        .next()
        .unwrap_or(Value::Null);
    let note = format!("{} raw beams", report.plan.count);
    Widget::Column {
        items: vec![Widget::Card {
            title: "Beam cutting plan".into(),
            note: Some(note),
            items: vec![
                Widget::Drawing {
                    id: "plan".into(),
                    page,
                },
                Widget::Button {
                    id: "cut-list".into(),
                    label: "Save PDF".into(),
                    action: Some("cut-list".into()),
                },
            ],
        }],
    }
}

/// The answer of `panel`.
pub fn panel(id: &str, state: &Value) -> Result<Value, Failure> {
    let report = report_of(state);
    let root = match id {
        BEAMS => beams(&report, selected_of(state)),
        CUT_PLAN => cut_plan(&report),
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
            if ["raw_length", "first_hole", "kerf", "scope"].contains(&event.id.as_str()) {
                state["settings"][event.id.as_str()] = value.clone();
            }
        }
        EventKind::Select { row } => state["selected"] = json!(row),
        EventKind::Pick { fact } => {
            let report = report_of(&state);
            match report.pieces.iter().position(|(_, ids)| ids.contains(fact)) {
                Some(i) => state["selected"] = json!(i),
                None => state["selected"] = Value::Null,
            }
        }
        EventKind::Click => {}
    }
    panel(id, &state)
}
