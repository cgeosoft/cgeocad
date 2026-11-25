//! The build of a model from its tree (PLAN.md, section 5, "Build").
//!
//! 1. OpenSCAD writes the tree (`read_tree`). No geometry yet.
//! 2. `cocad_model_tree::read` finds the marks, the different shapes, the
//!    copies and the rest.
//! 3. `build_marked` builds each different shape one time, in parallel,
//!    with the disk cache, and the rest as one mesh. An empty rest is not an
//!    error. Each copy becomes a mesh at its place. A mirrored copy turns
//!    its triangles.
//!
//! A tree without marks gives `Reading::NoMarks`. The caller then takes the
//! path of CoCAD 0.8.0. The export of the whole model is not built here: it
//! builds as one union, as before.

use anyhow::{Context, Result};
use cocad_geom::mesh::Mesh;
use cocad_geom::ops::transformed;
use cocad_model_tree::{Bounds, Model, Options, Reading, fact_sizes, read};
use cocad_openscad::Config;
pub use cocad_openscad::shapes::cache_folder;
use cocad_openscad::shapes::{CacheUse, build_shapes};
use glam::Mat4;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// The tree of a model and what the reader found in it.
pub struct Tree {
    /// The `.csg` text that OpenSCAD wrote.
    pub text: String,
    pub reading: Reading,
    /// The time of the OpenSCAD run and the read.
    pub elapsed: Duration,
}

/// Writes the tree of `file` with the `-D` values `defines` and reads its
/// marks. Relative file paths of the tree become absolute with the folder
/// of the model.
pub fn read_tree(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<Tree> {
    let start = Instant::now();
    let text = cocad_openscad::csg::tree_text(cfg, file, defines, cancel)?;
    let base_dir = cocad_openscad::absolute(file)
        .ok()
        .and_then(|f| f.parent().map(|d| d.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let reading = read(&text, &Options { base_dir })
        .map_err(|e| anyhow::anyhow!("cannot read the model tree: {}", e.message))?;
    Ok(Tree {
        text,
        reading,
        elapsed: start.elapsed(),
    })
}

/// One copy of a shape at its place.
pub struct Piece {
    /// The fact of the copy.
    pub fact: Option<u32>,
    /// The index of the copy in `Model::copies`.
    pub copy: usize,
    /// The triangles at the place of the copy.
    pub mesh: Mesh,
}

/// A model with marks, built from its tree.
pub struct Built {
    pub model: Model,
    /// One piece for each copy, in the order of `Model::copies`. A copy of
    /// a shape without 3D geometry gives no piece.
    pub pieces: Vec<Piece>,
    /// The rest of the tree as one mesh. `None` when nothing is left.
    pub rest: Option<Mesh>,
    /// The bounds of each fact in the frame of its mark.
    pub sizes: Vec<Option<Bounds>>,
    pub cache: CacheUse,
    /// The time of the shape builds.
    pub elapsed: Duration,
}

impl Built {
    /// The number of triangles of all pieces and the rest.
    pub fn triangles(&self) -> usize {
        self.pieces
            .iter()
            .map(|p| p.mesh.triangles.len())
            .sum::<usize>()
            + self.rest.as_ref().map_or(0, |m| m.triangles.len())
    }
}

/// The place of a copy as a matrix.
pub fn matrix(m: &[f64; 16]) -> Mat4 {
    Mat4::from_cols_array(&m.map(|v| v as f32))
}

/// The bounds of a mesh, for `fact_sizes`.
fn bounds(m: &Mesh) -> Option<Bounds> {
    m.bounds().map(|b| Bounds {
        min: b.min.to_array().map(f64::from),
        max: b.max.to_array().map(f64::from),
    })
}

/// Builds the shapes and the rest of `model`, with the shape cache.
/// `cache` is the folder of the shape cache (`cache_folder()`), or `None`
/// for no cache.
pub fn build_marked(
    cfg: &Config,
    model: Model,
    cache: Option<&Path>,
    cancel: &Arc<AtomicBool>,
) -> Result<Built> {
    let start = Instant::now();
    let mut texts: Vec<&str> = model.shapes.iter().map(|s| s.text.as_str()).collect();
    if let Some(rest) = &model.rest {
        texts.push(rest);
    }
    let (mut meshes, cache) =
        build_shapes(cfg, &texts, cache, cancel).context("the parts of the tree")?;
    let rest = if model.rest.is_some() {
        meshes.pop().flatten()
    } else {
        None
    };
    let pieces = (model.copies.iter().enumerate())
        .filter_map(|(k, c)| {
            let mesh = meshes.get(c.shape)?.as_ref()?;
            Some(Piece {
                fact: c.fact,
                copy: k,
                mesh: transformed(mesh, matrix(&c.matrix)),
            })
        })
        .collect();
    let sizes = fact_sizes(&model, &|i| meshes.get(i)?.as_ref().and_then(bounds));
    Ok(Built {
        model,
        pieces,
        rest,
        sizes,
        cache,
        elapsed: start.elapsed(),
    })
}

/// True when a part mark of `model` has no `size` key, so that the parts
/// list needs the size of its geometry.
pub fn needs_sizes(model: &Model) -> bool {
    model
        .facts
        .iter()
        .any(|f| f.kind == "part" && f.get("size").is_none() && f.has_geometry())
}

/// The sizes of the facts without a build: all `None`.
pub fn no_sizes(model: &Model) -> Vec<Option<Bounds>> {
    vec![None; model.facts.len()]
}
