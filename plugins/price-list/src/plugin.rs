//! The [`Plugin`] of the price list plugin.
//!
//! The input of `act` and `document` is the input object of [`crate::contract`]. The books come from the store.
//!
//! | Action | More input | Answer |
//! |---|---|---|
//! | `get_price_items` | `filter`: `missing` (default), `old` or `all` | The shape of [`crate::get_price_items`] |
//! | `propose_prices` | `offers` (see [`crate::parse_proposals`]) | `{ proposed, same, accepted, refused, marked }` |
//! | `set_preferred_shops` | `shops`: `[{ name, town }]` | `{ shops }` |
//! | `accept_all` | - | `{ accepted, kept }` (item keys) |
//! | `paste_price` | `key`, `text`, `shop` (optional) | `{ key, shop }` |
//! | `import_csv` | `text`, `shop` (for rows without one) | `{ proposed, same, accepted, refused, marked, warnings }` |
//! | `export_csv` | `separator` (default `;`) | `{ text }` |
//! | `export_markdown` | - | `{ text }` |
//!
//! The document `shopping-list` gives `{ "pages": [...] }`: A4 pages at 1:1. `analyze` gives no rows. Its findings
//! tell the rows with no price (`price-missing`), with an old price (`price-old`) and with proposals
//! (`price-proposed`). It reads `rows` and `today` from its settings.

use crate::book::By;
use crate::contract::{
    Books, Settings, facts_by_key, load_books, no_day, rows_of, settings_of, today_of,
};
use crate::csv::{CsvDefaults, export_csv, export_markdown, import_csv};
use crate::events;
use crate::items::{ItemFilter, get_price_items, parse_proposals, set_preferred_shops};
use crate::list::{shopping_list, shopping_list_pages};
use crate::propose::{ProposeOptions, ProposeReport, accept_all, paste_price, propose};
use crate::state::PriceState;
use crate::totals::{Totals, totals};
use cgeocad_plugin_api::{
    Analysis, Describe, Fact, Failure, Finding, Host, Level, Plugin, Setting,
};
use serde_json::{Value, json};

/// The id of the plugin.
pub const ID: &str = "price-list";

/// The price list plugin. It has no state: the books are in the store of the host.
#[derive(Clone, Copy, Debug, Default)]
pub struct PriceList;

/// The settings of the plugin. It reads no marks.
pub fn describe() -> Describe {
    let setting =
        |key: &str, label: &str, kind: &str, unit: Option<&str>, default: Value| Setting {
            key: key.into(),
            label: label.into(),
            kind: kind.into(),
            unit: unit.map(String::from),
            default,
            option_texts: Vec::new(),
        };
    Describe {
        settings: vec![
            setting("max_age", "Old after", "1:1:365", Some("days"), json!(30)),
            setting(
                "auto_accept",
                "Accept proposals without a click",
                "bool",
                None,
                json!(false),
            ),
            setting(
                "currency",
                "Currency of a new price book",
                "text",
                None,
                json!("EUR"),
            ),
        ],
        kinds: Default::default(),
    }
}

fn totals_of(books: &Books, input: &Value, s: &Settings) -> Totals {
    totals(
        &books.merged,
        &rows_of(input),
        &today_of(input).unwrap_or_else(no_day),
        s.max_age,
    )
}

fn report_json(r: &ProposeReport) -> Value {
    json!({
        "proposed": r.proposed,
        "same": r.same,
        "accepted": r.accepted.iter().map(|c| c.key.clone()).collect::<Vec<_>>(),
        "refused": r.refused,
        "marked": r.marked,
    })
}

/// Writes the items of a fill into the target book.
fn save_report(host: &mut dyn Host, books: &Books, input: &Value, r: &ProposeReport) {
    let mut keys: Vec<String> = r.proposed.clone();
    keys.extend(r.accepted.iter().map(|c| c.key.clone()));
    keys.sort();
    keys.dedup();
    if !keys.is_empty() {
        books.save(host, input, &keys, false);
    }
}

fn need_today(input: &Value) -> Result<String, Failure> {
    today_of(input)
        .map(|d| d.to_string())
        .ok_or_else(|| Failure::new("no-date", "The input needs \"today\": YYYY-MM-DD."))
}

fn act(host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
    let s = settings_of(input);
    let mut books = load_books(host, &s);
    let rows = rows_of(input);
    let today = today_of(input).unwrap_or_else(no_day);
    let opts = |by| ProposeOptions {
        auto_accept: s.auto_accept,
        by,
    };
    match id {
        "get_price_items" => {
            let f = input
                .get("filter")
                .and_then(Value::as_str)
                .unwrap_or("missing");
            let filter = ItemFilter::parse(f).ok_or_else(|| {
                Failure::new("bad-filter", "The filter must be missing, old or all.")
            })?;
            Ok(get_price_items(
                &books.merged,
                &rows,
                filter,
                &today,
                s.max_age,
            ))
        }
        "propose_prices" => {
            let offers =
                parse_proposals(input).map_err(|e| Failure::new("bad-offers", e.join("\n")))?;
            let r = propose(&mut books.merged, &rows, &offers, &opts(By::Agent));
            save_report(host, &books, input, &r);
            Ok(report_json(&r))
        }
        "set_preferred_shops" => {
            set_preferred_shops(&mut books.merged, input)
                .map_err(|e| Failure::new("bad-shops", e))?;
            books.save(host, input, &[], true);
            Ok(
                json!({ "shops": books.merged.shops.iter().map(|s| json!({ "name": s.name, "town": s.town })).collect::<Vec<_>>() }),
            )
        }
        "accept_all" => {
            let (changes, kept) = accept_all(&mut books.merged);
            let keys: Vec<String> = changes.iter().map(|c| c.key.clone()).collect();
            if !keys.is_empty() {
                books.save(host, input, &keys, false);
            }
            Ok(json!({ "accepted": keys, "kept": kept }))
        }
        "paste_price" => {
            let day = need_today(input)?;
            let key = input.get("key").and_then(Value::as_str).unwrap_or("");
            let text = input.get("text").and_then(Value::as_str).unwrap_or("");
            let shop = crate::panel::paste_shop(input, books.merged.item(key), &books.merged);
            paste_price(&mut books.merged, key, &shop, text, &day)
                .map_err(|e| Failure::new("paste", e))?;
            books.save(host, input, &[key.to_string()], false);
            Ok(json!({ "key": key, "shop": shop }))
        }
        "import_csv" => {
            let day = need_today(input)?;
            let text = input.get("text").and_then(Value::as_str).unwrap_or("");
            let d = CsvDefaults {
                currency: books.merged.currency.clone(),
                shop: input
                    .get("shop")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                date: day,
                unit: String::new(),
            };
            let imp = import_csv(text, &d).map_err(|e| Failure::new("bad-csv", e))?;
            let r = propose(&mut books.merged, &rows, &imp.offers, &opts(By::Import));
            save_report(host, &books, input, &r);
            let mut out = report_json(&r);
            out["warnings"] = json!(imp.warnings);
            Ok(out)
        }
        "export_csv" => {
            let sep = input
                .get("separator")
                .and_then(Value::as_str)
                .and_then(|t| t.chars().next())
                .unwrap_or(';');
            Ok(json!({ "text": export_csv(&totals_of(&books, input, &s), sep) }))
        }
        "export_markdown" => Ok(json!({ "text": export_markdown(&totals_of(&books, input, &s)) })),
        _ => Err(Failure::new(
            "unknown-action",
            format!("This plugin has no action `{id}`."),
        )),
    }
}

fn finding(level: Level, code: &str, text: String, facts: Vec<u32>) -> Finding {
    Finding {
        level,
        code: code.into(),
        text,
        facts,
    }
}

impl Plugin for PriceList {
    fn describe(&mut self) -> Value {
        describe().to_value()
    }

    /// No rows. Findings for missing, old and proposed prices of the `rows` in the settings.
    fn analyze(
        &mut self,
        host: &mut dyn Host,
        _facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, Failure> {
        let input = json!({ "rows": settings.get("rows").cloned().unwrap_or(Value::Null),
            "today": settings.get("today").cloned().unwrap_or(Value::Null), "settings": settings });
        let s = settings_of(&input);
        let books = load_books(host, &s);
        let t = totals_of(&books, &input, &s);
        let by_key = facts_by_key(&input);
        let facts_of = |state: PriceState| -> (usize, Vec<u32>) {
            let rows: Vec<_> = t.rows.iter().filter(|r| r.state == state).collect();
            let facts = rows
                .iter()
                .flat_map(|r| {
                    by_key
                        .iter()
                        .filter(|e| e.0 == r.key)
                        .flat_map(|e| e.1.clone())
                })
                .collect();
            (rows.len(), facts)
        };
        let mut findings: Vec<Finding> = books
            .notes
            .iter()
            .map(|n| finding(Level::Warning, "price-book", n.clone(), Vec::new()))
            .collect();
        let (n, f) = facts_of(PriceState::Missing);
        if n > 0 {
            let text = format!("{n} rows have no price. The totals do not include them.");
            findings.push(finding(Level::Warning, "price-missing", text, f));
        }
        let (n, f) = facts_of(PriceState::Old);
        if n > 0 {
            let text = format!("{n} prices are older than {} days.", s.max_age);
            findings.push(finding(Level::Note, "price-old", text, f));
        }
        let (n, f) = facts_of(PriceState::Proposed);
        if n > 0 {
            let text = format!("{n} items have proposals that wait for you.");
            findings.push(finding(Level::Note, "price-proposed", text, f));
        }
        Ok(Analysis {
            rows: Vec::new(),
            findings,
            overlays: Vec::new(),
        })
    }

    fn panel(&mut self, host: &mut dyn Host, id: &str, state: &Value) -> Result<Value, Failure> {
        events::panel(host, id, state)
    }

    fn event(
        &mut self,
        host: &mut dyn Host,
        id: &str,
        event: &Value,
        state: &Value,
    ) -> Result<Value, Failure> {
        events::event(host, id, event, state)
    }

    fn act(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        act(host, id, input)
    }

    fn document(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        if id != "shopping-list" {
            return Err(Failure::new(
                "unknown-document",
                format!("This plugin has no document `{id}`."),
            ));
        }
        let s = settings_of(input);
        let books = load_books(host, &s);
        let list = shopping_list(&totals_of(&books, input, &s));
        Ok(json!({ "pages": shopping_list_pages(&list) }))
    }
}
