//! Models with marks in the app.
//!
//! - `from_tree` writes and reads the tree of a model. A model with marks
//!   builds each different shape one time (`cgeocad_session::tree`). Each
//!   marked fact with geometry is one part of the `Assembly`, the rest of
//!   the tree gives the parts "Other N".
//! - A model without marks takes the path of version 0.8.0. The text of its
//!   tree goes to the parts job, so that it is not written two times.
//! - A model with a part list in its definition keeps its view. Its marks
//!   feed only the Parts list panel.
//! - The export of the whole model, the volume and the slice use the union
//!   build of the model, as before.
//! - Only parts with `make = "print"` and unmarked geometry go to the print
//!   plate (`print_assembly`).

use crate::assembly::{Assembly, Kind, Shells, Source};
use crate::params::Param;
use anyhow::Result;
use cgeocad_model_tree::{Fact, Reading};
use cgeocad_openscad::Config;
use cgeocad_params::definition::Definition;
use cgeocad_parts_list::Make;
use cgeocad_session::marked::{fact_and_inside, fact_name};
use cgeocad_session::report::{Report, valued_tree};
use cgeocad_session::tree::{Built, build_marked, cache_folder, needs_sizes, no_sizes};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The marks of the model that the window shows.
pub struct Marks {
    pub report: Report,
    /// The fact of each part of the assembly. `None`: unmarked geometry, or
    /// the parts do not come from the marks.
    pub part_fact: Vec<Option<u32>>,
    /// True when the parts of the 3D view come from the marks.
    pub view: bool,
    /// The meshes of the sheet parts by shape hash, for the panel drawings
    /// of the plugins (`cgeocad_session::plugins::sheet_meshes`).
    pub sheets: std::collections::HashMap<String, crate::mesh::Mesh>,
    /// The meshes of all shapes by shape hash in the frame of their marks, for the mesh steps of the plugins
    /// (`cgeocad_session::steps::shape_meshes`). Empty when the build did not ask for them.
    pub shapes: std::collections::HashMap<String, crate::mesh::Mesh>,
}

/// How a fact is made: `make` of the mark, else `cut` for a sheet and `buy`
/// for hardware. `None` for a kind without a `make`.
pub fn make_of(f: &Fact) -> Option<Make> {
    match (f.get("make").and_then(Make::parse), f.kind.as_str()) {
        (Some(m), _) => Some(m),
        (None, "part") => Some(Make::Print),
        (None, "sheet") => Some(Make::Cut),
        (None, "hardware") => Some(Make::Buy),
        _ => None,
    }
}

impl Marks {
    /// The fact of part `i`.
    pub fn fact_of(&self, i: usize) -> Option<u32> {
        self.part_fact.get(i).copied().flatten()
    }

    /// The parts of the facts and of all facts inside them.
    pub fn parts_of(&self, facts: &[u32]) -> Vec<usize> {
        let mut all: Vec<u32> = (facts.iter())
            .flat_map(|&f| fact_and_inside(&self.report.model, f))
            .collect();
        all.sort_unstable();
        all.dedup();
        (self.part_fact.iter().enumerate())
            .filter(|(_, f)| f.is_some_and(|f| all.binary_search(&f).is_ok()))
            .map(|(i, _)| i)
            .collect()
    }

    /// True when part `i` goes to the print plate: unmarked geometry, or a
    /// fact with `make = "print"`.
    pub fn printed(&self, i: usize) -> bool {
        match self.fact_of(i) {
            None => true,
            Some(f) => {
                (self.report.model.facts.get(f as usize)).and_then(make_of) == Some(Make::Print)
            }
        }
    }
}

/// True when the definition gives the model a part list (a multicolor list
/// or the part parameter). Such a model keeps its view.
pub fn has_part_list(params: &[Param]) -> bool {
    !crate::parts::names(params).is_empty() || crate::part_param::selector(params).is_some()
}

/// The parts of a model built from its tree: one part for each copy, with
/// the name of its fact, the shells of the rest as "Other N", and the `%`
/// subtrees of the model as reference parts (`refs`: name and mesh). Equal
/// names get a number. Gives the assembly and the fact of each part.
pub fn assembly(
    built: &Built,
    refs: &[(String, crate::mesh::Mesh)],
) -> (Assembly, Vec<Option<u32>>) {
    let facts = &built.model.facts;
    let base: Vec<String> = (built.pieces.iter())
        .map(|p| {
            p.fact
                .map_or_else(String::new, |f| fact_name(&facts[f as usize]))
        })
        .collect();
    let mut total = std::collections::HashMap::<&str, usize>::new();
    for b in &base {
        *total.entry(b.as_str()).or_default() += 1;
    }
    let mut seen = std::collections::HashMap::<&str, usize>::new();
    let mut sources: Vec<Source> = Vec::with_capacity(built.pieces.len() + 1);
    for (p, b) in built.pieces.iter().zip(&base) {
        let n = seen.entry(b.as_str()).or_default();
        *n += 1;
        let name = if total[b.as_str()] > 1 {
            format!("{b} {n}")
        } else {
            b.clone()
        };
        let color = (p.fact)
            .and_then(|f| facts[f as usize].color)
            .map(|c| [c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8));
        sources.push(Source {
            name,
            color,
            mesh: &p.mesh,
            shells: Shells::Whole,
            reference: false,
        });
    }
    let empty = crate::mesh::Mesh::default();
    let rest = sources.len();
    sources.push(Source {
        name: String::new(),
        color: None,
        mesh: built.rest.as_ref().unwrap_or(&empty),
        shells: Shells::Numbered,
        reference: false,
    });
    for (name, mesh) in refs {
        sources.push(Source {
            name: name.clone(),
            color: None,
            mesh,
            shells: Shells::Whole,
            reference: true,
        });
    }
    let mut a = Assembly::build(&sources);
    a.kind = Kind::Marked;
    // The source of a part is its piece: the shape and place of its copy.
    a.copies = (a.parts.iter())
        .map(|p| {
            let c = &built.model.copies[built.pieces.get(p.source)?.copy];
            let m = glam::Mat4::from_cols_array(&c.matrix.map(|v| v as f32));
            Some((c.shape, m))
        })
        .collect();
    let others = a.parts.iter().filter(|p| p.source == rest).count();
    let mut k = 0;
    for p in a.parts.iter_mut().filter(|p| p.source == rest) {
        k += 1;
        p.name = if others == 1 {
            "Other".to_string()
        } else {
            format!("Other {k}")
        };
    }
    let part_fact = (a.parts.iter())
        .map(|p| built.pieces.get(p.source).and_then(|x| x.fact))
        .collect();
    (a, part_fact)
}

/// The assembly for the print plate: the parts that are not printed
/// (`Marks::printed`) become reference parts, which the plate leaves out.
pub fn print_assembly(a: &Assembly, marks: &Marks) -> Assembly {
    let mut parts = a.parts.clone();
    for (i, p) in parts.iter_mut().enumerate() {
        p.reference |= !marks.printed(i);
    }
    Assembly {
        mesh: a.mesh.clone(),
        parts,
        edges: a.edges.clone(),
        kind: a.kind.clone(),
        copies: a.copies.clone(),
    }
}

/// What the tree of a model gives.
pub enum FromTree {
    /// No marks: the path of version 0.8.0. `tree` is the text for the parts
    /// job (`csg_split::find_parts_in`).
    Plain { tree: String },
    /// Marks, but the parts come from the part list of the definition, or
    /// the build from the tree failed (`note`). The marks feed the panels.
    Panel {
        tree: String,
        marks: Marks,
        note: Option<String>,
    },
    /// The parts of the view come from the marks.
    View {
        assembly: Assembly,
        marks: Marks,
        elapsed: Duration,
    },
}

/// The result of `from_tree`. Each later run of the model gets the checked
/// unit values (see `cgeocad_session::report::valued_tree`).
pub struct TreeResult {
    pub found: FromTree,
}

/// Writes and reads the tree of `file` and builds a model with marks from
/// it. `params` are the values of the build. `shapes`: the marks keep the
/// meshes of all shapes, for the mesh steps.
pub fn from_tree(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    def: &Definition,
    shapes: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<TreeResult> {
    let start = std::time::Instant::now();
    let v = valued_tree(cfg, file, &crate::params::defines(params), def, cancel)?;
    let defines = v.defines.clone();
    let text = v.tree.text;
    let model = match v.tree.reading {
        Reading::NoMarks { .. } => {
            return Ok(TreeResult {
                found: FromTree::Plain { tree: text },
            });
        }
        Reading::Marked(m) => m,
    };
    let panel = |model, sizes, note: Option<String>| {
        let report = Report::new(model, sizes, defines.clone(), &v.notes);
        FromTree::Panel {
            tree: text.clone(),
            marks: Marks {
                report,
                part_fact: Vec::new(),
                view: false,
                sheets: Default::default(),
                shapes: Default::default(),
            },
            note,
        }
    };
    if has_part_list(params) {
        // Only the sizes of the parts list need a build.
        let found = if needs_sizes(&model) {
            let cache = cache_folder();
            match build_marked(cfg, model.clone(), cache.as_deref(), cancel) {
                Ok(b) => panel(b.model, b.sizes, None),
                Err(e) => panel(model.clone(), no_sizes(&model), Some(format!("{e:#}"))),
            }
        } else {
            let sizes = no_sizes(&model);
            panel(model, sizes, None)
        };
        return Ok(TreeResult { found });
    }
    let cache = cache_folder();
    let built = match build_marked(cfg, model.clone(), cache.as_deref(), cancel) {
        Ok(b) => b,
        Err(e) => {
            let sizes = no_sizes(&model);
            let note = format!("The parts of the tree failed. The model builds as one: {e:#}");
            return Ok(TreeResult {
                found: panel(model, sizes, Some(note)),
            });
        }
    };
    let refs = references(cfg, file, &text, cancel);
    let (assembly, part_fact) = assembly(&built, &refs);
    let report = Report::of_built(&built, defines.clone(), &v.notes);
    let found = if assembly.parts.is_empty() {
        // Nothing to show from the tree: the union build shows the model.
        FromTree::Panel {
            tree: text,
            marks: Marks {
                report,
                part_fact: Vec::new(),
                view: false,
                sheets: Default::default(),
                shapes: Default::default(),
            },
            note: None,
        }
    } else {
        FromTree::View {
            assembly,
            marks: Marks {
                report,
                part_fact,
                view: true,
                sheets: cgeocad_session::plugins::sheet_meshes(&built.model, &built.pieces),
                shapes: if shapes {
                    let pieces = built.pieces.iter().map(|p| (p.fact, &p.mesh));
                    cgeocad_session::steps::shape_meshes(&built.model, pieces)
                } else {
                    Default::default()
                },
            },
            elapsed: start.elapsed(),
        }
    };
    Ok(TreeResult { found })
}

/// The `%` subtrees of a model with marks, built one time each with the
/// shape cache. A reference that fails to build is left out, as in CgeoCAD
/// 0.8.0.
fn references(
    cfg: &Config,
    file: &Path,
    tree: &str,
    cancel: &Arc<AtomicBool>,
) -> Vec<(String, crate::mesh::Mesh)> {
    let list = crate::csg_split::marked_references(tree, file);
    if list.is_empty() {
        return Vec::new();
    }
    let texts: Vec<&str> = list.iter().map(|(_, t)| t.as_str()).collect();
    let cache = cache_folder();
    let Ok((meshes, _)) =
        cgeocad_openscad::shapes::build_shapes(cfg, &texts, cache.as_deref(), cancel)
    else {
        return Vec::new();
    };
    (list.into_iter().zip(meshes))
        .filter_map(|((name, _), m)| Some((name, m?)))
        .filter(|(_, m)| !m.triangles.is_empty())
        .collect()
}

/// The parts of the print plate of a model with marks, for the command
/// line: the parts that are not printed are reference parts. `None` for a
/// model whose view does not come from its marks, and with `copies = off`.
pub fn print_parts(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    cancel: &Arc<AtomicBool>,
) -> Option<Assembly> {
    if cfg.copies == cgeocad_store::config::Copies::Off || !may_have_marks(file) {
        return None;
    }
    let def = crate::definition::load_for(file).unwrap_or_default();
    match from_tree(cfg, file, params, &def, false, cancel)
        .ok()?
        .found
    {
        FromTree::View {
            assembly, marks, ..
        } => Some(print_assembly(&assembly, &marks)),
        _ => None,
    }
}

/// True when the tree of the model can have marks: the file uses a library
/// (`use`) or includes another file. Other models take the path of CgeoCAD
/// 0.8.0 without a tree first.
pub fn may_have_marks(file: &Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|t| t.contains("cgeocad") || t.contains("include"))
}
