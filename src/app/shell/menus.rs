//! The menu bar and its menus: File, Model, View and Help. The Edit menu
//! is in `undo.rs`, the Plugins menu in `plugin_menu.rs`.

use crate::app::*;

impl App {
    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        self.menu_bar_rect = ui.max_rect();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
            ui::paint_app_mark(ui.painter(), r);
            ui.add_space(6.0);
            for (menu, label) in MENUS {
                let open = self.menu == Some(menu);
                let r = ui::menu_trigger(ui, label, open);
                if r.clicked() {
                    self.menu = if open { None } else { Some(menu) };
                } else if r.hovered() && self.menu.is_some() {
                    self.menu = Some(menu);
                }
                if self.menu == Some(menu) {
                    self.menu_at = r.rect.left_bottom();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.menu_bar_title(ui);
            });
        });
    }

    /// The open dropdown. A click on a row or outside it closes the menu.
    pub(crate) fn menu_popup(&mut self, ctx: &egui::Context) {
        let Some(menu) = self.menu else {
            return;
        };
        let area = egui::Area::new(egui::Id::unique("menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(self.menu_at + Vec2::new(0.0, 4.0))
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame(ui, |ui| match menu {
                        Menu::File => self.file_menu(ui),
                        Menu::Edit => self.edit_menu(ui),
                        Menu::Model => self.model_menu(ui),
                        Menu::View => self.view_menu(ui),
                        Menu::Plugins => self.plugins_menu(ui),
                        Menu::Help => self.help_menu(ui),
                    })
                })
            });
        if self.sub_row.is_some_and(|(m, _)| m != menu) {
            self.sub_row = None;
        }
        let sub_rect = self.sub_row.map(|(_, row)| {
            // The submenu touches the menu, so the pointer can move across.
            let at = egui::pos2(area.response.rect.right() - 2.0, row.top() - 7.0);
            match menu {
                Menu::Plugins => self.plugin_submenu(ctx, at),
                _ => self.examples_popup(ctx, at),
            }
        });
        let (pos, pressed, clicked, esc) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.any_pressed(),
                i.pointer.any_click(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let on_menu = pos.is_some_and(|p| area.response.rect.contains(p));
        let on_bar = pos.is_some_and(|p| self.menu_bar_rect.contains(p));
        let on_sub = pos.is_some_and(|p| sub_rect.is_some_and(|r| r.contains(p)));
        // The row spans the menu height only, so its margin keeps the submenu open.
        let on_row = pos.is_some_and(|p| {
            self.sub_row
                .is_some_and(|(_, r)| on_menu && r.y_range().contains(p.y))
        });
        if on_menu && !on_row {
            self.sub_row = None;
        }
        let picked = clicked && (on_sub || (on_menu && !on_row));
        if esc || (pressed && !on_menu && !on_bar && !on_sub) || picked {
            self.menu = None;
            self.sub_row = None;
        }
    }

    /// The Examples submenu at `at`. Returns its rectangle.
    pub(crate) fn examples_popup(&mut self, ctx: &egui::Context, at: egui::Pos2) -> egui::Rect {
        egui::Area::new(egui::Id::unique("examples_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame(ui, |ui| {
                        for project in &examples::PROJECTS {
                            ui::menu_header(ui, project.title);
                            for (label, file) in project.models {
                                if ui::menu_item(ui, label, "", true, false).clicked() {
                                    self.open_example(file);
                                }
                            }
                        }
                    })
                })
            })
            .response
            .rect
    }

    /// Opens the example project of the model `file` and shows the object
    /// of that model.
    pub(crate) fn open_example(&mut self, file: &str) {
        match examples::extract(file) {
            Ok(path) => match Self::example_project(&path) {
                Some(project) => self.open_with(project, None, Some(&path)),
                None => self.open(path),
            },
            Err(e) => self.error = Some(format!("cannot write the examples: {e}")),
        }
    }

    pub(crate) fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "New project…", "Ctrl+Shift+N", true, false).clicked() {
            self.new_project();
        }
        if ui::menu_item(ui, "New model…", "Ctrl+N", true, false).clicked() {
            self.new_model();
        }
        if ui::menu_item(ui, "Open…", "Ctrl+O", true, false).clicked() {
            self.pick_file();
        }
        let has = self.project.is_some();
        if ui::menu_item(ui, "Add object…", "", has, false)
            .on_hover_text("Add a .scad, STL or 3MF file to the project")
            .clicked()
        {
            self.add_object_file();
        }
        let scene_tip = if has && self.single_model() {
            "A model that is open alone has no scenes. Save it as a project first"
        } else {
            "Add a scene. A scene has its own list of the objects that show. \
             The Project tab then has the list of the scenes"
        };
        if ui::menu_item(ui, "New scene", "", self.can_add_scene(), false)
            .on_hover_text(scene_tip)
            .clicked()
        {
            self.open_left_tab(ui.ctx(), 0);
            self.new_scene();
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Save project", "Ctrl+S", has, false).clicked() {
            self.save_project();
        }
        if ui::menu_item(ui, "Save project as…", "Ctrl+Shift+S", has, false).clicked() {
            self.save_project_as();
        }
        if ui::menu_item(ui, "Discard changes…", "", self.can_discard(), false)
            .on_hover_text("Open the project as its file has it. A window asks first")
            .clicked()
        {
            self.discard_ask = true;
        }
        if ui::menu_item(ui, "Close project", "Ctrl+W", has, false)
            .on_hover_text("Show the start page. Changes that are not saved stay in a working copy")
            .clicked()
        {
            self.close_to_start();
        }
        ui::menu_separator(ui);
        let examples = ui::menu_item(ui, "Examples", "\u{25B6}", true, false);
        if examples.hovered() {
            self.sub_row = Some((Menu::File, examples.rect));
        }
        ui::menu_header(ui, "Recent");
        if self.recent.is_empty() {
            ui::menu_item(ui, "No recent projects", "", false, false);
        }
        // The list is newest first, so the first entry is the open project.
        for (i, path) in self.recent.clone().into_iter().enumerate() {
            if recent_row(ui, &path, i == 0 && self.project.is_some()) {
                self.open(path);
            }
        }
        if !self.recent.is_empty() && ui::menu_item(ui, "Clear list", "", true, false).clicked() {
            self.clear_recent();
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Settings", "Ctrl+,", true, false).clicked() {
            self.open_settings();
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Quit", "Ctrl+Q", true, false).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(crate) fn model_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "Build now", "F5", self.file.is_some(), false).clicked() {
            self.start_render();
        }
        if ui::menu_item(ui, "Auto build", "", true, self.auto_render).clicked() {
            self.auto_render = !self.auto_render;
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Edit source", "", self.file.is_some(), false)
            .on_hover_text("Open the .scad file in a text editor")
            .clicked()
        {
            self.edit_source();
        }
        let has_file = self.file.is_some() || self.project.is_some();
        if ui::menu_item(ui, "Show in folder", "", has_file, false)
            .on_hover_text("Show the file in the file manager")
            .clicked()
        {
            self.show_in_folder();
        }
        ui::menu_separator(ui);
        let can_export = self.can_export();
        // The same words as the export menu of the bars: each entry tells
        // what the file has.
        for (fmt, built) in EXPORTS {
            let label = format!("Export {}", export_label(fmt, built));
            if ui::menu_item(ui, &label, "", can_export, false)
                .on_hover_text(export_tip(fmt, built))
                .clicked()
            {
                self.export_as(fmt, built);
            }
        }
        if !crate::parts::names(&self.params).is_empty() {
            for slicer in Slicer::ALL {
                let label = format!("Export multicolor 3MF for {}", slicer.label());
                if ui::menu_item(ui, &label, "", can_export, false).clicked() {
                    self.export_parts(slicer);
                }
            }
        }
    }

    pub(crate) fn view_menu(&mut self, ui: &mut egui::Ui) {
        for e in self.tabs().into_iter().filter(|e| e.standard) {
            let key = e.key.map_or("", |k| k.name());
            let shown = self.shown_tab() == Some(e.id.as_str());
            if ui::menu_item(ui, &e.label, key, true, shown).clicked() {
                self.open_tab(&e.id);
            }
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Fit", "F", self.mesh.is_some(), false).clicked() {
            self.fit();
        }
        for (label, yaw, pitch) in VIEWS {
            if ui::menu_item(ui, label, "", true, false).clicked() {
                self.set_view(yaw, pitch);
            }
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Wireframe", "W", true, self.wireframe).clicked() {
            self.wireframe = !self.wireframe;
        }
        if ui::menu_item(ui, "Grid", "", true, self.grid).clicked() {
            self.grid = !self.grid;
        }
        if ui::menu_item(ui, "Shadow", "", true, self.shadow).clicked() {
            self.shadow = !self.shadow;
        }
        let parts = self.assembly.as_ref().map_or(0, |a| a.parts.len());
        let explode = self.view3d.explode;
        if ui::menu_item(ui, "Explode", "E", parts >= 2, explode).clicked() {
            self.toggle_explode();
        }
        let has_project = self.project.is_some();
        if ui::menu_item(ui, "All objects", "", has_project, self.show_all)
            .on_hover_text("Show all objects of the scene, not only the selected object")
            .clicked()
        {
            self.set_show_all(!self.show_all);
        }
        // The console is a tab of the tab strip, which shows only with a model.
        let has_model = self.file.is_some();
        if ui::menu_item(ui, "OpenSCAD console", "", has_model, self.show_log).clicked() {
            self.show_log = !self.show_log;
            self.side_dock.set_open(true);
        }
        if ui::menu_item(ui, "Tab names", "", true, self.cfg.tab_names)
            .on_hover_text(
                "Show the name of each tab below its icon. A small window shows only the icons",
            )
            .clicked()
        {
            self.cfg.tab_names = !self.cfg.tab_names;
            if let Some(edit) = &mut self.cfg_edit {
                edit.tab_names = self.cfg.tab_names;
            }
            if let Err(e) = self.cfg.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
        }
        ui::menu_separator(ui);
        let full = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
        if ui::menu_item(ui, "Full screen", "F11", true, full).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
    }

    pub(crate) fn help_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "Welcome tour", "", true, false).clicked() {
            self.tour = Some(tour::Tour::new());
        }
        if ui::menu_item(ui, "Documentation", "", true, false)
            .on_hover_text("Open the wiki in the browser: the pages for each tab, the examples and the answers")
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(docs::WIKI));
        }
        if ui::menu_item(ui, "GitHub page", "", true, false).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPO));
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "About and shortcuts", "", true, false).clicked() {
            self.show_about = true;
        }
    }
}
