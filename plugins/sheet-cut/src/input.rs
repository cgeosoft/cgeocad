//! Input types: the sheet parts and the stock.

use serde::{Deserialize, Serialize};

/// The grain rule of a part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grain {
    /// The part can turn on the sheet.
    #[default]
    Free,
    /// The length of the part must go along the grain of the sheet.
    Fixed,
}

/// The grain direction of a stock sheet or an offcut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StockGrain {
    /// No grain (for example MDF). All parts can turn.
    #[default]
    None,
    /// The grain goes along the length of the sheet (the x axis).
    Length,
    /// The grain goes along the width of the sheet (the y axis).
    Width,
}

/// One kind of sheet part. `length` goes along the grain of the part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetPart {
    /// A key that is the same for equal parts.
    pub id: String,
    /// The text on the plan and on the panel drawing.
    pub label: String,
    /// The material name. It must agree with a stock material.
    pub material: String,
    /// Thickness in mm.
    pub thickness: f64,
    /// Length in mm, along the grain of the part.
    pub length: f64,
    /// Width in mm.
    pub width: f64,
    /// Number of copies.
    pub quantity: u32,
    /// The grain rule.
    #[serde(default)]
    pub grain: Grain,
    /// The facts (model parts) of this part.
    #[serde(default)]
    pub facts: Vec<u32>,
}

/// One stock sheet size for a material and a thickness.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetSize {
    /// The material name.
    pub material: String,
    /// Thickness in mm.
    pub thickness: f64,
    /// Length in mm (the x axis of the plan).
    pub length: f64,
    /// Width in mm (the y axis of the plan).
    pub width: f64,
    /// The grain direction.
    #[serde(default)]
    pub grain: StockGrain,
}

/// An offcut that the user has. The plan uses offcuts before new sheets.
/// The trim edge does not apply to offcuts, because their edges are sawn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offcut {
    /// A name of the user, for example "shelf rest".
    pub id: String,
    /// The material name.
    pub material: String,
    /// Thickness in mm.
    pub thickness: f64,
    /// Length in mm (the x axis of the plan).
    pub length: f64,
    /// Width in mm (the y axis of the plan).
    pub width: f64,
    /// Number of equal offcuts.
    #[serde(default = "one")]
    pub quantity: u32,
    /// The grain direction.
    #[serde(default)]
    pub grain: StockGrain,
}

fn one() -> u32 {
    1
}

/// The stock data: sheet sizes, offcuts and the saw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stock {
    /// The sheet sizes that a shop sells.
    pub sheets: Vec<SheetSize>,
    /// The offcuts that the user has.
    #[serde(default)]
    pub offcuts: Vec<Offcut>,
    /// The width of the saw cut in mm.
    pub kerf: f64,
    /// The edge in mm that is cut off on each side of a new sheet.
    pub trim: f64,
    /// The smallest offcut to keep, as length and width in mm.
    #[serde(default = "min_offcut")]
    pub min_offcut: [f64; 2],
}

fn min_offcut() -> [f64; 2] {
    [200.0, 100.0]
}

impl Default for Stock {
    fn default() -> Self {
        Stock {
            sheets: Vec::new(),
            offcuts: Vec::new(),
            kerf: 3.0,
            trim: 0.0,
            min_offcut: min_offcut(),
        }
    }
}

/// True when two material names are the same. Case and the spaces at the
/// ends do not count.
pub fn same_material(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// True when two thickness values are the same within 0.01 mm.
pub fn same_thickness(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}
