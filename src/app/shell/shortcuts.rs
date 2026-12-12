//! The keys of the window. `SHORTCUTS` in `app.rs` lists them for the About
//! window.

use crate::app::*;

impl App {
    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        // A file that the user drops on the window (`drop_file.rs`).
        self.take_drop(ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
        // The tour uses the arrow keys, and the app waits behind it.
        if self.tour.is_some() || self.consent.is_some() || self.no_manifold.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.pick_file();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)) {
            self.close_to_start();
        }
        let save_as = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        if ctx.input_mut(|i| i.consume_key(save_as, egui::Key::S)) {
            self.save_project_as();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_project();
        }
        // Ctrl+Shift+N first: the match of a key ignores a Shift that is
        // not in the modifiers.
        if ctx.input_mut(|i| i.consume_key(save_as, egui::Key::N)) {
            self.new_project();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.new_model();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.open_settings();
        }
        for (key, menu) in [
            (egui::Key::F, Menu::File),
            (egui::Key::E, Menu::Edit),
            (egui::Key::M, Menu::Model),
            (egui::Key::V, Menu::View),
            (egui::Key::P, Menu::Plugins),
            (egui::Key::H, Menu::Help),
        ] {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key)) {
                self.menu = if self.menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
            }
        }
        if std::mem::take(&mut self.undo_wanted) {
            self.undo_from_message();
        }
        // The keys of the 3D view and of the tabs do nothing while the
        // Settings view fills the window.
        if self.cfg_edit.is_some() {
            return;
        }
        // A text field has its own undo.
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        // Ctrl+Shift+Z first: the match of a key ignores a Shift that is
        // not in the modifiers.
        let redo = ctx.input_mut(|i| {
            i.consume_key(save_as, egui::Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
        });
        if redo {
            self.redo();
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undo();
        }
        self.select_escape(ctx);
        let (f5, f, w, up, down, pgup, pgdn) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::F5),
                i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::W),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::PageDown),
            )
        });
        if ctx.input(|i| i.key_pressed(egui::Key::E)) {
            self.toggle_explode();
        }
        let plain = |key| {
            ctx.input(|i| {
                let m = i.modifiers;
                i.key_pressed(key) && !m.command && !m.ctrl && !m.alt
            })
        };
        if plain(egui::Key::M) && self.can_measure() {
            self.measure.toggle();
        }
        // The keys 1 to 4 open the tabs of the left panel.
        for (n, key) in [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
        ]
        .into_iter()
        .enumerate()
        {
            if plain(key) {
                self.open_left_tab(ctx, n);
            }
        }
        // O and R open their tab, and the same key goes back to the Model
        // tab. Ctrl+O (open a file) is used above.
        for e in self.tabs() {
            let Some(key) = e.key else { continue };
            let pressed = ctx.input(|i| {
                let m = i.modifiers;
                i.key_pressed(key) && !m.command && !m.ctrl && !m.alt
            });
            if pressed {
                let back = self.shown_tab() == Some(e.id.as_str());
                self.open_tab(if back { tabs::MODEL } else { &e.id });
            }
        }
        if f5 {
            self.start_render();
        }
        if f {
            self.fit();
        }
        if w {
            self.wireframe = !self.wireframe;
        }
        if self.tab_view() == TabView::Plate {
            let max = self
                .sliced
                .as_ref()
                .map(|s| s.layers.len())
                .unwrap_or(1)
                .saturating_sub(1);
            if up {
                self.layer = (self.layer + 1).min(max);
            }
            if down {
                self.layer = self.layer.saturating_sub(1);
            }
            if pgup {
                self.layer = (self.layer + 10).min(max);
            }
            if pgdn {
                self.layer = self.layer.saturating_sub(10);
            }
        }
    }
}
