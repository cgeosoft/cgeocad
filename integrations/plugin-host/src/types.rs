//! The values that the calls of [`crate::PluginHost`] take and give.

use crate::fault::Fault;
use cgeocad_plugin_api::{Fact, Failure, Finding, Manifest};
use serde_json::Value;

/// An error of a call into a plugin.
#[derive(Clone, Debug, PartialEq)]
pub enum CallError {
    /// The host has no package with this id.
    Unknown(String),
    /// The model does not include the plugin.
    NotIncluded(String),
    /// The manifest has no panel, action or document with this id.
    NotInManifest(String),
    /// The plugin stopped because of a fault. [`PluginHost::restart`] loads it again.
    Fault(Fault),
    /// The plugin gave a failure, or its answer does not read.
    Failure(Failure),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::Unknown(id) => write!(f, "CgeoCAD has no plugin `{id}`."),
            CallError::NotIncluded(id) => {
                write!(f, "The model does not include the plugin `{id}`.")
            }
            CallError::NotInManifest(t) => f.write_str(t),
            CallError::Fault(x) => x.fmt(f),
            CallError::Failure(x) => x.fmt(f),
        }
    }
}

impl std::error::Error for CallError {}

/// The facts of the open model and the results of the core.
#[derive(Clone, Debug, Default)]
pub struct ModelInput {
    /// The facts of all objects. See [`crate::facts_from_model`].
    pub facts: Vec<Fact>,
    /// The rows of the core parts list. See [`crate::core_rows`].
    pub core_rows: Vec<cgeocad_parts_list::PartRow>,
    /// The findings of the core. See [`crate::core_findings`].
    pub core_findings: Vec<Finding>,
    /// The date of today, `YYYY-MM-DD`. The plugins have no clock.
    pub today: Option<String>,
}

/// A change of a setting from a panel. The app writes it into the `settings` of the data of the model.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingChange {
    /// The plugin id.
    pub plugin: String,
    /// The key of the setting.
    pub key: String,
    /// The new value.
    pub value: Value,
}

/// A change of a value of a unit, from `set_unit` in a panel state or `set_units` in an action answer. The app
/// writes it into `units` of the data of the model and builds the model again.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitChange {
    /// The unit id.
    pub id: String,
    /// The field key.
    pub key: String,
    /// The new value.
    pub value: Value,
}

/// The changes of one panel answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    /// New values of settings.
    pub settings: Vec<SettingChange>,
    /// New values of units.
    pub units: Vec<UnitChange>,
    /// The new steps of the plugin for the selected object, from `set_steps` in a panel state. See
    /// [`StepsChange`].
    pub steps: Option<StepsChange>,
}

impl Changes {
    /// Tells if nothing changed.
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.units.is_empty() && self.steps.is_none()
    }
}

/// The new list of the steps of one plugin, from `set_steps` in a panel state. The app puts them into the `steps`
/// of the selected object in place of the steps of this plugin, and builds the object again.
#[derive(Clone, Debug, PartialEq)]
pub struct StepsChange {
    /// The plugin id. Each step gets it as its `plugin` key.
    pub plugin: String,
    /// The steps in their order, as JSON objects with the keys `name`, `off` and the keys of the plugin.
    pub steps: Vec<Value>,
}

/// What the host tells the panels of a plugin with `reshape` about its steps: the steps of the selected object and
/// the result of the last `reshape` call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepState {
    /// All steps of the selected object, as JSON objects with `plugin`, `name`, `off` and the keys of the plugin.
    pub steps: Vec<Value>,
    /// The findings and the report of the last `reshape` call, by plugin id.
    pub results: Vec<(String, Vec<Finding>, Value)>,
}

/// The unit changes of an answer: `set_unit: {id, key, value}` and `set_units: [...]`.
pub fn unit_changes(answer: &Value) -> Vec<UnitChange> {
    let one = |v: &Value| {
        Some(UnitChange {
            id: v.get("id")?.as_str()?.to_string(),
            key: v.get("key")?.as_str()?.to_string(),
            value: v.get("value")?.clone(),
        })
    };
    let mut out: Vec<UnitChange> = answer.get("set_unit").and_then(one).into_iter().collect();
    if let Some(list) = answer.get("set_units").and_then(Value::as_array) {
        out.extend(list.iter().filter_map(one));
    }
    out
}

/// What the host tells about one plugin.
#[derive(Clone, Debug)]
pub struct PluginInfo {
    /// The manifest.
    pub manifest: Manifest,
    /// The model includes the plugin in the version of the host.
    pub included: bool,
    /// The code is loaded.
    pub loaded: bool,
    /// The fault, when the plugin stopped.
    pub fault: Option<Fault>,
}

/// An action of an included plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionInfo {
    /// The plugin id.
    pub plugin: String,
    /// The action id.
    pub id: String,
    /// The title.
    pub title: String,
    /// `true` when the action changes nothing.
    pub read_only: bool,
}

/// A template or an example `.scad` file of a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateFile {
    /// The plugin id.
    pub plugin: String,
    /// The plugin name.
    pub plugin_name: String,
    /// The title.
    pub title: String,
    /// The path in the package, for example `templates/storage-rack.scad`.
    pub file: String,
    /// The text of the file.
    pub text: String,
    /// `true` for an example, `false` for a template.
    pub example: bool,
}
