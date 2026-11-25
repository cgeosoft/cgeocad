//! The sheet data file (`data/sheets.yml`).

use crate::input::{Offcut, SheetSize, Stock, StockGrain};
use serde_json::Value;

/// The generic sheet data that comes with the plugin.
pub const SHEETS_YML: &str = include_str!("../data/sheets.yml");

/// The newest version of the sheet data file that this code reads.
const VERSION: u64 = 1;

fn num(v: &Value, what: &str) -> Result<f64, String> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{what} must be a number"))
}

fn grain(v: Option<&Value>) -> Result<StockGrain, String> {
    match v.and_then(Value::as_str) {
        None => Ok(StockGrain::None),
        Some("none") => Ok(StockGrain::None),
        Some("length") => Ok(StockGrain::Length),
        Some("width") => Ok(StockGrain::Width),
        Some(other) => Err(format!("grain \"{other}\" is not none, length or width")),
    }
}

/// Reads a sheet data file. The file has `cgeocad_sheets: 1`, `kerf`, `trim`,
/// an optional `min_offcut`, a list `materials` (each with `material`,
/// `grain`, `sizes` as `[length, width]` and `thicknesses`) and an optional
/// list `offcuts`. Each size goes with each thickness of its material.
pub fn stock_from_yaml(text: &str) -> Result<Stock, String> {
    let root: Value =
        serde_yaml_ng::from_str(text).map_err(|e| format!("sheet data is not valid YAML: {e}"))?;
    let obj = root.as_object().ok_or("sheet data must be a mapping")?;
    let version = obj
        .get("cgeocad_sheets")
        .and_then(Value::as_u64)
        .ok_or("sheet data has no cgeocad_sheets version")?;
    if version > VERSION {
        return Err(format!(
            "sheet data version {version} is newer than this plugin ({VERSION})"
        ));
    }
    let mut stock = Stock::default();
    if let Some(k) = obj.get("kerf") {
        stock.kerf = num(k, "kerf")?;
    }
    if let Some(t) = obj.get("trim") {
        stock.trim = num(t, "trim")?;
    }
    if let Some(m) = obj.get("min_offcut") {
        let a = m
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or("min_offcut must be [length, width]")?;
        stock.min_offcut = [num(&a[0], "min_offcut")?, num(&a[1], "min_offcut")?];
    }
    for m in obj
        .get("materials")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = m
            .get("material")
            .and_then(Value::as_str)
            .ok_or("each material needs a name")?;
        let g = grain(m.get("grain"))?;
        let sizes = m
            .get("sizes")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{name} has no sizes"))?;
        let thick = m
            .get("thicknesses")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{name} has no thicknesses"))?;
        for t in thick {
            let t = num(t, "thickness")?;
            for s in sizes {
                let a = s
                    .as_array()
                    .filter(|a| a.len() == 2)
                    .ok_or("a size must be [length, width]")?;
                stock.sheets.push(SheetSize {
                    material: name.to_string(),
                    thickness: t,
                    length: num(&a[0], "length")?,
                    width: num(&a[1], "width")?,
                    grain: g,
                });
            }
        }
    }
    if let Some(list) = obj.get("offcuts") {
        let offcuts: Vec<Offcut> = serde_json::from_value(list.clone())
            .map_err(|e| format!("offcuts are not valid: {e}"))?;
        stock.offcuts = offcuts;
    }
    Ok(stock)
}
