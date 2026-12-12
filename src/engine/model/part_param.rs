//! The builds of the part parameter: each value of the list on its own.
//! The parameter and its list are in `cgeocad_params::part_param`.

pub use cgeocad_params::part_param::*;

use crate::openscad::{self, Config};
use crate::params::{self, Param, Value};
use crate::parts::Part;
use anyhow::{Result, bail};
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The parts of all values.
pub struct Built {
    /// The parts, each one with the label of its value as its name, and
    /// the color of its value, else white.
    pub parts: Vec<Part>,
    /// The color of each part in `parts` from the definition. `None`: the
    /// value has no color.
    pub colors: Vec<Option<[u8; 3]>>,
    /// The exact build of each value, for the "Other" test. A part that
    /// comes from the module split of a value builds from the CSG tree,
    /// which has rounded numbers.
    pub cover: Vec<Part>,
}

/// One value: its build and the module split of its CSG tree.
struct Run {
    label: String,
    /// `None`: the value gives no 3D geometry.
    mesh: Option<crate::mesh::Mesh>,
    /// The .csg text of each piece of the module split, when the pieces
    /// can give more solids than `mesh` has.
    pieces: Vec<String>,
}

/// Builds each value of the list on its own, in parallel. A value whose
/// solids touch, for example four segments of one board, gives one solid.
/// So CgeoCAD also applies the module split to the CSG tree of each value.
/// When the pieces give more solids than the build of the value, the
/// pieces are the parts, else the build is. Each part has the label as its
/// name and the color of its value. A value without 3D geometry gives no
/// part. An error of one value
/// fails the job, and so does a list where no value gives geometry.
pub fn render(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    cancel: &Arc<AtomicBool>,
) -> Result<Built> {
    let Some((param, list)) = separate(params) else {
        bail!("the model has no part parameter");
    };
    let (name, choices) = (param.name.as_str(), &list.choices);
    let prefix = format!("{name}=");
    let mut defines = params::defines(params);
    defines.retain(|d| !d.starts_with(&prefix));

    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let results: Mutex<Vec<(usize, Result<Run>)>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(choices.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if failed.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(c) = choices.get(i) else {
                        break;
                    };
                    let r = run(cfg, file, &defines, name, c, cancel);
                    if r.is_err() {
                        failed.store(true, Ordering::Relaxed);
                    }
                    results.lock().unwrap().push((i, r));
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        bail!("cancelled");
    }
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(i, _)| *i);
    let mut runs = Vec::with_capacity(results.len());
    for (_, r) in results {
        runs.push(r?);
    }
    if runs.len() < choices.len() {
        bail!("a part build stopped");
    }

    // All pieces of all values build in one pool.
    let texts: Vec<String> = runs.iter().flat_map(|r| r.pieces.iter().cloned()).collect();
    let mut meshes = crate::csg_split::build_texts(cfg, &texts, cancel)?.into_iter();
    let mut out = Built {
        parts: Vec::new(),
        colors: Vec::new(),
        cover: Vec::new(),
    };
    for (r, c) in runs.into_iter().zip(choices) {
        let pieces: Vec<_> = meshes.by_ref().take(r.pieces.len()).flatten().collect();
        let Some(mesh) = r.mesh else {
            continue;
        };
        let part = |mesh| Part {
            name: r.label.clone(),
            color: c.color.unwrap_or([0xff; 3]),
            mesh,
        };
        let solids: usize = pieces
            .iter()
            .map(crate::assembly::Assembly::solid_count)
            .sum();
        if pieces.len() >= 2 && solids > crate::assembly::Assembly::solid_count(&mesh) {
            out.parts.extend(pieces.into_iter().map(part));
            out.cover.push(part(mesh));
        } else {
            out.cover.push(part(mesh.clone()));
            out.parts.push(part(mesh));
        }
        out.colors.resize(out.parts.len(), c.color);
    }
    if out.parts.is_empty() {
        bail!("no value of the {name} list gives 3D geometry");
    }
    Ok(out)
}

/// Builds one value, and writes the pieces of its module split when they
/// can give more solids than the build.
fn run(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    param: &str,
    c: &Choice,
    cancel: &Arc<AtomicBool>,
) -> Result<Run> {
    let mut defs = defines.to_vec();
    defs.push(format!("{param}={}", Value::Str(c.value.clone()).to_scad()));
    let mesh = match openscad::render(cfg, file, &defs, cancel) {
        Ok(out) => Some(out.mesh),
        Err(e) if crate::csg_split::is_empty_error(&e) => None,
        Err(e) => return Err(e.context(format!("{param} = \"{}\"", c.value))),
    };
    let mut pieces = Vec::new();
    if let Some(m) = &mesh {
        // A failed CSG export only costs the module split: the build stays.
        if let Ok(Some(texts)) = crate::csg_split::split_texts(cfg, file, &defs, None, cancel)
            && texts.len() > crate::assembly::Assembly::solid_count(m)
        {
            pieces = texts;
        }
    }
    Ok(Run {
        label: c.label.clone(),
        mesh,
        pieces,
    })
}
