use super::*;

impl App {
    /// The space of the cut in the current tab.
    pub(crate) fn section_space(&self) -> Space {
        Space::of(self.tab_view())
    }

    /// The section cut of the 3D view in this frame. The Optimize tab cuts
    /// the plate. The plate parts have no offset.
    pub(crate) fn section_view(&self) -> render::Section {
        let s = &self.view3d.section;
        let space = self.section_space();
        if !s.any() {
            return render::Section::default();
        }
        let mut outlines = Vec::new();
        if let Some(k) = s.shown
            && s.cuts[k].on
            && let (Some(at), Some(all)) = (s.position(space, k), s.bounds(space))
        {
            let styles = match (space, &self.assembly) {
                (Space::Model, Some(_)) => self.part_styles(),
                _ => Vec::new(),
            };
            if styles.iter().all(|st| st.offset == Vec3::ZERO) {
                outlines.push(outline(k, at, &all, Vec3::ZERO));
            } else if let Some(a) = &self.assembly {
                // Each part moves with its cut: one rectangle for each part
                // that the plane cuts.
                for (p, st) in a.parts.iter().zip(&styles) {
                    if p.bounds.min[k] <= at && at <= p.bounds.max[k] {
                        outlines.push(outline(k, at, &p.bounds, st.offset));
                    }
                }
            }
        }
        render::Section {
            planes: s.planes(space),
            outlines,
        }
    }

    /// The section cut of the model for the photo, for parts with these
    /// offsets. `None` without a cut.
    pub(crate) fn photo_clip(&self, offsets: &[Vec3]) -> Option<Arc<pathtrace::Clip>> {
        let planes = self.view3d.section.planes(Space::Model);
        if planes.is_empty() {
            return None;
        }
        let parts = self.assembly.as_ref().map_or(&[][..], |a| &a.parts[..]);
        let ranges = (parts.iter().zip(offsets)).map(|(p, o)| (p.tris.end as u32, *o));
        Some(Arc::new(pathtrace::Clip::new(planes, ranges)))
    }

    /// The Section menu: it opens above the view bar `bar` at the bottom
    /// right of the 3D view `rect`. A switch for each axis, and for each cut
    /// that is on, its position and the side to keep. Returns the rectangle
    /// of the menu when it is open. The cuts stay when the menu closes.
    pub(crate) fn section_menu(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        bar: egui::Rect,
    ) -> Option<egui::Rect> {
        self.view3d.section.shown = None;
        let space = self.section_space();
        let bounds = self.view3d.section.bounds(space)?;
        if !self.view3d.section.open {
            return None;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.view3d.section.open = false;
            return None;
        }
        let rows = self.view3d.section.any();
        let m = 16.0;
        // A fixed width: the rows of the cuts do not change it.
        let width = 300.0_f32.min(rect.width() - 2.0 * m).max(0.0);
        let what = if space == Space::Plate {
            "the plate"
        } else {
            "the model"
        };
        let info = if space == Space::Plate {
            "Cuts the plate to show the inside, across the axes of the bed. The cuts stay \
             in all tabs. The plate has its own positions. The export does not use the cut."
        } else {
            "Cuts the model to show the inside. The cuts stay in all tabs. The photo shows \
             the cut. The export does not use it."
        };
        let s = &mut self.view3d.section;
        let r = egui::Area::new(egui::Id::unique("section_menu"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(egui::pos2(bar.right(), bar.bottom() + 8.0))
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                egui::Frame::NONE
                    .fill(ui::glass())
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_width(width - 8.0);
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                        ui.spacing_mut().button_padding = Vec2::new(10.0, 5.0);
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new("Section").size(13.5))
                                .on_hover_text(info);
                            ui.add_space(6.0);
                            for (k, axis) in LABELS.into_iter().enumerate() {
                                let on = s.cuts[k].on;
                                if ui
                                    .add(ui::ghost(axis, on))
                                    .on_hover_text(format!("Cut {what} across the {axis} axis"))
                                    .clicked()
                                {
                                    s.cuts[k].on = !on;
                                }
                            }
                            if s.changed() {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(ui::ghost("Reset", false))
                                            .on_hover_text(
                                                "Turn off all cuts and move them to the center",
                                            )
                                            .clicked()
                                        {
                                            s.reset();
                                        }
                                    },
                                );
                            }
                        });
                        if rows {
                            for k in 0..3 {
                                if s.cuts[k].on {
                                    cut_row(ui, s, space, &bounds, k);
                                }
                            }
                        }
                    });
            });
        Some(r.response.rect)
    }
}

/// The row of the cut on axis `k`: the axis, a slider, the position in mm
/// and the side to keep.
pub(crate) fn cut_row(ui: &mut egui::Ui, s: &mut Section, space: Space, bounds: &Bounds, k: usize) {
    let axis = LABELS[k];
    let (lo, hi, step) = range(bounds, k);
    let mut at = s.position(space, k).unwrap_or(0.0);
    // The center of a model at the origin can be −0.0 or a rounding error:
    // show 0.
    if at.abs() < (step * 0.5) as f32 {
        at = 0.0;
    }
    let mut active = false;
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.add_sized(
            [14.0, 26.0],
            egui::Label::new(RichText::new(axis).strong().color(AXIS_COLORS[k])),
        );
        ui.add_space(4.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let below = s.cuts[k].keep_below;
            let (side, other) = if below {
                ("\u{2212}", "+")
            } else {
                ("+", "\u{2212}")
            };
            if ui
                .add(ui::ghost(&format!("{side}{axis}"), false).min_size(Vec2::new(42.0, 0.0)))
                .on_hover_text(format!(
                    "The cut keeps the {side}{axis} side. Click to keep the {other}{axis} side."
                ))
                .clicked()
            {
                s.cuts[k].keep_below = !below;
            }
            let d = crate::app::decimals(step);
            let r = ui.add_sized(
                [78.0, 22.0],
                egui::DragValue::new(&mut at)
                    .range(lo..=hi)
                    .speed(step)
                    .max_decimals(d)
                    .min_decimals(d)
                    .suffix(" mm"),
            );
            if r.changed() {
                s.set_position(space, k, Some(at));
            }
            active |= r.dragged() || r.has_focus();
            ui.add_space(4.0);
            ui.spacing_mut().slider_width = ui.available_width().max(40.0);
            let r = ui.add(
                egui::Slider::new(&mut at, lo..=hi)
                    .step_by(step)
                    .show_value(false),
            );
            if r.changed() {
                s.set_position(space, k, Some(at));
            }
            active |= r.dragged() || r.hovered();
        });
    });
    if active {
        s.shown = Some(k);
        ui.ctx().request_repaint();
    }
}
