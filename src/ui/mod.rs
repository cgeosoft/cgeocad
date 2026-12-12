//! Theme, vector icons, and reusable egui widgets.

pub mod containers;
pub mod controls;
pub mod icons;
pub mod nav;
pub mod theme;

pub use containers::*;
pub use controls::*;
pub use icons::*;
pub use nav::*;
#[allow(unused_imports)]
pub use theme::{
    ACCENT, BAR_INSET, GOOD, PANEL_PAD, Palette, apply, c, dark, dark_scope, dim, fonts, glass,
    is_dark, visuals, warning_tint,
};

#[cfg(all(test, feature = "suite"))]
use eframe::egui::{self, Color32};
#[cfg(all(test, feature = "suite"))]
use theme::{DARK, LIGHT};

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/ui.rs"]
mod tests;
