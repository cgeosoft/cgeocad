//! Totals: net (amount times unit price) and buy (whole packs).

use crate::book::PriceBook;
use crate::date::Date;
use crate::items::{PartRow, join_rows};
use crate::state::{PriceState, state};
use serde::Serialize;

/// One row of the totals.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TotalRow {
    /// The key of the item.
    pub key: String,
    /// The name of the item, or the label of the row.
    pub label: String,
    /// The size text of the row.
    pub size: String,
    /// The needed amount.
    pub needed: f64,
    /// The unit.
    pub unit: String,
    /// The state of the price.
    pub state: PriceState,
    /// The shop of the chosen offer.
    pub shop: Option<String>,
    /// The product name of the chosen offer.
    pub product: Option<String>,
    /// The link of the chosen offer.
    pub link: Option<String>,
    /// The text of the pack of the chosen offer.
    pub pack_text: Option<String>,
    /// The price of one pack.
    pub price: Option<f64>,
    /// The amount in one pack.
    pub pack_amount: Option<f64>,
    /// The price of one unit.
    pub unit_price: Option<f64>,
    /// The number of whole packs to buy.
    pub packs: Option<u64>,
    /// `needed` times `unit_price`.
    pub net: Option<f64>,
    /// `packs` times `price`.
    pub buy: Option<f64>,
}

/// The totals of a list of rows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Totals {
    /// The currency of the book.
    pub currency: String,
    /// The rows, with equal keys joined.
    pub rows: Vec<TotalRow>,
    /// The sum of the net values of the rows with a price.
    pub net: f64,
    /// The sum of the buy values of the rows with a price.
    pub buy: f64,
    /// The number of rows with no price. They do not count as 0: the
    /// totals are not complete when this is above 0.
    pub missing: usize,
}

/// The number of whole packs for an amount.
pub fn packs_for(needed: f64, pack: f64) -> u64 {
    if needed <= 0.0 || pack <= 0.0 {
        return 0;
    }
    (needed / pack - 1e-9).ceil().max(0.0) as u64
}

/// A value rounded to cents.
pub fn round_cents(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// The totals of `rows` with the prices of `book`. A row with no chosen
/// offer has no values and counts in `missing`. An old price counts.
pub fn totals(book: &PriceBook, rows: &[PartRow], today: &Date, max_age: u32) -> Totals {
    let mut out = Vec::new();
    let (mut net, mut buy, mut missing) = (0.0, 0.0, 0);
    for r in join_rows(rows) {
        let item = book.item(&r.key);
        let st = state(item, today, max_age);
        let o = item.and_then(|i| i.chosen());
        let mut row = TotalRow {
            key: r.key.clone(),
            label: item.map(|i| i.name.clone()).unwrap_or(r.label.clone()),
            size: r.size.clone(),
            needed: r.needed,
            unit: item.map(|i| i.unit.clone()).unwrap_or(r.unit.clone()),
            state: st,
            shop: None,
            product: None,
            link: None,
            pack_text: None,
            price: None,
            pack_amount: None,
            unit_price: None,
            packs: None,
            net: None,
            buy: None,
        };
        match o {
            Some(o) => {
                let pk = o.pack_amount();
                let packs = packs_for(r.needed, pk);
                let n = r.needed * o.unit_price();
                let b = packs as f64 * o.price;
                net += n;
                buy += b;
                row.shop = Some(o.shop.clone());
                row.product = o.product.clone();
                row.link = o.link.clone();
                row.pack_text = o.pack.as_ref().and_then(|p| p.text.clone());
                row.price = Some(o.price);
                row.pack_amount = Some(pk);
                row.unit_price = Some(o.unit_price());
                row.packs = Some(packs);
                row.net = Some(n);
                row.buy = Some(b);
            }
            None => missing += 1,
        }
        out.push(row);
    }
    Totals {
        currency: book.currency.clone(),
        rows: out,
        net,
        buy,
        missing,
    }
}
