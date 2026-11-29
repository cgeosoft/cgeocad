//! The auto save of the Settings view. A change saves itself when no other
//! change comes for `DELAY`. While a text field has the cursor, the save
//! waits until the user leaves the field: a half typed program name must
//! not run. A close of the view saves at once.
//!
//! Each save keeps the values from before it. The message at the bottom
//! right of the view names the change and has Undo, which puts those
//! values back. Ctrl+Z does the same while no text field has the cursor.
//! The privacy switches apply at once and are not part of this.

use super::*;
use cgeocad_session::plugins as sp;
use serde_json::Value;

/// The time without a change before the save.
pub(super) const DELAY: Duration = Duration::from_millis(600);
/// The most saves that Undo can take back.
const MOST: usize = 20;

/// The value of a plugin setting before a save. `None`: the user settings
/// did not have it, and the plugin used its default.
struct Old {
    plugin: String,
    key: String,
    value: Option<Value>,
}

/// The values from before one save, and the names of the changed settings.
struct Step {
    cfg: AppSettings,
    plugins: Vec<Old>,
    names: Vec<String>,
}

/// The message of the Settings view.
struct Message {
    text: String,
    at: Instant,
    /// The message has Undo.
    undo: bool,
    /// The message tells a failure: it stays until the user closes it.
    failure: bool,
}

/// The state of the auto save.
#[derive(Default)]
pub(super) struct Autosave {
    /// The time of the last change that is not saved.
    changed_at: Option<Instant>,
    steps: Vec<Step>,
    message: Option<Message>,
}

/// The names of the settings that are not the same in `a` and `b`.
fn changed_names(a: &AppSettings, b: &AppSettings) -> Vec<String> {
    let mut out = Vec::new();
    let mut add = |changed: bool, name: &str| {
        if changed {
            out.push(name.to_string());
        }
    };
    add(a.theme != b.theme, "Theme");
    add(a.text_size != b.text_size, "Text size");
    add(a.autosave_sets != b.autosave_sets, "Auto save of sets");
    add(a.close_ask != b.close_ask, "Ask at close");
    add(a.update_check != b.update_check, "Check for new versions");
    add(a.binary != b.binary, "OpenSCAD binary");
    add(a.args != b.args, "Extra arguments");
    add(a.editor != b.editor, "Text editor");
    add(a.mcp != b.mcp, "Allow MCP clients");
    add(
        a.bed != b.bed || a.bed_preset != b.bed_preset,
        "Print area",
    );
    if out.is_empty() && a != b {
        out.push("Settings".to_string());
    }
    out
}

/// The text of a message about `names`: the names, or their number when
/// there are more than three.
fn names_text(start: &str, names: &[String]) -> String {
    if names.len() > 3 {
        format!("{start} {} changes", names.len())
    } else {
        format!("{start}: {}", names.join(", "))
    }
}

impl App {
    /// The auto save of one frame of the Settings view. `changed` is true
    /// when a page changed a value in this frame. `close` saves at once.
    pub(super) fn settings_autosave(
        &mut self,
        ctx: &egui::Context,
        edit: &AppSettings,
        changed: bool,
        close: bool,
    ) {
        if changed {
            self.settings_save.changed_at = Some(Instant::now());
        }
        let pending = *edit != self.cfg || !self.plugin_edit.is_empty();
        if !pending {
            self.settings_save.changed_at = None;
            return;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let waited = (self.settings_save.changed_at).map_or(DELAY, |t| t.elapsed());
        if close || (waited >= DELAY && !typing) {
            self.commit_settings(ctx, edit);
        } else if !typing {
            ctx.request_repaint_after(DELAY.saturating_sub(waited));
        }
    }

    /// Saves the changed settings and gives them to the window. The values
    /// from before go on the stack of Undo.
    fn commit_settings(&mut self, ctx: &egui::Context, edit: &AppSettings) {
        self.settings_save.changed_at = None;
        let old = self.cfg.clone();
        let mut names = changed_names(&old, edit);
        let mut failure = None;
        if *edit != old {
            if let Err(e) = edit.save() {
                failure = Some(format!("Cannot save settings: {e}"));
            }
            self.apply_settings(ctx, edit.clone());
        }
        let (plugins, labels, plugin_failure) = self.save_plugin_settings();
        names.extend(labels);
        if let Some(text) = failure.or(plugin_failure) {
            self.settings_message(text, false, true);
            return;
        }
        if names.is_empty() {
            return;
        }
        let text = names_text("Saved", &names);
        let s = &mut self.settings_save;
        s.steps.push(Step {
            cfg: old,
            plugins,
            names,
        });
        if s.steps.len() > MOST {
            s.steps.remove(0);
        }
        self.settings_message(text, true, false);
    }

    /// Writes the waiting changes of the plugin settings into the user
    /// settings and gives them to the plugins. A model that uses a changed
    /// value of a library builds again. Gives the values from before, the
    /// names of the settings, and the text of a failure.
    fn save_plugin_settings(&mut self) -> (Vec<Old>, Vec<String>, Option<String>) {
        let (mut old, mut names, mut failure) = (Vec::new(), Vec::new(), None);
        let user = sp::user_settings();
        let mut build = false;
        for c in std::mem::take(&mut self.plugin_edit) {
            let before = (user.get(&c.plugin))
                .and_then(|v| v.get(&c.key))
                .cloned();
            if let Err(e) = sp::save_user_setting(&c.plugin, &c.key, c.value.clone()) {
                failure = Some(format!("Cannot save: {e:#}"));
            }
            let host = &mut self.plugins.host;
            let name = (host.setting_list(&c.plugin).ok())
                .and_then(|l| l.into_iter().find(|s| s.key == c.key))
                .map_or_else(|| c.key.clone(), |s| s.label);
            names.push(name);
            let mut l = host.layers(&c.plugin);
            l.user.insert(c.key.clone(), c.value);
            host.set_layers(&c.plugin, l);
            build |= host.active().contains(&c.plugin) && sp::library_setting(host, &c.plugin);
            old.push(Old {
                plugin: c.plugin,
                key: c.key,
                value: before,
            });
        }
        if !old.is_empty() {
            self.plugins.panels.refresh();
        }
        if build {
            self.start_render();
        }
        (old, names, failure)
    }

    /// Makes `cfg` the settings of the window: the MCP server, and a new
    /// build when the OpenSCAD program or its arguments changed.
    fn apply_settings(&mut self, ctx: &egui::Context, cfg: AppSettings) {
        let rerender = (&cfg.binary, &cfg.args) != (&self.cfg.binary, &self.cfg.args);
        self.cfg = cfg;
        self.sync_server(ctx);
        if rerender {
            self.check_openscad();
            self.start_render();
        }
    }

    /// Undo of the Settings view: puts back the values from before the last
    /// save. A change that waits for its save is dropped.
    pub(super) fn undo_settings(&mut self, ctx: &egui::Context, edit: &mut AppSettings) {
        self.plugin_edit.clear();
        self.settings_save.changed_at = None;
        let Some(step) = self.settings_save.steps.pop() else {
            *edit = self.cfg.clone();
            self.settings_message("Nothing to undo".into(), false, false);
            return;
        };
        // The choices that change outside the pages stay: the names of the
        // tabs (View menu) and the closed cards.
        let mut back = step.cfg;
        back.tab_names = self.cfg.tab_names;
        back.closed_cards = self.cfg.closed_cards.clone();
        *edit = back.clone();
        let mut failure = None;
        if back != self.cfg {
            if let Err(e) = back.save() {
                failure = Some(format!("Cannot save settings: {e}"));
            }
            self.apply_settings(ctx, back);
        }
        let mut build = false;
        for o in step.plugins {
            let r = match &o.value {
                Some(v) => sp::save_user_setting(&o.plugin, &o.key, v.clone()),
                None => sp::remove_user_setting(&o.plugin, &o.key),
            };
            if let Err(e) = r {
                failure = Some(format!("Cannot save: {e:#}"));
            }
            let host = &mut self.plugins.host;
            let mut l = host.layers(&o.plugin);
            match o.value {
                Some(v) => l.user.insert(o.key, v),
                None => l.user.remove(&o.key),
            };
            host.set_layers(&o.plugin, l);
            build |= host.active().contains(&o.plugin) && sp::library_setting(host, &o.plugin);
        }
        self.plugins.panels.refresh();
        if build {
            self.start_render();
        }
        match failure {
            Some(text) => self.settings_message(text, false, true),
            None => {
                let more = !self.settings_save.steps.is_empty();
                self.settings_message(names_text("Undone", &step.names), more, false);
            }
        }
    }

    fn settings_message(&mut self, text: String, undo: bool, failure: bool) {
        self.settings_save.message = Some(Message {
            text,
            at: Instant::now(),
            undo,
            failure,
        });
    }

    /// The message of the Settings view at the bottom right of `page`. It
    /// stays while the pointer is on it. Returns true on a click of Undo.
    pub(super) fn settings_message_box(&mut self, ctx: &egui::Context, page: egui::Rect) -> bool {
        let Some(m) = &self.settings_save.message else {
            return false;
        };
        if let Some(life) = message::life(m.failure, m.undo) {
            let left = life.saturating_sub(m.at.elapsed());
            if left.is_zero() {
                self.settings_save.message = None;
                return false;
            }
            ctx.request_repaint_after(left);
        }
        let (mut undo, mut close) = (false, false);
        let frame = egui::Frame::NONE
            .fill(ui::c().card)
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 8))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
            .shadow(ctx.global_style().visuals.popup_shadow);
        let area = egui::Area::new(egui::Id::unique("settings_message"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(page.right_bottom() - Vec2::new(18.0, 18.0))
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let color = if m.failure {
                            ui::c().danger
                        } else {
                            ui::c().text
                        };
                        let text = RichText::new(&m.text).size(13.5).color(color);
                        ui.add(egui::Label::new(text).wrap());
                        if m.undo {
                            undo = (ui.add(ui::ghost("Undo", true)))
                                .on_hover_text("Put the values from before back (Ctrl+Z)")
                                .clicked();
                        }
                        close = (ui.add(ui::ghost("×", false)))
                            .on_hover_text("Close this message")
                            .clicked();
                    });
                });
            });
        if close {
            self.settings_save.message = None;
        } else if area.response.contains_pointer()
            && let Some(m) = &mut self.settings_save.message
        {
            // The message stays while the pointer is on it.
            m.at = Instant::now();
        }
        undo
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/settings_save.rs"]
mod tests;
