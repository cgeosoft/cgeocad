//! The build of the objects of a project:
//!
//! - `scad`: the tree of the model with the values of the object, then the
//!   different shapes (with the shape cache) and the rest. A model without
//!   marks builds as one mesh, as in version 0.8.
//! - `mesh`: an STL or 3MF file.
//! - `box`: a box with one corner at the origin of the object.
//!
//! Each build is kept by a key of its inputs: the file, its time and size,
//! the `-D` arguments and the library folders. The place is not in the key,
//! so a new place needs no build. A new value changes the key of its object
//! only. `builds()` counts the builds that ran.

use crate::project::{Note, ProjectSession};
use crate::project_scad::{build_scad, scad_inputs};
use crate::report::Report;
use anyhow::{Context, Result, bail};
use cgeocad_geom::mesh::{Mesh, cube};
use cgeocad_geom::ops::transformed;
use cgeocad_model_tree::{Bounds, Model};
use cgeocad_openscad::Config;
use cgeocad_scene::Source;
use cgeocad_scene::resolve::Visible;
use glam::Mat4;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The number of builds that the cache keeps.
pub const CACHE_SIZE: usize = 64;

/// One copy of a shape in the frame of its object.
#[derive(Clone, Debug)]
pub struct ShapeCopy {
    /// The index in `ObjectBuild::shapes`.
    pub shape: usize,
    pub matrix: Mat4,
    /// The fact of the copy, `None` for the rest or a plain mesh.
    pub fact: Option<u32>,
    /// The color of the fact, when the model gives one.
    pub color: Option<[f32; 4]>,
}

/// The result of the build of one object.
pub struct ObjectBuild {
    pub object: String,
    /// The different shapes, each in its own frame.
    pub shapes: Vec<Arc<Mesh>>,
    /// The copies of the shapes. A plain mesh is one shape with one copy.
    pub copies: Vec<ShapeCopy>,
    /// The model of the marks. `None` for a model without marks, a mesh and
    /// a box.
    pub model: Option<Model>,
    /// The bounds of each fact in the frame of its mark.
    pub sizes: Vec<Option<Bounds>>,
    /// The parts list and the checks of a `scad` object.
    pub report: Option<Report>,
    /// The `-D` arguments of the parameters, units and settings.
    pub defines: Vec<String>,
}

impl ObjectBuild {
    pub(crate) fn plain(object: &str, mesh: Mesh) -> ObjectBuild {
        ObjectBuild {
            object: object.to_string(),
            shapes: vec![Arc::new(mesh)],
            copies: vec![ShapeCopy {
                shape: 0,
                matrix: Mat4::IDENTITY,
                fact: None,
                color: None,
            }],
            model: None,
            sizes: Vec::new(),
            report: None,
            defines: Vec::new(),
        }
    }

    /// All copies as one mesh in the frame of the object.
    pub fn mesh(&self) -> Mesh {
        let mut out = Mesh::default();
        for c in &self.copies {
            append(&mut out, &self.shapes[c.shape], c.matrix);
        }
        out
    }
}

/// Adds `m` moved by `place` to `into`.
pub fn append(into: &mut Mesh, m: &Mesh, place: Mat4) {
    let t = transformed(m, place);
    let base = into.vertices.len() as u32;
    into.vertices.extend(t.vertices);
    into.triangles
        .extend(t.triangles.iter().map(|t| t.map(|i| i + base)));
}

/// The builds of a session, by key.
#[derive(Default)]
pub(crate) struct BuildCache {
    entries: Vec<(String, Arc<ObjectBuild>)>,
    pub(crate) builds: usize,
    /// The shape cache folder. `None` until set: then `cache_folder()`.
    pub(crate) shape_cache: Option<Option<PathBuf>>,
}

impl BuildCache {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    fn get(&mut self, key: &str) -> Option<Arc<ObjectBuild>> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        let e = self.entries.remove(i);
        let b = e.1.clone();
        self.entries.push(e);
        Some(b)
    }

    fn put(&mut self, key: String, b: Arc<ObjectBuild>) {
        self.entries.retain(|(k, _)| *k != key);
        self.entries.push((key, b));
        if self.entries.len() > CACHE_SIZE {
            self.entries.remove(0);
        }
    }
}

/// One mesh of the scene for a renderer: a shape at its place in the
/// world. Copies of one shape share the `Arc`.
#[derive(Clone, Debug)]
pub struct SceneItem {
    pub object: String,
    pub mesh: Arc<Mesh>,
    /// The place of the object times the place of the copy, in column
    /// order.
    pub matrix: Mat4,
    pub fact: Option<u32>,
    /// Red, green, blue and alpha from 0 to 1.
    pub color: [f32; 4],
    /// The material name of the object, if it has one.
    pub material: Option<String>,
}

/// The visible scene for a renderer.
#[derive(Clone, Debug, Default)]
pub struct SceneView {
    pub items: Vec<SceneItem>,
    /// The objects that did not build, with the reason.
    pub errors: Vec<(String, String)>,
}

/// The color of an object without a material and a fact color.
pub const DEFAULT_COLOR: [f32; 4] = [0.8, 0.8, 0.8, 1.0];

pub(crate) fn bounds(m: &Mesh) -> Option<Bounds> {
    m.bounds().map(|b| Bounds {
        min: b.min.to_array().map(f64::from),
        max: b.max.to_array().map(f64::from),
    })
}

fn stamp(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) => {
            let t = (m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}:{t}:{}", path.display(), m.len())
        }
        Err(_) => format!("{}:missing", path.display()),
    }
}

/// A box mesh with one corner at the origin.
pub fn box_mesh(size: [f64; 3]) -> Mesh {
    let s = Mat4::from_scale(glam::Vec3::new(
        size[0] as f32,
        size[1] as f32,
        size[2] as f32,
    ));
    transformed(&cube(1.0), s)
}

/// Reads an STL or 3MF file.
pub fn read_mesh(path: &Path) -> Result<Mesh> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let ext = (path.extension())
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mesh = match ext.as_str() {
        "stl" => cgeocad_geom::mesh::read_stl(&bytes)?,
        "3mf" => cgeocad_export::read_3mf(&bytes)?.mesh,
        _ => bail!(
            "{}: a mesh object needs an .stl or .3mf file",
            path.display()
        ),
    };
    if mesh.triangles.is_empty() {
        bail!("{} has no triangles", path.display());
    }
    Ok(mesh)
}

impl ProjectSession {
    /// The number of object builds that ran (not the ones that came from
    /// the cache).
    pub fn builds(&self) -> usize {
        self.cache.builds
    }

    /// Sets the folder of the shape cache. `None`: no shape cache. Without
    /// a call, the session uses `cache_folder()`.
    pub fn set_shape_cache(&mut self, folder: Option<PathBuf>) {
        self.cache.shape_cache = Some(folder);
    }

    fn shape_cache(&self) -> Option<PathBuf> {
        match &self.cache.shape_cache {
            Some(f) => f.clone(),
            None => crate::tree::cache_folder(),
        }
    }

    /// Builds the object `id` with the values of the active scene, or gives
    /// the build from the cache.
    pub fn build(
        &mut self,
        cfg: &Config,
        id: &str,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Arc<ObjectBuild>> {
        let v = (self.objects().into_iter().find(|o| o.id == id))
            .or_else(|| self.objects_of("").into_iter().find(|o| o.id == id))
            .with_context(|| format!("the project has no object `{id}`"))?;
        self.build_visible(cfg, &v, cancel)
    }

    /// Builds one visible object (from `objects` or `objects_of`), or gives
    /// the build from the cache.
    pub fn build_visible(
        &mut self,
        cfg: &Config,
        v: &Visible,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Arc<ObjectBuild>> {
        let dirs = self.library_dirs();
        let key_dirs: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        match &v.source {
            Source::Box { size } => {
                let key = format!("box|{}|{size:?}", v.id);
                if let Some(b) = self.cache.get(&key) {
                    return Ok(b);
                }
                let b = Arc::new(ObjectBuild::plain(&v.id, box_mesh(*size)));
                self.cache.builds += 1;
                self.cache.put(key, b.clone());
                Ok(b)
            }
            Source::Mesh { file } => {
                let path = self.path_of(file);
                let key = format!("mesh|{}|{}", v.id, stamp(&path));
                if let Some(b) = self.cache.get(&key) {
                    return Ok(b);
                }
                let b = Arc::new(ObjectBuild::plain(&v.id, read_mesh(&path)?));
                self.cache.builds += 1;
                self.cache.put(key, b.clone());
                Ok(b)
            }
            Source::Scad { file } => {
                let path = self.path_of(file);
                let entry = self.project.model(file).cloned().unwrap_or_default();
                let inputs = scad_inputs(v, &path, &entry)?;
                let key = format!(
                    "scad|{}|{}|{}|{}|{}|{}",
                    v.id,
                    stamp(&path),
                    inputs.params.join(" "),
                    inputs.first.join(" "),
                    key_dirs.join(";"),
                    crate::steps::key(&v.steps),
                );
                if let Some(b) = self.cache.get(&key) {
                    return Ok(b);
                }
                if self.scene_path {
                    cgeocad_openscad::library::set_scene_dirs(dirs);
                } else {
                    cgeocad_openscad::library::set_extra_dirs(dirs);
                }
                let shape_cache = self.shape_cache();
                let b = Arc::new(build_scad(
                    cfg,
                    &v.id,
                    &path,
                    inputs,
                    &v.steps,
                    shape_cache.as_deref(),
                    cancel,
                )?);
                self.cache.builds += 1;
                self.cache.put(key, b.clone());
                Ok(b)
            }
        }
    }

    /// The visible objects of the active scene as meshes at their places.
    /// An object that does not build is in `errors`.
    pub fn scene(&mut self, cfg: &Config, cancel: &Arc<AtomicBool>) -> SceneView {
        self.scene_without(cfg, None, cancel)
    }

    /// `scene` without the object `skip`: the window builds that object
    /// itself.
    pub fn scene_without(
        &mut self,
        cfg: &Config,
        skip: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> SceneView {
        let mut out = SceneView::default();
        for v in self.objects() {
            if skip == Some(v.id.as_str()) {
                continue;
            }
            let b = match self.build_visible(cfg, &v, cancel) {
                Ok(b) => b,
                Err(e) => {
                    out.errors.push((v.id.clone(), format!("{e:#}")));
                    continue;
                }
            };
            let place = crate::tree::matrix(&v.matrix);
            let mat = v.material.as_ref();
            for c in &b.copies {
                let color = (mat.and_then(|(_, m)| m.rgba()))
                    .or(c.color)
                    .unwrap_or(DEFAULT_COLOR);
                out.items.push(SceneItem {
                    object: v.id.clone(),
                    mesh: b.shapes[c.shape].clone(),
                    matrix: place * c.matrix,
                    fact: c.fact,
                    color,
                    material: mat.map(|(n, _)| n.clone()),
                });
            }
        }
        out
    }

    /// The visible scene as one flat mesh in world coordinates, for export.
    pub fn world_mesh(&mut self, cfg: &Config, cancel: &Arc<AtomicBool>) -> Result<Mesh> {
        let view = self.scene(cfg, cancel);
        if let Some((id, e)) = view.errors.first() {
            bail!("the object `{id}` does not build: {e}");
        }
        let mut out = Mesh::default();
        for i in &view.items {
            append(&mut out, &i.mesh, i.matrix);
        }
        Ok(out)
    }

    /// The notes of the builds of the visible objects: build errors as
    /// warnings.
    pub fn build_notes(&mut self, cfg: &Config, cancel: &Arc<AtomicBool>) -> Vec<Note> {
        let view = self.scene(cfg, cancel);
        (view.errors.iter())
            .map(|(id, e)| Note::warning(Some(id), format!("the object does not build: {e}")))
            .collect()
    }
}
