//! The notice after the first start copied the settings of version 0.8, when CgeoCAD had the name CoCAD
//! (old name). It shows one time.

use crate::app::App;
use crate::ui;
use eframe::egui::{self, RichText, Vec2};

/// The command of the MCP server for the AI clients.
const MCP_LINE: &str = "cgeocad mcp";

impl App {
    pub(crate) fn copy_notice_window(&mut self, ctx: &egui::Context) {
        let Some(notice) = self.copy_notice.clone() else {
            return;
        };
        let mut close = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        egui::Modal::new(egui::Id::unique("copy_notice"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.heading("CoCAD is now CgeoCAD");
                ui.add_space(6.0);
                match &notice {
                    Ok(()) => ui.label(
                        "CgeoCAD copied your settings, your recent models and your choices about \
                         data from version 0.8. Version 0.8 keeps its own settings.",
                    ),
                    Err(e) => ui.label(format!(
                        "CgeoCAD could not copy the settings of version 0.8 ({e}). It starts \
                         with the default settings. Version 0.8 keeps its own settings."
                    )),
                };
                ui.add_space(8.0);
                ui.label(
                    "The command is now cgeocad. In the MCP settings of your AI client and in \
                     your scripts, use this command:",
                );
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    ui.label(RichText::new(MCP_LINE).monospace().color(ui::c().dim));
                    if ui
                        .add(ui::secondary("Copy"))
                        .on_hover_text("Copy this line")
                        .clicked()
                    {
                        ui.ctx().copy_text(MCP_LINE.to_string());
                    }
                });
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    close = ui.add(ui::primary("OK")).clicked();
                });
            });
        if close {
            self.copy_notice = None;
        }
    }
}
