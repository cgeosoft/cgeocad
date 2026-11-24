//! Price list plugin: the pure logic.
//!
//! - The price book (`prices.yml`, `cocad_prices: 1`): [`parse_book`],
//!   [`write_book`] (keeps the lines of items that did not change) and
//!   [`merge`] of the user book and the project book.
//! - States of a price ([`state`]): set, proposed, old, missing.
//! - Proposals of auto fill ([`propose`], [`accept`], [`accept_all`]), each
//!   accepted change with the data for an undo stack ([`Change`]).
//! - The JSON of the MCP price tools ([`get_price_items`],
//!   [`parse_proposals`], [`set_preferred_shops`]) and the prompt
//!   [`FILL_PRICES`].
//! - Net and buy [`totals`], [`parse_price`] for pasted text, CSV import
//!   and export, Markdown, and the shopping list by shop.
//!
//! - [`PriceList`]: the plugin of the contract, with the Prices tab, the
//!   MCP actions and the shopping list document. The JSON input and the
//!   store keys of the books are in [`contract`].
//!
//! The user sets the prices. Auto fill only proposes (decision P11). The
//! crate has no shop client and no network (P12), no files, no clock and
//! no threads. The date of today is a parameter.

#![forbid(unsafe_code)]

mod book;
pub mod contract;
mod csv;
mod date;
mod events;
mod items;
mod list;
mod panel;
mod paste;
mod plugin;
mod prompt;
mod propose;
mod state;
mod totals;
mod write;

pub use plugin::{ID, PriceList, describe};

pub use book::{By, Item, Offer, Pack, PriceBook, Shop, VERSION, book_to_yaml, parse_book};
pub use csv::{CsvDefaults, CsvImport, export_csv, export_markdown, import_csv, md_link, md_text};
pub use date::Date;
pub use items::{
    ItemFilter, PartRow, ProposalInput, get_price_items, join_rows, parse_proposals,
    set_preferred_shops,
};
pub use list::{
    ShopGroup, ShopLine, ShoppingList, shopping_list, shopping_list_markdown, shopping_list_pages,
};
pub use paste::{PastedPrice, parse_number, parse_number_with, parse_price};
pub use prompt::{FILL_PRICES, FILL_PRICES_NAME};
pub use propose::{
    Change, ProposeOptions, ProposeReport, Refusal, accept, accept_all, big_change, paste_price,
    propose, redo, reject, same_unit, undo,
};
pub use state::{BookSource, DEFAULT_MAX_AGE, Merged, PriceState, merge, state};
pub use totals::{TotalRow, Totals, packs_for, round_cents, totals};
pub use write::write_book;

/// The plugin manifest (`plugin.toml`).
pub const MANIFEST: &str = include_str!("../plugin.toml");
