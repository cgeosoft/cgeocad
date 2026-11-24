//! CSV, Markdown and JSON text of a parts list.

use serde_json::{Value, json};

use crate::marks::num;
use crate::row::{JoinedRow, groups};
use crate::totals::Totals;

/// Writes joined rows as CSV (RFC 4180, lines end with CR LF). Columns:
/// `make,label,size,qty,key`. A field with a comma, a quote or a line end
/// is in quotes.
pub fn to_csv(rows: &[JoinedRow]) -> String {
    let mut out = String::from("make,label,size,qty,key\r\n");
    for r in rows {
        let fields = [
            r.make.as_str().to_string(),
            r.label.clone(),
            r.size.clone(),
            num(r.qty),
            r.key.clone(),
        ];
        let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

fn csv_field(f: &str) -> String {
    if f.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", f.replace('"', "\"\""))
    } else {
        f.to_string()
    }
}

/// Writes joined rows as Markdown: one heading and one table for each make
/// group, then the totals when given. `currency` goes after each amount.
pub fn to_markdown(rows: &[JoinedRow], totals: Option<&Totals>, currency: &str) -> String {
    let mut out = String::new();
    for g in groups(rows) {
        out.push_str(&format!(
            "## {}\n\n| Part | Size | Qty |\n|---|---|---:|\n",
            g.make.title()
        ));
        for r in &g.rows {
            out.push_str(&format!(
                "| {} | {} | {} |\n",
                md_cell(&r.label),
                md_cell(&r.size),
                num(r.qty)
            ));
        }
        out.push('\n');
    }
    if let Some(t) = totals {
        let money = |v: f64| {
            if currency.is_empty() {
                format!("{v:.2}")
            } else {
                format!("{v:.2} {}", md_cell(currency))
            }
        };
        out.push_str("## Totals\n\n");
        out.push_str(&format!(
            "- Net: {}\n- Buy: {}\n",
            money(t.net),
            money(t.buy)
        ));
        if t.missing_rows > 0 {
            let s = if t.missing_rows == 1 {
                "row has"
            } else {
                "rows have"
            };
            out.push_str(&format!(
                "- {} {s} no price. The totals do not include them.\n",
                t.missing_rows
            ));
        }
        out.push('\n');
    }
    out
}

/// Escapes a Markdown table cell: `|` and `\` get a backslash, line ends become spaces.
fn md_cell(t: &str) -> String {
    t.replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace(['\r', '\n'], " ")
}

fn qty_value(q: f64) -> Value {
    if q.fract() == 0.0 && q.abs() < 9.0e15 {
        json!(q as i64)
    } else {
        json!(q)
    }
}

/// Gives the JSON shape of the MCP tool `get_parts_list`:
/// `{ "rows": [ { "key", "label", "size", "qty", "make", "facts" } ] }`.
/// With totals, the key `totals` is added:
/// `{ "net", "buy", "missing_rows", "counted_rows", "lines": [ { "key", "amount", "unit", "state", "packs", "net", "buy" } ] }`.
pub fn to_json(rows: &[JoinedRow], totals: Option<&Totals>) -> Value {
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "key": r.key,
                "label": r.label,
                "size": r.size,
                "qty": qty_value(r.qty),
                "make": r.make.as_str(),
                "facts": r.facts,
            })
        })
        .collect();
    let mut v = json!({ "rows": rows });
    if let Some(t) = totals {
        v["totals"] = serde_json::to_value(t).unwrap_or(Value::Null);
    }
    v
}
