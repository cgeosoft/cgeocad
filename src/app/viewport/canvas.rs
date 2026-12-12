//! The 3D view in the middle of the window, and the display bar at its
//! bottom left (Parallel, Wire, Grid and Measure).

use crate::app::*;

impl App {
    /// The bar at the bottom left of the 3D view `rect`: Parallel (the
    /// parallel projection), Wire and Grid. Returns its rectangle. The name
    /// Iso is only for the direction of the camera (View > Iso).
    pub(crate) fn display_bar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) -> egui::Rect {
        let m = 16.0;
        let id = egui::Id::unique("display_bar");
        let at = rect.left_bottom() + Vec2::new(m, -m);
        let render = self.tab_view() == TabView::Photo;
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(at)
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui::glass_group(ui, |ui| {
                        // The Render tab always uses perspective, as the photo.
                        let parallel = ui
                            .add_enabled(!render, ui::ghost("Parallel", self.ortho && !render))
                            .on_hover_text(
                                "On: parallel projection. Lines that are parallel stay parallel, \
                                 and a part has the same size at each distance.\nOff: perspective.",
                            )
                            .on_disabled_hover_text("The Render tab uses perspective");
                        if parallel.clicked() {
                            self.ortho = !self.ortho;
                        }
                        if ui
                            .add(ui::ghost("Wire", self.wireframe))
                            .on_hover_text("W")
                            .clicked()
                        {
                            self.wireframe = !self.wireframe;
                        }
                        if ui
                            .add(ui::ghost("Grid", self.grid))
                            .on_hover_text(
                                "The cells are 10 mm. Each fifth line is brighter: 50 mm",
                            )
                            .clicked()
                        {
                            self.grid = !self.grid;
                        }
                        // The size of a cell, so that the grid is a scale.
                        if self.grid && !render {
                            ui.label(ui::dim("10 mm").size(12.0))
                                .on_hover_text("The size of one cell of the grid");
                        }
                    });
                    // The measure tool works on the parts of the Model tab.
                    if self.can_measure() {
                        ui::glass_group(ui, |ui| {
                            if ui
                                .add(ui::ghost("Measure", self.measure.on))
                                .on_hover_text(
                                    "Measure the distance between two points: click two points \
                                     of the model. A click near a corner takes the corner (M)",
                                )
                                .clicked()
                            {
                                self.measure.toggle();
                            }
                        });
                    }
                });
            })
            .response
            .rect
    }

    pub(crate) fn viewport(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        self.view_rect = rect;
        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        self.cam.ortho = self.ortho && self.tab_view() != TabView::Photo;
        // A new size of the window or of a side panel keeps the model at
        // the same size relative to the view.
        self.cam.set_aspect(rect.width() / rect.height().max(1.0));
        // When Explode goes on and moves parts out of the view, the view
        // fits the parts again.
        let explode = self.view3d.explode;
        if explode
            && !self.explode_seen
            && let Some(b) = self.view_bounds()
            && !self.cam.sees(&b, self.cam.aspect)
        {
            self.fit_view();
        }
        self.explode_seen = explode;
        // In the Render tab, the center of the view and the fit use the
        // frame of the photo.
        let photo = self.tab_view() == TabView::Photo;
        let size = (self.photo.width, self.photo.height);
        if photo {
            self.cam.clear = frame_clear(rect, size);
            if !self.photo_seen {
                self.enter_photo();
            } else if size != self.photo_size_seen {
                // A frame with another shape shows the full model again.
                let (w, h) = self.photo_size_seen;
                if size.0 * h != size.1 * w {
                    self.fit_view();
                } else {
                    self.fit_if_cut();
                }
            }
        }
        self.photo_seen = photo;
        self.photo_size_seen = size;

        // Camera input.
        if resp.dragged() || (resp.hovered() && ui.input(|i| i.smooth_scroll_delta.y != 0.0)) {
            self.no_fit_all();
        }
        // After a turn or a move of the camera, another point is below the
        // pointer.
        if resp.dragged() {
            self.zoom_at = None;
        }
        if resp.dragged_by(egui::PointerButton::Primary) && !ui.input(|i| i.modifiers.shift) {
            let d = resp.drag_delta();
            self.cam.orbit(-d.x * 0.008, d.y * 0.008);
        } else if resp.dragged_by(egui::PointerButton::Secondary)
            || resp.dragged_by(egui::PointerButton::Middle)
            || (resp.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.shift))
        {
            self.cam.pan(resp.drag_delta(), rect.height());
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                // The wheel zooms to the point below the pointer.
                let k = (-scroll * 0.0015).exp();
                match resp.hover_pos() {
                    Some(pos) => {
                        // The search for the point runs one time for each
                        // place of the pointer: the point stays there
                        // while the wheel turns.
                        let p = match self.zoom_at {
                            Some((at, p)) if at.distance(pos) < 3.0 => p,
                            _ => self.point_under(rect, pos),
                        };
                        self.zoom_at = Some((pos, p));
                        self.cam.zoom_to(p, k);
                    }
                    None => self.cam.dist = (self.cam.dist * k).clamp(0.5, 20_000.0),
                }
            }
        }
        // The Optimize tab shows the plate on the bed.
        let optimize = self.tab_view() == TabView::Plate;
        if optimize {
            self.plate_click(&resp, rect);
            self.ensure_plate();
            // The Section bar cuts the parts on the plate.
            let plate = self.plate_mesh().0.and_then(|a| a.bounds(&[]));
            (self.view3d.section).set_bounds(section::Space::Plate, plate);
        }
        // With the measure tool on, a click sets a point and does not
        // select a part.
        if !self.measure_input(&resp, rect) {
            self.select_input(&resp, rect);
        }
        if resp.double_clicked() && !self.measure.on {
            self.fit();
        }
        self.update_selection();

        let sliced = (self.sliced.clone()).filter(|_| self.sliced_for == self.plate_key());
        let layer_max = sliced.as_ref().map(|s| s.layers.len()).unwrap_or(0);
        let slicing = optimize && self.opt.view == optimize_tab::PlateView::Layers && layer_max > 0;
        if self.renderer.is_some() {
            let [top, bottom] = ui::c().view;
            let rgb = |c: Color32| [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
            let view = View {
                mvp: self.cam.matrix(rect.width() / rect.height().max(1.0)),
                eye: self.cam.eye(),
                show_mesh: !slicing || self.ghost,
                mesh_alpha: if slicing { 0.12 } else { 1.0 },
                parts: if optimize {
                    self.plate_styles()
                } else {
                    self.part_styles()
                },
                wireframe: self.wireframe,
                grid: self.grid,
                layer: slicing.then_some(self.layer),
                section: self.section_view(),
                background: render::Background::Gradient(rgb(top), rgb(bottom)),
                shadow: self.shadow,
                line_scale: ui.ctx().pixels_per_point(),
                scene: self.tab_view() == TabView::Model,
            };
            let (assembly, assembly_rev) = if optimize {
                self.plate_mesh()
            } else {
                (self.assembly.clone(), self.assembly_rev)
            };
            let slice_rev = self.slice_rev;
            let bounds = if self.tab_view() == TabView::Model {
                self.grid_bounds()
            } else {
                self.view_bounds()
            };
            let (scene, scene_rev) = (self.scene.draw.clone(), self.scene.rev);
            let bed = optimize.then_some(self.opt.state.area);
            let dark = ui::is_dark();
            let Some(s) = &mut self.renderer else { return };
            let r = &mut s.view;
            r.set_mesh(assembly.as_deref(), assembly_rev);
            r.set_scene(&scene, scene_rev);
            r.set_overlay(slice_rev, || sliced.as_deref().map(slicer::overlay));
            if let Some(a) = bed {
                r.set_bed(a.w, a.d, dark);
            } else {
                let b = bounds.unwrap_or(Bounds {
                    min: Vec3::splat(-50.0),
                    max: Vec3::splat(50.0),
                });
                r.set_grid(b.min, b.max, dark);
            }
            s.show(ui.painter(), rect, &view);
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "GPU renderer not available",
                egui::FontId::proportional(16.0),
                ui::c().danger,
            );
        }

        if self.tab_view() == TabView::Model {
            self.paint_overlays(ui, rect);
        }
        if self.tab_view() == TabView::Photo {
            self.photo_view(ui, rect);
        } else {
            // The Render tab starts no render by itself: the user clicks Render.
            self.photo_on = false;
            self.photo_want = None;
            self.photo_job = None;
            self.photo_key = None;
        }

        let m = 16.0;
        // The view cube, the views and the Section menu at the top right,
        // the display at the bottom left.
        let corner = self.view_corner(ui, rect);
        let section = self.section_menu(ui, rect, corner);
        let left = self.display_bar(ui, rect);
        // The next frame keeps a fitted model clear of these controls. In
        // the Render tab, the clear area is the frame of the photo.
        self.cam.clear = if photo {
            frame_clear(rect, size)
        } else {
            clear_area(rect, self.view_block, left)
        };
        if optimize && self.mesh.is_some() {
            self.plate_status(ui, rect);
        }

        // Layer slider, right edge, below the controls at the top right and
        // the open Section menu, with the number above the slider.
        if slicing {
            let top = section.map_or(corner.bottom(), |s| s.bottom()) + 46.0;
            let bottom = (rect.bottom() - m - 14.0).max(top + 60.0);
            let strip = egui::Rect::from_min_max(
                egui::pos2(rect.right() - m - 36.0, top),
                egui::pos2(rect.right() - m, bottom),
            );
            ui.painter()
                .rect_filled(strip.expand2(Vec2::new(0.0, 14.0)), 18.0, ui::glass());
            self.layer = ui::vertical_slider(ui, strip, self.layer, layer_max);
            ui::pill(
                ui.painter(),
                egui::pos2(strip.center().x, strip.top() - 22.0),
                egui::Align2::CENTER_BOTTOM,
                &format!("{}", self.layer + 1),
                egui::FontId::proportional(14.0),
                Color32::BLACK,
                ui::ACCENT,
            );
        }

        let painter = ui.painter_at(rect);
        let font = egui::FontId::proportional(13.5);

        // Empty view: say why. A model that needs a plugin says so and has
        // Include here: the text of OpenSCAD does not name the plugin.
        if self.mesh.is_none() && self.job.is_none() {
            let needs = self.needed_plugin().filter(|_| self.error.is_some());
            let msg = match (&self.file, &self.error) {
                _ if needs.is_some() => None,
                (None, _) => None,
                (Some(_), Some(e)) => Some(e.clone()),
                _ => None,
            };
            if needs.is_some() {
                self.view_plugin_notice(ui.ctx(), rect);
            }
            if let Some(msg) = msg {
                // With other objects in the view, the notice is at a
                // corner: it tells about one object only.
                let others = self.show_all && !self.scene.draw.is_empty();
                self.view_error(ui.ctx(), rect, &msg, others);
            }
        }

        // The points and the distance of the measure tool.
        self.measure_paint(ui, rect);

        // The message, centred above the bars at the bottom.
        let at = egui::pos2(rect.center().x, left.top() - 8.0);
        if self.export_rx.is_some() {
            ui::pill(
                &painter,
                at,
                egui::Align2::CENTER_BOTTOM,
                "Exporting…",
                font,
                ui::c().text,
                ui::glass(),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if let Some(m) = self.shown_message() {
            if m.failure || m.stays || m.undo || m.folder.is_some() {
                // A message with a button, or in the danger color.
                self.message_box(ui.ctx(), at, &m);
            } else {
                ui::pill(
                    &painter,
                    at,
                    egui::Align2::CENTER_BOTTOM,
                    &m.text,
                    font,
                    ui::c().text,
                    ui::glass(),
                );
            }
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        self.part_menu(ui.ctx(), rect);
    }
}
