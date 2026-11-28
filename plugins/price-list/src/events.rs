//! The events of the Prices tab.
//!
//! | Widget id | Event | Does |
//! |---|---|---|
//! | `items` | `select` | Selects an item row |
//! | `proposals` | `select` | Selects a proposal of the selected item |
//! | `offers` | `select` | Picks the offer of that shop for the item (book change) |
//! | `lock` | `change` (bool) | Locks or unlocks the chosen offer (book change) |
//! | `accept` | `click` | Accepts the selected proposal, or the first one (book change) |
//! | `reject` | `click` | Removes the selected proposal, or the first one (book change) |
//! | `accept_all` | `click` | Accepts all proposals that do not replace a locked offer (book change) |
//! | `shop` | `change` (text) | The shop for a typed or pasted price |
//! | `price` | `change` (text) | The price that the user types |
//! | `set_price` | `click` | Sets the price of the shop from the typed text, as a paste does (book change) |
//! | `paste` | `change` (text) | The host sends the text of the clipboard. Sets the price of the shop with the date of today (book change) |
//! | `paste` | `click` | The same, with the text of `clipboard` in the state |
//! | `auto_accept`, `max_age` | `change` | Write into `settings` of the state |
//! | any | `pick` (fact) | Selects the item row of the fact |
//!
//! A book change writes the target book into the store (see `contract`) and sets `message`.

use crate::book::PriceBook;
use crate::contract::{Books, facts_by_key};
use crate::panel::{PRICES, View, paste_shop, prices, selected_key, view};
use crate::propose::{accept, accept_all, paste_price, reject};
use cgeocad_plugin_api::{Event, EventKind, Failure, Host, Panel};
use serde_json::{Value, json};

/// The answer of `panel`.
pub fn panel(host: &mut dyn Host, id: &str, state: &Value) -> Result<Value, Failure> {
    if id != PRICES {
        return Err(Failure::new(
            "unknown-panel",
            format!("This plugin has no panel `{id}`."),
        ));
    }
    let v = view(host, state);
    Ok(Panel {
        state: state.clone(),
        root: prices(&v, state),
    }
    .to_value())
}

/// Changes the item `key` of the merged book and saves it. Gives the message.
fn change(
    host: &mut dyn Host,
    books: &mut Books,
    state: &Value,
    key: &str,
    f: impl FnOnce(&mut PriceBook) -> Result<String, String>,
) -> String {
    match f(&mut books.merged) {
        Ok(m) => {
            books.save(host, state, &[key.to_string()], false);
            m
        }
        Err(e) => e,
    }
}

fn proposal_index(state: &Value) -> usize {
    state.get("proposal").and_then(Value::as_u64).unwrap_or(0) as usize
}

fn paste(host: &mut dyn Host, v: &mut View, state: &Value, key: &str, text: &str) -> String {
    let Some(today) = state.get("today").and_then(Value::as_str) else {
        return "The host gave no date of today.".into();
    };
    let today = today.to_string();
    let shop = paste_shop(state, v.books.merged.item(key), &v.books.merged);
    if shop.is_empty() {
        return "Type the shop of the price first.".into();
    }
    if v.books.merged.item(key).is_none() {
        let r = v.totals.rows.iter().find(|r| r.key == key);
        let (name, unit) = r.map_or((key.to_string(), "pcs".to_string()), |r| {
            (r.label.clone(), r.unit.clone())
        });
        v.books
            .merged
            .put(key, Some(crate::book::Item::new(key, &name, &unit)));
    }
    change(host, &mut v.books, state, key, |b| {
        paste_price(b, key, &shop, text, &today).map(|_| format!("Price of {shop} set."))
    })
}

/// The answer of `event`.
pub fn event(
    host: &mut dyn Host,
    id: &str,
    event: &Value,
    state: &Value,
) -> Result<Value, Failure> {
    let ev = Event::from_value(event).map_err(|e| Failure::new("bad-event", e.to_string()))?;
    let mut state = if state.is_object() {
        state.clone()
    } else {
        json!({})
    };
    if let Some(o) = state.as_object_mut() {
        o.remove("message");
    }
    let mut v = view(host, &state);
    let key = selected_key(&v, &state);
    let mut message = None;
    match (ev.id.as_str(), &ev.kind, key) {
        ("items", EventKind::Select { row }, _) => {
            state["selected"] = json!(row);
            state["proposal"] = Value::Null;
        }
        ("proposals", EventKind::Select { row }, _) => state["proposal"] = json!(row),
        ("offers", EventKind::Select { row }, Some(k)) => {
            message = Some(change(host, &mut v.books, &state, &k, |b| {
                let it = b.item_mut(&k).ok_or("No item.")?;
                let shop = it.offers.get(*row).ok_or("No such offer.")?.shop.clone();
                it.pick = Some(shop.clone());
                Ok(format!("The offer of {shop} counts now."))
            }))
        }
        ("lock", EventKind::Change { value }, Some(k)) => {
            let on = value.as_bool().unwrap_or(false);
            message = Some(change(host, &mut v.books, &state, &k, |b| {
                let it = b.item_mut(&k).ok_or("No item.")?;
                let shop = it.chosen().ok_or("The item has no offer.")?.shop.clone();
                for o in it.offers.iter_mut().filter(|o| o.shop == shop) {
                    o.locked = on;
                }
                Ok(if on {
                    "Offer locked."
                } else {
                    "Offer unlocked."
                }
                .into())
            }))
        }
        ("accept", EventKind::Click, Some(k)) => {
            let i = proposal_index(&state);
            message = Some(change(host, &mut v.books, &state, &k, |b| {
                accept(b, &k, i).map(|_| "Proposal accepted.".to_string())
            }));
            state["proposal"] = Value::Null;
        }
        ("reject", EventKind::Click, Some(k)) => {
            let i = proposal_index(&state);
            message = Some(change(host, &mut v.books, &state, &k, |b| {
                reject(b, &k, i).map(|_| "Proposal removed.".to_string())
            }));
            state["proposal"] = Value::Null;
        }
        ("accept_all", EventKind::Click, _) => {
            let (changes, kept) = accept_all(&mut v.books.merged);
            let keys: Vec<String> = changes.iter().map(|c| c.key.clone()).collect();
            if !keys.is_empty() {
                v.books.save(host, &state, &keys, false);
            }
            let mut m = format!("{} items accepted.", keys.len());
            if !kept.is_empty() {
                m += &format!(" {} items keep proposals because of a lock.", kept.len());
            }
            message = Some(m);
        }
        ("shop", EventKind::Change { value }, _) => state["shop"] = value.clone(),
        ("price", EventKind::Change { value }, _) => state["price"] = value.clone(),
        ("set_price", EventKind::Click, Some(k)) => {
            let text = (state.get("price").and_then(Value::as_str))
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                message = Some("Type the price first.".into());
            } else {
                let m = paste(host, &mut v, &state, &k, &text);
                // The field is empty again after a price that was set.
                if m.starts_with("Price of ") {
                    state["price"] = json!("");
                }
                message = Some(m);
            }
        }
        ("paste", EventKind::Change { value }, Some(k)) => {
            let text = value.as_str().unwrap_or("").to_string();
            message = Some(paste(host, &mut v, &state, &k, &text));
        }
        ("paste", EventKind::Click, Some(k)) => {
            let text = state
                .get("clipboard")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            message = Some(paste(host, &mut v, &state, &k, &text));
        }
        ("paste" | "set_price" | "accept" | "reject" | "lock" | "offers", _, None) => {
            message = Some("Select an item first.".into());
        }
        ("auto_accept" | "max_age", EventKind::Change { value }, _) => {
            if !state.get("settings").is_some_and(Value::is_object) {
                state["settings"] = json!({});
            }
            state["settings"][ev.id.as_str()] = value.clone();
        }
        (_, EventKind::Pick { fact }, _) => {
            let keys = facts_by_key(&state);
            let k = keys
                .iter()
                .find(|(_, f)| f.contains(fact))
                .map(|e| e.0.clone());
            let row = k.and_then(|k| v.totals.rows.iter().position(|r| r.key == k));
            state["selected"] = row.map_or(Value::Null, |r| json!(r));
        }
        _ => {}
    }
    if let Some(m) = message {
        state["message"] = json!(m);
    }
    panel(host, id, &state)
}
