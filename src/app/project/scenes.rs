//! The scenes of the project in the window: the Scene row of the project
//! card, its menu, and the commands that add, rename and remove a scene.
//! A scene has its own list of visible objects: the eye of a row of the
//! Objects list changes it (`set_shown`). The row shows when the project
//! has two or more scenes. **File > New scene** adds the second scene.

use crate::app::App;
use crate::app::project_file::{Shown, first_object};
use crate::app::rename::{Named, Rename, Typed};
use crate::ui;
use eframe::egui::{self, Vec2};
use std::time::Instant;

/// What the user did in the Scene row in one frame.
pub(crate) enum SceneAct {
    /// Shows the scene with this id.
    Pick(String),
    New,
    /// Starts the rename of the active scene.
    Rename,
    /// The text of a rename that ended.
    Named(String),
    /// A rename that ended with Escape.
    Cancel,
    Remove,
}

impl App {
    /// The Scene row of the project card: the list of the scenes and a
    /// gear with the commands. While a rename is open, the field is at the
    /// place of the list.
    pub(crate) fn scene_row(&mut self, ui: &mut egui::Ui) -> Option<SceneAct> {
        let s = self.project.as_ref()?;
        let scenes = s.scenes();
        if scenes.len() < 2 {
            self.scene_menu = false;
            return None;
        }
        let now = s.scene_id().to_string();
        let name =
            (scenes.iter().find(|(id, _)| *id == now)).map_or(now.clone(), |(_, n)| n.clone());
        let mut act = None;
        let mut gear_rect = egui::Rect::NOTHING;
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(ui::dim("Scene"));
            // The height of the list. The gear is a square of this size.
            let sp = ui.spacing();
            let row = (ui.text_style_height(&egui::TextStyle::Button) + 2.0 * sp.button_padding.y)
                .max(sp.interact_size.y);
            let width = ui.available_width() - row - 6.0;
            let edit = (self.rename.as_mut()).filter(|e| e.what == Named::Scene(now.clone()));
            // The field of a rename is as high as the list was, so that
            // the rows below do not move.
            let height_id = egui::Id::unique("scene_list_height");
            if let Some(edit) = edit {
                let height = ui.data(|d| d.get_temp::<f32>(height_id)).unwrap_or(row);
                match edit.field(ui, egui::vec2(width, height), &now) {
                    Typed::Open => {}
                    Typed::Done(text) => act = Some(SceneAct::Named(text)),
                    Typed::Cancel => act = Some(SceneAct::Cancel),
                }
            } else {
                let list = egui::ComboBox::from_id_salt("scene")
                    .selected_text(name.as_str())
                    .width(width)
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (id, n) in &scenes {
                            if ui.selectable_label(*id == now, n).clicked() && *id != now {
                                act = Some(SceneAct::Pick(id.clone()));
                            }
                        }
                    })
                    .response
                    .on_hover_text("The scene: the objects that show and their values");
                ui.data_mut(|d| d.insert_temp(height_id, list.rect.height()));
            }
            let gear = ui::icon_button(ui, ui::Icon::Gear, row, self.scene_menu)
                .on_hover_text("New scene, rename scene, remove scene");
            if gear.clicked() {
                self.scene_menu = !self.scene_menu;
            }
            gear_rect = gear.rect;
        });
        if self.scene_menu {
            let ctx = ui.ctx().clone();
            let mut pick = None;
            let area = egui::Area::new(egui::Id::unique("scene_menu"))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_TOP)
                .fixed_pos(gear_rect.right_bottom() + Vec2::new(0.0, 4.0))
                .show(&ctx, |ui| {
                    ui::menu_frame_width(ui, 220.0, |ui| {
                        if ui::menu_item(ui, "New scene", "", true, false)
                            .on_hover_text("Add a scene that shows the objects of this scene")
                            .clicked()
                        {
                            pick = Some(SceneAct::New);
                        }
                        if ui::menu_item(ui, "Rename scene", "", true, false).clicked() {
                            pick = Some(SceneAct::Rename);
                        }
                        ui::menu_separator(ui);
                        let text = format!("Remove {name}");
                        if ui::menu_item(ui, &text, "", true, false)
                            .on_hover_text("Remove the scene. Its objects stay in the project")
                            .clicked()
                        {
                            pick = Some(SceneAct::Remove);
                        }
                    })
                });
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p) && !gear_rect.contains(p))
            });
            let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if pick.is_some() || outside || escape {
                self.scene_menu = false;
            }
            act = pick.or(act);
        }
        act
    }

    /// Does what the user did in the Scene row.
    pub(crate) fn scene_action(&mut self, act: SceneAct) {
        match act {
            SceneAct::Pick(id) => self.switch_scene(&id),
            SceneAct::New => self.new_scene(),
            SceneAct::Rename => self.start_scene_rename(),
            SceneAct::Named(text) => {
                self.rename = None;
                self.rename_scene(&text);
            }
            SceneAct::Cancel => self.rename = None,
            SceneAct::Remove => self.remove_scene(),
        }
    }

    /// True when the window can add a scene: a project that is not a model
    /// alone.
    pub(crate) fn can_add_scene(&self) -> bool {
        self.project.is_some() && !self.single_model()
    }

    /// Adds a scene that shows the objects of the active scene, shows it,
    /// and opens the field for its name in the project card. Undo removes
    /// the scene.
    pub(crate) fn new_scene(&mut self) {
        self.flush_autosave();
        self.store_values();
        let Some(s) = &mut self.project else { return };
        let before = s.scene_id().to_string();
        match s.add_scene("") {
            Ok(_) => {
                self.work_at = Some(Instant::now());
                self.scene_before = Some(before);
                self.start_scene_rename();
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Opens the field for the name of the active scene.
    pub(crate) fn start_scene_rename(&mut self) {
        let Some(s) = &self.project else { return };
        let id = s.scene_id().to_string();
        let name = (s.scenes().into_iter().find(|(i, _)| *i == id)).map(|(_, n)| n);
        self.rename = Some(Rename::new(Named::Scene(id), &name.unwrap_or_default()));
    }

    /// Gives the name `text` to the active scene as one undo step. An
    /// empty text keeps the name.
    pub(crate) fn rename_scene(&mut self, text: &str) {
        let Some(s) = &mut self.project else { return };
        let id = s.scene_id().to_string();
        let old = s.project().scene(&id).and_then(|c| c.name.clone());
        let text = text.trim();
        if text.is_empty() || old.as_deref() == Some(text) {
            return;
        }
        match s.rename_scene(&id, text) {
            Ok(()) => self.work_at = Some(Instant::now()),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Removes the active scene. The scene before it shows. The message
    /// has Undo.
    pub(crate) fn remove_scene(&mut self) {
        self.flush_autosave();
        self.store_values();
        let old = self.view_frame();
        let cam = (self.cam.target, self.cam.yaw, self.cam.dist);
        let Some(s) = &mut self.project else { return };
        let id = s.scene_id().to_string();
        let name = (s.scenes().into_iter().find(|(i, _)| *i == id)).map_or(id.clone(), |(_, n)| n);
        match s.remove_scene(&id) {
            Ok(()) => {
                self.work_at = Some(Instant::now());
                self.rename = None;
                self.scene_before = Some(id);
                self.show_scene_objects();
                self.keep_camera(old, cam);
                self.offer_undo(format!("Removed the scene {name}"));
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Shows the selected object again after the scene changed. When the
    /// scene does not show it, the first object of the scene shows.
    pub(crate) fn show_scene_objects(&mut self) {
        let Some(s) = &self.project else { return };
        if !s.shows(&self.object) {
            self.object = first_object(s);
        }
        self.show_object(Shown::Selected);
    }

    /// Shows the object `id` in the active scene (`on`), or hides it, as
    /// one undo step. The 3D view shows the selected object always: when
    /// the selected object hides, the first object of the scene shows.
    pub(crate) fn set_shown(&mut self, id: &str, on: bool) {
        self.flush_autosave();
        self.store_values();
        let Some(s) = &mut self.project else { return };
        if let Err(e) = s.show_object(id, on) {
            self.fail(format!("{e:#}"));
            return;
        }
        self.work_at = Some(Instant::now());
        let next = (s.objects().into_iter().next()).map(|v| v.id);
        if !on
            && id == self.object
            && let Some(next) = next
        {
            self.select_object(&next);
        }
    }
}
