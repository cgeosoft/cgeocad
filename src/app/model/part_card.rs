//! The Model tab at the right: the selected object of a project
//! (`object_fields.rs`) and its selected part.
//!
//! - The Part card: the name, the size and the volume of the part, and its
//!   settings: Printable, Opacity, its color and the focus.
//! - The Unit card of its unit and the cards of the plugins
//!   (`marks_ui.rs`).
//!
//! The settings of all parts of the object (Part colors, Explode) are in
//! the Parts tab at the left. With no selected part, the Part card tells
//! how to select one.

use crate::app::App;
use crate::app::view3d::{MIN_OPACITY, base_name, name_groups, volume};
use crate::ui;
use cgeocad_plugin_api::quantity;
use eframe::egui::{self, RichText};

/// What the user did in the Part card.
enum Act {
    Color(String),
    Focus(usize),
    Leave,
}

impl App {
    /// The Model tab: the selected object of a project, its selected part,
    /// then the cards of the unit of the part.
    pub(crate) fn model_panel(&mut self, ui: &mut egui::Ui) {
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            self.object_fields_card(ui);
            self.part_card(ui);
            self.marks_cards(ui);
        });
    }

    /// The Part card: the selected part and its settings.
    pub(crate) fn part_card(&mut self, ui: &mut egui::Ui) {
        let a = self.assembly.clone().filter(|a| !a.parts.is_empty());
        let picked = (a.as_ref()).and_then(|a| {
            let p = self.view3d.sel.selected(&a.parts)?;
            let i = a.parts.iter().position(|q| q.name == p.name)?;
            Some((i, p.clone()))
        });
        let note = picked.as_ref().map_or("None", |(_, p)| p.name.as_str());
        let info = "The part that you selected in the 3D view or in the Parts list. \
                    Printable off keeps the part out of the Optimize tab and the export. \
                    Opacity makes the part transparent in this tab: a click on an opaque \
                    part behind it selects that part. Focus turns the view around the part. \
                    The photo and the export do not use the opacity. The settings of all \
                    parts are in the Parts tab at the left.";
        let mut act = None;
        ui::card(ui, |ui| {
            if !self.card_head_info(ui, "Part", note, info) {
                return;
            }
            let (Some(a), Some((i, p))) = (&a, &picked) else {
                let text = if a.is_none() {
                    "The model has no parts yet. Build it first."
                } else {
                    "No part is selected. Click a part in the 3D view, or a row in the \
                     Parts list at the left. Esc clears the selection."
                };
                ui.add(egui::Label::new(ui::dim(text)).wrap());
                return;
            };
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&p.name).strong().size(15.0));
                if self.model_skips(p) || !self.opt.state.printed(&p.name) {
                    ui.label(ui::dim("not printed"));
                }
                if self.view3d.sel.has_focus(&p.name) {
                    ui.label(ui::dim("focus"));
                }
            });
            let s = p.bounds.size();
            let mut line = format!(
                "{} · {}",
                quantity::size(&[s.x as f64, s.y as f64, s.z as f64]),
                volume(p.volume)
            );
            let base = base_name(a, &p.name);
            if let Some((_, n)) = name_groups(a)
                .into_iter()
                .find(|(g, n)| g == base && *n > 1)
            {
                line.push_str(&format!(" · {n} equal"));
            }
            ui.label(ui::dim(line));
            ui.add_space(4.0);
            // The parts that the model does not print have no switch.
            if !self.model_skips(p) {
                let mut on = self.opt.state.printed(&p.name);
                ui.horizontal(|ui| {
                    ui.label("Printable");
                    let rtl = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(rtl, |ui| {
                        let hover = "Off: the part does not go to the Optimize tab, the plate \
                                     and the export";
                        if ui::toggle(ui, &mut on).on_hover_text(hover).changed() {
                            self.opt.state.set_printed(&p.name, on);
                        }
                    });
                });
            }
            // The reference parts are always transparent gray.
            if p.reference {
                ui.label(ui::dim(
                    "A reference part: it shows in gray, and it is not printed or exported.",
                ));
                return;
            }
            let v = &mut self.view3d;
            let mut pct = (v.opacity(p) * 100.0).round();
            let min = (MIN_OPACITY * 100.0).round();
            if crate::app::setting(ui, "Opacity", &mut pct, min..=100.0, 1.0, " %") {
                v.set_opacity(p, pct / 100.0);
            }
            ui.horizontal(|ui| {
                ui.label("Color");
                let [r, g, b] = self.view3d.color_on(*i, p);
                let (dot, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot.center(), 8.0, egui::Color32::from_rgb(r, g, b));
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(rtl, |ui| {
                    if ui
                        .add(egui::Button::new("Change…").corner_radius(8))
                        .on_hover_text("Select the color of this part")
                        .clicked()
                    {
                        act = Some(Act::Color(p.name.clone()));
                    }
                });
            });
            ui.add_space(4.0);
            let focused = self.view3d.sel.has_focus(&p.name);
            let (label, hover) = if focused {
                ("Leave focus", "The view turns around the model again (Esc)")
            } else {
                (
                    "Focus",
                    "Turn the view around this part. The other parts become transparent.",
                )
            };
            let size = egui::vec2(ui.available_width(), 30.0);
            let button = egui::Button::new(label).corner_radius(8);
            if ui.add_sized(size, button).on_hover_text(hover).clicked() {
                act = Some(if focused { Act::Leave } else { Act::Focus(*i) });
            }
        });
        ui.add_space(4.0);
        match act {
            Some(Act::Color(part)) => self.open_part_color(part),
            Some(Act::Focus(i)) => self.focus_on(i, self.cam.aspect),
            Some(Act::Leave) => self.leave_focus(),
            None => {}
        }
    }
}
