//! Proposals: auto fill writes them, the user accepts them. Each accepted
//! change is one undo step.

use crate::book::{By, Item, Offer, Pack, PriceBook};
use crate::items::{PartRow, ProposalInput};
use serde::Serialize;

/// The change of one item, for an undo stack. `before` is `None` when the
/// item was new. `after` is `None` when the item was removed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    /// The key of the item.
    pub key: String,
    /// The item before the change.
    pub before: Option<Item>,
    /// The item after the change.
    pub after: Option<Item>,
}

/// Undoes a change: the item gets its state before the change.
pub fn undo(book: &mut PriceBook, c: &Change) {
    book.put(&c.key, c.before.clone());
}

/// Does a change again after an undo.
pub fn redo(book: &mut PriceBook, c: &Change) {
    book.put(&c.key, c.after.clone());
}

/// Options of a fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProposeOptions {
    /// Accept proposals without a click. Off by default. It never replaces
    /// an offer that the user typed or locked.
    pub auto_accept: bool,
    /// Who sends the proposals: agent or import.
    pub by: By,
}

impl Default for ProposeOptions {
    fn default() -> Self {
        ProposeOptions {
            auto_accept: false,
            by: By::Agent,
        }
    }
}

/// A proposal that is not taken, with a text that tells the sender how to
/// repair it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Refusal {
    /// The index of the offer in the input.
    pub index: usize,
    /// The key of the item.
    pub item: String,
    /// `unknown-item`, `currency`, `unit`, `price`, `pack`, `date`, `shop`
    /// or `product`.
    pub code: String,
    /// The error text.
    pub text: String,
}

/// The result of a fill.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ProposeReport {
    /// Keys of items that got a new proposal.
    pub proposed: Vec<String>,
    /// Proposals that were the same as the present offer: no change.
    pub same: Vec<String>,
    /// Changes of auto accept, one undo step each.
    pub accepted: Vec<Change>,
    /// Refused proposals.
    pub refused: Vec<Refusal>,
    /// Keys of items whose proposal changes the unit price by more than 3
    /// times.
    pub marked: Vec<String>,
}

/// The unit names that mean the same.
fn norm_unit(u: &str) -> String {
    let u = u.trim().to_lowercase();
    match u.as_str() {
        "m²" | "sqm" | "sq m" | "m^2" => "m2".into(),
        "m³" | "m^3" => "m3".into(),
        "pc" | "pcs" | "piece" | "pieces" | "ea" | "each" | "unit" | "units" => "pcs".into(),
        "meter" | "metre" | "meters" | "metres" | "lm" => "m".into(),
        _ => u,
    }
}

/// True when two units are the same.
pub fn same_unit(a: &str, b: &str) -> bool {
    norm_unit(a) == norm_unit(b)
}

/// True when the unit price of `new` is more than 3 times, or less than a
/// third of, the unit price of `old`.
pub fn big_change(old: &Offer, new: &Offer) -> bool {
    let (a, b) = (old.unit_price(), new.unit_price());
    a > 0.0 && b > 0.0 && (b / a > 3.0 || a / b > 3.0)
}

/// True when auto fill may change the item with this offer: the chosen
/// offer and the offer of the same shop are not typed by the user and not
/// locked.
fn may_auto(item: &Item, shop: &str) -> bool {
    let free = |o: &Offer| o.by != By::User && !o.locked;
    item.chosen().is_none_or(free) && item.offers.iter().filter(|o| o.shop == shop).all(free)
}

fn refuse(r: &mut ProposeReport, index: usize, item: &str, code: &str, text: String) {
    r.refused.push(Refusal {
        index,
        item: item.to_string(),
        code: code.into(),
        text,
    });
}

/// Writes proposals into the book. An item that is not in the book, but
/// is in `rows`, is made from its row. Each proposal is checked first: a
/// different currency or unit, a bad price or date, or a missing shop or
/// product is refused with a text that tells the sender how to repair it.
/// A proposal that is the same as the present offer of its shop changes
/// nothing. A new proposal replaces an older proposal of the same shop.
/// With `auto_accept`, a proposal is accepted at once unless it would
/// replace an offer that the user typed or locked.
pub fn propose(
    book: &mut PriceBook,
    rows: &[PartRow],
    inputs: &[ProposalInput],
    opts: &ProposeOptions,
) -> ProposeReport {
    let mut r = ProposeReport::default();
    for (index, p) in inputs.iter().enumerate() {
        let key = p.item.trim();
        let row = rows.iter().find(|x| x.key == key);
        let (name, unit) = match (book.item(key), row) {
            (Some(i), _) => (i.name.clone(), i.unit.clone()),
            (None, Some(row)) => (row.label.clone(), row.unit.clone()),
            (None, None) => {
                refuse(
                    &mut r,
                    index,
                    key,
                    "unknown-item",
                    format!(
                        "Item \"{key}\" is not in the price list. Use a key from get_price_items and send the offer again."
                    ),
                );
                continue;
            }
        };
        if !p.currency.trim().eq_ignore_ascii_case(&book.currency) {
            refuse(
                &mut r,
                index,
                key,
                "currency",
                format!(
                    "The price is in {}, but the price book uses {}. Convert the price to {} with a known rate, or find an offer in {}, and send the offer again.",
                    p.currency.trim(),
                    book.currency,
                    book.currency,
                    book.currency
                ),
            );
            continue;
        }
        if !same_unit(&p.unit, &unit) {
            refuse(
                &mut r,
                index,
                key,
                "unit",
                format!(
                    "The unit is \"{}\", but item \"{key}\" uses \"{unit}\". Give pack_amount in {unit} (for example 3.125 for a sheet of 250 x 125 cm when the unit is m2) with unit \"{unit}\", and send the offer again.",
                    p.unit.trim()
                ),
            );
            continue;
        }
        if !(p.price.is_finite() && p.price > 0.0) {
            refuse(
                &mut r,
                index,
                key,
                "price",
                "The price must be a number above 0, for one pack.".into(),
            );
            continue;
        }
        if !(p.pack_amount.is_finite() && p.pack_amount > 0.0) {
            refuse(
                &mut r,
                index,
                key,
                "pack",
                format!("pack_amount must be above 0: the amount of {unit} in one pack."),
            );
            continue;
        }
        if crate::date::Date::parse(&p.date).is_none() {
            refuse(
                &mut r,
                index,
                key,
                "date",
                "The date must be YYYY-MM-DD, the day the price was read.".into(),
            );
            continue;
        }
        if p.shop.trim().is_empty() {
            refuse(
                &mut r,
                index,
                key,
                "shop",
                "The shop name is missing.".into(),
            );
            continue;
        }
        if p.product.trim().is_empty() {
            refuse(
                &mut r,
                index,
                key,
                "product",
                "The product name is missing. Send only real products of the shop.".into(),
            );
            continue;
        }
        let existed = book.item(key).is_some();
        if !existed {
            book.items.push(Item::new(key, &name, &unit));
        }
        let offer = Offer {
            shop: p.shop.trim().to_string(),
            price: p.price,
            pack: if (p.pack_amount - 1.0).abs() < 1e-12 && p.pack_text.is_none() {
                None
            } else {
                Some(Pack {
                    amount: p.pack_amount,
                    text: p.pack_text.clone(),
                })
            },
            date: Some(p.date.trim().to_string()),
            link: p.link.clone().filter(|l| !l.trim().is_empty()),
            product: Some(p.product.trim().to_string()),
            by: opts.by,
            locked: false,
        };
        let item = book.item_mut(key).expect("item exists");
        let alike = |o: &Offer| {
            o.shop == offer.shop
                && (o.price - offer.price).abs() < 1e-9
                && (o.pack_amount() - offer.pack_amount()).abs() < 1e-9
        };
        let same = item.offers.iter().any(alike) || item.proposals.contains(&offer);
        if same {
            r.same.push(key.to_string());
            continue;
        }
        if let Some(old) = item.chosen()
            && big_change(old, &offer)
        {
            r.marked.push(key.to_string());
        }
        let before = item.clone();
        item.proposals.retain(|o| o.shop != offer.shop);
        item.proposals.push(offer.clone());
        if opts.auto_accept && may_auto(item, &offer.shop) {
            let n = item.proposals.len() - 1;
            take(item, n);
            let before = if existed { Some(before) } else { None };
            r.accepted.push(Change {
                key: key.to_string(),
                before,
                after: Some(item.clone()),
            });
        } else {
            r.proposed.push(key.to_string());
        }
    }
    r
}

/// Moves proposal `n` to the offers, in place of the offer of its shop.
fn take(item: &mut Item, n: usize) {
    let p = item.proposals.remove(n);
    match item.offers.iter_mut().find(|o| o.shop == p.shop) {
        Some(o) => *o = p,
        None => item.offers.push(p),
    }
}

/// Accepts proposal `index` of item `key` (a click of the user). It
/// replaces the offer of the same shop, also a typed one, but not a locked
/// one. Gives the change for the undo stack, or an error text.
pub fn accept(book: &mut PriceBook, key: &str, index: usize) -> Result<Change, String> {
    let item = book
        .item_mut(key)
        .ok_or_else(|| format!("Item \"{key}\" is not in the price list."))?;
    let p = item
        .proposals
        .get(index)
        .ok_or("There is no such proposal.")?;
    if item.offers.iter().any(|o| o.shop == p.shop && o.locked) {
        return Err(format!(
            "The offer of {} is locked. Unlock it to accept the proposal.",
            p.shop
        ));
    }
    let before = item.clone();
    take(item, index);
    Ok(Change {
        key: key.to_string(),
        before: Some(before),
        after: Some(item.clone()),
    })
}

/// Accepts all proposals that do not replace a locked offer. Gives one
/// change for each item, and the keys of the items with proposals that
/// stay because of a lock.
pub fn accept_all(book: &mut PriceBook) -> (Vec<Change>, Vec<String>) {
    let mut changes = Vec::new();
    let mut kept = Vec::new();
    for item in &mut book.items {
        if item.proposals.is_empty() {
            continue;
        }
        let before = item.clone();
        let mut i = 0;
        while i < item.proposals.len() {
            let shop = item.proposals[i].shop.clone();
            if item.offers.iter().any(|o| o.shop == shop && o.locked) {
                i += 1;
            } else {
                take(item, i);
            }
        }
        if !item.proposals.is_empty() {
            kept.push(item.key.clone());
        }
        if *item != before {
            changes.push(Change {
                key: item.key.clone(),
                before: Some(before),
                after: Some(item.clone()),
            });
        }
    }
    (changes, kept)
}

/// Removes proposal `index` of item `key`. Gives the change for the undo
/// stack.
pub fn reject(book: &mut PriceBook, key: &str, index: usize) -> Result<Change, String> {
    let item = book
        .item_mut(key)
        .ok_or_else(|| format!("Item \"{key}\" is not in the price list."))?;
    if index >= item.proposals.len() {
        return Err("There is no such proposal.".into());
    }
    let before = item.clone();
    item.proposals.remove(index);
    Ok(Change {
        key: key.to_string(),
        before: Some(before),
        after: Some(item.clone()),
    })
}

/// Sets the price of the offer of `shop` from a pasted text, with the date
/// `today` (`YYYY-MM-DD`), as a price of the user. A new offer is made
/// when the shop has none. A text in a different currency is an error.
pub fn paste_price(
    book: &mut PriceBook,
    key: &str,
    shop: &str,
    text: &str,
    today: &str,
) -> Result<Change, String> {
    let p =
        crate::paste::parse_price(text).ok_or_else(|| format!("No price found in \"{text}\"."))?;
    if let Some(c) = &p.currency
        && !c.eq_ignore_ascii_case(&book.currency)
    {
        return Err(format!(
            "The price is in {c}, but the price book uses {}.",
            book.currency
        ));
    }
    let item = book
        .item_mut(key)
        .ok_or_else(|| format!("Item \"{key}\" is not in the price list."))?;
    let before = item.clone();
    match item.offers.iter_mut().find(|o| o.shop == shop) {
        Some(o) => {
            o.price = p.amount;
            o.date = Some(today.to_string());
            o.by = By::User;
        }
        None => item.offers.push(Offer {
            shop: shop.to_string(),
            price: p.amount,
            pack: None,
            date: Some(today.to_string()),
            link: None,
            product: None,
            by: By::User,
            locked: false,
        }),
    }
    Ok(Change {
        key: key.to_string(),
        before: Some(before),
        after: Some(item.clone()),
    })
}
