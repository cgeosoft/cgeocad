//! A project in the session: the `.cgeocad` file, its
//! objects and scenes, undo and save. A single model is a project in memory
//! with one object, so that both use one code path.
//!
//! The other parts of the project session are in their own files:
//!
//! - `project_build`: the build of each object with a cache, the scene for
//!   a renderer and the flat world mesh.
//! - `project_undo`: the undo and redo stack of `cgeocad_scene::ops::Op`.
//! - `project_plugins`: the plugins of the project, their accept and the lock file.
//! - `project_results`: the parts list, the checks, the facts, the beam
//!   plan and the compare of two scenes over the project.
//! - `project_export`: the GLB file and the package zip.

use crate::project_build::BuildCache;
use crate::project_plugins::Plugins;
use crate::project_undo::History;
use anyhow::{Context, Result, bail};
use cgeocad_model_tree::{Finding, Level};
use cgeocad_scene::ops::Op;
use cgeocad_scene::resolve::{SINGLE_SCENE, Visible, all_objects, scene_objects, single_model};
use cgeocad_scene::{Project, Scene};
use std::path::{Path, PathBuf};

/// A note of the session: a warning of the reader, a missing file, a build
/// error. The window shows them in the Checks panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub level: Level,
    /// The object that the note is about, or `None` for the project.
    pub object: Option<String>,
    pub text: String,
}

impl Note {
    pub fn warning(object: Option<&str>, text: impl Into<String>) -> Note {
        Note {
            level: Level::Warning,
            object: object.map(str::to_string),
            text: text.into(),
        }
    }

    pub fn info(object: Option<&str>, text: impl Into<String>) -> Note {
        Note {
            level: Level::Note,
            object: object.map(str::to_string),
            text: text.into(),
        }
    }

    /// The note as a finding with the code `project`.
    pub fn finding(&self) -> Finding {
        Finding {
            level: self.level,
            code: "project".into(),
            text: self.text.clone(),
            facts: Vec::new(),
        }
    }
}

/// An open project, or a single model as a project in memory.
pub struct ProjectSession {
    pub(crate) project: Project,
    /// The `.cgeocad` file. `None` for a single model before "Save as
    /// project".
    pub(crate) file: Option<PathBuf>,
    /// The folder that the relative paths of the objects start from.
    pub(crate) base_dir: PathBuf,
    /// The text of the file at the last open or save, for a save that
    /// keeps the comments.
    pub(crate) saved_text: Option<String>,
    /// The project at the last open or save.
    pub(crate) saved: Project,
    pub(crate) scene: String,
    /// The notes of the reader and of the lock file. Build notes are in the
    /// build results.
    pub(crate) notes: Vec<Note>,
    pub(crate) history: History,
    pub(crate) cache: BuildCache,
    pub(crate) plugins: Plugins,
}

/// The folder of `file`, or `.` when it has none.
fn folder_of(file: &Path) -> PathBuf {
    match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

impl ProjectSession {
    fn with(project: Project, file: Option<PathBuf>, base_dir: PathBuf) -> ProjectSession {
        let scene = project
            .scenes
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        ProjectSession {
            saved: project.clone(),
            project,
            file,
            base_dir,
            saved_text: None,
            scene,
            notes: Vec::new(),
            history: History::default(),
            cache: BuildCache::default(),
            plugins: Plugins::default(),
        }
    }

    /// Opens a `.cgeocad` file. Warnings of the reader become notes. The lock
    /// file is read and checked when it exists.
    pub fn open(file: &Path) -> Result<ProjectSession> {
        let text = std::fs::read_to_string(file)
            .with_context(|| format!("cannot read {}", file.display()))?;
        let loaded = cgeocad_scene::parse(&text).map_err(|e| match e.line {
            Some(l) => anyhow::anyhow!("{}, line {l}: {}", file.display(), e.message),
            None => anyhow::anyhow!("{}: {}", file.display(), e.message),
        })?;
        let mut s = ProjectSession::with(loaded.project, Some(file.to_path_buf()), folder_of(file));
        s.saved_text = Some(text);
        for i in loaded.issues {
            let line = i.line.map(|l| format!("line {l}: ")).unwrap_or_default();
            let text = format!("{line}{}", i.message);
            s.notes.push(match i.level {
                cgeocad_scene::Level::Warning => Note::warning(None, text),
                cgeocad_scene::Level::Note => Note::info(None, text),
            });
        }
        s.read_lock();
        Ok(s)
    }

    /// A single model as a project in memory: one object at the origin and
    /// one scene. The data of the model comes from its temporary project,
    /// else from the project in its folder that lists it (see
    /// `cgeocad_store::temp_projects::find`). The plugins are the ones that
    /// this data includes.
    pub fn single_model(scad: &Path) -> ProjectSession {
        let name = scad
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut project = single_model(&name);
        let entry = cgeocad_store::temp_projects::find(scad)
            .and_then(|place| cgeocad_store::definition::entry(&place).ok().flatten())
            .unwrap_or_default();
        let def = cgeocad_params::definition::parse_entry(&entry);
        project.models.insert(name, serde_json::Value::Object(entry));
        let mut s = ProjectSession::with(project, None, folder_of(scad));
        s.plugins.read_model(&def);
        s
    }

    /// A new empty project for the file `file`, with one scene `main`. It
    /// is not written: call `save`.
    pub fn new_project(file: &Path, title: Option<&str>) -> ProjectSession {
        let project = Project {
            title: title.map(str::to_string),
            scenes: vec![Scene::new(SINGLE_SCENE, &[])],
            ..Project::default()
        };
        let mut s = ProjectSession::with(project, Some(file.to_path_buf()), folder_of(file));
        // Nothing is saved yet.
        s.saved = Project::default();
        s
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    /// The `.cgeocad` file, `None` for a single model.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// True for a single model that is not saved as a project.
    pub fn is_single(&self) -> bool {
        self.file.is_none()
    }

    /// True when the project differs from the file.
    pub fn is_dirty(&self) -> bool {
        self.project != self.saved
    }

    /// The notes of the reader, of the lock file and of the plugins.
    pub fn notes(&self) -> Vec<Note> {
        let mut out = self.notes.clone();
        out.extend(self.plugin_notes());
        out
    }

    /// The id of the active scene. Empty when the project has no scenes:
    /// then all objects are visible.
    pub fn scene_id(&self) -> &str {
        &self.scene
    }

    /// Makes the scene `id` the active scene.
    pub fn set_scene(&mut self, id: &str) -> Result<()> {
        if self.project.scene(id).is_none() {
            bail!("the project has no scene `{id}`");
        }
        self.scene = id.to_string();
        Ok(())
    }

    /// The visible objects of the active scene with their values, units,
    /// settings, material and place matrix.
    pub fn objects(&self) -> Vec<Visible> {
        self.objects_of(&self.scene)
    }

    /// The visible objects of the scene `scene` (all objects for an empty
    /// or unknown id).
    pub fn objects_of(&self, scene: &str) -> Vec<Visible> {
        scene_objects(&self.project, scene).unwrap_or_else(|_| all_objects(&self.project))
    }

    /// The path on the disk of a file of an object. A relative path starts
    /// at the folder of the project file.
    pub fn path_of(&self, file: &str) -> PathBuf {
        let p = Path::new(file);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.base_dir.join(p)
        }
    }

    /// A path for the project file: relative to the project folder when the
    /// file is in it or below it, else with `..`, else absolute.
    pub fn relative_path(&self, path: &Path) -> String {
        relative_to(&self.base_dir, path)
    }

    /// Applies a change as one undo step. The objects that the change
    /// does not touch keep their builds.
    pub fn apply(&mut self, op: Op) -> Result<()> {
        let project = self.history.apply(&self.project, op)?;
        self.set_project(project);
        Ok(())
    }

    /// Undoes the last change. False when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        match self.history.undo(&self.project) {
            Some(p) => {
                self.set_project(p);
                true
            }
            None => false,
        }
    }

    /// Does the last undone change again. False when there is nothing.
    pub fn redo(&mut self) -> bool {
        match self.history.redo(&self.project) {
            Some(p) => {
                self.set_project(p);
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    fn set_project(&mut self, p: Project) {
        self.project = p;
        if !self.scene.is_empty() && self.project.scene(&self.scene).is_none() {
            self.scene = (self.project.scenes.first())
                .map(|s| s.id.clone())
                .unwrap_or_default();
        } else if self.scene.is_empty()
            && let Some(s) = self.project.scenes.first()
        {
            self.scene = s.id.clone();
        }
    }

    /// Writes the project file. Only the changed blocks are written, so
    /// the comments in the other blocks stay. With included plugins, the
    /// lock file is written too. A single model needs `save_as`.
    pub fn save(&mut self) -> Result<()> {
        let Some(file) = self.file.clone() else {
            bail!("a single model is not a project file: use Save as project");
        };
        let text = cgeocad_scene::save(self.saved_text.as_deref(), &self.project);
        write_atomic(&file, text.as_bytes())?;
        self.saved_text = Some(text);
        self.saved = self.project.clone();
        self.write_lock()?;
        Ok(())
    }

    /// "Save as project": writes the project to a new file. The relative
    /// paths of the objects change so that they point to the same files
    /// from the new folder.
    pub fn save_as(&mut self, file: &Path) -> Result<()> {
        let new_base = folder_of(file);
        let mut p = self.project.clone();
        for o in &mut p.objects {
            let new_file = match &o.source {
                cgeocad_scene::Source::Scad { file } | cgeocad_scene::Source::Mesh { file } => {
                    relative_to(&new_base, &self.path_of(file))
                }
                cgeocad_scene::Source::Box { .. } => continue,
            };
            match &mut o.source {
                cgeocad_scene::Source::Scad { file } | cgeocad_scene::Source::Mesh { file } => {
                    *file = new_file
                }
                cgeocad_scene::Source::Box { .. } => {}
            }
        }
        if self.file.is_none() && p.title.is_none() {
            p.title = file.file_stem().map(|s| s.to_string_lossy().into_owned());
        }
        let same = self.file.as_deref() == Some(file);
        self.project = p;
        self.base_dir = new_base;
        self.file = Some(file.to_path_buf());
        if !same {
            self.saved_text = None;
        }
        // The paths changed, so the keys of the builds can change too.
        self.cache.clear();
        self.save()
    }
}

/// Writes `bytes` to `file` through a temp file and a rename.
pub(crate) fn write_atomic(file: &Path, bytes: &[u8]) -> Result<()> {
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = file.with_file_name(format!(".{name}.{}.part", std::process::id()));
    std::fs::write(&tmp, bytes).with_context(|| format!("cannot write {}", tmp.display()))?;
    std::fs::rename(&tmp, file).with_context(|| format!("cannot write {}", file.display()))
}

/// The absolute form of a path without a check that it exists: `..` and
/// `.` are resolved by text.
fn absolute(p: &Path) -> PathBuf {
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// `path` relative to the folder `base`, with `/` as separator. A path on
/// another drive stays absolute.
pub fn relative_to(base: &Path, path: &Path) -> String {
    let b = absolute(base);
    let p = absolute(path);
    let bc: Vec<_> = b.components().collect();
    let pc: Vec<_> = p.components().collect();
    let same = bc.iter().zip(&pc).take_while(|(x, y)| x == y).count();
    if same == 0 {
        return p.to_string_lossy().replace('\\', "/");
    }
    let mut parts: Vec<String> = vec!["..".into(); bc.len() - same];
    parts.extend(
        pc[same..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}
