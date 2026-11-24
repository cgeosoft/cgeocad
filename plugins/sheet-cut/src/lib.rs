//! Sheet cutting plugin: the pure logic.
//!
//! - [`plan`] puts the sheet parts on stock sheets in strips (guillotine
//!   cuts) and gives the saw order, the totals and the findings.
//! - [`outline`] gives the section of a part mesh at half thickness, with
//!   round holes as circles.
//! - [`plan_pages`] and [`panel_pages`] give the documents as drawing
//!   pages (JSON).
//! - [`stock_from_yaml`] reads the sheet data file `data/sheets.yml`.
//! - [`SheetCut`] is the plugin of the contract: the facts of the kind
//!   `sheet` in, rows of whole sheets to buy, the Sheets tab, the plan
//!   window, the action `sheet_plan` and the documents `sheet-plan` and
//!   `panels` out.
//!
//! The crate has no files, no clock, no network and no threads. It
//! compiles to `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

mod analysis;
mod data;
mod drawing;
mod facts;
mod input;
mod outline;
mod packer;
pub mod panel;
mod plan;
mod plugin;
mod saw;

pub use analysis::{Report, material_key, run};
pub use facts::{Part, SHEET, Settings, label, material_name};
pub use plugin::{ID, SheetCut, describe};

pub use data::{SHEETS_YML, stock_from_yaml};
pub use drawing::{LAYERS, PanelInput, note_page, panel_pages, plan_pages};
pub use input::{
    Grain, Offcut, SheetPart, SheetSize, Stock, StockGrain, same_material, same_thickness,
};
pub use outline::{Frame, Hole, Mesh, Outline, outline};
pub use plan::{
    Cut, CutDir, CutKind, Finding, Level, MaterialTotal, Placement, Plan, PlanOptions, PlanSheet,
    Rect, ReusableOffcut, SheetSource, area_lower_bound, plan, plan_with,
};

/// The plugin manifest (`plugin.toml`).
pub const MANIFEST: &str = include_str!("../plugin.toml");
