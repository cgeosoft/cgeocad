//! A model with marks: the Unit card of the Model tab, and the tabs Parts
//! list and Checks of the panel at the left (`left_tabs.rs`).
//!
//! - A click on a row of the Parts list selects its parts in the 3D view. A
//!   click on a part in the view marks its row.
//! - A click on a check selects the parts that it is about.
//! - A click on a part inside a unit shows the Unit card. A change of a
//!   value goes to `units` in the data of the model and the model builds again. The
//!   `.scad` file does not change.

use super::App;
use crate::ui;
use cgeocad_plugin_api::quantity;
use cgeocad_model_tree::{FieldType, Level};
use cgeocad_openscad::library::{CORE_USE, needs_core_use, with_core_use};
use cgeocad_session::marked::unit_of;
use cgeocad_session::units::{json_value, set_unit};
use eframe::egui::{self, RichText};
use serde_json::Value as Json;
use std::time::{Duration, Instant};

/// A unit value waits this long after the last change before it is saved.
const UNIT_SETTLE: Duration = Duration::from_millis(400);

/// A change of a unit value that is not saved yet.
pub(super) struct UnitEdit {
    pub unit: String,
    pub key: String,
    pub value: Json,
    pub at: Instant,
}

/// One row of the Parts list: the text on the left, the size on the right.
/// A selected row has the selection color.
pub(super) fn list_row(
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
pub(super) fn list_row_cut(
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
const NO_MARKS: &str = "The model names no parts. A model names its parts with the modules of \
                        the CgeoCAD library.";

/// Two lines that name one part, for the user to paste in a `.scad` file.
pub(super) const EXAMPLE: &str =
    "use <cgeocad/core.scad>\ncgeocad_part(\"Lid\", make = \"print\") cube([40, 30, 2]);\n";

/// What the buttons of the Parts list card ask for.
#[derive(Clone, Copy)]
enum ListOutput {
    /// The list as Markdown to the clipboard.
    Copy,
    /// The list as a CSV file.
    Csv,
}

/// One line of the Checks tab: a check, and the number of equal checks
/// that it stands for.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct CheckRow {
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
pub(super) fn check_rows(checks: &[cgeocad_model_tree::Finding]) -> Vec<CheckRow> {
    let mut rows: Vec<CheckRow> = Vec::new();
    for f in checks {
        let same = (rows.iter_mut())
            .find(|r| r.level == f.level && r.code == f.code && r.text == f.text);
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
    pub(super) fn selected_fact(&self) -> Option<u32> {
        let m = self.marks.as_ref()?;
        let a = self.assembly.as_ref()?;
        let name = self.view3d.sel.part()?;
        let i = a.parts.iter().position(|p| p.name == name)?;
        m.marks.fact_of(i)
    }

    /// Selects the parts of the facts in the 3D view.
    pub(super) fn select_facts(&mut self, facts: &[u32]) {
        let (Some(m), Some(a)) = (&self.marks, &self.assembly) else {
            return;
        };
        let names: Vec<String> = (m.marks.parts_of(facts).into_iter())
            .filter_map(|i| a.parts.get(i).map(|p| p.name.clone()))
            .collect();
        self.view3d.sel.select_group(names);
    }

    /// The id of the unit of the Unit card: the unit of the selected part.
    pub(super) fn shown_unit(&self) -> Option<String> {
        let m = self.marks.as_ref()?;
        let f = self.selected_fact()?;
        unit_of(&m.marks.report.model, f).map(|u| u.id.clone())
    }

    /// The offer to add the `use` line of the core library, when the log of
    /// OpenSCAD tells about an unknown `cgeocad_` module. It is the only change
    /// of the code that CgeoCAD makes, and only on a click.
    pub(super) fn core_use_card(&mut self, ui: &mut egui::Ui) {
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
    pub(super) fn marks_cards(&mut self, ui: &mut egui::Ui) {
        if self.marks.is_none() {
            return;
        }
        self.unit_card(ui);
        self.plugin_cards(ui);
    }

    /// The text of the Parts list and the Checks tabs when they have no rows.
    fn no_marks_text(&self) -> &'static str {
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
    fn no_marks_help(&self, ui: &mut egui::Ui, text: &str) -> bool {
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
                RichText::new("The CgeoCAD library").size(13.0).color(ui::ACCENT),
                format!("{}/wiki/Library", super::REPO),
            );
        });
        copy
    }

    /// Copies the example lines of the library and tells the next step.
    fn copy_example(&mut self, ctx: &egui::Context) {
        ctx.copy_text(EXAMPLE.to_string());
        let text = "Copied the example. Paste it in the .scad file: Model > Edit source";
        self.toast = Some((text.to_string(), Instant::now()));
    }

    /// The Parts tab: the Parts card and the Explode card of the whole
    /// object, then the Parts list: the rows of the list in its groups.
    pub(super) fn parts_tab(&mut self, ui: &mut egui::Ui) {
        let list = self.shown_list().filter(|l| !l.rows.is_empty());
        let view = self.marks.as_ref().is_some_and(|m| m.marks.view);
        let note = (list.as_ref()).map_or(String::new(), |l| {
            super::plural_of(l.rows.len(), "row", "rows")
        });
        let mut info = String::from(
            "The parts that the model names, with equal parts on one row. Buy: parts to buy. \
             Cut: parts to cut from sheets or bars. Print: parts to print. Own: parts that you have.",
        );
        if view {
            info.push_str(" A click on a row selects its parts in the 3D view.");
        }
        let empty = self.no_marks_text();
        let selected = self.selected_fact();
        let mut click = None;
        let mut output = None;
        let mut example = false;
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            // The parts of the whole object: their colors and the explode.
            self.parts_card(ui);
            self.explode_card(ui);
            ui::card(ui, |ui| {
                if !self.left_card(ui, "Parts list", &note, &info) {
                    return;
                }
                let Some(list) = &list else {
                    example |= self.no_marks_help(ui, empty);
                    return;
                };
                let selected = selected.and_then(|f| list.row_of(f));
                ui.spacing_mut().item_spacing.y = 2.0;
                for g in &list.groups() {
                    ui.label(ui::dim(format!("{} ({})", g.make.title(), g.rows.len())));
                    for r in &g.rows {
                        let i = list.rows.iter().position(|x| x.key == r.key);
                        let qty = cgeocad_parts_list::num(r.qty);
                        let text = format!("{qty} × {}", quantity::times(&r.label));
                        let size = quantity::times(&r.size);
                        let on = i.is_some() && i == selected;
                        let (mut resp, cut) = list_row_cut(ui, on, view, &text, &size);
                        // A row with cut text shows the full text.
                        if cut {
                            resp = resp.on_hover_text(format!("{text}\n{size}"));
                        }
                        if resp.clicked() && view {
                            click = Some(r.facts.clone());
                        }
                    }
                    ui.add_space(4.0);
                }
                // The list as text: for a message, or for a spreadsheet.
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let w = (ui.available_width() - 6.0) / 2.0;
                    let button = |text: &str| ui::secondary(text).min_size(egui::vec2(w, 30.0));
                    if ui
                        .add(button("Copy"))
                        .on_hover_text("Copy the parts list as a Markdown table")
                        .clicked()
                    {
                        output = Some(ListOutput::Copy);
                    }
                    if ui
                        .add(button("Save CSV…"))
                        .on_hover_text("Write the parts list to a CSV file for a spreadsheet")
                        .clicked()
                    {
                        output = Some(ListOutput::Csv);
                    }
                });
            });
        });
        if let Some(f) = click {
            self.select_facts(&f);
        }
        if example {
            self.copy_example(ui.ctx());
        }
        match (output, &list) {
            (Some(ListOutput::Copy), Some(l)) => {
                ui.ctx().copy_text(cgeocad_parts_list::to_markdown(&l.rows, None, ""));
                let rows = super::plural_of(l.rows.len(), "row", "rows");
                self.toast = Some((format!("Copied the parts list: {rows}"), Instant::now()));
            }
            (Some(ListOutput::Csv), Some(l)) => {
                let text = cgeocad_parts_list::to_csv(&l.rows);
                self.save_parts_csv(&text);
            }
            _ => {}
        }
    }

    /// Asks for a file and writes the parts list as CSV to it.
    fn save_parts_csv(&mut self, text: &str) {
        let mut d = rfd::FileDialog::new()
            .set_title("Save the parts list")
            .set_file_name(format!("{}-parts.csv", self.stem()))
            .add_filter("CSV", &["csv"]);
        if let Some(dir) = self.export_dir() {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let message = match std::fs::write(&path, text) {
            Ok(()) => {
                crate::recent::set_export_dir(&path);
                format!("Saved {name}")
            }
            Err(e) => format!("Cannot save {name}: {e}"),
        };
        self.toast = Some((message, Instant::now()));
    }

    /// The Checks tab: the warnings, then the notes.
    pub(super) fn checks_tab(&mut self, ui: &mut egui::Ui) {
        let checks = self.shown_checks();
        let warnings = cgeocad_session::marked::warnings(&checks);
        let notes = checks.len() - warnings;
        let w = super::plural_of(warnings, "warning", "warnings");
        let n = super::plural_of(notes, "note", "notes");
        let note = match (warnings, notes) {
            (0, 0) => String::new(),
            (0, _) => n,
            (_, 0) => w,
            _ => format!("{w}, {n}"),
        };
        let info = "Warnings and notes of the model and of CgeoCAD. A click on a check selects \
                    the parts that it is about.";
        let empty = match &self.marks {
            Some(_) => "The model has no warnings and no notes.",
            None => self.no_marks_text(),
        };
        // The tab of the plugin that gave a check, to open it from the check.
        let tabs = self.tabs();
        let merged = &self.plugins.host.merged().findings;
        let rows: Vec<(CheckRow, Option<(String, String)>)> = (check_rows(&checks).into_iter())
            .map(|r| {
                let plugin = (merged.iter())
                    .find(|(_, f)| f.code == r.code && f.text == r.text)
                    .map(|(p, _)| p.clone());
                let tab = plugin.and_then(|p| {
                    let owner = super::tabs::Owner::Plugin(p);
                    tabs.iter()
                        .find(|e| e.owner == owner)
                        .map(|e| (e.id.clone(), e.label.clone()))
                });
                (r, tab)
            })
            .collect();
        let mut click = None;
        let mut open = None;
        let mut example = false;
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            ui::card(ui, |ui| {
                if !self.left_card(ui, "Checks", &note, info) {
                    return;
                }
                if rows.is_empty() {
                    example |= self.no_marks_help(ui, empty);
                    return;
                }
                ui.spacing_mut().item_spacing.y = 4.0;
                for (r, tab) in &rows {
                    let (word, color) = match r.level {
                        Level::Warning => ("Warning", ui::c().warning),
                        Level::Note => ("Note", ui::c().dim),
                    };
                    let mut job = egui::text::LayoutJob::default();
                    let font = egui::FontId::proportional(13.0);
                    let fmt = |color| egui::TextFormat::simple(font.clone(), color);
                    job.append(&format!("{word}  "), 0.0, fmt(color));
                    job.append(&r.text, 0.0, fmt(ui::c().text));
                    if r.count > 1 {
                        job.append(&format!("  ({} times)", r.count), 0.0, fmt(ui::c().dim));
                    }
                    // The line reacts to a click when the check has parts: it
                    // shows a hover state and a hand.
                    let can = !r.facts.is_empty();
                    let back = ui.painter().add(egui::Shape::Noop);
                    let sense = if can {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    let resp = ui
                        .add(egui::Label::new(job).wrap().sense(sense))
                        .on_hover_text(format!("Code: {}", r.code));
                    if can && resp.hovered() {
                        let rect = resp.rect.expand2(egui::vec2(6.0, 3.0));
                        let fill = ui::c().input_hover;
                        ui.painter()
                            .set(back, egui::Shape::rect_filled(rect, 6.0, fill));
                    }
                    let resp = if can {
                        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    } else {
                        resp
                    };
                    if resp.clicked() {
                        click = Some(r.facts.clone());
                    }
                    if can || tab.is_some() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let rtl = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(rtl, |ui| {
                                if let Some((id, label)) = tab
                                    && ui
                                        .add(ui::secondary(&format!("Open {label}")))
                                        .on_hover_text("Open the tab of the plugin of this check")
                                        .clicked()
                                {
                                    open = Some(id.clone());
                                }
                                if can
                                    && ui
                                        .add(ui::secondary("Show parts"))
                                        .on_hover_text("Select the parts of this check in the 3D view")
                                        .clicked()
                                {
                                    click = Some(r.facts.clone());
                                }
                            });
                        });
                    }
                    ui.add_space(2.0);
                }
            });
        });
        if example {
            self.copy_example(ui.ctx());
        }
        if let Some(f) = click {
            self.select_facts(&f);
        }
        if let Some(id) = open {
            self.open_tab(&id);
        }
    }

    fn unit_card(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.shown_unit() else { return };
        let Some(m) = &self.marks else { return };
        let Some(unit) = m
            .marks
            .report
            .model
            .units
            .iter()
            .find(|u| u.id == id)
            .cloned()
        else {
            return;
        };
        let saved = self.def.unit(&id).cloned();
        let info = "The values of the unit of the selected part. A change goes to the data of the model \
                    of the model, and the model builds again. The .scad file does not change.";
        let mut edit: Option<(String, Option<Json>)> = None;
        ui::card(ui, |ui| {
            if !self.card_head_info(ui, &format!("Unit {id}"), "", info) {
                return;
            }
            for f in &unit.fields {
                let pending = (self.unit_edit.as_ref())
                    .filter(|e| e.unit == id && e.key == f.key)
                    .map(|e| e.value.clone());
                let shown = pending
                    .clone()
                    .or_else(|| saved.as_ref().and_then(|s| s.get(&f.key).cloned()))
                    .and_then(|v| cgeocad_params::definition::value_text(&v))
                    .or_else(|| f.value.clone())
                    .unwrap_or_else(|| f.default.clone());
                let kind = f.field_type();
                let label = super::humanize(&f.key);
                match &kind {
                    FieldType::Range { min, step, max } => {
                        let mut v: f64 = shown.trim().parse().unwrap_or(*min);
                        if super::setting(ui, &label, &mut v, *min..=*max, *step, "") {
                            edit = Some((f.key.clone(), Some(json_value(&kind, &v.to_string()))));
                        }
                    }
                    FieldType::Choice(list) => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&label).size(14.0));
                            let rtl = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(rtl, |ui| {
                                egui::ComboBox::from_id_salt(("unit", &id, &f.key))
                                    .selected_text(&shown)
                                    .show_ui(ui, |ui| {
                                        for c in list {
                                            if ui.selectable_label(*c == shown, c).clicked() {
                                                edit = Some((
                                                    f.key.clone(),
                                                    Some(json_value(&kind, c)),
                                                ));
                                            }
                                        }
                                    });
                            });
                        });
                    }
                    FieldType::Bool => {
                        let mut on = shown == "true";
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&label).size(14.0));
                            let rtl = egui::Layout::right_to_left(egui::Align::Center);
                            ui.with_layout(rtl, |ui| {
                                if ui::toggle(ui, &mut on).changed() {
                                    edit = Some((f.key.clone(), Some(Json::Bool(on))));
                                }
                            });
                        });
                    }
                    FieldType::Text | FieldType::Other(_) => {
                        let mut t = shown.clone();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&label).size(14.0));
                            let resp = ui.text_edit_singleline(&mut t);
                            if resp.changed() {
                                edit = Some((f.key.clone(), Some(json_value(&kind, &t))));
                            }
                        });
                    }
                }
            }
            let any = saved.as_ref().is_some_and(|s| !s.values.is_empty());
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(any, ui::secondary("Defaults"))
                        .on_hover_text("Remove the values of this unit from the data of the model")
                        .clicked()
                    {
                        edit = Some((String::new(), None));
                    }
                });
            });
        });
        ui.add_space(4.0);
        match edit {
            Some((key, None)) if key.is_empty() => {
                let keys: Vec<String> = saved
                    .map(|s| s.values.into_iter().map(|v| v.0).collect())
                    .unwrap_or_default();
                for k in keys {
                    self.save_unit(&id, &k, None);
                }
            }
            Some((key, value)) => {
                ui.ctx().request_repaint_after(UNIT_SETTLE);
                self.unit_edit = Some(UnitEdit {
                    unit: id,
                    key,
                    value: value.unwrap_or(Json::Null),
                    at: Instant::now(),
                });
            }
            None => {}
        }
    }

    /// Saves a waiting unit change when it did not change for a moment.
    pub(super) fn poll_unit_edit(&mut self, ctx: &egui::Context) {
        let Some(e) = &self.unit_edit else { return };
        let wait = UNIT_SETTLE.saturating_sub(e.at.elapsed());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        let Some(e) = self.unit_edit.take() else {
            return;
        };
        self.save_unit(&e.unit, &e.key, Some(e.value));
    }

    /// Writes a unit value to the data of the model and builds the model again.
    /// `None` removes the value.
    pub(super) fn save_unit(&mut self, unit: &str, key: &str, value: Option<Json>) {
        if let Err(e) = self.set_unit_value(unit, key, value) {
            self.toast = Some((format!("Cannot set the value: {e}"), Instant::now()));
        }
    }

    /// Checks and writes a unit value, then builds again.
    pub(super) fn set_unit_value(
        &mut self,
        unit: &str,
        key: &str,
        value: Option<Json>,
    ) -> Result<(), String> {
        let m = self.marks.as_ref().ok_or("The model has no marks")?;
        let units = m.marks.report.model.units.clone();
        let place = self.work_place()?;
        set_unit(&place, &units, unit, key, value).map_err(|e| format!("{e:#}"))?;
        self.load_def();
        self.start_render();
        Ok(())
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/marks_ui.rs"]
mod tests;
