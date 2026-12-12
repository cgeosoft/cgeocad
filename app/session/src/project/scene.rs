//! The scene of the window. The window builds the selected object itself,
//! with its plugin host. The other visible objects of the active scene
//! build in a second session on another thread (`scene_builder`), with its
//! own build cache, and show at their places.

use crate::project::ProjectSession;
use crate::project_plugins::Plugins;
use cgeocad_scene::Place;
use glam::Mat4;

/// The matrix of a place, with `f32` numbers.
pub fn place_matrix(place: &Place) -> Mat4 {
    crate::tree::matrix(&place.matrix())
}

impl ProjectSession {
    /// A session for the builds of the scene of the window. It has the
    /// project, the file and the active scene, no undo and an empty build
    /// cache. The plugins of the data of each model are included, as the
    /// window includes them for the selected model. Its builds put the
    /// plugin folders on the scene path of OpenSCAD
    /// (`cgeocad_openscad::library::set_scene_dirs`), so that they do not
    /// change the folders of the build of the window.
    pub fn scene_builder(&self) -> ProjectSession {
        let mut s = ProjectSession::with(
            self.project.clone(),
            self.file.clone(),
            self.base_dir.clone(),
        );
        s.scene = self.scene.clone();
        s.plugins = Plugins::of_models(&self.project.models);
        s.scene_path = true;
        s
    }

    /// Takes the project and the active scene of `from`. The builds of the
    /// objects that did not change stay in the cache.
    pub fn follow(&mut self, from: &ProjectSession) {
        if self.project.models != from.project.models {
            self.plugins = Plugins::of_models(&from.project.models);
        }
        self.base_dir = from.base_dir.clone();
        self.file = from.file.clone();
        self.set_project(from.project.clone());
        self.scene = from.scene.clone();
    }

    /// The place matrix of the object `id`, with the place of the object.
    /// `None` when the project has no object `id`.
    pub fn place_of(&self, id: &str) -> Option<Mat4> {
        self.project.object(id).map(|o| place_matrix(&o.place))
    }

    /// The ids of the scenes and their names, in file order.
    pub fn scenes(&self) -> Vec<(String, String)> {
        (self.project.scenes.iter())
            .map(|s| (s.id.clone(), s.name.clone().unwrap_or_else(|| s.id.clone())))
            .collect()
    }
}
