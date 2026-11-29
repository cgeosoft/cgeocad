//! The pages of the Settings view: the rows and the cards of each section.
//! A page changes the copy of the settings that the auto save writes
//! (`settings_save.rs`).

use super::*;

/// Id of the OpenSCAD binary field.
pub(super) fn binary_id() -> egui::Id {
    egui::Id::unique("settings-binary")
}

/// Checks the OpenSCAD binary, except while its name is being typed.
pub(super) fn settings_probe(ctx: &egui::Context, edit: &AppSettings) -> Option<openscad::Probe> {
    // A half typed name must not run as a program.
    let typing = ctx.memory(|m| m.has_focus(binary_id()));
    (!typing).then(|| openscad::probe(&edit.binary()))
}

/// The Theme row of the General page of the Settings window.
pub(super) fn theme_row(ui: &mut egui::Ui, edit: &mut AppSettings) {
    let row = Vec2::new(ui.available_width(), 36.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        let mut theme: &str = match edit.theme.as_str() {
            "dark" => "dark",
            "light" => "light",
            _ => "system",
        };
        // Right to left: the last item comes first on screen.
        let options = [("light", "Light"), ("dark", "Dark"), ("system", "System")];
        ui::segmented(ui, &mut theme, &options);
        edit.theme = theme.to_string();
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| ui.label("Theme"));
    });
}

/// The Text size row of the General page: three sizes of the text and of
/// the controls. The window shows the size at once.
pub(super) fn text_size_row(ui: &mut egui::Ui, edit: &mut AppSettings) {
    use cgeocad_store::config::TextSize;
    let row = Vec2::new(ui.available_width(), 36.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        let mut size = edit.text_size;
        // Right to left: the last item comes first on screen.
        let options = [TextSize::Large, TextSize::Normal, TextSize::Small].map(|s| (s, s.label()));
        ui::segmented(ui, &mut size, &options);
        edit.text_size = size;
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| ui.label("Text size"));
    });
    ui.label(ui::dim(
        "The size of the text and of the controls. Large is 20 % larger than Normal, \
         Small is 10 % smaller.",
    ));
}

/// The Projects card of the General page: the question at the close.
pub(super) fn project_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Projects");
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Ask at close",
        "Asks at the close of a project with changes that are not in its file: save, keep \
         for later or discard. Off: CgeoCAD keeps the changes and offers them at the next open.",
        &mut edit.close_ask,
    );
}

/// The Parameter sets card of the General page.
pub(super) fn sets_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Parameter sets");
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Auto save",
        "Saves the values to the selected set when you change them. With Model defaults \
         selected, nothing is saved.",
        &mut edit.autosave_sets,
    );
    ui.add_space(8.0);
    ui.label(ui::dim(
        "When you open a model, CgeoCAD loads the set that you used last, else the first set. \
         The sets are in the data of the model in its project file.",
    ));
}

/// The Printer page of the Settings window, in the list of the plugins:
/// the default print area.
pub(super) fn printer_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Print area");
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(ui::dim(
            "The default print area of the printer, for a model that you open for the first \
             time. Select a printer, or type the width, depth and height.",
        ))
        .wrap(),
    );
    ui.add_space(6.0);
    crate::printer::area_editor(ui, &mut edit.bed, &mut edit.bed_preset);
}

/// The MCP server page of the Settings window.
pub(super) fn mcp_settings(ui: &mut egui::Ui, edit: &mut AppSettings, running: bool) {
    let (ok, text) = match (edit.mcp, running) {
        (true, true) => (true, "Running"),
        (false, false) => (false, "Off"),
        (true, false) => (false, "Starts now"),
        (false, true) => (true, "Stops now"),
    };
    let color = if ok { ui::GOOD } else { ui::c().dim };
    card_header(ui, "MCP server", color, text);
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Allow MCP clients",
        "Clients on this computer, such as Claude Desktop, can control this window.",
        &mut edit.mcp,
    );
}

/// The Updates card of the General page.
pub(super) fn update_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Updates");
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Check for new versions",
        "Asks GitHub for the list of releases when the window opens and each hour after that. \
         GitHub sees your IP address and the app version. CgeoCAD does not install anything.",
        &mut edit.update_check,
    );
}

/// The Privacy page of the Settings window.
pub(super) fn privacy_settings(ui: &mut egui::Ui, p: &mut PrivacyEdit) {
    toggle_row(ui, "Usage analytics", ANALYTICS_NOTE, &mut p.analytics);
    ui.add_space(8.0);
    toggle_row(ui, "Error reports", ERRORS_NOTE, &mut p.errors);
    ui.add_space(8.0);
    // The choice applies at once, as the Privacy Notice tells. Undo of the
    // Settings view does not change it.
    p.apply();
    ui.label(
        ui::dim("A change of these two switches applies at once. Undo does not change them.")
            .size(12.5),
    );
    if let Some(e) = &p.error {
        ui.label(RichText::new(e).color(ui::c().danger).size(12.5));
    }
    ui.add_space(4.0);
    ui.label(ui::dim(VENDOR_NOTE).size(12.5));
    ui.add_space(6.0);
    install_id_row(ui, p);
    ui.add_space(6.0);
    ui.hyperlink_to("Privacy Notice", telemetry::PRIVACY_URL);
}

/// The text editor of Model > Edit source, on the OpenSCAD page of the
/// Settings window.
pub(super) fn editor_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Text editor");
    ui.add_space(4.0);
    ui.label(ui::dim("Command"));
    ui.add(
        egui::TextEdit::singleline(&mut edit.editor)
            .hint_text(ui::dim("Automatic: the text editor of the system"))
            .desired_width(f32::INFINITY)
            .margin(Vec2::new(10.0, 6.0)),
    );
    ui.label(ui::dim(
        "Model > Edit source opens the .scad file with this command. The file is its last word.",
    ));
}

/// One step of a way to get OpenSCAD: its number and text, and the line to
/// copy when it has one.
pub(super) fn install_step(ui: &mut egui::Ui, number: usize, step: &str, line: Option<&str>) {
    ui.add(egui::Label::new(format!("{number}. {step}")).wrap());
    let Some(line) = line else { return };
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        let text = RichText::new(line).monospace().size(12.0).color(ui::c().dim);
        ui.add(egui::Label::new(text).wrap());
        if ui
            .add(ui::secondary("Copy"))
            .on_hover_text("Copy this line")
            .clicked()
        {
            ui.ctx().copy_text(line.to_string());
        }
    });
}

/// The OpenSCAD page of the Settings window.
pub(super) fn openscad_settings(ui: &mut egui::Ui, edit: &mut AppSettings, probe: &Option<openscad::Probe>) {
    match probe {
        None => card_header(
            ui,
            "OpenSCAD",
            ui::c().dim,
            "Checks when you leave the field",
        ),
        Some(p) if p.version == "not found" => {
            card_header(ui, "OpenSCAD", ui::c().danger, "Not found. Set the binary.");
        }
        Some(p) => {
            let version = p.version.trim_start_matches("OpenSCAD version ");
            let short: String = version.chars().take(32).collect();
            let color = if p.manifold { ui::GOOD } else { ui::c().danger };
            card_header(ui, "OpenSCAD", color, &short);
        }
    }
    ui.add_space(4.0);
    ui.label(ui::dim("Binary"));
    let row = Vec2::new(ui.available_width(), 30.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        if ui.add(ui::secondary("Browse")).clicked()
            && let Some(p) = rfd::FileDialog::new().pick_file()
        {
            edit.binary = p.display().to_string();
        }
        ui.add(
            egui::TextEdit::singleline(&mut edit.binary)
                .id(binary_id())
                .hint_text(ui::dim("Automatic"))
                .desired_width(f32::INFINITY)
                .margin(Vec2::new(10.0, 6.0)),
        );
    });
    ui.label(ui::dim("Extra arguments"));
    ui.add(
        egui::TextEdit::singleline(&mut edit.args)
            .hint_text(ui::dim("For example --enable=lazy-union"))
            .desired_width(f32::INFINITY)
            .margin(Vec2::new(10.0, 6.0)),
    );
    ui.add_space(4.0);
    if probe.as_ref().is_some_and(|p| !p.manifold) {
        ui.label(
            RichText::new(
                "This binary has no Manifold backend. CgeoCAD needs an OpenSCAD development \
                 snapshot.",
            )
            .size(12.5)
            .color(ui::c().danger),
        );
        ui.hyperlink_to(
            RichText::new("Development snapshots").size(12.5),
            openscad::SNAPSHOTS_URL,
        );
    } else {
        ui.label(ui::dim(
            "CgeoCAD builds with the Manifold backend. It adds --backend=manifold.",
        ));
    }
    if openscad::cgal_arg(&edit.args) {
        ui.label(
            RichText::new(
                "--backend=cgal turns off Manifold. Builds are much slower, and CgeoCAD needs \
                 Manifold.",
            )
            .size(12.5)
            .color(ui::c().warning),
        );
    }
    if std::env::var_os("OPENSCAD").is_some() || std::env::var_os("OPENSCAD_ARGS").is_some() {
        ui.label(ui::dim(
            "$OPENSCAD or $OPENSCAD_ARGS override these values.",
        ));
    }
}

/// The ID that a deletion request needs, with Copy and Reset.
pub(super) fn install_id_row(ui: &mut egui::Ui, p: &mut PrivacyEdit) {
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

/// Title and note on the left, switch on the right.
pub(super) fn toggle_row(ui: &mut egui::Ui, title: &str, note: &str, on: &mut bool) {
    let row = Vec2::new(ui.available_width(), 38.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        ui::toggle(ui, on);
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(title);
            ui.add(egui::Label::new(ui::dim(note).size(12.5)).wrap());
        });
    });
}
