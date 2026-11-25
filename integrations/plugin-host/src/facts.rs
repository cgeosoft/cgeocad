//! Facts for plugins: the facts of `cgeocad_model_tree` in the form of the contract, and which facts each
//! plugin gets.
//!
//! Routing rules:
//!
//! 1. A plugin owns the kinds of the `marks` patterns of its manifest and the kinds of its `describe`. For
//!    example `slotted-angle/*`, and `sheet` for `sheet-cut`.
//! 2. It gets the facts of its own kinds, and the facts of the core kinds (`part`, `sheet`, `hardware`,
//!    `unit`, `field`, `warn`, `note`) in the same tree as one of its own facts: below the same top fact.
//!    For example the cabinet plugin gets the unit, the fields and the hardware of its drawers.
//! 3. A plugin that owns no kind (`price-list`) gets no facts. It gets the merged rows in its settings.

use cgeocad_model_tree::{Bounds, Model};
use cgeocad_plugin_api::{Describe, Fact, Manifest};
use serde_json::{Map, Number, Value};
use std::collections::{HashMap, HashSet};

/// The mark kinds of the core.
pub const CORE_KINDS: [&str; 7] = ["part", "sheet", "hardware", "unit", "field", "warn", "note"];

/// A value of a mark as JSON: a number when the text is a finite number, a bool for `true` and `false`, else
/// the text. A list such as `[600, 400, 18]` stays text: the plugins read both forms.
pub fn mark_value(v: &str) -> Value {
    match v {
        "true" => return Value::Bool(true),
        "false" => return Value::Bool(false),
        _ => {}
    }
    match v.trim().parse::<f64>() {
        Ok(x) if x.is_finite() && !v.trim().is_empty() => Number::from_f64(x)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(v.into())),
        _ => Value::String(v.into()),
    }
}

/// The facts of a model tree in the form of the contract.
///
/// `sizes` is the result of [`cgeocad_model_tree::fact_sizes`] when the shapes are built: the `size` of a fact is
/// the size of its bounds. Without it, or for a fact without bounds, the size is empty. `object` is the id of
/// the project object of all facts. It is empty for a single model.
pub fn facts_from_model(
    model: &Model,
    sizes: Option<&[Option<Bounds>]>,
    object: &str,
) -> Vec<Fact> {
    model
        .facts
        .iter()
        .map(|f| {
            let mut data = Map::new();
            for (k, v) in &f.data {
                data.insert(k.clone(), mark_value(v));
            }
            let size = sizes
                .and_then(|s| s.get(f.id as usize).copied().flatten())
                .map(|b| b.size().iter().map(|&x| x as f32).collect())
                .unwrap_or_default();
            Fact {
                id: f.id,
                parent: f.parent,
                kind: f.kind.clone(),
                data: Value::Object(data),
                color: f.color.map(|c| c.to_vec()).unwrap_or_default(),
                matrix: f.matrix.iter().map(|&x| x as f32).collect(),
                shape: f.shape.clone(),
                size,
                cut: f.cut,
                object: object.into(),
            }
        })
        .collect()
}

/// The facts of more objects in one list: the ids of each object after the first move up, so that the ids
/// stay unique. The parents move with them.
pub fn join_objects(objects: Vec<Vec<Fact>>) -> Vec<Fact> {
    let mut out = Vec::new();
    let mut offset = 0u32;
    for list in objects {
        let n = list.iter().map(|f| f.id + 1).max().unwrap_or(0);
        for mut f in list {
            f.id += offset;
            f.parent = f.parent.map(|p| p + offset);
            out.push(f);
        }
        offset += n;
    }
    out
}

/// The kinds of a plugin: the `marks` patterns of the manifest and the kinds of `describe`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kinds {
    patterns: Vec<String>,
    exact: Vec<String>,
}

impl Kinds {
    /// The kinds of a manifest and a describe answer.
    pub fn of(manifest: &Manifest, describe: &Describe) -> Kinds {
        Kinds {
            patterns: manifest
                .scad
                .as_ref()
                .map(|s| s.marks.clone())
                .unwrap_or_default(),
            exact: describe.kinds.keys().cloned().collect(),
        }
    }

    /// Tells if the plugin owns no kind. Such a plugin gets the rows, not the facts.
    pub fn is_empty(&self) -> bool {
        self.patterns.is_empty() && self.exact.is_empty()
    }

    /// Tells if the plugin owns a kind.
    pub fn owns(&self, kind: &str) -> bool {
        self.exact.iter().any(|k| k == kind)
            || self.patterns.iter().any(|m| match m.strip_suffix('*') {
                Some(start) => kind.starts_with(start),
                None => kind == m,
            })
    }
}

/// The facts that a plugin gets, with the rules of the module text. The order and the ids stay.
pub fn route(kinds: &Kinds, facts: &[Fact]) -> Vec<Fact> {
    if kinds.is_empty() {
        return Vec::new();
    }
    let by_id: HashMap<u32, &Fact> = facts.iter().map(|f| (f.id, f)).collect();
    let top = |f: &Fact| {
        let mut at = f;
        let mut steps = 0;
        while let Some(p) = at.parent.and_then(|p| by_id.get(&p)) {
            at = p;
            steps += 1;
            if steps > facts.len() {
                break;
            }
        }
        (at.object.clone(), at.id)
    };
    let tops: HashSet<(String, u32)> = facts
        .iter()
        .filter(|f| kinds.owns(&f.kind))
        .map(top)
        .collect();
    facts
        .iter()
        .filter(|f| {
            kinds.owns(&f.kind) || (CORE_KINDS.contains(&f.kind.as_str()) && tops.contains(&top(f)))
        })
        .cloned()
        .collect()
}

/// A value of the data of a fact as the text of the mark.
fn data_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The facts as marks of `cgeocad_parts_list`, for the rows of the core ([`cgeocad_parts_list::rows_from_marks`]).
pub fn marks_of(facts: &[Fact]) -> Vec<cgeocad_parts_list::Mark> {
    facts
        .iter()
        .map(|f| cgeocad_parts_list::Mark {
            kind: f.kind.clone(),
            data: f
                .data
                .as_object()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), data_text(v))).collect())
                .unwrap_or_default(),
            size: f.size.iter().map(|&x| x as f64).collect(),
            fact: f.id,
            object: f.object.clone(),
        })
        .collect()
}

/// The rows of the core kinds `part`, `sheet` and `hardware` of the facts, and notes for bad marks.
pub fn core_rows(facts: &[Fact]) -> cgeocad_parts_list::MarkRows {
    cgeocad_parts_list::rows_from_marks(&marks_of(facts))
}
