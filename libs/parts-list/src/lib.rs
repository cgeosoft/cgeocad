#![forbid(unsafe_code)]
//! The parts list of the core: rows, join, groups and totals (section 12 of
//! `PLAN.md`, "Parts list" and "Totals").
//!
//! Steps:
//!
//! 1. `rows_from_marks` makes one `PartRow` for each mark of the core kinds
//!    `part`, `sheet` and `hardware`. Plugins give rows for their own kinds.
//! 2. `replace_rows` lets a plugin replace the rows of its own kinds, for
//!    example single angles with raw beams.
//! 3. `join` adds equal rows (same key). `groups` puts them in the groups
//!    buy, cut, print and own.
//! 4. `totals` gives the net and the buy totals with the prices of the caller.
//!    A missing price never counts as 0: the totals tell how many rows have no price.
//! 5. `to_csv`, `to_markdown` and `to_json` give the text.
//!
//! The crate does no I/O.

mod marks;
mod output;
mod row;
mod totals;

pub use marks::{
    CORE_KINDS, Mark, MarkRows, num, parse_numbers, row_from_mark, rows_from_marks, size_text,
};
pub use output::{to_csv, to_json, to_markdown};
pub use row::{
    Group, JoinedRow, Make, MaterialUse, PartRow, groups, join, merge_uses, natural_cmp,
    replace_rows,
};
pub use totals::{Price, PriceLookup, PriceState, TotalLine, Totals, needs, totals};
