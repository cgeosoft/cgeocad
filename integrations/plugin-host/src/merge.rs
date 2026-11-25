//! The merge of the plugin results into the core parts list, the checks and the 3D view.
//!
//! A plugin row replaces the core rows of the facts that it lists. So nothing counts two times: the cabinet
//! plugin counts the slides in pairs and the hinges by door height, and the core rows of these hardware marks
//! go out. Rows of different plugins do not replace each other.

use cgeocad_plugin_api::{Analysis, Fact, Finding, Level, Overlay, PartRow};
use std::collections::{HashMap, HashSet};

/// The rows, findings and overlays of the core and the plugins together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Merged {
    /// The rows of the parts list, before the join.
    pub rows: Vec<cgeocad_parts_list::PartRow>,
    /// The findings with their source: `core` or the plugin id.
    pub findings: Vec<(String, Finding)>,
    /// The overlays for the 3D view with the plugin id.
    pub overlays: Vec<(String, Overlay)>,
    /// Notes of the host, for example an overlay that does not read.
    pub notes: Vec<String>,
}

/// The make of the contract as the make of the parts list.
pub fn make_of(m: cgeocad_plugin_api::Make) -> cgeocad_parts_list::Make {
    match m {
        cgeocad_plugin_api::Make::Buy => cgeocad_parts_list::Make::Buy,
        cgeocad_plugin_api::Make::Cut => cgeocad_parts_list::Make::Cut,
        cgeocad_plugin_api::Make::Print => cgeocad_parts_list::Make::Print,
        cgeocad_plugin_api::Make::Own => cgeocad_parts_list::Make::Own,
    }
}

/// The make of the parts list as the make of the contract.
pub fn make_to_api(m: cgeocad_parts_list::Make) -> cgeocad_plugin_api::Make {
    match m {
        cgeocad_parts_list::Make::Buy => cgeocad_plugin_api::Make::Buy,
        cgeocad_parts_list::Make::Cut => cgeocad_plugin_api::Make::Cut,
        cgeocad_parts_list::Make::Print => cgeocad_plugin_api::Make::Print,
        cgeocad_parts_list::Make::Own => cgeocad_plugin_api::Make::Own,
    }
}

/// A row of a plugin as a row of the parts list. The kind is the plugin id. The object is the object of the
/// first fact of the row.
pub fn row_of(
    plugin: &str,
    r: &PartRow,
    objects: &HashMap<u32, &str>,
) -> cgeocad_parts_list::PartRow {
    cgeocad_parts_list::PartRow {
        key: r.key.clone(),
        label: r.label.clone(),
        size: r.size.clone(),
        qty: r.qty,
        make: make_of(r.make),
        uses: r
            .uses
            .iter()
            .map(|u| cgeocad_parts_list::MaterialUse {
                key: u.key.clone(),
                amount: u.amount,
                unit: u.unit.clone(),
            })
            .collect(),
        facts: r.facts.clone(),
        object: r
            .facts
            .iter()
            .find_map(|f| objects.get(f))
            .map(|o| o.to_string())
            .unwrap_or_default(),
        kind: plugin.to_string(),
    }
}

/// A row of the parts list in the form of the contract, for a plugin that reads rows (`price-list`).
pub fn row_to_api(r: &cgeocad_parts_list::PartRow) -> PartRow {
    PartRow {
        key: r.key.clone(),
        label: r.label.clone(),
        size: r.size.clone(),
        qty: r.qty,
        make: make_to_api(r.make),
        uses: r
            .uses
            .iter()
            .map(|u| cgeocad_plugin_api::MaterialUse {
                key: u.key.clone(),
                amount: u.amount,
                unit: u.unit.clone(),
            })
            .collect(),
        facts: r.facts.clone(),
    }
}

/// The rows of the core and the plugins: the core rows of the facts that a plugin row lists go out, and the
/// plugin rows come after the core rows that stay, in the order of `plugins`.
pub fn merge_rows(
    core: Vec<cgeocad_parts_list::PartRow>,
    plugins: &[(String, Vec<PartRow>)],
    facts: &[Fact],
) -> Vec<cgeocad_parts_list::PartRow> {
    let objects: HashMap<u32, &str> = facts.iter().map(|f| (f.id, f.object.as_str())).collect();
    let taken: HashSet<u32> = plugins
        .iter()
        .flat_map(|(_, rows)| rows.iter().flat_map(|r| r.facts.iter().copied()))
        .collect();
    let mut out: Vec<cgeocad_parts_list::PartRow> = core
        .into_iter()
        .filter(|r| !r.facts.iter().any(|f| taken.contains(f)))
        .collect();
    for (id, rows) in plugins {
        out.extend(rows.iter().map(|r| row_of(id, r, &objects)));
    }
    out
}

/// The core findings of the model tree in the form of the contract.
pub fn core_findings(findings: &[cgeocad_model_tree::Finding]) -> Vec<Finding> {
    findings
        .iter()
        .map(|f| Finding {
            level: match f.level {
                cgeocad_model_tree::Level::Warning => Level::Warning,
                cgeocad_model_tree::Level::Note => Level::Note,
            },
            code: f.code.clone(),
            text: f.text.clone(),
            facts: f.facts.clone(),
        })
        .collect()
}

/// Merges the results: rows with [`merge_rows`], the findings of the core first, warnings before notes in
/// each source, and the overlays that read.
pub fn merge(
    core_rows: Vec<cgeocad_parts_list::PartRow>,
    core_findings: &[Finding],
    analyses: &[(String, Analysis)],
    facts: &[Fact],
) -> Merged {
    let rows: Vec<(String, Vec<PartRow>)> = analyses
        .iter()
        .map(|(id, a)| (id.clone(), a.rows.clone()))
        .collect();
    let mut m = Merged {
        rows: merge_rows(core_rows, &rows, facts),
        ..Merged::default()
    };
    let mut add = |source: &str, list: &[Finding]| {
        let mut l: Vec<&Finding> = list.iter().collect();
        l.sort_by_key(|f| f.level != Level::Warning);
        m.findings
            .extend(l.into_iter().map(|f| (source.to_string(), f.clone())));
    };
    add("core", core_findings);
    for (id, a) in analyses {
        add(id, &a.findings);
    }
    for (id, a) in analyses {
        for (i, o) in a.overlays.iter().enumerate() {
            match Overlay::from_value(o) {
                Ok(o) => m.overlays.push((id.clone(), o)),
                Err(e) => m
                    .notes
                    .push(format!("{id}: overlay {i} does not read: {e}")),
            }
        }
    }
    m
}
