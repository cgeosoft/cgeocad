#![forbid(unsafe_code)]
//! One neutral drawing model and three writers: SVG, PDF and DXF (P18).
//!
//! A drawing is a list of pages. A page has a paper size in mm, a scale,
//! layers and items. Items are `rect`, `circle`, `line`, `path` (with bulges
//! for arcs) and `text`. The writers give text or bytes. They do no I/O.
//!
//! # Coordinates
//!
//! Drawing units are mm. The y axis points up. A drawing point `p` is at
//! `origin + p * scale` on the paper, in mm from the bottom left corner.
//! Text sizes, stroke widths and dash lengths are paper mm: they do not
//! change with the scale.
//!
//! # JSON
//!
//! The JSON shape is the "Drawing page" of Appendix D of `PLAN.md`:
//!
//! ```json
//! { "size": [297, 210], "unit": "mm", "scale": 0.1, "layers": ["outline", "holes", "text"],
//!   "items": [ { "d": "rect", "layer": "outline", "at": [0, 0], "size": [2438.4, 36] },
//!              { "d": "circle", "layer": "holes", "at": [38.1, 22], "r": 4.5 },
//!              { "d": "path", "layer": "outline", "closed": true, "points": [[0, 0], [10, 0]], "bulges": [0, 0] },
//!              { "d": "text", "layer": "text", "at": [0, 40], "size": 8, "text": "7u", "align": "l" } ] }
//! ```
//!
//! This crate adds these keys. A reader of the first draft ignores them.
//!
//! | Key | Where | Meaning |
//! |---|---|---|
//! | `origin` | page | Paper position in mm of the drawing point (0, 0). Default `[0, 0]` |
//! | layer object | `layers` | A layer can be `{ "name", "color", "width", "dash" }` in place of a name |
//! | `d: "line"` | item | A line with `from` and `to` |
//! | `color` | item, layer | `#rrggbb`. Default black |
//! | `width` | item, layer | Stroke width in paper mm. Default 0.25 |
//! | `dash` | item, layer | Dash pattern in paper mm, for example `[2, 1]` |
//! | `fill` | item | `none` (default), `solid` or `hatch`. Only closed shapes use it |
//!
//! Other rules: `bulges` is optional (missing values are 0). `align` is
//! `l`, `c` or `r` (default `l`). The text point is on the base line. The
//! default `unit` is `mm` and the default `scale` is 1.
//!
//! # Print at 1:1
//!
//! `Page::fit` sets 1:1 when the items fit on the paper, else a standard
//! scale. Then `Page::add_check_line` adds a 100 mm check line and the scale
//! text, so that the user can check the print.

mod dxf;
pub mod geom;
mod model;
mod pdf;
mod pdf_font;
mod svg;

pub use dxf::write_dxf;
pub use model::{
    Align, CHECK_LAYER, DEFAULT_COLOR, DEFAULT_WIDTH, DrawingError, Fill, HATCH_ANGLE,
    HATCH_SPACING, Item, Layer, Page, STANDARD_SCALES, Shape, Style, fit_scale, parse_color,
    scale_text,
};
pub use pdf::write_pdf;
pub use pdf_font::PdfFont;
pub use svg::{escape as xml_escape, write_svg};
