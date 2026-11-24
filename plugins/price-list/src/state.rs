//! Price states and the two books.

use crate::book::{Item, PriceBook};
use crate::date::Date;
use serde::Serialize;

/// The default age in days after which a price is old.
pub const DEFAULT_MAX_AGE: u32 = 30;

/// The state of the price of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PriceState {
    /// A price exists and is not old.
    Set,
    /// A proposal waits for the user.
    Proposed,
    /// The price is older than the maximum age.
    Old,
    /// No price.
    Missing,
}

impl PriceState {
    /// The text in JSON and in the window.
    pub fn as_str(&self) -> &'static str {
        match self {
            PriceState::Set => "set",
            PriceState::Proposed => "proposed",
            PriceState::Old => "old",
            PriceState::Missing => "missing",
        }
    }
}

/// The state of an item on the date `today`. A pending proposal gives
/// `Proposed`. Else the chosen offer gives `Old` when its date is more than
/// `max_age` days before `today`, and `Set` when it is not. An offer with
/// no date is `Set`. No item or no offer gives `Missing`.
pub fn state(item: Option<&Item>, today: &Date, max_age: u32) -> PriceState {
    let Some(it) = item else {
        return PriceState::Missing;
    };
    if !it.proposals.is_empty() {
        return PriceState::Proposed;
    }
    match it.chosen() {
        None => PriceState::Missing,
        Some(o) => match o.date.as_deref().and_then(Date::parse) {
            Some(d) if d.days_to(today) > max_age as i64 => PriceState::Old,
            _ => PriceState::Set,
        },
    }
}

/// The book that an item comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BookSource {
    /// The user book in the config folder.
    User,
    /// The project book next to the project or model.
    Project,
}

/// The two books as one.
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    /// All items. The project book wins for a key in both books.
    pub book: PriceBook,
    /// The source of each item, in the order of `book.items`.
    pub sources: Vec<BookSource>,
    /// Notes, for example items that were left out.
    pub notes: Vec<String>,
}

/// Joins the user book and the project book. The project book wins: its
/// currency, tax and shops count when it exists, and its item replaces a
/// user item with the same key. A user item in a different currency is
/// left out with a note.
pub fn merge(user: Option<&PriceBook>, project: Option<&PriceBook>) -> Merged {
    let (base, other) = match (project, user) {
        (Some(p), u) => (p.clone(), u),
        (None, Some(u)) => {
            let n = u.items.len();
            return Merged {
                book: u.clone(),
                sources: vec![BookSource::User; n],
                notes: Vec::new(),
            };
        }
        (None, None) => {
            return Merged {
                book: PriceBook::new("EUR"),
                sources: Vec::new(),
                notes: Vec::new(),
            };
        }
    };
    let mut book = base;
    let mut sources = vec![BookSource::Project; book.items.len()];
    let mut notes = Vec::new();
    if let Some(u) = other {
        if book.shops.is_empty() {
            book.shops = u.shops.clone();
        }
        for it in &u.items {
            if book.item(&it.key).is_some() {
                continue;
            }
            if !u.currency.eq_ignore_ascii_case(&book.currency) {
                notes.push(format!(
                    "item {} of the user book is in {}, not in {}. It is left out",
                    it.key, u.currency, book.currency
                ));
                continue;
            }
            book.items.push(it.clone());
            sources.push(BookSource::User);
        }
    }
    Merged {
        book,
        sources,
        notes,
    }
}
