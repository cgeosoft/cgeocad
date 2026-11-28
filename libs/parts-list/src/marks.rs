//! Rows from the marks of the core kinds `part`, `sheet` and `hardware`.

use crate::row::{Make, MaterialUse, PartRow};

/// The data of one mark, as the caller reads it from the model tree.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mark {
    /// The mark kind, for example `part`, `sheet` or `hardware`.
    pub kind: String,
    /// The keys and values of the mark, in the order of the mark.
    pub data: Vec<(String, String)>,
    /// The bounds of the marked part in the frame of the mark, in mm. Can be empty.
    pub size: Vec<f64>,
    /// The id of the fact.
    pub fact: u32,
    /// The id of the project object. Empty for a single model.
    pub object: String,
}

impl Mark {
    /// Gives the value of a key, or `None`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.data
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// The rows from a list of marks, and notes about marks with bad data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkRows {
    /// One row for each part mark, in the order of the marks.
    pub rows: Vec<PartRow>,
    /// One text for each problem, with the fact id.
    pub notes: Vec<String>,
}

/// The mark kinds that make rows in the core.
pub const CORE_KINDS: [&str; 3] = ["part", "sheet", "hardware"];

/// Makes the rows of the core kinds. Marks of other kinds give no row and no
/// note: plugins make their rows, and `unit`, `field`, `warn` and `note` are
/// not parts.
///
/// - `part`: keys `name`, `make` (default `print`) and `size` (a number or a
///   list like `[20, 30, 5]`; else the mark size). Row key `part/<name>/<size>/<make>`.
/// - `sheet`: keys `size` (three values; else the mark size) and `material`.
///   The values are sorted, largest first. The smallest is the thickness.
///   Row key `sheet/<material>/<thickness>/<a>x<b>`, make `cut`, one use of
///   `sheet/<material>/<thickness>` in `m2`.
/// - `hardware`: keys `key`, `name` (default the key) and `qty` (default 1).
///   Row key `hardware/<key>`, make `buy`, one use of `<key>` in `pcs`.
pub fn rows_from_marks(marks: &[Mark]) -> MarkRows {
    let mut out = MarkRows::default();
    for m in marks {
        match row_from_mark(m) {
            Ok(Some(r)) => out.rows.push(r),
            Ok(None) => {}
            Err(e) => out.notes.push(format!("fact {}: {e}", m.fact)),
        }
    }
    out
}

/// Makes the row of one mark of a core kind. Gives `Ok(None)` for other
/// kinds and an error text for bad data.
pub fn row_from_mark(m: &Mark) -> Result<Option<PartRow>, String> {
    let base =
        |key: String, label: String, size: String, make: Make, qty: f64, uses: Vec<MaterialUse>| {
            PartRow {
                key,
                label,
                size,
                qty,
                make,
                uses,
                facts: vec![m.fact],
                object: m.object.clone(),
                kind: m.kind.clone(),
            }
        };
    match m.kind.as_str() {
        "part" => {
            let name = m
                .get("name")
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .ok_or("a part has no name")?;
            let make = match m.get("make") {
                None => Make::Print,
                Some(t) => {
                    Make::parse(t).ok_or_else(|| format!("unknown make {t:?} of part {name:?}"))?
                }
            };
            let size = match m.get("size") {
                Some(t) => size_text(
                    &parse_numbers(t).ok_or_else(|| format!("bad size {t:?} of part {name:?}"))?,
                ),
                None => size_text(&m.size),
            };
            let key = format!("part/{name}/{size}/{}", make.as_str());
            Ok(Some(base(
                key,
                name.to_string(),
                size,
                make,
                1.0,
                Vec::new(),
            )))
        }
        "sheet" => {
            let mut v = match m.get("size") {
                Some(t) => parse_numbers(t).ok_or_else(|| format!("bad sheet size {t:?}"))?,
                None => m.size.clone(),
            };
            if v.len() != 3 || v.iter().any(|x| !x.is_finite() || *x <= 0.0) {
                return Err(format!("a sheet needs three sizes above 0, not {v:?}"));
            }
            v.sort_by(|a, b| b.total_cmp(a));
            let material = m
                .get("material")
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .unwrap_or("sheet");
            let t = num(v[2]);
            let use_key = format!("sheet/{material}/{t}");
            let size = format!("{} x {}", num(v[0]), num(v[1]));
            let area = v[0] * v[1] / 1e6;
            let key = format!("sheet/{material}/{t}/{}x{}", num(v[0]), num(v[1]));
            let label = sheet_label(material, &t);
            let uses = vec![MaterialUse {
                key: use_key,
                amount: area,
                unit: "m2".into(),
            }];
            Ok(Some(base(key, label, size, Make::Cut, 1.0, uses)))
        }
        "hardware" => {
            let key = m
                .get("key")
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .ok_or("hardware has no key")?;
            let name = m
                .get("name")
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or(key);
            let qty = match m.get("qty") {
                None => 1.0,
                Some(t) => t
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|q| q.is_finite() && *q >= 0.0)
                    .ok_or_else(|| format!("bad qty {t:?} of {key:?}"))?,
            };
            let uses = vec![MaterialUse {
                key: key.to_string(),
                amount: qty,
                unit: "pcs".into(),
            }];
            // A size of numbers gets the size text of the list; other text
            // stays as it is, for example "M8 x 16".
            let size = m
                .get("size")
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(|t| parse_numbers(t).map_or_else(|| t.to_string(), |v| size_text(&v)))
                .unwrap_or_default();
            Ok(Some(base(
                format!("hardware/{key}"),
                name.to_string(),
                size,
                Make::Buy,
                qty,
                uses,
            )))
        }
        _ => Ok(None),
    }
}

/// Reads a number (`18`) or a list of numbers as OpenSCAD writes it
/// (`[600, 400, 18]`). Gives `None` for other text.
/// The label of a sheet of `material` with the thickness `t` in mm, for
/// example `osb 8 mm`. A material text that ends with its thickness, as
/// `osb-8` or `ply_18`, shows the thickness one time. The key of the row
/// keeps the full material text.
pub fn sheet_label(material: &str, t: &str) -> String {
    let name = (material.strip_suffix(t))
        .and_then(|m| m.strip_suffix(['-', '_', ' ']))
        .map(str::trim_end)
        .filter(|m| !m.is_empty())
        .unwrap_or(material);
    format!("{name} {t} mm")
}

/// The name of the material text `material` for the user: a text that
/// ends with a number, as `osb-8`, is the material and its thickness in
/// mm (`osb 8 mm`). Another text stays.
pub fn material_name(material: &str) -> String {
    let digits = material
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map_or(0, |i| i + 1);
    let (head, t) = material.split_at(digits);
    let name = head.strip_suffix(['-', '_', ' ']).map(str::trim_end);
    match name {
        Some(name) if !name.is_empty() && t.parse::<f64>().is_ok() => format!("{name} {t} mm"),
        _ => material.to_string(),
    }
}

pub fn parse_numbers(text: &str) -> Option<Vec<f64>> {
    let t = text.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(t);
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    inner
        .split(',')
        .map(|p| p.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect()
}

/// Writes sizes as `600 x 400 x 18`.
pub fn size_text(values: &[f64]) -> String {
    values
        .iter()
        .map(|v| num(*v))
        .collect::<Vec<_>>()
        .join(" x ")
}

/// Writes a number with at most 3 decimals and no zeros at the end.
pub fn num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let mut t = format!("{v:.3}");
    if t.contains('.') {
        while t.ends_with('0') {
            t.pop();
        }
        if t.ends_with('.') {
            t.pop();
        }
    }
    if t == "-0" { "0".into() } else { t }
}
