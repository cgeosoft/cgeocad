//! The [`Plugin`] of the cabinet plugin.
//!
//! The input of `act` is `{ "facts": [...], "unit": "<unit id>" (optional), "drawers": [1, 3] (optional) }`. The
//! actions `open_drawers` and `close_drawers` give `{ "set_units": [ { "id", "key": "pull", "value" } ] }`: one
//! change for the unit, or for each cabinet unit when the input has no unit. `drawers` opens only these drawers.
//! The host applies the changes as for `set_unit` of the Cabinet card (see [`crate::panel`]).

use crate::analysis::{Settings, analyze};
use crate::marks::{self, open_text};
use crate::panel::{self, facts_of, rows_of};
use cgeocad_plugin_api::{
    Analysis, Describe, Fact, Failure, Host, KindInfo, Make, Plugin, Setting,
};
use serde_json::{Value, json};

/// The id of the plugin.
pub const ID: &str = "cabinet";

/// The cabinet plugin. It has no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cabinet;

/// The settings and the mark kinds of the plugin.
pub fn describe() -> Describe {
    let settings = vec![
        Setting {
            key: "front_room".into(),
            label: "Free room in front of the cabinet".into(),
            kind: "0:10:3000".into(),
            unit: Some("mm".into()),
            default: json!(0),
            option_texts: Vec::new(),
        },
        Setting {
            key: "side_tolerance".into(),
            label: "Tolerance of the slide gap".into(),
            kind: "0:0.1:5".into(),
            unit: Some("mm".into()),
            default: json!(1),
            option_texts: Vec::new(),
        },
    ];
    let kind = |label: &str| KindInfo {
        label: label.into(),
        make: Make::Cut,
        material: Some("wood".into()),
    };
    let mut kinds = std::collections::BTreeMap::new();
    kinds.insert(marks::CARCASS.to_string(), kind("Cabinet carcass"));
    kinds.insert(marks::DRAWERS.to_string(), kind("Drawers"));
    kinds.insert(marks::TRAYS.to_string(), kind("Trays"));
    kinds.insert(marks::CASES.to_string(), kind("Tool cases"));
    kinds.insert(marks::DRAWER.to_string(), kind("Drawer"));
    kinds.insert(marks::TRAY.to_string(), kind("Tray"));
    kinds.insert(marks::DOOR.to_string(), kind("Door"));
    Describe { settings, kinds }
}

fn drawers(id: &str, input: &Value) -> Result<Value, Failure> {
    let open = match id {
        "open_drawers" => true,
        "close_drawers" => false,
        _ => {
            return Err(Failure::new(
                "unknown-action",
                format!("This plugin has no action `{id}`."),
            ));
        }
    };
    let m = marks::read(&facts_of(input));
    let want = input.get("unit").and_then(Value::as_str);
    if let Some(w) = want
        && !m.units.iter().any(|u| u.id == w)
    {
        return Err(Failure::new(
            "unknown-unit",
            format!("The model has no cabinet unit `{w}`."),
        ));
    }
    let only = input.get("drawers").map(|d| marks::open_list(Some(d)));
    let changes: Vec<Value> = m
        .units
        .iter()
        .filter(|u| want.is_none_or(|w| w == u.id))
        .map(|u| {
            let fill = m.fills.iter().find(|f| f.unit.as_deref() == Some(&u.id));
            let n = rows_of(u, fill);
            let now = marks::open_list(u.value("pull"));
            let list: Vec<u32> = match (&only, open) {
                (None, true) => (1..=n).collect(),
                (None, false) => Vec::new(),
                (Some(o), true) => {
                    let mut l: Vec<u32> = now
                        .into_iter()
                        .chain(o.iter().copied())
                        .filter(|x| (1..=n).contains(x))
                        .collect();
                    l.sort_unstable();
                    l.dedup();
                    l
                }
                (Some(o), false) => now.into_iter().filter(|x| !o.contains(x)).collect(),
            };
            json!({ "id": u.id, "key": "pull", "value": open_text(&list) })
        })
        .collect();
    Ok(json!({ "set_units": changes }))
}

impl Plugin for Cabinet {
    fn describe(&mut self) -> Value {
        describe().to_value()
    }

    fn analyze(
        &mut self,
        _host: &mut dyn Host,
        facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, Failure> {
        Ok(analyze(facts, &Settings::from_value(settings)))
    }

    fn panel(&mut self, _host: &mut dyn Host, id: &str, state: &Value) -> Result<Value, Failure> {
        panel::panel(id, state)
    }

    fn event(
        &mut self,
        _host: &mut dyn Host,
        id: &str,
        event: &Value,
        state: &Value,
    ) -> Result<Value, Failure> {
        panel::event(id, event, state)
    }

    fn act(&mut self, _host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        drawers(id, input)
    }

    /// The plugin has no documents yet: the drill plan comes later.
    fn document(
        &mut self,
        _host: &mut dyn Host,
        id: &str,
        _input: &Value,
    ) -> Result<Value, Failure> {
        Err(Failure::new(
            "unknown-document",
            format!("This plugin has no document `{id}`."),
        ))
    }
}
