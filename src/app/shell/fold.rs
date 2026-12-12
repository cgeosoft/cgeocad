//! The header of a side panel: the name of the open tab, and a button that
//! opens or closes all boxes of the tab.
//!
//! A box that can fold tells its open state to the pass of its panel
//! (`seen`). The header uses the states of the last pass: it shows Close
//! all when a box is open, else Open all. A click gives a command to the
//! boxes of the same pass (`command`). The boxes of the core keep their
//! state in the config file, the boxes of a plugin in the egui memory.

use crate::app::App;
use crate::ui;
use eframe::egui;

/// The state of one pass of a panel.
#[derive(Clone, Default)]
struct Pass {
    /// Close (true) or open (false) all boxes in this pass.
    set: Option<bool>,
    /// The open state of each box of this pass.
    seen: Vec<bool>,
}

fn pass_id() -> egui::Id {
    egui::Id::unique("fold-pass")
}

/// The command of the header to the boxes of this pass: `Some(true)`
/// closes them, `Some(false)` opens them.
pub(crate) fn command(ctx: &egui::Context) -> Option<bool> {
    ctx.data(|d| d.get_temp::<Pass>(pass_id()))
        .and_then(|p| p.set)
}

/// Records the open state of a box of this pass. Outside a pass, for
/// example in a plugin window, it does nothing.
pub(crate) fn seen(ctx: &egui::Context, open: bool) {
    ctx.data_mut(|d| {
        if let Some(mut p) = d.get_temp::<Pass>(pass_id()) {
            p.seen.push(open);
            d.insert_temp(pass_id(), p);
        }
    });
}

impl App {
    /// Draws the header of a side panel with the name `title`, then the
    /// content `add` in a pass. `key` names the tab: each tab keeps the
    /// states of its boxes from the last pass.
    pub(crate) fn fold_panel(
        &mut self,
        ui: &mut egui::Ui,
        key: &str,
        title: &str,
        add: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        let last = self.fold_states.get(key).cloned().unwrap_or_default();
        // Close all when a box is open, else open all. No button without
        // boxes.
        let any_open = (!last.is_empty()).then(|| last.iter().any(|o| *o));
        let clicked = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(ui::PANEL_PAD, 0))
            .show(ui, |ui| ui::panel_header(ui, title, any_open))
            .inner;
        let set = clicked.then_some(any_open == Some(true));
        let ctx = ui.ctx().clone();
        let pass = Pass {
            set,
            seen: Vec::new(),
        };
        ctx.data_mut(|d| d.insert_temp(pass_id(), pass));
        add(self, ui);
        let seen = (ctx.data_mut(|d| d.remove_temp::<Pass>(pass_id())))
            .map(|p| p.seen)
            .unwrap_or_default();
        if seen != last {
            // The button changes with the states: draw it again.
            ui.ctx().request_repaint();
        }
        self.fold_states.insert(key.to_string(), seen);
    }

    /// The header of the core box `name` that folds. A click opens or
    /// closes it, and the config file keeps the choice for all models.
    /// `note` shows at the right: always when `note_open`, else only
    /// while the box is closed. With an `info` text, an info icon after
    /// the name shows it on hover. Returns true when the box is open.
    pub(crate) fn card_fold(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        title: &str,
        note: &str,
        info: &str,
        note_open: bool,
    ) -> bool {
        if let Some(closed) = command(ui.ctx())
            && self.card_closed(name) != closed
        {
            self.set_cards_closed(&[name], closed);
        }
        let open = !self.card_closed(name);
        let note = if open && !note_open { "" } else { note };
        let page = crate::app::docs::page_of(title);
        let (head, info_click) = ui::fold_header_doc(ui, title, open, note, info, page.is_some());
        if head.clicked() {
            self.set_cards_closed(&[name], open);
        }
        if let (true, Some(page)) = (info_click, page) {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(crate::app::docs::url(page)));
        }
        let open = !self.card_closed(name);
        seen(ui.ctx(), open);
        if open {
            ui.add_space(6.0);
        }
        open
    }
}

/// The header of the plugin card `id` with `title` and a dim `note` at
/// the right. A click opens or closes the card. The egui memory keeps the
/// state. Returns true when the card is open.
pub(crate) fn plugin_card_head(ui: &mut egui::Ui, id: egui::Id, title: &str, note: &str) -> bool {
    let id = id.with("fold");
    let ctx = ui.ctx().clone();
    if let Some(closed) = command(&ctx) {
        ctx.data_mut(|d| d.insert_persisted(id, closed));
    }
    let closed = ctx.data_mut(|d| d.get_persisted::<bool>(id).unwrap_or(false));
    if ui::fold_header(ui, title, !closed, note, "").clicked() {
        ctx.data_mut(|d| d.insert_persisted(id, !closed));
    }
    let open = !ctx.data_mut(|d| d.get_persisted::<bool>(id).unwrap_or(false));
    seen(&ctx, open);
    open
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/fold.rs"]
mod tests;
