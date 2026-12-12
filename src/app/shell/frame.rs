//! Top-level window layout (`eframe::App`), menus list, and modal frame.

use crate::app::*;

/// The width of the list of sections of the Settings view, the width of
/// the list of the plugins, and the most width of its pages.
pub(crate) const SETTINGS_NAV: f32 = 240.0;
pub(crate) const SETTINGS_SUB: f32 = 240.0;
pub(crate) const SETTINGS_PAGE: f32 = 760.0;

/// The least width of the 3D view with both side panels open. In a
/// narrower window, the panel at the right hides by itself.
pub(crate) const VIEW_MIN: f32 = 360.0;

#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Menu {
    File,
    Edit,
    Model,
    View,
    Plugins,
    Help,
}

pub(crate) const MENUS: [(Menu, &str); 6] = [
    (Menu::File, "File"),
    (Menu::Edit, "Edit"),
    (Menu::Model, "Model"),
    (Menu::View, "View"),
    (Menu::Plugins, "Plugins"),
    (Menu::Help, "Help"),
];

pub(crate) const SHORTCUTS: [(&str, &str); 26] = [
    ("Ctrl+Shift+N", "New project"),
    ("Ctrl+N", "New model"),
    ("Ctrl+O", "Open a file"),
    ("Ctrl+S", "Save project"),
    ("Ctrl+Shift+S", "Save project as"),
    ("Ctrl+W", "Close the project and show the start page"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z, Ctrl+Y", "Redo"),
    ("Ctrl+,", "Settings"),
    ("Ctrl+Q", "Quit"),
    ("Alt+F, E, M, V, P, H", "Open a menu"),
    (
        "1, 2, 3, 4",
        "The tabs at the left: Project, Parameters, Parts, Checks",
    ),
    ("F11", "Full screen"),
    ("F5", "Build now"),
    ("F, double click", "Fit the selected object"),
    ("W", "Wireframe"),
    ("E", "Explode the parts"),
    ("M", "Measure the distance between two points"),
    ("O", "Model or Optimize tab"),
    ("R", "Model or Render tab"),
    ("Up, Down, PgUp, PgDn", "Change the slice layer"),
    ("Left drag", "Orbit"),
    ("Right drag, Shift + left drag", "Pan"),
    ("Click", "Select a part, or another object"),
    ("Right click", "Part menu: focus, color"),
    ("Esc", "Clear the selection and the focus"),
];

impl App {
    /// The frame of a small modal window.
    pub(crate) fn dialog_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
    }
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        // The Settings window previews its theme before it is saved.
        let theme = self
            .cfg_edit
            .as_ref()
            .map_or(self.cfg.theme.as_str(), |e| e.theme.as_str());
        let dark = match theme {
            "dark" => true,
            "light" => false,
            _ => ctx.system_theme().is_none_or(|t| t == egui::Theme::Dark),
        };
        if dark != ui::is_dark() || !self.themed {
            ui::apply(ctx, dark);
            self.themed = true;
        }
        // The size of the text and of the controls. The Settings window
        // shows its size before it is saved, as its theme.
        let size = (self.cfg_edit.as_ref()).map_or(self.cfg.text_size, |e| e.text_size);
        if self.text_size != Some(size) {
            ctx.set_zoom_factor(size.scale());
            self.text_size = Some(size);
        }
        self.poll(ctx);
        // A close of the window with changes in the project asks first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.window_can_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.send_thumbs(ctx);
        self.refresh_kinds();
        self.update.poll(ctx, self.cfg.update_check);
        self.shortcuts(ctx);
        let title = match self.project_name() {
            Some(n) if self.can_discard() => format!("CgeoCAD · {n} *"),
            Some(n) => format!("CgeoCAD · {n}"),
            None => "CgeoCAD".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        // The outer size: 32 points and the stroke above and below.
        egui::Panel::top("top")
            .exact_size(34.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui::dark().bg)
                    .inner_margin(egui::Margin::symmetric(10, 0))
                    .stroke(egui::Stroke::new(1.0_f32, ui::dark().line)),
            )
            .show(root, |ui| ui::dark_scope(ui, |ui| self.menu_bar(ui)));
        self.work_notice(ctx);
        self.discard_window(ctx);
        self.close_window(ctx);
        self.new_model_window(ctx);
        self.drop_window(ctx);
        self.new_set_dialog(ctx);
        self.delete_set_dialog(ctx);
        self.about_window(ctx);
        if self.consent.is_some() {
            self.consent_window(ctx);
        } else if self.no_manifold.is_some() {
            self.openscad_notice(ctx);
        } else if self.copy_notice.is_some() {
            self.copy_notice_window(ctx);
        } else {
            self.tour_window(ctx);
        }
        self.fix_info_window(ctx);
        self.changes_window(ctx);
        self.part_colors_window(ctx);
        self.part_color_window(ctx);
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(14, 0))
                    .stroke(line),
            )
            .show(root, |ui| self.status_bar(ui));
        // The side panels have a border only on the side of the 3D view.
        let side = egui::Frame::NONE
            .fill(ui::c().panel)
            .inner_margin(egui::Margin::same(18));
        let edge = |ctx: &egui::Context, x: f32, rect: egui::Rect| {
            ctx.layer_painter(egui::LayerId::background())
                .vline(x, rect.y_range(), line);
        };
        // The Settings view fills the window, with or without a project.
        if self.cfg_edit.is_some() {
            self.settings_view(root);
            self.menu_popup(ctx);
            self.update_notice(ctx);
            return;
        }
        // Without a project, the start page fills the window at the right
        // of the tab strip. The strip then has only the Settings tab.
        if self.project.is_none() {
            self.strip_names = self.cfg.tab_names
                && ui::strip_names_fit(ctx.content_rect().size(), 0.0, VIEW_MIN, 62.0, 5);
            let strip = egui::Panel::left("left_strip")
                .resizable(false)
                .exact_size(ui::strip_width(self.strip_names))
                .frame(
                    egui::Frame::NONE
                        .fill(ui::c().bg)
                        .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
                )
                .show_separator_line(false)
                .show(root, |ui| self.left_strip(ui))
                .response
                .rect;
            ctx.layer_painter(egui::LayerId::background()).vline(
                strip.right() - 0.5,
                strip.y_range(),
                line,
            );
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(root, |ui| self.start_page(ui));
            self.menu_popup(ctx);
            self.update_notice(ctx);
            return;
        }
        // In a narrow window, for example a window tiled to half of the
        // screen, a side panel gets at most 40 % of the width, so that the
        // 3D view keeps some room. The content of each tab of the app fits
        // in 320 points, so that a change of tab does not change the width
        // of a panel.
        let size = ctx.content_rect().size();
        let width = size.x;
        let range = |max: f32| 320.0..=max.min(width * 0.4).max(320.0);
        // The tab strips show the names of their tabs when the window has
        // the room for the names, the open panels and the 3D view. A
        // narrower window shows only the icons, before the panel at the
        // right hides.
        let (params_range, side_range) = (range(560.0), range(480.0));
        let side_tab = if self.show_log {
            "console"
        } else {
            self.tab.as_str()
        }
        .to_string();
        self.params_dock
            .tab(left_tabs::open_tab_name(ctx, self.single_model()));
        self.side_dock.tab(&side_tab);
        let (left_w, left_open) = self.params_dock.state(ctx, &params_range);
        let (right_w, right_open) = self.side_dock.state(ctx, &side_range);
        let panels = if left_open { left_w } else { 0.0 } + if right_open { right_w } else { 0.0 };
        // The menu bar and the status bar.
        let bars = 34.0 + 28.0;
        let tabs = self.tabs().len().max(4) + 1;
        self.strip_names =
            self.cfg.tab_names && ui::strip_names_fit(size, panels, VIEW_MIN, bars, tabs);
        let strip_width = ui::strip_width(self.strip_names);
        // The tab strip of the panel at the left, at the left edge of the
        // window. It has the style of the tab strip at the right edge.
        let left_strip = egui::Panel::left("left_strip")
            .resizable(false)
            .exact_size(strip_width)
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
            )
            .show_separator_line(false)
            .show(root, |ui| self.left_strip(ui))
            .response
            .rect;
        edge(ctx, left_strip.right() - 0.5, left_strip);
        // The handles at the middle of the panel edges set the width and
        // hide the panels (`dock`), not the edges.
        let area = root.available_rect_before_wrap();
        let (w, mut open) = self.params_dock.state(ctx, &params_range);
        let left_width = if open { w } else { 0.0 };
        let params = egui::Panel::left("params")
            .resizable(false)
            .exact_size(w)
            .frame(side.inner_margin(egui::Margin {
                top: ui::PANEL_PAD,
                ..egui::Margin::ZERO
            }))
            .show_collapsible(root, &mut open, |ui| {
                let room = ui.available_width();
                self.left_panel(ui);
                ui.min_rect().width() - room
            })
            .map(|r| {
                self.params_dock.fit(w, r.inner);
                r.response.rect
            });
        if let Some(r) = params {
            edge(ctx, r.right() - 0.5, r);
        }
        // The tab strip at the right edge of the window, at the right of
        // the side panel. It has the darker color of the status bar.
        let strip = egui::Panel::right("tab_strip")
            .resizable(false)
            .exact_size(strip_width)
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
            )
            .show_separator_line(false)
            .show(root, |ui| self.side_tabs(ui))
            .response
            .rect;
        edge(ctx, strip.left() + 0.5, strip);
        // In a window that leaves the 3D view less than `VIEW_MIN` with
        // both panels, the panel at the right hides by itself. A click on
        // a tab of the strip shows it again.
        let (w, _) = self.side_dock.state(ctx, &side_range);
        let view = width - 2.0 * strip_width - left_width - w;
        self.side_dock.auto_hide(view < VIEW_MIN);
        let (w, mut open) = self.side_dock.state(ctx, &side_range);
        let side_panel = egui::Panel::right("side")
            .resizable(false)
            .exact_size(w)
            .frame(side.inner_margin(egui::Margin::ZERO))
            .show_collapsible(root, &mut open, |ui| {
                let room = ui.available_width();
                const PAD: i8 = ui::PANEL_PAD;
                // The bar at the bottom before the tab, so that the tab gets
                // the height that is left above it: Export in the Optimize
                // tab, Render and Save in the Render tab. The bar goes to the
                // edges of the panel.
                let bar = |id: &'static str| {
                    egui::Panel::bottom(id)
                        .frame(
                            egui::Frame::NONE
                                .fill(ui::c().card)
                                .inner_margin(egui::Margin::symmetric(PAD, 14)),
                        )
                        .show_separator_line(false)
                };
                // The console shows over the open tab.
                let open = (!self.show_log).then(|| self.open_entry());
                let core = open.as_ref().filter(|e| e.owner == Owner::Core);
                let shown = match core.map(|e| e.id.as_str()) {
                    Some(tabs::OPTIMIZE) => {
                        Some(bar("export").show(ui, |ui| self.export_bar(ui)).response)
                    }
                    Some(tabs::RENDER) => {
                        Some(bar("render").show(ui, |ui| self.render_bar(ui)).response)
                    }
                    _ => None,
                };
                if let Some(r) = &shown {
                    ui.painter().hline(r.rect.x_range(), r.rect.top(), line);
                }
                egui::CentralPanel::default()
                    // No side margin: the tabs put it inside their scroll
                    // area, so the scroll bar is at the edge of the panel.
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: PAD,
                        bottom: 0,
                    }))
                    .show(ui, |ui| {
                        // The header with the name of the tab, then the tab.
                        let (key, title) = match &open {
                            None => ("right/console".to_string(), "OpenSCAD console".to_string()),
                            Some(e) => (format!("right/{}", e.id), e.label.clone()),
                        };
                        self.fold_panel(ui, &key, &title, |me, ui| match &open {
                            None => me.console_panel(ui),
                            Some(e) => match &e.owner {
                                Owner::Plugin(p) => me.plugin_tab_panel(ui, p, &e.tab),
                                Owner::Core => match e.id.as_str() {
                                    tabs::OPTIMIZE => me.optimize_panel(ui),
                                    tabs::RENDER => me.render_panel(ui),
                                    _ => me.model_panel(ui),
                                },
                            },
                        });
                    });
                ui.min_rect().width() - room
            })
            .map(|r| {
                self.side_dock.fit(w, r.inner);
                r.response.rect
            });
        if let Some(r) = side_panel {
            edge(ctx, r.left() + 0.5, r);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root, |ui| self.viewport(ui));
        let (ys, left, right) = (area.y_range(), left_strip.right(), strip.left());
        let x = params.map_or(left, |r| r.right());
        self.params_dock.handle(root, left, x, ys, &params_range);
        let x = side_panel.map_or(right, |r| r.left());
        self.side_dock.handle(root, right, x, ys, &side_range);
        self.menu_popup(ctx);
        self.update_notice(ctx);
        self.plugins_frame(ctx);
    }

    fn on_exit(&mut self) {
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(j) = &self.parts_job {
            j.cancel.store(true, Ordering::Relaxed);
        }
        self.scene_reset();
        self.close_project();
        self.draw_thumbs();
    }
}
