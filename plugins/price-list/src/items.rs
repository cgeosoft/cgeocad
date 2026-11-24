//! Price items from parts rows, and the JSON of the MCP price tools.

use crate::book::{PriceBook, Shop};
use crate::date::Date;
use crate::state::{PriceState, state};
use serde_json::{Value, json};

/// A row of the parts list that needs a price.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    /// The key of the price item.
    pub key: String,
    /// A plain description.
    pub label: String,
    /// The size as text, for example "2500 x 1250 x 12".
    pub size: String,
    /// The needed amount in `unit`.
    pub needed: f64,
    /// The unit, for example `m2`, `m` or `pcs`.
    pub unit: String,
}

/// Rows with the same key as one row: the amounts are added.
pub fn join_rows(rows: &[PartRow]) -> Vec<PartRow> {
    let mut out: Vec<PartRow> = Vec::new();
    for r in rows {
        match out.iter_mut().find(|o| o.key == r.key) {
            Some(o) => o.needed += r.needed,
            None => out.push(r.clone()),
        }
    }
    out
}

/// The filter of `get_price_items`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemFilter {
    /// Only items with no price.
    Missing,
    /// Only items with an old price.
    Old,
    /// All items.
    All,
}

impl ItemFilter {
    /// Reads `missing`, `old` or `all`.
    pub fn parse(s: &str) -> Option<ItemFilter> {
        match s.trim() {
            "missing" => Some(ItemFilter::Missing),
            "old" => Some(ItemFilter::Old),
            "all" => Some(ItemFilter::All),
            _ => None,
        }
    }
}

/// The answer of the MCP tool `get_price_items`: `{ currency,
/// preferred_shops: [{ name, town }], items: [{ key, description, size,
/// needed, unit, currency, state, price }] }`. `price` is the present
/// offer `{ shop, price, pack_amount, date, link }` or null.
pub fn get_price_items(
    book: &PriceBook,
    rows: &[PartRow],
    filter: ItemFilter,
    today: &Date,
    max_age: u32,
) -> Value {
    let items: Vec<Value> = join_rows(rows)
        .iter()
        .filter_map(|r| {
            let it = book.item(&r.key);
            let st = state(it, today, max_age);
            let keep = match filter {
                ItemFilter::All => true,
                ItemFilter::Missing => st == PriceState::Missing,
                ItemFilter::Old => st == PriceState::Old,
            };
            if !keep {
                return None;
            }
            let price = it.and_then(|i| i.chosen()).map(|o| {
                json!({ "shop": o.shop, "price": o.price, "pack_amount": o.pack_amount(),
                        "date": o.date, "link": o.link })
            });
            Some(json!({
                "key": r.key,
                "description": it.map(|i| i.name.clone()).unwrap_or_else(|| r.label.clone()),
                "size": r.size,
                "needed": r.needed,
                "unit": it.map(|i| i.unit.clone()).unwrap_or_else(|| r.unit.clone()),
                "currency": book.currency,
                "state": st.as_str(),
                "price": price,
            }))
        })
        .collect();
    let shops: Vec<Value> = book
        .shops
        .iter()
        .map(|s| json!({ "name": s.name, "town": s.town }))
        .collect();
    json!({ "currency": book.currency, "preferred_shops": shops, "items": items })
}

/// One offer of an agent or an import, before the check of the book.
#[derive(Clone, Debug, PartialEq)]
pub struct ProposalInput {
    /// The key of the price item.
    pub item: String,
    /// The price of one pack.
    pub price: f64,
    /// The currency code of the price.
    pub currency: String,
    /// The amount of the item unit in one pack.
    pub pack_amount: f64,
    /// The unit of `pack_amount`.
    pub unit: String,
    /// A text of the pack for people, for example "250 x 125 cm".
    pub pack_text: Option<String>,
    /// The shop name.
    pub shop: String,
    /// The date of the price, `YYYY-MM-DD`.
    pub date: String,
    /// The product name of the shop.
    pub product: String,
    /// A link to the product page.
    pub link: Option<String>,
}

fn field_text(o: &serde_json::Map<String, Value>, k: &str) -> Option<String> {
    match o.get(k)? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn field_number(o: &serde_json::Map<String, Value>, k: &str) -> Option<f64> {
    match o.get(k)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => crate::paste::parse_price(s).map(|p| p.amount),
        _ => None,
    }
}

/// Checks the input of the MCP tool `propose_prices`: `{ "offers": [{
/// item, price, currency, pack_amount, unit, shop, date, product, link?,
/// pack_text? }] }`. Gives the offers, or one error text for each missing
/// or bad field, with the place of the offer and an example.
pub fn parse_proposals(input: &Value) -> Result<Vec<ProposalInput>, Vec<String>> {
    let Some(list) = input.get("offers").and_then(Value::as_array) else {
        return Err(vec!["The input needs \"offers\": a list of offers.".into()]);
    };
    let mut out = Vec::new();
    let mut errors = Vec::new();
    for (i, v) in list.iter().enumerate() {
        let at = format!("offers[{i}]");
        let Some(o) = v.as_object() else {
            errors.push(format!("{at}: an offer must be an object."));
            continue;
        };
        let mut need = |k: &str, example: &str| -> Option<String> {
            let t = field_text(o, k);
            if t.is_none() {
                errors.push(format!("{at}: \"{k}\" is missing. Example: {example}."));
            }
            t
        };
        let item = need("item", "\"sheet-osb-12\", a key from get_price_items");
        let currency = need("currency", "\"EUR\"");
        let unit = need("unit", "\"m2\", the unit of the item");
        let shop = need("shop", "\"My local store\"");
        let date = need("date", "\"2026-11-24\"");
        let product = need("product", "the product name of the shop");
        let price = field_number(o, "price").filter(|p| p.is_finite() && *p > 0.0);
        if price.is_none() {
            errors.push(format!(
                "{at}: \"price\" must be a number above 0. Example: 29.49."
            ));
        }
        let pack = field_number(o, "pack_amount").filter(|p| p.is_finite() && *p > 0.0);
        if pack.is_none() {
            errors.push(format!(
                "{at}: \"pack_amount\" must be a number above 0: the amount of the unit in one pack. Example: 3.125."
            ));
        }
        if let Some(d) = &date
            && Date::parse(d).is_none()
        {
            errors.push(format!(
                "{at}: \"date\" must be YYYY-MM-DD. Example: \"2026-11-24\"."
            ));
        }
        if let (
            Some(item),
            Some(currency),
            Some(unit),
            Some(shop),
            Some(date),
            Some(product),
            Some(price),
            Some(pack),
        ) = (item, currency, unit, shop, date, product, price, pack)
        {
            out.push(ProposalInput {
                item,
                price,
                currency,
                pack_amount: pack,
                unit,
                pack_text: field_text(o, "pack_text"),
                shop,
                date,
                product,
                link: field_text(o, "link"),
            });
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// The input of the MCP tool `set_preferred_shops`: `{ "shops": [{ name,
/// town? }] }`. It replaces the preferred shops of the book.
pub fn set_preferred_shops(book: &mut PriceBook, input: &Value) -> Result<(), String> {
    let list = input
        .get("shops")
        .and_then(Value::as_array)
        .ok_or("The input needs \"shops\": a list of { name, town }.")?;
    let mut shops = Vec::new();
    for (i, s) in list.iter().enumerate() {
        let (name, town) = match s {
            Value::String(n) => (Some(n.trim().to_string()), None),
            Value::Object(o) => (field_text(o, "name"), field_text(o, "town")),
            _ => (None, None),
        };
        match name.filter(|n| !n.is_empty()) {
            Some(name) => shops.push(Shop { name, town }),
            None => return Err(format!("shops[{i}]: \"name\" is missing.")),
        }
    }
    book.shops = shops;
    Ok(())
}
