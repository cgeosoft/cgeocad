use super::*;

impl App {
    /// The Parts tab: the Parts card and the Explode card of the whole
    /// object, then the Parts list: the rows of the list in its groups.
    pub(crate) fn parts_tab(&mut self, ui: &mut egui::Ui) {
        let list = self.shown_list().filter(|l| !l.rows.is_empty());
        let view = self.marks.as_ref().is_some_and(|m| m.marks.view);
        let note = (list.as_ref()).map_or(String::new(), |l| {
            crate::app::plural_of(l.rows.len(), "row", "rows")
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
                ui.ctx()
                    .copy_text(cgeocad_parts_list::to_markdown(&l.rows, None, ""));
                let rows = crate::app::plural_of(l.rows.len(), "row", "rows");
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
    pub(crate) fn save_parts_csv(&mut self, text: &str) {
        let mut d = rfd::FileDialog::new()
            .set_title("Save the parts list")
            .set_file_name(format!("{}-parts.csv", self.stem()))
            .add_filter("CSV", &["csv"]);
        if let Some(dir) = self.export_dir() {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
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
    pub(crate) fn checks_tab(&mut self, ui: &mut egui::Ui) {
        let checks = self.shown_checks();
        let warnings = cgeocad_session::marked::warnings(&checks);
        let notes = checks.len() - warnings;
        let w = crate::app::plural_of(warnings, "warning", "warnings");
        let n = crate::app::plural_of(notes, "note", "notes");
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
                    let owner = crate::app::tabs::Owner::Plugin(p);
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
                                        .on_hover_text(
                                            "Select the parts of this check in the 3D view",
                                        )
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
}
