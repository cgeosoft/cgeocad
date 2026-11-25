//! The JSON input of the plugin and the price books in the store of the host.
//!
//! # Input and state
//!
//! The state of the panel `prices` and the input of `act` and `document` are one object:
//!
//! ```json
//! { "today": "2026-11-25",
//!   "rows": [ { "key": "sheet-cut/sheet-osb-12/2500x1250", "label": "Sheet osb 12 mm", "size": "2500 x 1250 x 12",
//!               "qty": 2, "make": "buy", "uses": [ { "key": "sheet-osb-12", "amount": 6.25, "unit": "m2" } ],
//!               "facts": [4, 5] } ],
//!   "settings": { "max_age": 30, "auto_accept": false, "currency": "EUR" },
//!   "book": "project" }
//! ```
//!
//! - `today`: the date of today, `YYYY-MM-DD`. The plugin has no clock, so the host gives it. Without it no price
//!   is old, and a paste gives an error.
//! - `rows`: the rows of the parts list, in the shape of the rows of `analyze` (`PartRow` of the contract). The
//!   rule of the core parts list makes the price items: a row with `uses` needs each use (key, amount, unit). A
//!   `buy` row without uses needs its own key, `qty` pieces (`pcs`). Other rows need nothing. Equal keys are
//!   added. A row with `needed` and `unit` (and no `qty`) is a price item as it is.
//! - `settings`: the settings of the plugin (see `describe`). `analyze` gets `rows` and `today` in its settings.
//! - `book`: the book that gets the changes: `project` or `user`. Default: `project` when the store has a
//!   project book, else `user`.
//!
//! # Store keys
//!
//! The plugin has no file access. The host keeps the text of the two `prices.yml` files in the store:
//!
//! | Key | Value |
//! |---|---|
//! | `prices/user` | The text of the user book (`prices.yml` in the config folder), as a JSON string. Null or no value: no book |
//! | `prices/project` | The text of the project book (`prices.yml` next to the project or model), as a JSON string |
//!
//! A change writes the full new text of one book with one `store_set`. The host writes the file and can keep the
//! old text as one undo step. Lines of items that did not change stay as they are.

use crate::book::{PriceBook, parse_book};
use crate::date::Date;
use crate::items::PartRow;
use crate::state::{DEFAULT_MAX_AGE, merge};
use crate::write::write_book;
use cgeocad_plugin_api::Host;
use serde_json::Value;

/// The store key of the user book.
pub const USER_KEY: &str = "prices/user";
/// The store key of the project book.
pub const PROJECT_KEY: &str = "prices/project";

/// The settings of the plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// A price is old after this number of days.
    pub max_age: u32,
    /// Accept proposals without a click.
    pub auto_accept: bool,
    /// The currency of a new book.
    pub currency: String,
}

impl Settings {
    /// Reads the settings object. Missing or bad values get the default.
    pub fn from_value(v: &Value) -> Settings {
        Settings {
            max_age: v
                .get("max_age")
                .and_then(Value::as_f64)
                .filter(|x| *x >= 1.0)
                .map_or(DEFAULT_MAX_AGE, |x| x as u32),
            auto_accept: v
                .get("auto_accept")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            currency: v
                .get("currency")
                .and_then(Value::as_str)
                .filter(|c| !c.trim().is_empty())
                .unwrap_or("EUR")
                .to_string(),
        }
    }
}

fn number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

/// The price items of the parts rows of the input, with the rule of the module text.
pub fn rows_of(input: &Value) -> Vec<PartRow> {
    let mut out = Vec::new();
    for r in input
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let key = text(r.get("key"));
        let label = text(r.get("label"));
        let size = text(r.get("size"));
        if let (Some(needed), None) = (number(r.get("needed")), r.get("qty")) {
            if !key.is_empty() {
                let unit = text(r.get("unit"));
                out.push(PartRow {
                    key,
                    label,
                    size,
                    needed,
                    unit,
                });
            }
            continue;
        }
        let uses = r
            .get("uses")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if !uses.is_empty() {
            for u in &uses {
                let k = text(u.get("key"));
                if k.is_empty() {
                    continue;
                }
                out.push(PartRow {
                    key: k,
                    label: label.clone(),
                    size: size.clone(),
                    needed: number(u.get("amount")).unwrap_or(0.0),
                    unit: text(u.get("unit")),
                });
            }
        } else if r.get("make").and_then(Value::as_str).unwrap_or("buy") == "buy" && !key.is_empty()
        {
            out.push(PartRow {
                key,
                label,
                size,
                needed: number(r.get("qty")).unwrap_or(0.0),
                unit: "pcs".into(),
            });
        }
    }
    out
}

/// The facts of the rows of the input for each price item key.
pub fn facts_by_key(input: &Value) -> Vec<(String, Vec<u32>)> {
    let mut out: Vec<(String, Vec<u32>)> = Vec::new();
    for r in input
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let facts: Vec<u32> = r
            .get("facts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|f| f.as_u64().map(|x| x as u32))
            .collect();
        let mut keys = vec![text(r.get("key"))];
        for u in r
            .get("uses")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            keys.push(text(u.get("key")));
        }
        for k in keys.into_iter().filter(|k| !k.is_empty()) {
            match out.iter_mut().find(|e| e.0 == k) {
                Some(e) => e.1.extend(&facts),
                None => out.push((k, facts.clone())),
            }
        }
    }
    out
}

/// The date of today of the input, if the host gave one.
pub fn today_of(input: &Value) -> Option<Date> {
    input
        .get("today")
        .and_then(Value::as_str)
        .and_then(Date::parse)
}

/// A day long before all prices, for an input without `today`: then no price is old.
pub fn no_day() -> Date {
    Date {
        year: 1,
        month: 1,
        day: 1,
    }
}

/// The settings of the input: `{ "settings": {...} }`.
pub fn settings_of(input: &Value) -> Settings {
    Settings::from_value(input.get("settings").unwrap_or(&Value::Null))
}

/// One book from the store: its text, and the book when the text reads.
pub struct Stored {
    /// The text in the store.
    pub text: Option<String>,
    /// The book, or the error of the reader.
    pub book: Option<Result<PriceBook, String>>,
}

fn load(host: &mut dyn Host, key: &str) -> Stored {
    let text = host
        .store_get(key)
        .and_then(|v| v.as_str().map(String::from));
    let book = text.as_deref().map(|t| parse_book(t).map(|(b, _)| b));
    Stored { text, book }
}

/// The two books of the store and the merged book.
pub struct Books {
    /// The user book.
    pub user: Stored,
    /// The project book.
    pub project: Stored,
    /// Both books as one. The project book wins.
    pub merged: PriceBook,
    /// Errors of the readers and notes of the merge.
    pub notes: Vec<String>,
}

/// Reads the books from the store. A book that does not read counts as no book, with a note.
pub fn load_books(host: &mut dyn Host, settings: &Settings) -> Books {
    let user = load(host, USER_KEY);
    let project = load(host, PROJECT_KEY);
    let mut notes = Vec::new();
    let ok = |s: &Stored, name: &str, notes: &mut Vec<String>| match &s.book {
        Some(Ok(b)) => Some(b.clone()),
        Some(Err(e)) => {
            notes.push(format!("The {name} price book does not read: {e}"));
            None
        }
        None => None,
    };
    let u = ok(&user, "user", &mut notes);
    let p = ok(&project, "project", &mut notes);
    let m = merge(u.as_ref(), p.as_ref());
    notes.extend(m.notes);
    let mut merged = m.book;
    if u.is_none() && p.is_none() {
        merged.currency = settings.currency.clone();
    }
    Books {
        user,
        project,
        merged,
        notes,
    }
}

impl Books {
    /// The store key of the book that gets the changes: `book` of the input, else the project book when it
    /// exists, else the user book.
    pub fn target(&self, input: &Value) -> &'static str {
        match input.get("book").and_then(Value::as_str) {
            Some("user") => USER_KEY,
            Some("project") => PROJECT_KEY,
            _ if self.project.text.is_some() => PROJECT_KEY,
            _ => USER_KEY,
        }
    }

    /// Writes the items with `keys` of the merged book, and its shops when `shops` is true, into the target
    /// book, and the new text of that book into the store.
    pub fn save(&self, host: &mut dyn Host, input: &Value, keys: &[String], shops: bool) {
        let key = self.target(input);
        let stored = if key == PROJECT_KEY {
            &self.project
        } else {
            &self.user
        };
        let mut book = match &stored.book {
            Some(Ok(b)) => b.clone(),
            _ => {
                let mut b = PriceBook::new(&self.merged.currency);
                b.tax = self.merged.tax.clone();
                b
            }
        };
        for k in keys {
            book.put(k, self.merged.item(k).cloned());
        }
        if shops {
            book.shops = self.merged.shops.clone();
        }
        let old = match &stored.book {
            Some(Ok(_)) => stored.text.as_deref(),
            _ => None,
        };
        host.store_set(key, Value::String(write_book(old, &book)));
    }
}
