//! Totals with prices: net and buy.

use serde::Serialize;

use crate::row::{JoinedRow, Make, MaterialUse, merge_uses};

/// The price of one pack of an item, from the price book of the caller.
#[derive(Debug, Clone, PartialEq)]
pub struct Price {
    /// The price of one pack.
    pub price: f64,
    /// The amount in one pack, in `unit`. For example 3.125 for a sheet of 3.125 m2.
    pub pack: f64,
    /// The unit of the pack amount. It must be the unit of the use.
    pub unit: String,
}

/// Gives the price of an item key. The caller gives it: a closure
/// `Fn(&str) -> Option<Price>` is one.
pub trait PriceLookup {
    /// Gives the price of the item, or `None` when the book has no price.
    fn price(&self, key: &str) -> Option<Price>;
}

impl<F: Fn(&str) -> Option<Price>> PriceLookup for F {
    fn price(&self, key: &str) -> Option<Price> {
        self(key)
    }
}

/// The state of the price of one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PriceState {
    /// The line has a price.
    Set,
    /// The book has no price, or the price or pack is not above 0.
    Missing,
    /// The book has a price in a different unit.
    Unit,
}

/// One material or item of the totals.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TotalLine {
    /// The item key.
    pub key: String,
    /// The amount that all rows need.
    pub amount: f64,
    /// The unit of the amount.
    pub unit: String,
    /// The state of the price.
    pub state: PriceState,
    /// The number of whole packs to buy, when the price is set.
    pub packs: Option<f64>,
    /// Amount times unit price, when the price is set.
    pub net: Option<f64>,
    /// Whole packs times pack price, when the price is set.
    pub buy: Option<f64>,
}

/// The totals of a parts list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Totals {
    /// One line for each item key and unit, in the order of the rows.
    pub lines: Vec<TotalLine>,
    /// The sum of the net values of the lines with a price.
    pub net: f64,
    /// The sum of the buy values of the lines with a price.
    pub buy: f64,
    /// The number of rows that need an item without a price. These rows do
    /// not count as 0: the totals are then too low.
    pub missing_rows: usize,
    /// The number of rows that count in the totals.
    pub counted_rows: usize,
}

impl Totals {
    /// Tells if each counted row has all of its prices.
    pub fn complete(&self) -> bool {
        self.missing_rows == 0
    }
}

/// Gives the items that a row needs for the totals.
///
/// - A row with make `own` needs nothing.
/// - A row with material uses needs these uses.
/// - A `buy` row without uses needs its own key, `qty` pieces (`pcs`).
/// - Other rows without uses need nothing.
pub fn needs(row: &JoinedRow) -> Vec<MaterialUse> {
    if row.make == Make::Own {
        return Vec::new();
    }
    if !row.uses.is_empty() {
        return row.uses.clone();
    }
    if row.make == Make::Buy {
        return vec![MaterialUse {
            key: row.key.clone(),
            amount: row.qty,
            unit: "pcs".into(),
        }];
    }
    Vec::new()
}

/// Calculates the totals of joined rows.
///
/// The needs of all rows add up by item key and unit first. Then each item
/// gets its price: net is amount times pack price divided by pack amount,
/// buy is whole packs times pack price. So two parts from one sheet buy one sheet.
pub fn totals(rows: &[JoinedRow], prices: &impl PriceLookup) -> Totals {
    let mut sum: Vec<MaterialUse> = Vec::new();
    let mut counted = 0;
    for r in rows {
        let n = needs(r);
        if !n.is_empty() {
            counted += 1;
        }
        merge_uses(&mut sum, &n);
    }
    let lines: Vec<TotalLine> = sum
        .into_iter()
        .map(|u| {
            let p = prices.price(&u.key).filter(|p| {
                p.price.is_finite() && p.price >= 0.0 && p.pack.is_finite() && p.pack > 0.0
            });
            match p {
                None => TotalLine {
                    key: u.key,
                    amount: u.amount,
                    unit: u.unit,
                    state: PriceState::Missing,
                    packs: None,
                    net: None,
                    buy: None,
                },
                Some(p) if p.unit.trim() != u.unit => TotalLine {
                    key: u.key,
                    amount: u.amount,
                    unit: u.unit,
                    state: PriceState::Unit,
                    packs: None,
                    net: None,
                    buy: None,
                },
                Some(p) => {
                    let packs = (u.amount / p.pack - 1e-9).ceil().max(0.0);
                    TotalLine {
                        net: Some(u.amount * p.price / p.pack),
                        buy: Some(packs * p.price),
                        packs: Some(packs),
                        key: u.key,
                        amount: u.amount,
                        unit: u.unit,
                        state: PriceState::Set,
                    }
                }
            }
        })
        .collect();
    let missing_rows = rows
        .iter()
        .filter(|r| {
            needs(r).iter().any(|u| {
                lines
                    .iter()
                    .any(|l| l.key == u.key && l.unit == u.unit && l.state != PriceState::Set)
            })
        })
        .count();
    Totals {
        net: lines.iter().filter_map(|l| l.net).sum(),
        buy: lines.iter().filter_map(|l| l.buy).sum(),
        lines,
        missing_rows,
        counted_rows: counted,
    }
}
