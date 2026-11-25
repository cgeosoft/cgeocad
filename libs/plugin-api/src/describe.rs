//! The shape of the answer of `describe`.

use crate::types::Make;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// What a plugin tells about itself: its settings and the mark kinds that it reads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Describe {
    /// The values on the settings page of the plugin.
    pub settings: Vec<Setting>,
    /// The mark kinds of the plugin, by kind.
    pub kinds: BTreeMap<String, KindInfo>,
}

/// One value on the settings page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setting {
    /// The key of the value in the settings object.
    pub key: String,
    /// The name for the user.
    pub label: String,
    /// The same text as in `cgeocad_unit`: `"min:step:max"`, `"a,b,c"` (a choice), `"bool"` or `"text"`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The unit of a number, for example `mm`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// The value when the user did not set one.
    pub default: Value,
}

/// What a mark kind is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KindInfo {
    /// The name for the user.
    pub label: String,
    /// How the user gets the part.
    pub make: Make,
    /// The material, if the kind has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

impl Describe {
    /// Gives the describe shape as JSON.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
