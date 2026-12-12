//! The parts of the model in the 3D view. The display mesh holds the
//! triangles of each part in one range. The renderer then draws each part
//! with its own color, offset and transparency.
//!
//! An assembly comes from a list of source meshes (`Source`): the rendered
//! mesh, or the meshes of a background job that renders each part on its own
//! (a multicolor part list, see `parts.rs`). A source is one part, or each of
//! its shells is one part ("Part 1", "Part 2" and so on).
//!
//! Shells: two triangles are in one shell when they share an edge. A shell
//! with a negative volume is a cavity. It goes to the smallest solid shell
//! that holds it. A shell with almost no volume (a sliver that a union can
//! leave) goes to the nearest part. The shells of a source are in volume
//! order, the largest first.
//!
//! Reference parts are the `%` subtrees of the model (see `csg_split.rs`).
//! They show in the 3D view, but they are not printed: the export, the
//! slice and the photo leave them out. They come after all other parts, so
//! the triangles of the printed parts are the first part of the mesh.

use crate::mesh::{Bounds, Mesh};
use crate::parts::Part;
use crate::pathtrace::{self, Paint};
use glam::{Mat4, Vec3, Vec4};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

mod pick;
mod shells;

pub use pick::ray_triangle;
use shells::*;

/// Part colors for parts without a color of their own. Mid-bright colors,
/// so that they show on the dark and on the light view background.
pub const PALETTE: [[u8; 3]; 12] = [
    [0x4e, 0x8f, 0xd6], // blue
    [0xf2, 0x8e, 0x2b], // orange
    [0xe1, 0x57, 0x59], // red
    [0x3f, 0xb0, 0xa8], // teal
    [0x59, 0xa1, 0x4f], // green
    [0xed, 0xc9, 0x48], // yellow
    [0xb0, 0x7a, 0xa1], // mauve
    [0xff, 0x9d, 0xa7], // pink
    [0x9c, 0x75, 0x5f], // brown
    [0x7b, 0x6f, 0xd6], // violet
    [0xa5, 0xd6, 0x5a], // lime
    [0x5f, 0xc3, 0xe4], // sky
];

/// One part of the display mesh.
#[derive(Clone, Debug)]
pub struct PartInfo {
    pub name: String,
    /// The index of the `Source` that the part comes from.
    pub source: usize,
    /// The triangles of the part in `Assembly::mesh`.
    pub tris: Range<usize>,
    /// The wireframe edges of the part in `Assembly::edges`.
    pub edges: Range<usize>,
    /// The color of a named part. `None` for a shell.
    pub color: Option<[u8; 3]>,
    pub bounds: Bounds,
    /// The center of the bounds.
    pub center: Vec3,
    /// Volume in mm^3. The cavities of the part are not in it.
    pub volume: f32,
    /// A `%` part of the model: shown, but never printed or exported.
    pub reference: bool,
}

/// The model as parts, for the 3D view and the photo.
pub struct Assembly {
    /// All triangles, with the triangles of each part in one range, in the
    /// order of `parts`. For one shell, this is the rendered mesh.
    pub mesh: Arc<Mesh>,
    pub parts: Vec<PartInfo>,
    /// Unique edges of `mesh`, grouped by part.
    pub edges: Vec<[u32; 2]>,
    /// Where the parts come from. `Kind::Modules` also for the shells of
    /// one mesh.
    pub kind: Kind,
    /// For each part of a marked model: its shape (an index of the model
    /// tree) and the place of the copy. The 3D view then draws each shape
    /// one time and each copy as an instance. Empty for other models.
    pub copies: Vec<Option<(usize, Mat4)>>,
}

/// How a source divides into parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shells {
    /// The source is one part with its name.
    Whole,
    /// Each shell of the mesh is one part, with the name "Part N". The
    /// number counts on over all sources.
    Numbered,
    /// Each shell of the mesh is one part with the name of the source:
    /// "Name" for one shell, else "Name 1", "Name 2" and so on. The number
    /// counts on over all sources with the same name.
    Named,
}

/// One mesh that goes into an assembly.
pub struct Source<'a> {
    /// The part name. Not used for `Shells::Numbered`.
    pub name: String,
    /// The color of a named part, for example from the model definition.
    pub color: Option<[u8; 3]>,
    pub mesh: &'a Mesh,
    pub shells: Shells,
    /// The part is a reference part (`PartInfo::reference`).
    pub reference: bool,
}

/// Where the parts of a background parts job come from. See
/// `Assembly::assemble`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// A multicolor part list: each part is one part with its name and color.
    Colors,
    /// The `part` selector with all parts shown: each shell of each part is
    /// one part, named after its part (`Shells::Named`).
    Labeled,
    /// The module split: each shell of each part is one part, "Part N".
    #[default]
    Modules,
    /// The `part` selector with one value shown: the shells of the main
    /// mesh, named with this label. When the parts (the pieces of the
    /// module split of the value) give more solids, they replace the main
    /// mesh, for example for segments that touch.
    Shown(String),
    /// A model with marks: each marked fact is one part with its name, the
    /// shells of the unmarked geometry are "Other N" (see `crate::marks`).
    Marked,
}

/// A part before the measurements.
struct Group {
    name: String,
    color: Option<[u8; 3]>,
    source: usize,
    tris: Range<usize>,
    reference: bool,
}

impl Assembly {
    /// The parts of all sources, in source order. Empty sources give no part.
    pub fn build(sources: &[Source]) -> Assembly {
        let solids: Vec<Vec<Vec<u32>>> = (sources.iter())
            .map(|s| {
                if s.shells == Shells::Whole || s.mesh.is_empty() {
                    Vec::new()
                } else {
                    solids(s.mesh, shell_groups(s.mesh))
                }
            })
            .collect();
        // The number of solids for each name of `Shells::Named`.
        let mut totals: HashMap<&str, usize> = HashMap::new();
        for (s, list) in sources.iter().zip(&solids) {
            if s.shells == Shells::Named {
                *totals.entry(s.name.as_str()).or_default() += list.len();
            }
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut mesh = Mesh::default();
        let mut groups: Vec<Group> = Vec::new();
        let mut number = 0;
        for (k, (s, list)) in sources.iter().zip(solids).enumerate() {
            if s.mesh.is_empty() {
                continue;
            }
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend_from_slice(&s.mesh.vertices);
            let moved = |t: &[u32; 3]| t.map(|v| v + base);
            if s.shells == Shells::Whole {
                let start = mesh.triangles.len();
                mesh.triangles.extend(s.mesh.triangles.iter().map(moved));
                groups.push(Group {
                    name: s.name.clone(),
                    color: s.color,
                    source: k,
                    tris: start..mesh.triangles.len(),
                    reference: s.reference,
                });
                continue;
            }
            for tris in list {
                let start = mesh.triangles.len();
                let src = &s.mesh.triangles;
                mesh.triangles
                    .extend(tris.iter().map(|&t| moved(&src[t as usize])));
                let name = if s.shells == Shells::Named {
                    let n = seen.entry(s.name.as_str()).or_default();
                    *n += 1;
                    if totals[s.name.as_str()] == 1 {
                        s.name.clone()
                    } else {
                        format!("{} {n}", s.name)
                    }
                } else {
                    number += 1;
                    format!("Part {number}")
                };
                groups.push(Group {
                    name,
                    color: s.color,
                    source: k,
                    tris: start..mesh.triangles.len(),
                    reference: s.reference,
                });
            }
        }
        Assembly::measure(Arc::new(mesh), groups)
    }

    /// The number of solids of `mesh`, as `build` divides it.
    pub fn solid_count(mesh: &Mesh) -> usize {
        solids(mesh, shell_groups(mesh)).len()
    }

    /// The shells of the rendered mesh, each one a part "Part N", or named
    /// after `label` (see `Shells::Named`). When the shells keep the
    /// triangle order, the display mesh is `mesh` itself.
    pub fn shells(mesh: &Arc<Mesh>, label: Option<&str>) -> Assembly {
        let mut a = Assembly::build(&[Source {
            name: label.unwrap_or_default().to_string(),
            color: None,
            mesh,
            shells: if label.is_some() {
                Shells::Named
            } else {
                Shells::Numbered
            },
            reference: false,
        }]);
        if a.mesh.triangles == mesh.triangles && a.mesh.vertices == mesh.vertices {
            a.mesh = mesh.clone();
        }
        a
    }

    /// The parts of a `csg_split::Split`, as `assemble`. For the "Other"
    /// test, it uses `Split::cover` when it has meshes.
    pub fn from_split(main: &Mesh, split: &crate::csg_split::Split) -> Assembly {
        let cover = if split.cover.is_empty() {
            &split.parts
        } else {
            &split.cover
        };
        Assembly::assemble(
            main,
            &split.parts,
            cover,
            &split.colors,
            &split.kind,
            &split.references,
        )
    }

    /// The parts of a background job that renders each part on its own.
    /// `main` is the rendered model with all parts.
    ///
    /// - `Kind::Colors` (a multicolor part list): each part is one part with
    ///   its name and color.
    /// - `Kind::Labeled` (the `part` selector): each shell of each part is
    ///   one part, named after its part. It has the color of its part from
    ///   the definition (`Split::colors`), else no color.
    /// - `Kind::Modules` (the module split, `csg_split.rs`): each shell of
    ///   each part is one part "Part N" without a color. With no parts (no
    ///   module split), the shells of `main` are the parts.
    /// - `Kind::Shown`: the shells of `main`, named with the label. When
    ///   `parts` are two or more and give more solids, the shells of
    ///   `parts` replace them.
    ///
    /// With `Colors` and `Labeled`, the triangles of `main` that are in no
    /// part, for example hardware previews, become the parts "Other 1",
    /// "Other 2" and so on (one shell each), or "Other" for one shell. A seam
    /// where two parts touch is not a part (see `leftover`). The
    /// module split gives no "Other" part: its parts hold all of the model,
    /// but they render from the CSG tree, which has rounded numbers, so
    /// their corners do not agree with the corners of `main`.
    ///
    /// `references` are the `%` parts. They come last, each one a part with
    /// its name.
    ///
    /// `cover` are the parts that the "Other" test uses, `colors` the colors
    /// of the `Labeled` parts.
    fn assemble(
        main: &Mesh,
        parts: &[Part],
        cover: &[Part],
        colors: &[Option<[u8; 3]>],
        kind: &Kind,
        references: &[Part],
    ) -> Assembly {
        let other = match kind {
            Kind::Colors | Kind::Labeled => leftover(main, cover),
            Kind::Modules | Kind::Shown(_) | Kind::Marked => Mesh::default(),
        };
        let mut sources: Vec<Source> = match kind {
            Kind::Shown(label) if divides(parts, main) => (parts.iter())
                .map(|p| Source {
                    name: label.clone(),
                    color: None,
                    mesh: &p.mesh,
                    shells: Shells::Named,
                    reference: false,
                })
                .collect(),
            Kind::Shown(label) => vec![Source {
                name: label.clone(),
                color: None,
                mesh: main,
                shells: Shells::Named,
                reference: false,
            }],
            Kind::Modules if parts.is_empty() => vec![Source {
                name: String::new(),
                color: None,
                mesh: main,
                shells: Shells::Numbered,
                reference: false,
            }],
            _ => (parts.iter().enumerate())
                .map(|(k, p)| Source {
                    name: p.name.clone(),
                    color: match kind {
                        Kind::Colors => Some(p.color),
                        Kind::Labeled => colors.get(k).copied().flatten(),
                        _ => None,
                    },
                    mesh: &p.mesh,
                    shells: match kind {
                        Kind::Colors => Shells::Whole,
                        Kind::Labeled => Shells::Named,
                        _ => Shells::Numbered,
                    },
                    reference: false,
                })
                .collect(),
        };
        let rest = sources.len();
        sources.push(Source {
            name: String::new(),
            color: None,
            mesh: &other,
            shells: Shells::Numbered,
            reference: false,
        });
        sources.extend(references.iter().map(|r| Source {
            name: r.name.clone(),
            color: None,
            mesh: &r.mesh,
            shells: Shells::Whole,
            reference: true,
        }));
        let mut a = Assembly::build(&sources);
        a.kind = kind.clone();
        let count = a.parts.iter().filter(|p| p.source == rest).count();
        for (i, p) in a.parts.iter_mut().filter(|p| p.source == rest).enumerate() {
            p.name = if count == 1 {
                "Other".to_string()
            } else {
                format!("Other {}", i + 1)
            };
        }
        a
    }

    /// Bounds, volume and wireframe edges of each group.
    fn measure(mesh: Arc<Mesh>, groups: Vec<Group>) -> Assembly {
        let mut edges = Vec::new();
        let parts = groups
            .into_iter()
            .filter(|g| !g.tris.is_empty())
            .map(|g| {
                let Group {
                    name,
                    color,
                    source,
                    tris,
                    reference,
                } = g;
                let start = edges.len();
                let mut keys: Vec<u64> = Vec::with_capacity(tris.len() * 3);
                let mut volume = 0.0f64;
                let first = mesh.vertices[mesh.triangles[tris.start][0] as usize];
                let mut bounds = Bounds {
                    min: first,
                    max: first,
                };
                for i in tris.clone() {
                    let t = mesh.triangles[i];
                    for k in 0..3 {
                        keys.push(edge_key(t[k], t[(k + 1) % 3]));
                    }
                    let [a, b, c] = mesh.tri(i);
                    for v in [a, b, c] {
                        bounds.min = bounds.min.min(v);
                        bounds.max = bounds.max.max(v);
                    }
                    volume += a.dot(b.cross(c)) as f64;
                }
                keys.sort_unstable();
                keys.dedup();
                edges.extend(keys.iter().map(|&k| [(k >> 32) as u32, k as u32]));
                PartInfo {
                    name,
                    source,
                    tris,
                    edges: start..edges.len(),
                    color,
                    bounds,
                    center: bounds.center(),
                    volume: (volume / 6.0).abs() as f32,
                    reference,
                }
            })
            .collect();
        Assembly {
            mesh,
            parts,
            edges,
            kind: Kind::Modules,
            copies: Vec::new(),
        }
    }

    /// Gives all parts this color, except the reference parts. For a model
    /// that shows one named part.
    pub fn paint_all(&mut self, color: [u8; 3]) {
        for p in self.parts.iter_mut().filter(|p| !p.reference) {
            p.color = Some(color);
        }
    }

    /// The number of reference parts.
    pub fn references(&self) -> usize {
        self.parts.iter().filter(|p| p.reference).count()
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/assembly.rs"]
mod tests;
