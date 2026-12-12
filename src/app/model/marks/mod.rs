//! A model with marks: the Unit card of the Model tab, and the tabs Parts
//! list and Checks of the panel at the left (`left_tabs.rs`).
//!
//! - A click on a row of the Parts list selects its parts in the 3D view. A
//!   click on a part in the view marks its row.
//! - A click on a check selects the parts that it is about.
//! - A click on a part inside a unit shows the Unit card. A change of a
//!   value goes to `units` in the data of the model and the model builds again. The
//!   `.scad` file does not change.

use crate::app::App;
use crate::ui;
use cgeocad_model_tree::{FieldType, Level};
use cgeocad_openscad::library::{CORE_USE, needs_core_use, with_core_use};
use cgeocad_plugin_api::quantity;
use cgeocad_session::marked::unit_of;
use cgeocad_session::units::{json_value, set_unit};
use eframe::egui::{self, RichText};
use serde_json::Value as Json;
use std::time::{Duration, Instant};

/// A unit value waits this long after the last change before it is saved.
const UNIT_SETTLE: Duration = Duration::from_millis(400);

mod tabs;
mod unit_card;

/// A change of a unit value that is not saved yet.
pub(crate) struct UnitEdit {
    pub unit: String,
    pub key: String,
    pub value: Json,
    pub at: Instant,
}

/// One row of the Parts list: the text on the left, the size on the right.
/// A selected row has the selection color.
pub(crate) fn list_row(
    ui: &mut egui::Ui,
    on: bool,
    click: bool,
    text: &str,
    size: &str,
) -> egui::Response {
    list_row_cut(ui, on, click, text, size).0
}

/// `list_row`, and true when the text or the size does not fit and ends
/// with "…".
pub(crate) fn list_row_cut(
    ui: &mut egui::Ui,
    on: bool,
    click: bool,
    text: &str,
    size: &str,
) -> (egui::Response, bool) {
    let w = ui.available_width();
    let sense = if click {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), sense);
    let p = ui.painter();
    if on || (click && resp.hovered()) {
        let fill = if on { ui::c().selection } else { ui::c().input };
        p.rect_filled(rect, 4.0, fill);
    }
    let left = rect.left_center() + egui::vec2(6.0, 0.0);
    let right = rect.right_center() - egui::vec2(6.0, 0.0);
    // The size takes at most half the row, so that the label keeps room.
    let font = egui::FontId::proportional(12.5);
    let mut job = egui::text::LayoutJob::simple_singleline(size.into(), font, ui::c().dim);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() * 0.5 - 12.0);
    let g = p.layout_job(job);
    let mut cut = g.elided;
    let size =
        egui::Rect::from_min_size(right - egui::vec2(g.size().x, g.size().y / 2.0), g.size());
    p.galley(size.min, g, ui::c().dim);
    // A long label ends with "…" before the size.
    let font = egui::FontId::proportional(13.5);
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ui::c().text);
    job.wrap = egui::text::TextWrapping::truncate_at_width((size.left() - left.x - 8.0).max(24.0));
    let g = p.layout_job(job);
    cut |= g.elided;
    p.galley(left - egui::vec2(0.0, g.size().y / 2.0), g, ui::c().text);
    let resp = if click {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    (resp, cut)
}

/// The text of the Parts list and of the Checks tab for a model that names
/// no parts.
pub(crate) const NO_MARKS: &str = "The model names no parts. A model names its parts with the modules of \
                        the CgeoCAD library.";

/// Two lines that name one part, for the user to paste in a `.scad` file.
pub(crate) const EXAMPLE: &str =
    "use <cgeocad/core.scad>\ncgeocad_part(\"Lid\", make = \"print\") cube([40, 30, 2]);\n";

/// What the buttons of the Parts list card ask for.
#[derive(Clone, Copy)]
pub(crate) enum ListOutput {
    /// The list as Markdown to the clipboard.
    Copy,
    /// The list as a CSV file.
    Csv,
}

/// One line of the Checks tab: a check, and the number of equal checks
/// that it stands for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CheckRow {
    pub level: Level,
    pub code: String,
    pub text: String,
    /// The facts of all equal checks, each one time.
    pub facts: Vec<u32>,
    pub count: usize,
}

/// The lines of the Checks tab: the warnings first, then the notes, each
/// group in its order. Checks with the same level, code and text are one
/// line with a count.
pub(crate) fn check_rows(checks: &[cgeocad_model_tree::Finding]) -> Vec<CheckRow> {
    let mut rows: Vec<CheckRow> = Vec::new();
    for f in checks {
        let same =
            (rows.iter_mut()).find(|r| r.level == f.level && r.code == f.code && r.text == f.text);
        match same {
            Some(r) => {
                r.count += 1;
                for fact in &f.facts {
                    if !r.facts.contains(fact) {
                        r.facts.push(*fact);
                    }
                }
            }
            None => rows.push(CheckRow {
                level: f.level,
                code: f.code.clone(),
                text: f.text.clone(),
                facts: f.facts.clone(),
                count: 1,
            }),
        }
    }
    // A stable sort keeps the order in each group.
    rows.sort_by_key(|r| r.level != Level::Warning);
    rows
}

impl App {
    /// The fact of the selected part.
    pub(crate) fn selected_fact(&self) -> Option<u32> {
        let m = self.marks.as_ref()?;
        let a = self.assembly.as_ref()?;
        let name = self.view3d.sel.part()?;
        let i = a.parts.iter().position(|p| p.name == name)?;
        m.marks.fact_of(i)
    }

    /// Selects the parts of the facts in the 3D view.
    pub(crate) fn select_facts(&mut self, facts: &[u32]) {
        let (Some(m), Some(a)) = (&self.marks, &self.assembly) else {
            return;
        };
        let names: Vec<String> = (m.marks.parts_of(facts).into_iter())
            .filter_map(|i| a.parts.get(i).map(|p| p.name.clone()))
            .collect();
        self.view3d.sel.select_group(names);
    }

    /// The id of the unit of the Unit card: the unit of the selected part.
    pub(crate) fn shown_unit(&self) -> Option<String> {
        let m = self.marks.as_ref()?;
        let f = self.selected_fact()?;
        unit_of(&m.marks.report.model, f).map(|u| u.id.clone())
    }

    /// The offer to add the `use` line of the core library, when the log of
    /// OpenSCAD tells about an unknown `cgeocad_` module. It is the only change
    /// of the code that CgeoCAD makes, and only on a click.
    pub(crate) fn core_use_card(&mut self, ui: &mut egui::Ui) {
        if self.job.is_some() || !needs_core_use(&self.log) {
            return;
        }
        let Some(file) = self.file.clone() else {
            return;
        };
        // The file has the line: the unknown module is of a library that is
        // not on the path, for example of a plugin that is not included.
        if std::fs::read_to_string(&file).is_ok_and(|s| with_core_use(&s).is_none()) {
            return;
        }
        let mut add = false;
        ui::card(ui, |ui| {
            ui.label(RichText::new("CgeoCAD library").strong());
            ui.label(ui::dim(format!(
                "The model calls cgeocad_ modules, but it has no line {CORE_USE}. \
                 OpenSCAD then ignores them."
            )));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    add = ui
                        .add(ui::primary("Add the line"))
                        .on_hover_text("Write the line at the top of the .scad file")
                        .clicked();
                });
            });
        });
        ui.add_space(4.0);
        if add {
            let r = std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|src| match with_core_use(&src) {
                    Some(new) => std::fs::write(&file, new).map_err(|e| e.to_string()),
                    None => Ok(()),
                });
            match r {
                Ok(()) => self.reload(),
                Err(e) => {
                    self.toast = Some((format!("Cannot write the file: {e}"), Instant::now()))
                }
            }
        }
    }

    /// The cards of the marks in the Model tab, under the card of the
    /// selected part: the Unit card of its unit and the cards of the
    /// plugins.
    pub(crate) fn marks_cards(&mut self, ui: &mut egui::Ui) {
        if self.marks.is_none() {
            return;
        }
        self.unit_card(ui);
        self.plugin_cards(ui);
    }

    /// The text of the Parts list and the Checks tabs when they have no rows.
    pub(crate) fn no_marks_text(&self) -> &'static str {
        if self.marks.is_none() && (self.job.is_some() || self.parts_job.is_some()) {
            "CgeoCAD shows the data after the build."
        } else {
            NO_MARKS
        }
    }

    /// The text of an empty Parts list or Checks tab. For a model that
    /// names no parts, it also has the next step: a link to the wiki page
    /// of the library, and a button that copies two example lines. Gives
    /// true on a click of the button.
    pub(crate) fn no_marks_help(&self, ui: &mut egui::Ui, text: &str) -> bool {
        ui.add(egui::Label::new(ui::dim(text)).wrap());
        // A box or a mesh has no source, and a build that runs gives the
        // data soon.
        if self.file.is_none() || self.marks.is_some() || text != NO_MARKS {
            return false;
        }
        ui.add_space(6.0);
        let mut copy = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            copy = ui
                .add(ui::secondary("Copy an example"))
                .on_hover_text(format!("Copy these lines for the .scad file:\n{EXAMPLE}"))
                .clicked();
            ui.hyperlink_to(
                RichText::new("The CgeoCAD library")
                    .size(13.0)
                    .color(ui::ACCENT),
                format!("{}/wiki/Library", crate::app::REPO),
            );
        });
        copy
    }

    /// Copies the example lines of the library and tells the next step.
    pub(crate) fn copy_example(&mut self, ctx: &egui::Context) {
        ctx.copy_text(EXAMPLE.to_string());
        let text = "Copied the example. Paste it in the .scad file: Model > Edit source";
        self.toast = Some((text.to_string(), Instant::now()));
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/app/marks_ui.rs"]
mod tests;
