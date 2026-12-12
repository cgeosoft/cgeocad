//! Privacy consent switches and Install ID management in the Settings window.

use crate::app::*;

/// The ID that a deletion request needs, with Copy and Reset.
pub(crate) fn install_id_row(ui: &mut egui::Ui, p: &mut PrivacyEdit) {
    ui.label("Install ID");
    let Some(id) = p.id.clone() else {
        ui.label(ui::dim(
            "None yet. CgeoCAD makes one when it sends the first event.",
        ));
        return;
    };
    ui.label(RichText::new(&id).monospace().size(12.0));
    ui.label(ui::dim(
        "A request to delete your analytics data needs this ID.",
    ));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if p.confirm_reset {
            if ui.add(ui::secondary("Keep ID")).clicked() {
                p.confirm_reset = false;
            }
            if ui.add(ui::secondary("Reset ID")).clicked() {
                telemetry::reset_install_id();
                p.id = None;
                p.confirm_reset = false;
            }
        } else {
            if ui.add(ui::secondary("Copy")).clicked() {
                ui.ctx().copy_text(id.clone());
            }
            if ui.add(ui::secondary("Reset")).clicked() {
                p.confirm_reset = true;
            }
        }
    });
    if p.confirm_reset {
        ui.label(ui::dim(
            "Copy the ID first. Without the old ID, we cannot find and delete your old data.",
        ));
    }
}

/// The privacy card of the Settings window. `saved` is the choice that is
/// in force. Consent has its own file, so this is not part of `Config`.
///
/// A change of a switch applies at once (`apply`), and Undo of the other
/// settings does not change it: the Privacy Notice tells the user so.
#[derive(Default)]
pub(crate) struct PrivacyEdit {
    pub(crate) analytics: bool,
    pub(crate) errors: bool,
    pub(crate) saved: (bool, bool),
    pub(crate) id: Option<String>,
    pub(crate) confirm_reset: bool,
    /// Why the last change of a switch is not in force.
    pub(crate) error: Option<String>,
}

impl PrivacyEdit {
    pub(crate) fn current() -> PrivacyEdit {
        let record = telemetry::load_consent().record;
        let (analytics, errors) = (record.analytics.granted, record.errors.granted);
        PrivacyEdit {
            analytics,
            errors,
            saved: (analytics, errors),
            id: telemetry::install_id(),
            confirm_reset: false,
            error: None,
        }
    }

    /// True when a switch is not as the choice that is in force.
    pub(crate) fn dirty(&self) -> bool {
        (self.analytics, self.errors) != self.saved
    }

    /// Records and applies a change of a switch at once.
    pub(crate) fn apply(&mut self) {
        self.apply_with(|analytics, errors| {
            telemetry::set_consent(analytics, errors, Source::Settings)
        });
    }

    /// `apply` with the function `save` that records the choice. When the
    /// choice cannot be recorded, the switches go back to the choice that
    /// is in force, and the card shows the error.
    pub(crate) fn apply_with(&mut self, save: impl FnOnce(bool, bool) -> Result<(), String>) {
        if !self.dirty() {
            return;
        }
        match save(self.analytics, self.errors) {
            Ok(()) => {
                self.saved = (self.analytics, self.errors);
                self.error = None;
            }
            Err(e) => {
                (self.analytics, self.errors) = self.saved;
                self.error = Some(format!("Cannot save your choice: {e}"));
            }
        }
    }
}
