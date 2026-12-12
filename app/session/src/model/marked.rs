//! The parts list, the checks and the units of a model with marks, and their
//! JSON shapes for the MCP server.

use cgeocad_model_tree::{Bounds, Fact, Finding, Level, Model, Unit};
use cgeocad_parts_list::{Group, JoinedRow, Mark, groups, join, rows_from_marks};
use serde_json::{Value as Json, json};

/// The rows of the parts list of a model.
#[derive(Clone, Debug, Default)]
pub struct PartsList {
    /// The joined rows, in the order of the groups.
    pub rows: Vec<JoinedRow>,
    /// Problems of marks with bad data, with the fact id.
    pub notes: Vec<String>,
}

impl PartsList {
    /// The rows in the groups buy, cut, print and own.
    pub fn groups(&self) -> Vec<Group> {
        groups(&self.rows)
    }

    /// The index of the row that holds `fact`.
    pub fn row_of(&self, fact: u32) -> Option<usize> {
        self.rows.iter().position(|r| r.facts.contains(&fact))
    }
}

/// The marks of the facts for the parts list. `sizes` has the bounds of
/// each fact (see `cgeocad_model_tree::fact_sizes`), or `None`.
pub fn marks(model: &Model, sizes: &[Option<Bounds>]) -> Vec<Mark> {
    (model.facts.iter())
        .map(|f| Mark {
            kind: f.kind.clone(),
            data: f.data.clone(),
            size: (sizes.get(f.id as usize).copied().flatten())
                .map(|b| b.size().to_vec())
                .unwrap_or_default(),
            fact: f.id,
            object: String::new(),
        })
        .collect()
}

/// The parts list of the core kinds `part`, `sheet` and `hardware`: equal
/// rows joined, in the groups buy, cut, print and own.
pub fn parts_list(model: &Model, sizes: &[Option<Bounds>]) -> PartsList {
    let r = rows_from_marks(&marks(model, sizes));
    let rows = groups(&join(&r.rows))
        .into_iter()
        .flat_map(|g| g.rows)
        .collect();
    PartsList {
        rows,
        notes: r.notes,
    }
}

/// The checks of a model: the `warn` and `note` marks, what the reader
/// found, the notes of the parts list and `more` (for example the notes of
/// the unit values). Warnings come first.
pub fn checks(model: &Model, list: &PartsList, more: &[Finding]) -> Vec<Finding> {
    let mut out: Vec<Finding> = model.findings.clone();
    for n in &list.notes {
        let fact = n
            .strip_prefix("fact ")
            .and_then(|r| r.split(':').next())
            .and_then(|t| t.trim().parse::<u32>().ok());
        out.push(Finding {
            level: Level::Note,
            code: "list-mark".into(),
            text: n
                .split_once(": ")
                .map_or(n.as_str(), |(_, t)| t)
                .to_string(),
            facts: fact.into_iter().collect(),
        });
    }
    out.extend(more.iter().cloned());
    out.sort_by_key(|f| f.level != Level::Warning);
    out
}

/// The number of warnings in `checks`.
pub fn warnings(checks: &[Finding]) -> usize {
    checks.iter().filter(|f| f.level == Level::Warning).count()
}

pub fn level_name(l: Level) -> &'static str {
    match l {
        Level::Warning => "warning",
        Level::Note => "note",
    }
}

/// The name of a fact for the 3D view and the Parts card.
pub fn fact_name(f: &Fact) -> String {
    let get = |k: &str| f.get(k).map(str::trim).filter(|t| !t.is_empty());
    match f.kind.as_str() {
        "part" | "hardware" => get("name")
            .or_else(|| get("key"))
            .unwrap_or("Part")
            .to_string(),
        "sheet" => {
            let material = get("material").map(cgeocad_parts_list::material_name);
            format!("Sheet {}", material.unwrap_or_default())
                .trim()
                .to_string()
        }
        // The id of a unit comes from the structure, for example
        // `rack_0_2`. The name shows it with spaces.
        "unit" => format!("Unit {}", get("id").unwrap_or("").replace('_', " "))
            .trim()
            .to_string(),
        k => kind_name(k),
    }
}

/// The name of a fact kind of a plugin for the user: the text after the
/// plugin id, with a capital letter. `slotted-angle/angle` gives `Angle`.
pub fn kind_name(kind: &str) -> String {
    let last = kind
        .rsplit('/')
        .next()
        .unwrap_or(kind)
        .replace(['-', '_'], " ");
    let mut chars = last.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => kind.to_string(),
    }
}

/// The unit that a fact is in: the fact itself when it is a unit, else the
/// nearest unit above it.
pub fn unit_of(model: &Model, fact: u32) -> Option<&Unit> {
    let mut at = Some(fact);
    while let Some(id) = at {
        if let Some(u) = model.units.iter().find(|u| u.fact == id) {
            return Some(u);
        }
        at = model.facts.get(id as usize)?.parent;
    }
    None
}

/// The fact and all facts inside it.
pub fn fact_and_inside(model: &Model, fact: u32) -> Vec<u32> {
    let inside = |f: &Fact| {
        let mut at = Some(f.id);
        while let Some(id) = at {
            if id == fact {
                return true;
            }
            at = model.facts.get(id as usize).and_then(|x| x.parent);
        }
        false
    };
    model
        .facts
        .iter()
        .filter(|f| inside(f))
        .map(|f| f.id)
        .collect()
}

/// `get_parts_list`: `{ "rows": [ { "key", "label", "size", "qty", "make",
/// "facts" } ] }`.
pub fn parts_list_json(list: &PartsList) -> Json {
    cgeocad_parts_list::to_json(&list.rows, None)
}

/// `get_checks`: `{ "findings": [ { "level", "code", "text", "facts" } ] }`.
pub fn checks_json(checks: &[Finding]) -> Json {
    json!({
        "findings": checks.iter().map(|f| json!({
            "level": level_name(f.level),
            "code": f.code,
            "text": f.text,
            "facts": f.facts,
        })).collect::<Vec<_>>()
    })
}

/// `get_units`: `{ "units": [ { "id", "fields": [ { "key", "type",
/// "default", "value" } ] } ] }`. `value` is the value that the model used.
/// `fact` is added: the fact of the unit.
pub fn units_json(units: &[Unit]) -> Json {
    json!({
        "units": units.iter().map(|u| json!({
            "id": u.id,
            "fact": u.fact,
            "fields": u.fields.iter().map(|f| json!({
                "key": f.key,
                "type": f.kind,
                "default": f.default,
                "value": f.value.clone().unwrap_or_else(|| f.default.clone()),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>()
    })
}
