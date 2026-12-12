use super::*;

impl App {
    /// Click and right click in the 3D view `rect`. A drag does not select.
    /// A click on another object of the scene selects that object.
    pub(crate) fn select_input(&mut self, resp: &egui::Response, rect: Rect) {
        if self.tab_view() == TabView::Plate {
            return;
        }
        if resp.clicked()
            && self.view3d.sel.menu.is_none()
            && let Some(pos) = resp.interact_pointer_pos()
            && let Some(id) = self.object_at(rect, pos)
        {
            self.view3d.sel.swallow = false;
            self.select_object(&id);
            return;
        }
        if self.assembly.is_none() {
            return;
        }
        if resp.hovered() && resp.ctx.input(|i| i.pointer.primary_pressed()) {
            self.view3d.sel.swallow = self.view3d.sel.menu.is_some();
        }
        let Some(pos) = resp.interact_pointer_pos() else {
            return;
        };
        if resp.clicked() {
            if std::mem::take(&mut self.view3d.sel.swallow) {
                return;
            }
            let hit = self.part_at(rect, pos);
            let name = hit.and_then(|i| self.part_name(i));
            self.view3d.sel.select(name);
        } else if resp.secondary_clicked() {
            let hit = self.part_at(rect, pos).and_then(|i| self.part_name(i));
            let pass = resp.ctx.cumulative_pass_nr();
            let sel = &mut self.view3d.sel;
            if hit.is_some() {
                sel.part = hit.clone();
            }
            sel.menu = (hit.is_some() || sel.focus.is_some()).then_some(Menu {
                at: pos,
                pass,
                part: hit,
            });
        }
    }

    /// Keeps the selection up to date for this frame: drops names that the
    /// final parts do not have, and moves the camera target with the part
    /// in focus. Call it before the camera matrix of the frame.
    pub(crate) fn update_selection(&mut self) {
        if let Some(a) = self.assembly.clone()
            && self.job.is_none()
            && self.parts_job.is_none()
        {
            self.view3d.sel.keep(&a.parts);
        }
        let at = self.focus_bounds().map(|b| b.center());
        let sel = &mut self.view3d.sel;
        if let (Some(now), Some(before)) = (at, sel.focus_at)
            && now != before
        {
            self.cam.target += now - before;
        }
        if at.is_some() || sel.focus.is_none() {
            sel.focus_at = at;
        }
    }

    /// Gives the focus to part `i`. The camera turns around the center of
    /// the part. The distance stays when all of the part is in the view.
    pub(crate) fn focus_on(&mut self, i: usize, aspect: f32) {
        let Some(name) = self.part_name(i) else {
            return;
        };
        self.view3d.sel.part = Some(name.clone());
        self.view3d.sel.focus = Some(name);
        let Some(b) = self.focus_bounds() else {
            return;
        };
        self.cam.pivot = None;
        self.cam.target = b.center();
        if !self.cam.sees(&b, aspect) {
            self.cam.fit(&b);
        }
        self.view3d.sel.focus_at = Some(b.center());
    }

    /// Ends the focus. The camera target goes back to the center of the
    /// model. The direction and the distance stay.
    pub(crate) fn leave_focus(&mut self) {
        let sel = &mut self.view3d.sel;
        sel.focus = None;
        sel.focus_at = None;
        if let Some(b) = self.view_bounds() {
            self.cam.pivot = None;
            self.cam.target = b.center();
        }
    }

    /// Esc: closes the part menu or the color window. Else it clears the
    /// selection and ends the focus. Other windows that close on Esc go
    /// first.
    pub(crate) fn select_escape(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        // The About window closes first.
        if std::mem::take(&mut self.show_about) {
            return;
        }
        let sel = &mut self.view3d.sel;
        if sel.menu.take().is_some() || sel.color.take().is_some() {
            return;
        }
        if self.menu.is_some()
            || self.cfg_edit.is_some()
            || self.view3d.colors_open
            || self.show_changes
        {
            return;
        }
        // Esc first ends the measure tool.
        if self.measure.on {
            self.measure.stop();
            return;
        }
        self.view3d.sel.select(None);
        if self.view3d.sel.focus.is_some() {
            self.leave_focus();
        }
    }

    /// The part menu at the point of the right click. A click on an item or
    /// outside the menu closes it.
    pub(crate) fn part_menu(&mut self, ctx: &egui::Context, rect: Rect) {
        let Some(menu) = self.view3d.sel.menu.clone() else {
            return;
        };
        let Some(a) = self.assembly.clone() else {
            self.view3d.sel.menu = None;
            return;
        };
        let part = find(&a.parts, menu.part.as_deref());
        let focus = find(&a.parts, self.view3d.sel.focus.as_deref());
        let valid = match menu.part {
            Some(_) => part.is_some(),
            None => focus.is_some(),
        };
        if self.tab_view() == TabView::Plate || !valid {
            self.view3d.sel.menu = None;
            return;
        }
        enum Act {
            Focus(usize),
            Leave,
            Color(String),
        }
        let mut act = None;
        let area = egui::Area::new(egui::Id::unique("part_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(menu.at)
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame_width(ui, 220.0, |ui| {
                        let Some(i) = part.or(focus) else {
                            return;
                        };
                        let p = &a.parts[i];
                        ui::menu_header(ui, &p.name);
                        let focused = Some(i) == focus;
                        if focused {
                            if ui::menu_item(ui, "Leave focus", "Esc", true, false).clicked() {
                                act = Some(Act::Leave);
                            }
                        } else if ui::menu_item(ui, "Focus", "", true, false)
                            .on_hover_text("Turn the view around this part")
                            .clicked()
                        {
                            act = Some(Act::Focus(i));
                        }
                        if part.is_some()
                            && !p.reference
                            && ui::menu_item(ui, "Change color…", "", true, false).clicked()
                        {
                            act = Some(Act::Color(p.name.clone()));
                        }
                    })
                })
            });
        let (pos, pressed) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.any_pressed()));
        let outside = pressed
            && menu.pass != ctx.cumulative_pass_nr()
            && !pos.is_some_and(|p| area.response.rect.contains(p));
        if act.is_some() || outside {
            self.view3d.sel.menu = None;
        }
        match act {
            Some(Act::Focus(i)) => self.focus_on(i, rect.width() / rect.height().max(1.0)),
            Some(Act::Leave) => self.leave_focus(),
            Some(Act::Color(part)) => self.open_part_color(part),
            None => {}
        }
    }

    /// Opens the color window of `part` at the top left corner of the
    /// view: the view cube is at the top right, and the part is in the
    /// middle.
    pub(crate) fn open_part_color(&mut self, part: String) {
        let rect = self.view_rect;
        let at = (rect.is_positive()).then(|| rect.left_top() + egui::vec2(16.0, 16.0));
        self.view3d.sel.color = Some(ColorWindow { part, at });
    }

    /// The color window of one part. It does not block the view, so the
    /// view shows each change at once.
    pub(crate) fn part_color_window(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.view3d.sel.color else {
            return;
        };
        let at = w.at.take();
        let name = w.part.clone();
        let Some((a, i)) = (self.assembly.clone())
            .and_then(|a| find(&a.parts, Some(name.as_str())).map(|i| (a, i)))
        else {
            // While a render runs, the part can be missing for a moment.
            return;
        };
        let p = &a.parts[i];
        let v = &mut self.view3d;
        let mut close = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(16))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
            .shadow(ctx.global_style().visuals.popup_shadow);
        let mut window = egui::Window::new("Part color")
            .id(egui::Id::unique("part_color"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .frame(frame);
        if let Some(at) = at {
            window = window.current_pos(at);
        }
        window.show(ctx, |ui| {
            ui.set_width(COLOR_WIDTH);
            ui::section(ui, "Part color");
            ui.add_space(2.0);
            ui.label(egui::RichText::new(&p.name).strong());
            ui.add_space(8.0);
            let [r, g, b] = v.color_on(i, p);
            let mut color = Color32::from_rgb(r, g, b);
            let alpha = egui::color_picker::Alpha::Opaque;
            // The color field and the hue bar use the width of the window.
            ui.spacing_mut().slider_width = ui.available_width();
            if egui::color_picker::color_picker_color32(ui, &mut color, alpha) {
                v.set_color(p, [color.r(), color.g(), color.b()]);
            }
            ui.add_space(10.0);
            let row = Vec2::new(ui.available_width(), 30.0);
            let rtl = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(row, rtl, |ui| {
                ui.spacing_mut().button_padding = Vec2::new(14.0, 6.0);
                close = ui.add(ui::primary("Close")).clicked();
                if ui
                    .add_enabled(v.has_custom(p), ui::secondary("Reset"))
                    .on_hover_text("Use the default color")
                    .clicked()
                {
                    v.reset_color(p);
                }
            });
        });
        if close {
            self.view3d.sel.color = None;
        }
    }
}
