//! The settings of the plugin and the input of its calls.

use crate::check::BOLT;
use crate::plan::RawBeam;
use crate::profile::Profile;
use cgeocad_plugin_api::{Describe, Fact, KindInfo, Make, Setting};
use serde_json::{Value, json};

/// Plan the angles of the model only, or of the whole project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The angles of one object.
    Model,
    /// The angles of all objects.
    Project,
}

/// The settings of the plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The profile of the angles.
    pub profile: Profile,
    /// The raw beam.
    pub raw: RawBeam,
    /// Model or project.
    pub scope: Scope,
    /// The object of the model, for the scope `model`. Empty: all facts.
    pub object: String,
    /// The diameter of a frame bolt in mm.
    pub bolt: f64,
}

impl Default for Settings {
    fn default() -> Self {
        let profile = Profile::default();
        Settings {
            raw: RawBeam::of_profile(&profile),
            profile,
            scope: Scope::Model,
            object: String::new(),
            bolt: BOLT,
        }
    }
}

fn number(v: &Value, key: &str) -> Option<f64> {
    match v.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|x: &f64| x.is_finite())
}

impl Settings {
    /// Reads the settings from JSON. Missing and wrong values keep the default. A `profile` object replaces the
    /// default profile when it is complete.
    pub fn from_value(v: &Value) -> Settings {
        let mut s = Settings::default();
        if let Some(p) = v
            .get("profile")
            .and_then(|p| serde_json::from_value::<Profile>(p.clone()).ok())
        {
            s.raw = RawBeam::of_profile(&p);
            s.profile = p;
        }
        if let Some(x) = number(v, "raw_length").filter(|&x| x > 0.0) {
            s.raw.length = x;
        }
        if let Some(x) = number(v, "first_hole").filter(|&x| x >= 0.0) {
            s.raw.first_hole = x;
        }
        if let Some(x) = number(v, "kerf").filter(|&x| x >= 0.0) {
            s.raw.kerf = x;
        }
        if let Some(x) = number(v, "bolt").filter(|&x| x > 0.0) {
            s.bolt = x;
        }
        if v.get("scope").and_then(Value::as_str) == Some("project") {
            s.scope = Scope::Project;
        }
        if let Some(o) = v.get("object").and_then(Value::as_str) {
            s.object = o.to_string();
        }
        s
    }

    /// The settings as JSON, with the keys of [`describe`].
    pub fn to_value(&self) -> Value {
        json!({
            "raw_length": self.raw.length,
            "first_hole": self.raw.first_hole,
            "kerf": self.raw.kerf,
            "scope": if self.scope == Scope::Project { "project" } else { "model" },
            "bolt": self.bolt,
            "object": self.object,
        })
    }

    /// The facts that the scope selects.
    pub fn select<'a>(&self, facts: &'a [Fact]) -> Vec<&'a Fact> {
        facts
            .iter()
            .filter(|f| {
                self.scope == Scope::Project || self.object.is_empty() || f.object == self.object
            })
            .collect()
    }
}

/// The labels of the settings. The Beams tab and the settings page use the same texts.
pub const RAW_LENGTH: &str = "Raw beam length";
pub const FIRST_HOLE: &str = "First round hole";
pub const KERF: &str = "Saw kerf";
pub const SCOPE: &str = "Plan for";

/// The options of `scope` with their texts.
pub fn scope_options() -> Vec<(String, String)> {
    vec![
        ("model".into(), "This model".into()),
        ("project".into(), "Whole project".into()),
    ]
}

/// The settings and the mark kinds of the plugin.
pub fn describe() -> Describe {
    let d = Settings::default();
    let number = |key: &str, label: &str, kind: &str, default: f64| Setting {
        key: key.into(),
        label: label.into(),
        kind: kind.into(),
        unit: Some("mm".into()),
        default: json!(default),
        option_texts: Vec::new(),
    };
    let settings = vec![
        number(
            "raw_length",
            RAW_LENGTH,
            "500:0.1:6000",
            d.raw.length,
        ),
        number(
            "first_hole",
            FIRST_HOLE,
            "0:0.01:100",
            d.raw.first_hole,
        ),
        number("kerf", KERF, "0:0.1:5", d.raw.kerf),
        Setting {
            key: "scope".into(),
            label: SCOPE.into(),
            kind: "model,project".into(),
            unit: None,
            default: json!("model"),
            option_texts: scope_options(),
        },
        number("bolt", "Bolt diameter", "5:0.1:12", d.bolt),
    ];
    let mut kinds = std::collections::BTreeMap::new();
    kinds.insert(
        crate::marks::ANGLE.to_string(),
        KindInfo {
            label: "Slotted angle".into(),
            make: Make::Cut,
            material: Some("steel".into()),
        },
    );
    Describe { settings, kinds }
}

/// Reads the facts of an input object: `{ "facts": [...] }`. Facts that do not read are left out.
pub fn facts_of(input: &Value) -> Vec<Fact> {
    match input.get("facts") {
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|f| serde_json::from_value(f.clone()).ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// Reads a demand of an input object: `{ "demand": [[units, quantity], ...] }`.
pub fn demand_of(input: &Value) -> Option<Vec<(u32, u32)>> {
    let list = input.get("demand")?.as_array()?;
    let mut out = Vec::new();
    for e in list {
        let n = e.get(0)?.as_u64()?;
        let q = e.get(1)?.as_u64()?;
        out.push((u32::try_from(n).ok()?, u32::try_from(q).ok()?));
    }
    Some(out)
}
