//! The analysis of the sheet facts: the plan, the parts list rows and the findings.

use crate::facts::{Part, Settings, parts};
use crate::input::{Grain, StockGrain, same_material};
use crate::plan::{Plan, fmt, plan};
use cgeocad_plugin_api::{Analysis, Fact, Finding, Level, Make, MaterialUse, PartRow};

/// All that the analysis, the panels and the documents need.
#[derive(Clone, Debug)]
pub struct Report {
    /// The settings.
    pub settings: Settings,
    /// The different parts.
    pub parts: Vec<Part>,
    /// The sheet plan.
    pub plan: Plan,
    /// The findings of the facts and of the plan.
    pub findings: Vec<Finding>,
}

/// The key of the material use of a sheet material, for example `sheet-plywood-18`. The price book uses it.
pub fn material_key(material: &str, thickness: f64) -> String {
    format!("sheet-{}-{}", material.to_lowercase(), fmt(thickness))
}

/// Makes the plan of the sheet facts. Gives an error text when the sheet data of the settings does not read. A
/// part of a material whose stock sheets have no grain can turn.
pub fn run(facts: &[Fact], settings: &Settings) -> Result<Report, String> {
    let stock = settings.stock()?;
    let (mut parts, mut findings) = parts(facts, settings);
    for p in &mut parts {
        let grain = stock
            .sheets
            .iter()
            .any(|s| same_material(&s.material, &p.part.material) && s.grain != StockGrain::None);
        if !grain {
            p.part.grain = Grain::Free;
        }
    }
    let list: Vec<_> = parts.iter().map(|p| p.part.clone()).collect();
    let plan = plan(&list, &stock);
    for f in &plan.findings {
        findings.push(Finding {
            level: match f.level {
                crate::plan::Level::Warning => Level::Warning,
                crate::plan::Level::Note => Level::Note,
            },
            code: f.code.clone(),
            text: f.text.clone(),
            facts: f.facts.clone(),
        });
    }
    Ok(Report {
        settings: settings.clone(),
        parts,
        plan,
        findings,
    })
}

impl Report {
    /// The facts of the parts of one material and thickness.
    fn facts_of(&self, material: &str, thickness: f64) -> Vec<u32> {
        self.parts
            .iter()
            .filter(|p| p.part.material == material && (p.part.thickness - thickness).abs() < 0.05)
            .flat_map(|p| p.part.facts.iter().copied())
            .collect()
    }

    /// One row for each material and thickness: the whole new sheets to buy. The material use is the area of
    /// these sheets in m2, with the key of [`material_key`].
    pub fn rows(&self) -> Vec<PartRow> {
        self.plan
            .totals
            .iter()
            .filter(|t| t.sheets > 0)
            .map(|t| {
                let [l, w] = t.sheet_size;
                PartRow {
                    key: format!(
                        "sheet-cut/{}/{}x{}",
                        material_key(&t.material, t.thickness),
                        fmt(l),
                        fmt(w)
                    ),
                    label: format!("Sheet {}", sheet_name(&t.material, &fmt(t.thickness))),
                    size: format!("{} x {} x {}", fmt(l), fmt(w), fmt(t.thickness)),
                    qty: t.sheets as f64,
                    make: Make::Buy,
                    uses: vec![MaterialUse {
                        key: material_key(&t.material, t.thickness),
                        amount: t.sheets as f64 * l * w / 1e6,
                        unit: "m2".into(),
                    }],
                    facts: self.facts_of(&t.material, t.thickness),
                }
            })
            .collect()
    }

    /// The result of `analyze`.
    pub fn analysis(&self) -> Analysis {
        Analysis {
            rows: self.rows(),
            findings: self.findings.clone(),
            overlays: Vec::new(),
        }
    }

    /// The number of new sheets of the plan.
    pub fn new_sheets(&self) -> u32 {
        self.plan.totals.iter().map(|t| t.sheets).sum()
    }
}

/// The name of a sheet of `material` with the thickness `t` in mm, for
/// example `osb 8 mm`. A material text that ends with its thickness, as
/// `osb-8`, shows the thickness one time. This is the rule of the core
/// rows (`cgeocad_parts_list::sheet_label`).
pub(crate) fn sheet_name(material: &str, t: &str) -> String {
    let name = (material.strip_suffix(t))
        .and_then(|m| m.strip_suffix(['-', '_', ' ']))
        .map(str::trim_end)
        .filter(|m| !m.is_empty())
        .unwrap_or(material);
    format!("{name} {t} mm")
}
