//! The [`Plugin`] of the slotted angle plugin.

use crate::analysis::run;
use crate::drawing;
use crate::panel;
use crate::plan::plan_beams;
use crate::settings::{Settings, demand_of, describe, facts_of};
use cgeocad_plugin_api::{Analysis, Fact, Failure, Host, Plugin};
use serde_json::{Value, json};

/// The id of the plugin.
pub const ID: &str = "slotted-angle";

/// The slotted angle plugin. It has no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct SlottedAngle;

fn settings_of(input: &Value) -> Settings {
    Settings::from_value(input.get("settings").unwrap_or(&Value::Null))
}

/// The plan of an input: `{ "settings": {...}, "facts": [...] }` or `{ "settings": {...}, "demand": [[n, q]] }`.
fn plan_of(input: &Value) -> (Settings, crate::plan::Plan) {
    let settings = settings_of(input);
    let plan = match demand_of(input) {
        Some(d) => plan_beams(&d, &settings.raw, settings.profile.step),
        None => run(&facts_of(input), &settings).plan,
    };
    (settings, plan)
}

impl Plugin for SlottedAngle {
    fn describe(&mut self) -> Value {
        describe().to_value()
    }

    fn analyze(
        &mut self,
        _host: &mut dyn Host,
        facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, Failure> {
        Ok(run(facts, &Settings::from_value(settings)).analysis())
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

    /// `cut_plan` gives the plan as JSON. Its input is the settings with the facts or with a demand.
    fn act(&mut self, _host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        match id {
            "cut_plan" => {
                let (_, plan) = plan_of(input);
                serde_json::to_value(&plan).map_err(|e| Failure::new("json", e.to_string()))
            }
            _ => Err(Failure::new(
                "unknown-action",
                format!("This plugin has no action `{id}`."),
            )),
        }
    }

    /// `cut-list` gives `{ "pages": [...] }`: A4 drawing pages of the plan.
    fn document(
        &mut self,
        _host: &mut dyn Host,
        id: &str,
        input: &Value,
    ) -> Result<Value, Failure> {
        match id {
            "cut-list" => {
                let (settings, plan) = plan_of(input);
                Ok(json!({ "pages": drawing::pages(&plan, &settings.profile, true) }))
            }
            _ => Err(Failure::new(
                "unknown-document",
                format!("This plugin has no document `{id}`."),
            )),
        }
    }
}
