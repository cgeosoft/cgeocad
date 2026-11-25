//! Sheet parts from the facts of the kind `sheet`, and the settings of the
//! plugin.
//!
//! A `sheet` mark (core library, `cgeocad_sheet(size, material)`) has the
//! data `size` (`[x, y, z]` in mm, the full sheet) and `material` (for
//! example `ply-18`). The smallest of the three sizes is the thickness. The
//! material name is the text before a last `-<number>`, with the short
//! names `ply` and `chip` changed to `plywood` and `chipboard`, so that it
//! agrees with the sheet data. Equal parts (same material, thickness,
//! length, width and shape) are one part with a quantity. The labels are
//! `A`, `B`, ... in the order of the largest part first.

use crate::data::{SHEETS_YML, stock_from_yaml};
use crate::input::{Grain, SheetPart, Stock};
use crate::plan::fmt;
use cgeocad_plugin_api::{Fact, Finding, Level};
use serde_json::Value;

/// The mark kind of a sheet part.
pub const SHEET: &str = "sheet";

/// The settings of the plugin: `{ "kerf", "trim", "sheets", "grain" }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The saw kerf in mm. `None`: the value of the sheet data.
    pub kerf: Option<f64>,
    /// The trim edge in mm. `None`: the value of the sheet data.
    pub trim: Option<f64>,
    /// The sheet data as YAML text. Empty: the data of the plugin.
    pub sheets: String,
    /// `true`: the length of a part goes along the grain of the sheet.
    pub grain: bool,
}

impl Settings {
    /// Reads the settings object. Missing or bad values get the default.
    pub fn from_value(v: &Value) -> Settings {
        let num = |k: &str| {
            v.get(k)
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x >= 0.0)
        };
        Settings {
            kerf: num("kerf"),
            trim: num("trim"),
            sheets: v
                .get("sheets")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            grain: v.get("grain").and_then(Value::as_bool).unwrap_or(true),
        }
    }

    /// The stock: the sheet data with the kerf and the trim of the settings.
    pub fn stock(&self) -> Result<Stock, String> {
        let text = if self.sheets.trim().is_empty() {
            SHEETS_YML
        } else {
            &self.sheets
        };
        let mut stock = stock_from_yaml(text)?;
        if let Some(k) = self.kerf {
            stock.kerf = k;
        }
        if let Some(t) = self.trim {
            stock.trim = t;
        }
        Ok(stock)
    }
}

/// One different part with the shape of its mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The part for the plan.
    pub part: SheetPart,
    /// The shape hash of the first fact. Empty: no mesh.
    pub shape: String,
    /// The axes of the mark frame for length, width and thickness (0 x, 1 y, 2 z).
    pub axes: [usize; 3],
}

/// The material name for the sheet data.
pub fn material_name(text: &str) -> String {
    let t = text.trim();
    let base = match t.rsplit_once('-') {
        Some((a, b)) if !a.is_empty() && b.trim().parse::<f64>().is_ok() => a,
        _ => t,
    };
    match base.to_lowercase().as_str() {
        "ply" => "plywood".into(),
        "chip" => "chipboard".into(),
        _ => base.to_string(),
    }
}

fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The size of a mark: the `size` of the data (a list or a text `[a, b, c]`), else the size of the fact.
fn size_of(f: &Fact) -> Option<[f64; 3]> {
    let list: Vec<f64> = match f.data.get("size") {
        Some(Value::Array(a)) => a.iter().filter_map(number).collect(),
        Some(Value::String(s)) => s
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect(),
        _ => f.size.iter().map(|&x| x as f64).collect(),
    };
    let s: [f64; 3] = list.get(..3)?.try_into().ok()?;
    s.iter().all(|x| x.is_finite() && *x > 0.0).then_some(s)
}

/// The label of the part number `i`: `A` to `Z`, then `AA`, `AB`, ...
pub fn label(i: usize) -> String {
    let mut n = i + 1;
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push((b'A' + (n % 26) as u8) as char);
        n /= 26;
    }
    out.iter().rev().collect()
}

/// The different parts of the facts of the kind `sheet`, and a finding for each sheet fact without a size or a
/// material.
pub fn parts(facts: &[Fact], settings: &Settings) -> (Vec<Part>, Vec<Finding>) {
    let mut out: Vec<Part> = Vec::new();
    let mut bad = Vec::new();
    for f in facts.iter().filter(|f| f.kind == SHEET) {
        let material = f
            .data
            .get("material")
            .and_then(Value::as_str)
            .map(material_name);
        let (Some(size), Some(material)) = (size_of(f), material.filter(|m| !m.is_empty())) else {
            bad.push(f.id);
            continue;
        };
        let mut axes = [0, 1, 2];
        axes.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
        let (l, w, t) = (size[axes[0]], size[axes[1]], size[axes[2]]);
        let same = |p: &Part| {
            p.part.material == material
                && (p.part.thickness - t).abs() < 0.05
                && (p.part.length - l).abs() < 0.05
                && (p.part.width - w).abs() < 0.05
                && p.shape == f.shape
        };
        match out.iter_mut().find(|p| same(p)) {
            Some(p) => {
                p.part.quantity += 1;
                p.part.facts.push(f.id);
            }
            None => out.push(Part {
                part: SheetPart {
                    id: String::new(),
                    label: String::new(),
                    material,
                    thickness: t,
                    length: l,
                    width: w,
                    quantity: 1,
                    grain: if settings.grain {
                        Grain::Fixed
                    } else {
                        Grain::Free
                    },
                    facts: vec![f.id],
                },
                shape: f.shape.clone(),
                axes,
            }),
        }
    }
    out.sort_by(|a, b| (b.part.length * b.part.width).total_cmp(&(a.part.length * a.part.width)));
    for (i, p) in out.iter_mut().enumerate() {
        p.part.label = label(i);
        p.part.id = format!(
            "{}-{}-{}x{}-{}",
            p.part.material,
            fmt(p.part.thickness),
            fmt(p.part.length),
            fmt(p.part.width),
            p.part.label
        );
    }
    let mut findings = Vec::new();
    if !bad.is_empty() {
        findings.push(Finding {
            level: Level::Warning,
            code: "sheet-data".into(),
            text: format!(
                "{} sheet parts have no size or no material. The plan does not include them.",
                bad.len()
            ),
            facts: bad,
        });
    }
    (out, findings)
}
