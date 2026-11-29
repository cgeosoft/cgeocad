//! The [`Plugin`] of the sheet cutting plugin.
//!
//! The input of `act` and `document` is `{ "settings": {...}, "facts": [...] }`, the same as the state of the
//! panels. The settings are `{ "kerf": mm, "trim": mm, "sheets": YAML text of the sheet data, "grain": bool }`.

use crate::analysis::run;
use crate::drawing::{PanelInput, note_page, panel_pages, plan_pages};
use crate::facts::{Part, SHEET, Settings};
use crate::outline::{Frame, Mesh, outline};
use crate::panel::{self, facts_of, settings_of};
use cgeocad_plugin_api::{
    Analysis, Describe, Fact, Failure, Host, KindInfo, Make, Plugin, Setting,
};
use serde_json::{Value, json};

/// The id of the plugin.
pub const ID: &str = "sheet-cut";

/// The sheet cutting plugin. It has no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct SheetCut;

/// The settings and the mark kinds of the plugin.
pub fn describe() -> Describe {
    let setting =
        |key: &str, label: &str, kind: &str, unit: Option<&str>, default: Value| Setting {
            key: key.into(),
            label: label.into(),
            kind: kind.into(),
            unit: unit.map(String::from),
            default,
            option_texts: Vec::new(),
        };
    let settings = vec![
        setting("kerf", "Saw kerf", "0:0.1:10", Some("mm"), json!(3.2)),
        setting("trim", "Trim edge", "0:1:50", Some("mm"), json!(10)),
        setting("sheets", "Sheet sizes", "text", None, json!("")),
        setting("grain", crate::panel::GRAIN, "bool", None, json!(true)),
    ];
    let mut kinds = std::collections::BTreeMap::new();
    kinds.insert(
        SHEET.to_string(),
        KindInfo {
            label: "Sheet part".into(),
            make: Make::Cut,
            material: None,
        },
    );
    Describe { settings, kinds }
}

fn bad_settings(e: String) -> Failure {
    Failure::new("bad-settings", format!("The sheet data does not read: {e}"))
}

/// The frame that puts length, width and thickness of a part on the local x, y and z axes. An odd order of the
/// axes gets a turned y axis, so that the frame does not mirror.
fn frame(p: &Part) -> Frame {
    let mut m = [0.0; 16];
    let a = p.axes;
    let even = matches!(a, [0, 1, 2] | [1, 2, 0] | [2, 0, 1]);
    m[a[0]] = 1.0;
    m[4 + a[1]] = if even { 1.0 } else { -1.0 };
    m[8 + a[2]] = 1.0;
    if !even {
        m[12 + a[1]] = p.part.width;
    }
    m[15] = 1.0;
    Frame { matrix: m }
}

/// The panel drawings: one page for each different part, with the outline of its mesh when the host gives one.
fn panels(host: &mut dyn Host, parts: &[Part]) -> Vec<Value> {
    let inputs: Vec<PanelInput> = parts
        .iter()
        .map(|p| {
            let mesh = if p.shape.is_empty() {
                None
            } else {
                host.shape_mesh(&p.shape).ok()
            };
            let outline = mesh.and_then(|m| {
                let mesh = Mesh {
                    positions: m.positions,
                    triangles: m.triangles,
                };
                match outline(&mesh, &frame(p), p.part.thickness) {
                    Ok(o) => Some(o),
                    Err(e) => {
                        host.log(&format!("part {}: no outline: {e}", p.part.label));
                        None
                    }
                }
            });
            let mut part = p.part.clone();
            part.label = format!("Part {}", p.part.label);
            PanelInput { part, outline }
        })
        .collect();
    let pages = panel_pages(&inputs);
    if pages.is_empty() {
        vec![note_page("Panel drawings", "The model has no sheet parts.")]
    } else {
        pages
    }
}

impl Plugin for SheetCut {
    fn describe(&mut self) -> Value {
        describe().to_value()
    }

    fn analyze(
        &mut self,
        _host: &mut dyn Host,
        facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, Failure> {
        let r = run(facts, &Settings::from_value(settings)).map_err(bad_settings)?;
        Ok(r.analysis())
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

    /// `sheet_plan` gives the plan as JSON. `panel_drawings` gives `{ "pages": [...] }` as the document `panels`.
    fn act(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        match id {
            "sheet_plan" => {
                let r = run(&facts_of(input), &settings_of(input)).map_err(bad_settings)?;
                serde_json::to_value(&r.plan).map_err(|e| Failure::new("json", e.to_string()))
            }
            "panel_drawings" => self.document(host, "panels", input),
            _ => Err(Failure::new(
                "unknown-action",
                format!("This plugin has no action `{id}`."),
            )),
        }
    }

    /// `sheet-plan` and `panels` give `{ "pages": [...] }`: A4 drawing pages.
    fn document(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        if id != "sheet-plan" && id != "panels" {
            return Err(Failure::new(
                "unknown-document",
                format!("This plugin has no document `{id}`."),
            ));
        }
        let r = run(&facts_of(input), &settings_of(input)).map_err(bad_settings)?;
        let pages = if id == "panels" {
            panels(host, &r.parts)
        } else {
            let p = plan_pages(&r.plan);
            if p.is_empty() {
                vec![note_page("Sheet plan", "The model has no sheet parts.")]
            } else {
                p
            }
        };
        Ok(json!({ "pages": pages }))
    }
}
