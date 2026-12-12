use super::*;

impl App {
    /// Right column: one card with two tabs, recent projects and examples.
    /// Without recent projects (often the first start), Examples is the
    /// tab that shows first. An example opens its example project.
    pub(crate) fn start_lists(&mut self, ui: &mut egui::Ui) {
        let mut tab = self.start_tab.unwrap_or(if self.recent.is_empty() {
            StartTab::Examples
        } else {
            StartTab::Recent
        });
        let mut pick = None;
        let mut example = None;
        let mut plugin_example = None;
        let plugin_examples = self.plugin_examples();
        ui::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if ui::segmented(
                ui,
                &mut tab,
                &[
                    (StartTab::Recent, "Recent"),
                    (StartTab::Examples, "Examples"),
                ],
            ) {
                self.start_tab = Some(tab);
            }
            ui.add_space(10.0);
            // The card keeps its height when the tab changes.
            let rows = self.recent.len().clamp(1, RECENT_MAX) as f32;
            let examples: f32 = examples::PROJECTS
                .iter()
                .map(|p| PROJECT_ROW + p.models.len().div_ceil(2) as f32 * EXAMPLE_ROW)
                .sum::<f32>()
                + plugin_examples.len() as f32 * PROJECT_ROW;
            ui.set_min_height(
                ui.cursor().top() - ui.max_rect().top() + (rows * RECENT_ROW).max(examples),
            );
            match tab {
                StartTab::Recent if self.recent.is_empty() => {
                    ui.add_space(6.0);
                    ui.label(ui::dim(
                        "No recent projects yet. The projects and models that you open show here.",
                    ));
                }
                StartTab::Recent => {
                    for path in self.recent.iter().take(RECENT_MAX) {
                        let card = self.start_cache.card(ui.ctx(), path, None);
                        if recent_row(ui, path, &card) {
                            pick = Some(path.clone());
                        }
                    }
                }
                StartTab::Examples => {
                    let w = (ui.available_width() - 4.0) / 2.0;
                    for project in &examples::PROJECTS {
                        // The row of the project opens the project. The
                        // rows below it open the project at one model.
                        if project_row(ui, project.title, &project.line()) {
                            example = Some(project.file);
                        }
                        for pair in project.models.chunks(2) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for (label, file) in pair {
                                    let path = examples::path(file);
                                    let card = path.as_deref().map(|p| {
                                        self.start_cache.card(ui.ctx(), p, examples::thumb(file))
                                    });
                                    let texture = card.as_ref().and_then(|c| c.texture);
                                    if example_row(ui, label, w, texture) {
                                        example = Some(*file);
                                    }
                                }
                            });
                        }
                    }
                    // The examples of the plugins: one model each.
                    for t in &plugin_examples {
                        let line = format!("An example model of the {} plugin", t.plugin_name);
                        if project_row(ui, &t.title, &line) {
                            plugin_example = Some(t.clone());
                        }
                    }
                }
            }
        });
        if let Some(path) = pick {
            self.open(path);
        }
        if let Some(file) = example {
            self.open_example(file);
        }
        if let Some(t) = plugin_example {
            self.new_from_template(&t);
        }
    }
}

/// The tabs of the start page card.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartTab {
    Recent,
    Examples,
}

/// Row heights of the two tabs, and of the title of an example project.
pub(crate) const RECENT_ROW: f32 = 56.0;
pub(crate) const EXAMPLE_ROW: f32 = 48.0;
pub(crate) const PROJECT_ROW: f32 = 44.0;

/// The row of an example project in the Examples tab: its title and a
/// second line with its objects. A click opens the project.
pub(crate) fn project_row(ui: &mut egui::Ui, title: &str, line: &str) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), PROJECT_ROW), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, ui::c().input);
    }
    let x = rect.left() + 8.0;
    let max = rect.width() - 16.0;
    let name = ui::one_line(ui, title, FontId::proportional(14.5), max);
    let second = ui::one_line(ui, line, FontId::proportional(12.5), max);
    let p = ui.painter();
    p.galley(
        egui::pos2(x, rect.center().y - 1.0 - name.size().y),
        name,
        ui::c().text,
    );
    p.galley(egui::pos2(x, rect.center().y + 1.0), second, ui::c().dim);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(line)
        .clicked()
}

/// The thumbnail of a model in a square at the left of `row`, or an empty
/// square when the model has none yet. Returns the right edge of the square.
pub(crate) fn thumb_box(
    ui: &egui::Ui,
    row: egui::Rect,
    texture: Option<&egui::TextureHandle>,
) -> f32 {
    let side = row.height() - 8.0;
    let rect = egui::Rect::from_min_size(row.min + vec2(4.0, 4.0), Vec2::splat(side));
    let p = ui.painter();
    p.rect_filled(rect, 6.0, ui::c().view[1]);
    if let Some(t) = texture {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        p.image(t.id(), rect, uv, Color32::WHITE);
    }
    rect.right()
}

/// One example in the Examples tab: the thumbnail and the name.
pub(crate) fn example_row(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    texture: Option<&egui::TextureHandle>,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, EXAMPLE_ROW), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, ui::c().input);
    }
    let x = thumb_box(ui, rect, texture);
    ui.painter().text(
        egui::pos2(x + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        ui::c().text,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// A large row with a title, a second line and a shortcut at the right.
/// `primary` gives the row the accent color.
pub(crate) fn action_row(
    ui: &mut egui::Ui,
    title: &str,
    detail: &str,
    shortcut: &str,
    primary: bool,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
    let hot = resp.hovered();
    let (fill, fg, sub) = if primary {
        let fill = if hot {
            ui::ACCENT.gamma_multiply(0.88)
        } else {
            ui::ACCENT
        };
        (fill, Color32::BLACK, Color32::from_black_alpha(170))
    } else {
        let fill = if hot {
            ui::c().input_hover
        } else {
            ui::c().input
        };
        (fill, ui::c().text, ui::c().dim)
    };
    let p = ui.painter();
    p.rect_filled(rect, 10.0, fill);
    let x = rect.left() + 14.0;
    p.text(
        egui::pos2(x, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.0),
        fg,
    );
    p.text(
        egui::pos2(x, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        detail,
        FontId::proportional(12.5),
        sub,
    );
    p.text(
        rect.right_center() - vec2(14.0, 0.0),
        Align2::RIGHT_CENTER,
        shortcut,
        FontId::monospace(11.5),
        sub,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Row for a recent project: the thumbnail, the title and the description.
/// Without a title, the row shows the file name. Without a description, it
/// shows the folder. A missing file cannot be picked.
pub(crate) fn recent_row(ui: &mut egui::Ui, path: &Path, card: &thumb::Card) -> bool {
    let exists = path.exists();
    let sense = if exists {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), RECENT_ROW), sense);
    if exists && resp.hovered() {
        ui.painter().rect_filled(rect, 8.0, ui::c().input);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let dir = path
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let (fg, sub) = if exists {
        (ui::c().text, ui::c().dim)
    } else {
        (ui::c().dim, ui::c().dim.gamma_multiply(0.7))
    };
    let x = thumb_box(ui, rect, card.texture) + 10.0;
    let max = rect.right() - 10.0 - x;
    let p = ui.painter();
    let title = ui::one_line(
        ui,
        card.title.unwrap_or(&name),
        FontId::proportional(14.5),
        max,
    );
    p.galley(
        egui::pos2(x, rect.center().y - 2.0 - title.size().y),
        title,
        fg,
    );
    let dir = if !exists {
        format!("Not found: {dir}")
    } else if let Some(d) = card.description {
        // The first line of the description.
        d.lines().next().unwrap_or_default().to_string()
    } else {
        dir
    };
    let folder = ui::one_line(ui, &dir, FontId::proportional(12.0), max);
    p.galley(egui::pos2(x, rect.center().y + 1.0), folder, sub);
    let resp = resp.on_hover_text(path.display().to_string());
    if exists {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        false
    }
}
