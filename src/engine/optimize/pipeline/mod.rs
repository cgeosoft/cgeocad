//! The Optimize pipeline: from the printable parts of the built model to
//! the plate. The app runs `run` in a background thread when the model or
//! an Optimize value changes. The slow steps (joins, splits, fixes) keep
//! their results in a `Cache`, so a change runs only what it needs.

use super::{Area, Layers, Limits, check, fixes, orient, plate, scad, split};
use crate::mesh::Mesh;
use crate::openscad::Config;
use anyhow::Result;
use glam::{Mat4, Vec2, Vec3};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod storage;

/// The Optimize values of one print part, stored per model and part name.
#[derive(Clone, Debug, PartialEq)]
pub struct PartState {
    /// False: the part is not on the plate.
    pub include: bool,
    pub orientation: orient::Orientation,
    /// The split that the user accepted.
    pub split: Option<split::Split>,
}

impl Default for PartState {
    fn default() -> Self {
        PartState {
            include: true,
            orientation: orient::Orientation::default(),
            split: None,
        }
    }
}

/// The Optimize values of one model.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub area: Area,
    pub fixes: fixes::Settings,
    /// Gap between the parts on the plate, in mm.
    pub gap: f32,
    /// `Some(name)`: only this print part is on the plate.
    pub only: Option<String>,
    pub parts: BTreeMap<String, PartState>,
    /// The parts of the model that are not printed, by part name. The
    /// Printable switch of the Model tab sets them. They do not go to the
    /// pipeline: no print part, no plate, no export.
    pub not_printed: BTreeSet<String>,
}

impl State {
    pub fn new(area: Area) -> State {
        State {
            area,
            fixes: fixes::Settings::default(),
            gap: 10.0,
            only: None,
            parts: BTreeMap::new(),
            not_printed: BTreeSet::new(),
        }
    }

    pub fn part(&self, name: &str) -> PartState {
        self.parts.get(name).cloned().unwrap_or_default()
    }

    /// False when the user turned off Printable for the model part `name`.
    pub fn printed(&self, name: &str) -> bool {
        !self.not_printed.contains(name)
    }

    /// Turns Printable on or off for the model part `name`.
    pub fn set_printed(&mut self, name: &str, on: bool) {
        if on {
            self.not_printed.remove(name);
        } else {
            self.not_printed.insert(name.to_string());
        }
    }
}

/// One printable part of the built model, in the model frame.
#[derive(Clone)]
pub struct Input {
    pub name: String,
    pub mesh: Arc<Mesh>,
}

/// Everything that `run` needs.
#[derive(Clone)]
pub struct Job {
    /// The printable parts. Reference (`%`) parts are not in it.
    pub parts: Vec<Input>,
    /// Volume of the built mesh, for the overlap test.
    pub whole_volume: f32,
    /// The parts are the colors of one object (a multicolor part list).
    pub multicolor: bool,
    /// The model name, for a multicolor object.
    pub model_name: String,
    pub state: State,
    pub layers: Layers,
    pub limits: Limits,
}

/// One print part: a part, joined parts or a piece of a split part.
#[derive(Clone)]
pub struct PrintPart {
    pub name: String,
    /// The `Input` parts in it.
    pub sources: Vec<usize>,
    /// The number of this part in the model. The slicer sets other counts.
    pub count: u32,
    /// Copies on the plate: the count, or 0 when it is not on the plate.
    pub copies: u32,
    pub state: PartState,
    /// The part in the model frame, for the face pick.
    pub model: Arc<Mesh>,
    /// Model frame to print frame.
    pub matrix: Mat4,
    /// The part in print frame, with the fixes.
    pub mesh: Arc<Mesh>,
    pub report: fixes::Report,
    pub issues: Vec<check::Issue>,
    /// The part fits the print area in its print orientation.
    pub fits: bool,
    /// A split that makes the part fit, when it does not fit.
    pub proposal: Option<split::Split>,
    /// For a piece of a split part: the name of the part and the label.
    pub piece: Option<(String, String)>,
    /// For a piece of a split part: the whole part in the model frame, for
    /// a change of the split.
    pub whole: Option<Arc<Mesh>>,
}

/// One copy of a print part on the plate.
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    pub part: usize,
    /// Print frame to bed. The bed goes from (0, 0) to (area.w, area.d).
    /// When the parts do not fit the bed, some copies are outside it.
    pub at: Mat4,
}

/// The result of `run`.
#[derive(Clone, Default)]
pub struct Outcome {
    pub parts: Vec<PrintPart>,
    /// The copies on the plate. All copies of the print parts are on it.
    pub instances: Vec<Instance>,
    /// The copies need more room than the bed: some are outside it. The
    /// slicer arranges them on its plates.
    pub overflow: bool,
    /// Problems of single parts. The other parts are still on the plate.
    pub errors: Vec<String>,
}

impl Outcome {
    /// All copies on the plate as one mesh, in bed coordinates.
    pub fn plate_mesh(&self) -> Mesh {
        let mut out = Mesh::default();
        for i in &self.instances {
            append(&mut out, &self.parts[i.part].mesh, i.at);
        }
        out
    }

    /// The print parts on the plate that are too large for the print area.
    pub fn too_large(&self) -> Vec<&str> {
        (self.parts.iter())
            .filter(|p| p.copies > 0 && !p.fits)
            .map(|p| p.name.as_str())
            .collect()
    }

    /// A note for an export with parts that are too large, or `None`.
    pub fn too_large_note(&self) -> Option<String> {
        let names = self.too_large();
        (!names.is_empty()).then(|| {
            format!(
                "Too large for the print area: {}. Split or turn it in the Optimize tab.",
                names.join(", ")
            )
        })
    }

    /// The copies on the plate: (print part, bed matrix).
    pub fn on_plate(&self) -> Vec<(usize, Mat4)> {
        self.instances.iter().map(|i| (i.part, i.at)).collect()
    }
}

/// Appends `m` moved by `at` to `out`.
pub fn append(out: &mut Mesh, m: &Mesh, at: Mat4) {
    let base = out.vertices.len() as u32;
    out.vertices
        .extend(m.vertices.iter().map(|v| at.transform_point3(*v)));
    out.triangles
        .extend(m.triangles.iter().map(|t| t.map(|v| v + base)));
}

/// Results of the slow steps, kept between runs.
#[derive(Default)]
pub struct Cache {
    joined: HashMap<u64, Arc<Mesh>>,
    pieces: HashMap<u64, Arc<Vec<split::Piece>>>,
    fixed: HashMap<u64, Arc<(Mesh, fixes::Report, Vec<check::Issue>)>>,
    auto: HashMap<u64, Vec3>,
}

impl Cache {
    /// Keeps the cache small: a full map starts again.
    fn trim(&mut self) {
        const MAX: usize = 256;
        if self.fixed.len() > MAX {
            self.fixed.clear();
        }
        if self.pieces.len() > MAX {
            self.pieces.clear();
        }
        if self.joined.len() > MAX {
            self.joined.clear();
        }
        if self.auto.len() > MAX {
            self.auto.clear();
        }
    }
}

/// A hash of the mesh content.
pub fn mesh_hash(m: &Mesh) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    m.vertices.len().hash(&mut h);
    for v in &m.vertices {
        v.x.to_bits().hash(&mut h);
        v.y.to_bits().hash(&mut h);
        v.z.to_bits().hash(&mut h);
    }
    m.triangles.hash(&mut h);
    h.finish()
}

fn hash_of(parts: &[&dyn std::fmt::Debug]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for p in parts {
        format!("{p:?}").hash(&mut h);
    }
    h.finish()
}

/// A part before the orientation: its name, sources, count and mesh.
struct Pre {
    name: String,
    sources: Vec<usize>,
    count: u32,
    mesh: Arc<Mesh>,
    piece: Option<(String, String)>,
    whole: Option<Arc<Mesh>>,
    state: PartState,
    /// For a piece of a split part: how the whole part lies. A piece on
    /// Auto lies the same way, so that all pieces have the same face on the
    /// bed.
    lie_as: Option<orient::Choice>,
}

/// The bed face that Auto finds for `mesh`, as the direction that points
/// down. The cache keeps it, so the slow search runs one time.
fn auto_down(mesh: &Mesh, limits: &Limits, cache: &Mutex<Cache>) -> Vec3 {
    let key = hash_of(&[&mesh_hash(mesh), limits]);
    let hit = cache.lock().unwrap().auto.get(&key).copied();
    match hit {
        Some(d) => d,
        None => {
            let d = orient::auto_down(mesh, limits);
            cache.lock().unwrap().auto.insert(key, d);
            d
        }
    }
}

/// Runs the pipeline. A failed fix or split of one part goes to
/// `Outcome::errors`, and the part goes on without it.
pub fn run(
    cfg: &Config,
    job: &Job,
    cache: &Mutex<Cache>,
    cancel: &Arc<AtomicBool>,
) -> Result<Outcome> {
    let mut errors = Vec::new();
    let st = &job.state;

    // 1. Print parts: join the colors of one object, and parts that overlap.
    let meshes: Vec<&Mesh> = job.parts.iter().map(|p| p.mesh.as_ref()).collect();
    let sum: f32 = meshes.iter().map(|m| m.volume().abs()).sum();
    let groups: Vec<Vec<usize>> = if job.parts.is_empty() {
        Vec::new()
    } else if job.multicolor {
        vec![(0..job.parts.len()).collect()]
    } else if job.whole_volume < sum * 0.998 {
        plate::overlap_groups(&meshes)
    } else {
        (0..job.parts.len()).map(|i| vec![i]).collect()
    };
    let mut joined = Vec::with_capacity(groups.len());
    for g in &groups {
        if g.len() == 1 {
            joined.push((job.parts[g[0]].name.clone(), job.parts[g[0]].mesh.clone()));
            continue;
        }
        let name = if job.multicolor {
            job.model_name.clone()
        } else {
            g.iter()
                .map(|&i| job.parts[i].name.as_str())
                .collect::<Vec<_>>()
                .join(" + ")
        };
        let key = hash_of(&[&g.iter().map(|&i| mesh_hash(meshes[i])).collect::<Vec<_>>()]);
        let hit = cache.lock().unwrap().joined.get(&key).cloned();
        let mesh = match hit {
            Some(m) => m,
            None => {
                let parts: Vec<&Mesh> = g.iter().map(|&i| meshes[i]).collect();
                match scad::run(
                    cfg,
                    &parts,
                    |imports| format!("union() {{\n{}\n}}\n", imports.join("\n")),
                    cancel,
                ) {
                    Ok(m) => {
                        let m = Arc::new(m);
                        cache.lock().unwrap().joined.insert(key, m.clone());
                        m
                    }
                    Err(e) => {
                        errors.push(format!("{name}: cannot join the parts: {e:#}"));
                        // The slicer joins overlapping meshes itself.
                        let mut m = Mesh::default();
                        for p in &parts {
                            append(&mut m, p, Mat4::IDENTITY);
                        }
                        Arc::new(m)
                    }
                }
            }
        };
        joined.push((name, mesh));
    }

    // 2. Parts with the same shape: one row with a count.
    let sigs: Vec<plate::Signature> = joined.iter().map(|(_, m)| plate::signature(m)).collect();
    let mut pres: Vec<Pre> = Vec::new();
    for same in plate::group_same(&sigs) {
        let (name, mesh) = &joined[same[0]];
        let sources: Vec<usize> = same.iter().flat_map(|&k| groups[k].clone()).collect();
        pres.push(Pre {
            name: name.clone(),
            sources,
            count: same.len() as u32,
            mesh: mesh.clone(),
            piece: None,
            whole: None,
            state: st.part(name),
            lie_as: None,
        });
    }

    // 3. Splits that the user accepted: each piece is a print part.
    let mut split_pres = Vec::new();
    for p in pres {
        let Some(sp) = p.state.split.clone() else {
            split_pres.push(p);
            continue;
        };
        if cancel.load(Ordering::Relaxed) {
            anyhow::bail!("cancelled");
        }
        let key = hash_of(&[&mesh_hash(&p.mesh), &sp]);
        let hit = cache.lock().unwrap().pieces.get(&key).cloned();
        let pieces = match hit {
            Some(v) => Ok(v),
            None => split::apply(cfg, &p.mesh, &sp, cancel).map(|v| {
                let v = Arc::new(v);
                cache.lock().unwrap().pieces.insert(key, v.clone());
                v
            }),
        };
        match pieces {
            Ok(pieces) => {
                // A cut with no room for its pins or tabs is a flat cut.
                // Tell the user, so the joint is not a surprise.
                for (c, pl) in split::places(&p.mesh, &sp).iter().enumerate() {
                    let at = sp.cuts.get(c).map_or(0.0, |c| c.at);
                    let none = match sp.joint {
                        split::Joint::Pins => pl.pins.is_empty(),
                        split::Joint::Dovetail => pl.tabs.is_empty(),
                        split::Joint::Flat => false,
                    };
                    if none {
                        errors.push(format!(
                            "{}: the cut at {at:.1} mm has no room for {}. It is a flat cut.",
                            p.name,
                            if sp.joint == split::Joint::Pins {
                                "pins"
                            } else {
                                "tabs"
                            }
                        ));
                    }
                }
                // The pieces lie as the whole part lies. Auto finds the bed
                // face of the whole part, not of each piece.
                let whole = match p.state.orientation.choice {
                    orient::Choice::Auto => {
                        orient::Choice::Face(auto_down(&p.mesh, &job.limits, cache))
                    }
                    c => c,
                };
                for piece in pieces.iter() {
                    let name = format!("{} {}", p.name, piece.label);
                    // A piece keeps its own orientation. A pin is a part of
                    // its own: it does not lie as the whole part.
                    let mut state = st.part(&name);
                    state.split = None;
                    split_pres.push(Pre {
                        name,
                        sources: p.sources.clone(),
                        count: p.count,
                        mesh: Arc::new(piece.mesh.clone()),
                        piece: Some((p.name.clone(), piece.label.clone())),
                        whole: Some(p.mesh.clone()),
                        state,
                        lie_as: (piece.label != "pin").then_some(whole),
                    });
                }
            }
            Err(e) => {
                errors.push(format!("{}: cannot split the part: {e:#}", p.name));
                let mut p = p;
                p.state.split = None;
                split_pres.push(p);
            }
        }
    }
    // Pins of one split are the same part: one row with a count.
    let mut pres: Vec<Pre> = Vec::new();
    for p in split_pres {
        let pin = p.piece.as_ref().is_some_and(|(_, l)| l == "pin");
        if pin
            && let Some(q) = pres
                .iter_mut()
                .find(|q| q.piece.as_ref() == p.piece.as_ref() && q.name == p.name)
        {
            q.count += p.count;
            continue;
        }
        pres.push(p);
    }
    // Pins of one part get the same name: number the rows apart.
    let mut seen: HashMap<String, usize> = HashMap::new();
    for p in &mut pres {
        let n = seen.entry(p.name.clone()).or_default();
        *n += 1;
        if *n > 1 {
            p.name = format!("{} {}", p.name, n);
        }
    }

    // 4. Orientation, 5. fixes and check, in parallel.
    let mut parts: Vec<Option<PrintPart>> = (0..pres.len()).map(|_| None).collect();
    let errs = Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(pres.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(p) = pres.get(i) else { break };
                    let r = prepare(cfg, job, p, cache, &errs, cancel);
                    match r {
                        Ok(pp) => results.lock().unwrap().push((i, pp)),
                        Err(e) => errs.lock().unwrap().push(format!("{}: {e:#}", p.name)),
                    }
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        anyhow::bail!("cancelled");
    }
    errors.extend(errs.into_inner().unwrap());
    for (i, pp) in results.into_inner().unwrap() {
        parts[i] = Some(pp);
    }
    let mut parts: Vec<PrintPart> = parts.into_iter().flatten().collect();

    // 6. The plate. All copies go on it, also the parts that are too large:
    // the slicer arranges them again.
    let mut items = Vec::new();
    let mut sizes = Vec::new();
    for (k, p) in parts.iter_mut().enumerate() {
        let on = p.state.include
            && st.only.as_ref().is_none_or(|o| {
                *o == p.name || p.piece.as_ref().is_some_and(|(parent, _)| parent == o)
            });
        p.copies = if on { p.count } else { 0 };
        let b = super::bounds_or_zero(&p.mesh);
        let size = Vec2::new(b.max.x - b.min.x, b.max.y - b.min.y);
        for _ in 0..p.copies {
            items.push(k);
            sizes.push(size);
        }
    }
    let placed = plate::layout(&sizes, &st.area, st.gap);
    let mut instances = Vec::new();
    let mut overflow = false;
    for ((k, pl), size) in items.iter().zip(placed).zip(&sizes) {
        let foot = if pl.turned {
            Vec2::new(size.y, size.x)
        } else {
            *size
        };
        let (lo, hi) = (pl.center - foot * 0.5, pl.center + foot * 0.5);
        overflow |= lo.min_element() < -1e-3 || hi.x > st.area.w + 1e-3 || hi.y > st.area.d + 1e-3;
        let b = super::bounds_or_zero(&parts[*k].mesh);
        let c = b.center();
        let turn = if pl.turned {
            Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2)
        } else {
            Mat4::IDENTITY
        };
        let at = Mat4::from_translation(Vec3::new(pl.center.x, pl.center.y, 0.0))
            * turn
            * Mat4::from_translation(Vec3::new(-c.x, -c.y, 0.0));
        instances.push(Instance { part: *k, at });
    }
    cache.lock().unwrap().trim();
    Ok(Outcome {
        parts,
        instances,
        overflow,
        errors,
    })
}

/// Orientation, fixes and check of one print part.
fn prepare(
    cfg: &Config,
    job: &Job,
    p: &Pre,
    cache: &Mutex<Cache>,
    errs: &Mutex<Vec<String>>,
    cancel: &Arc<AtomicBool>,
) -> Result<PrintPart> {
    let st = &job.state;
    let mut o = p.state.orientation;
    if o.choice == orient::Choice::Auto {
        o.choice = match p.lie_as {
            // A piece of a split part on Auto lies as the whole part.
            Some(c) => c,
            None => orient::Choice::Face(auto_down(&p.mesh, &job.limits, cache)),
        };
    }
    let matrix = orient::matrix(&p.mesh, &o, &st.area, &job.limits);
    let print = super::transformed(&p.mesh, matrix);
    let fits = orient::fits(&print, &st.area);
    let proposal = if fits || p.piece.is_some() {
        None
    } else {
        split::propose(&p.mesh, &st.area, default_joint(&p.mesh))
    };
    // No split is needed when the part fits on another side.
    if !fits && proposal.is_none() && p.piece.is_none() && split::fits(&p.mesh, &st.area) {
        errs.lock().unwrap().push(format!(
            "{}: too large in this orientation. It fits on another side: select the bed face in the Orientation card.",
            p.name
        ));
    }
    // The pin holes of a split keep their size: the clearance of the
    // split sets their fit.
    let mut fix = st.fixes;
    if let Some((parent, _)) = &p.piece
        && let Some(sp) = st.part(parent).split
        && sp.joint == split::Joint::Pins
    {
        fix.hole_keep = sp.values.hole_d();
    }
    let key = hash_of(&[&mesh_hash(&print), &fix, &job.layers, &job.limits, &st.area]);
    let hit = cache.lock().unwrap().fixed.get(&key).cloned();
    let fixed = match hit {
        Some(f) => f,
        None => {
            let (mesh, report) = if fix.any() {
                fixes::apply(cfg, &print, &fix, job.layers, &job.limits, &st.area, cancel)?
            } else {
                (print, fixes::Report::default())
            };
            let issues = check::run(&mesh, job.layers, &job.limits, &st.area);
            let f = Arc::new((mesh, report, issues));
            cache.lock().unwrap().fixed.insert(key, f.clone());
            f
        }
    };
    Ok(PrintPart {
        name: p.name.clone(),
        sources: p.sources.clone(),
        count: p.count,
        copies: 0,
        state: p.state.clone(),
        model: p.mesh.clone(),
        matrix,
        mesh: Arc::new(fixed.0.clone()),
        report: fixed.1.clone(),
        issues: fixed.2.clone(),
        fits,
        proposal,
        piece: p.piece.clone(),
        whole: p.whole.clone(),
    })
}

/// The joint that CgeoCAD proposes: a dovetail for a flat part, pins for the
/// others.
pub fn default_joint(mesh: &Mesh) -> split::Joint {
    let b = super::bounds_or_zero(mesh);
    let s = b.size();
    if s.min_element() < 10.0 {
        split::Joint::Dovetail
    } else {
        split::Joint::Pins
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/pipeline.rs"]
mod tests;
