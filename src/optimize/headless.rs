//! The print preparation without the window, for `cgeocad export` and
//! `cgeocad slice`.
//!
//! 1. `inputs` builds the model and finds the parts as the app does: the
//!    multicolor part list, else the part list, else the module split,
//!    else the shells of the mesh. The `%` parts are reference parts: they are not printed.
//! 2. `stored_state` reads the Optimize values that the app stored for the
//!    model in `<config>/models.json`. It does not write the file.
//! 3. `Options` holds the print options of the command line. They change
//!    the state before the pipeline runs.
//! 4. `optimize` runs the pipeline (`pipeline::run`).

use super::check::Kind;
use super::orient::{Choice, Orientation};
use super::pipeline::{self, Cache, Input, Job, Outcome, State};
use super::{Area, Layers, Limits, fixes, split};
use crate::assembly::{self, Assembly};
use crate::csg_split;
use crate::export;
use crate::mesh::Mesh;
use crate::openscad::{self, Config};
use crate::params::{self, Param};
use crate::part_param;
use crate::parts;
use crate::settings::AppSettings;
use anyhow::{Context, Result, bail};
use serde_json::Value as Json;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the parts of a model come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// A multicolor part list: each part builds on its own.
    List,
    /// A part list: each value builds on its own.
    Selector,
    /// The module split of the CSG tree.
    Modules,
    /// The shells of the built mesh.
    Shells,
    /// The marks of the CgeoCAD library: the parts with `make = "print"` and
    /// the unmarked geometry.
    Marks,
}

impl Found {
    pub fn label(self) -> &'static str {
        match self {
            Found::List => "the multicolor part list",
            Found::Selector => "the part parameter",
            Found::Modules => "the module split",
            Found::Shells => "the shells of the mesh",
            Found::Marks => "the marks of the CgeoCAD library",
        }
    }
}

/// The built model and its printable parts.
pub struct Built {
    /// The model as OpenSCAD built it. The `%` parts are not in it.
    pub mesh: Arc<Mesh>,
    /// Time of the main build.
    pub elapsed: Duration,
    /// Time of the parts job. It runs at the same time as the main build.
    pub parts_elapsed: Duration,
    /// The printable parts in the model frame.
    pub parts: Vec<Input>,
    /// The names of the `%` parts. They are not printed.
    pub references: Vec<String>,
    /// Volume of the built mesh, for the overlap test of the pipeline.
    pub whole_volume: f32,
    /// The model has a multicolor part list: its parts are the colors of
    /// one object.
    pub multicolor: bool,
    /// The file name without the extension.
    pub model_name: String,
    pub found: Found,
    /// Problems that did not stop the build, for example a failed parts
    /// job. The shells of the mesh are then the parts, as in the app.
    pub warnings: Vec<String>,
}

impl Built {
    /// The pipeline job for these parts, without the parts that the user
    /// does not print.
    pub fn job(&self, state: State, layers: Layers, limits: Limits) -> Job {
        Job {
            parts: (self.parts.iter())
                .filter(|p| state.printed(&p.name))
                .cloned()
                .collect(),
            whole_volume: self.whole_volume,
            multicolor: self.multicolor,
            model_name: self.model_name.clone(),
            state,
            layers,
            limits,
        }
    }
}

/// Builds `file` with the values of `params` and finds its printable parts
/// with the same functions as the app. The main build and the parts job run
/// at the same time. A failed main build is an error. A failed parts job
/// is a warning: the shells of the mesh are then the parts.
pub fn inputs(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    cancel: &Arc<AtomicBool>,
) -> Result<Built> {
    let defines = params::defines(params);
    // The parts job stops when the main build fails or `cancel` is set.
    let stop = Arc::new(AtomicBool::new(cancel.load(Ordering::Relaxed)));
    let (main, found) = std::thread::scope(|s| {
        let job = s.spawn(|| {
            let t = Instant::now();
            // A model with marks: the print parts and the unmarked geometry.
            if let Some(a) = crate::marks::print_parts(cfg, file, params, &stop) {
                return ((Ok(None), Some(a)), t.elapsed());
            }
            let r = csg_split::find_parts(cfg, file, params, &defines, &stop);
            ((r, None), t.elapsed())
        });
        let main = openscad::render(cfg, file, &defines, cancel);
        if main.is_err() {
            stop.store(true, Ordering::Relaxed);
        }
        while !job.is_finished() {
            if cancel.load(Ordering::Relaxed) {
                stop.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let found = job.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        (main, found)
    });
    let main = main?;
    let ((found, marked), parts_elapsed) = found;
    let mut warnings = Vec::new();
    let split = match found {
        Ok(s) => {
            if let Some(s) = &s {
                warnings.extend(s.notes.iter().cloned());
            }
            s
        }
        Err(e) => {
            if cancel.load(Ordering::Relaxed) {
                bail!("cancelled");
            }
            warnings.push(format!(
                "The parts failed. The shells of the mesh are the parts: {e:#}"
            ));
            None
        }
    };
    let mesh = Arc::new(main.mesh);
    let (assembly, found) = match (&split, marked) {
        (_, Some(a)) => (a, Found::Marks),
        (split, None) => match split {
            Some(s) => {
                let a = Assembly::from_split(&mesh, s);
                // One shown value: its pieces give sources after the first.
                let pieces = a.parts.iter().any(|p| !p.reference && p.source > 0);
                let found = match (&s.kind, s.parts.is_empty()) {
                    (assembly::Kind::Shown(_), _) if pieces => Found::Selector,
                    (assembly::Kind::Shown(_), _) | (_, true) => Found::Shells,
                    (assembly::Kind::Colors, false) => Found::List,
                    (assembly::Kind::Labeled, false) => Found::Selector,
                    (assembly::Kind::Modules | assembly::Kind::Marked, false) => Found::Modules,
                };
                (a, found)
            }
            None => (
                Assembly::shells(&mesh, part_param::shown_label(params).as_deref()),
                Found::Shells,
            ),
        },
    };
    let parts = (assembly.parts.iter())
        .filter(|p| !p.reference)
        .map(|p| Input {
            name: p.name.clone(),
            mesh: Arc::new(super::sub_mesh(&assembly.mesh, p.tris.clone())),
        })
        .collect();
    let references = (assembly.parts.iter())
        .filter(|p| p.reference)
        .map(|p| p.name.clone())
        .collect();
    Ok(Built {
        whole_volume: mesh.volume().abs(),
        mesh,
        elapsed: main.elapsed,
        parts_elapsed,
        parts,
        references,
        multicolor: !parts::names(params).is_empty(),
        model_name: file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        found,
        warnings,
    })
}

// ------------------------------------------------------------ stored state

/// The key of a model in `models.json`: its canonical path, as in
/// `app/state.rs`.
fn model_key(file: &Path) -> String {
    file.canonicalize()
        .unwrap_or_else(|_| file.to_path_buf())
        .display()
        .to_string()
}

/// The Optimize state of the model `key` in the content of `models.json`.
fn state_in(all: &Json, key: &str, area: Area) -> Option<State> {
    Some(State::from_json(all.get(key)?.get("optimize")?, area))
}

/// The Optimize state that the app stored for `file` in
/// `<config>/models.json`, with `area` for a missing print area. `None`
/// when the model has no stored state. The file is not changed.
pub fn stored_state(file: &Path, area: Area) -> Option<State> {
    stored_state_in(&openscad::config_dir()?, file, area)
}

/// `stored_state` with the config folder `dir`.
fn stored_state_in(dir: &Path, file: &Path, area: Area) -> Option<State> {
    let text = std::fs::read_to_string(dir.join("models.json")).ok()?;
    let all: Json = serde_json::from_str(&text).ok()?;
    state_in(&all, &model_key(file), area)
}

// ----------------------------------------------------------------- options

/// The print options of `cgeocad export` and `cgeocad slice`. Each option
/// changes the stored state of the model. A missing option keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    /// `--part NAME`: only this print part. "all": all print parts.
    pub part: Option<String>,
    /// `--bed WxDxH`.
    pub bed: Option<Area>,
    /// `--orient model|auto`, for all parts.
    pub orient: Option<Choice>,
    /// `--chamfer[=MM]`. `Some(None)`: on, with the stored size.
    pub chamfer: Option<Option<f32>>,
    pub teardrops: bool,
    /// `--bridges[=sacrificial|stepped]`. `Some(None)`: on, with the stored
    /// choice for a hole above a bridge.
    pub bridges: Option<Option<fixes::HoleAbove>>,
    pub brim: bool,
    pub ears: bool,
    /// `--holes[=MM]`. `Some(None)`: on, with the stored value.
    pub holes: Option<Option<f32>>,
    /// `--no-fixes`: all stored fixes off. The fix options still turn
    /// single fixes on.
    pub no_fixes: bool,
    /// `--as-built`: the model as built, without the print preparation.
    pub as_built: bool,
}

/// The value of an option: the text after `=`, else the next argument.
fn arg(inline: Option<&str>, next: impl FnOnce() -> Result<String>) -> Result<String> {
    match inline {
        Some(v) => Ok(v.to_string()),
        None => next(),
    }
}

fn parse_bed(v: &str) -> Result<Area> {
    let mm: Vec<f32> = v
        .split(['x', 'X', '×'])
        .map(|s| s.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .ok()
        .filter(|mm: &Vec<f32>| mm.len() == 3)
        .with_context(|| format!("--bed needs WxDxH in mm, for example 250x210x220, got {v}"))?;
    let (lo, hi) = (crate::printer::MIN_MM, crate::printer::MAX_MM);
    if mm.iter().any(|x| !(lo..=hi).contains(x)) {
        bail!("--bed values must be from {lo} to {hi} mm, got {v}");
    }
    Ok(Area {
        w: mm[0],
        d: mm[1],
        h: mm[2],
    })
}

fn parse_orient(v: &str) -> Result<Choice> {
    match v {
        "model" => Ok(Choice::Model),
        "auto" => Ok(Choice::Auto),
        _ => bail!("--orient must be model or auto, got {v}"),
    }
}

fn parse_chamfer(v: &str) -> Result<f32> {
    match v.trim().parse::<f32>() {
        Ok(mm) if (0.0..=2.0).contains(&mm) => Ok(mm),
        _ => bail!("--chamfer needs a size from 0 to 2 mm, got {v}"),
    }
}

fn parse_hole_add(v: &str) -> Result<f32> {
    match v.trim().parse::<f32>() {
        Ok(mm) if (0.0..=1.0).contains(&mm) => Ok(mm),
        _ => bail!("--holes needs a value from 0 to 1 mm, got {v}"),
    }
}

fn parse_hole_above(v: &str) -> Result<fixes::HoleAbove> {
    fixes::HoleAbove::from_name(v)
        .with_context(|| format!("--bridges must be sacrificial or stepped, got {v}"))
}

impl Options {
    /// Reads the print option `flag`. `next` gives the next argument, for
    /// an option with a value. An option with a value also takes the form
    /// `--bed=250x210x220`. Returns false when `flag` is not a print option.
    pub fn parse_flag(
        &mut self,
        flag: &str,
        next: impl FnOnce() -> Result<String>,
    ) -> Result<bool> {
        if !flag.starts_with("--") {
            return Ok(false);
        }
        let (name, inline) = match flag.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (flag, None),
        };
        match (name, inline) {
            ("--plate", _) => bail!(
                "--plate is not an option now. CgeoCAD puts all parts on one plate, and the slicer \
                 arranges them on its plates."
            ),
            ("--part", v) => {
                let v = arg(v, next)?;
                if v.trim().is_empty() {
                    bail!("--part needs a part name or all");
                }
                self.part = Some(v);
            }
            ("--bed", v) => self.bed = Some(parse_bed(&arg(v, next)?)?),
            ("--orient", v) => self.orient = Some(parse_orient(&arg(v, next)?)?),
            ("--chamfer", v) => self.chamfer = Some(v.map(parse_chamfer).transpose()?),
            ("--bridges", v) => self.bridges = Some(v.map(parse_hole_above).transpose()?),
            ("--teardrops", None) => self.teardrops = true,
            ("--brim", None) => self.brim = true,
            ("--ears", None) => self.ears = true,
            ("--holes", v) => self.holes = Some(v.map(parse_hole_add).transpose()?),
            ("--no-fixes", None) => self.no_fixes = true,
            ("--as-built", None) => self.as_built = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// True when an option changes the print preparation. `--part` and
    /// `--as-built` do not count: they also apply to the model as built.
    pub fn changes_print(&self) -> bool {
        self.bed.is_some()
            || self.orient.is_some()
            || self.chamfer.is_some()
            || self.teardrops
            || self.bridges.is_some()
            || self.brim
            || self.ears
            || self.holes.is_some()
            || self.no_fixes
    }

    /// The part that `--part` selects. `None` for no `--part` and for
    /// `--part all`.
    pub fn only(&self) -> Option<&str> {
        self.part.as_deref().filter(|p| *p != "all")
    }

    /// Changes `st` as the options tell. `--orient` changes the stored
    /// parts here; `optimize` also sets it for the other parts.
    pub fn apply(&self, st: &mut State) {
        if let Some(a) = self.bed {
            st.area = a;
        }
        match self.part.as_deref() {
            Some("all") => st.only = None,
            Some(name) => {
                st.only = Some(name.to_string());
                // The user asks for this part: print it, also when the
                // app turned it off. The pieces of a split part too.
                let piece = format!("{name} ");
                for (k, p) in st.parts.iter_mut() {
                    if k == name || k.starts_with(&piece) {
                        p.include = true;
                    }
                }
            }
            None => {}
        }
        let f = &mut st.fixes;
        if self.no_fixes {
            f.teardrops = false;
            f.bridges = false;
            f.chamfer = false;
            f.brim = false;
            f.ears = false;
            f.hole_size = false;
        }
        match self.chamfer {
            Some(Some(mm)) if mm <= 0.0 => f.chamfer = false,
            Some(Some(mm)) => {
                f.chamfer = true;
                f.chamfer_mm = mm;
            }
            Some(None) => f.chamfer = true,
            None => {}
        }
        if self.teardrops {
            f.teardrops = true;
        }
        if let Some(h) = self.bridges {
            f.bridges = true;
            if let Some(h) = h {
                f.hole_above = h;
            }
        }
        if self.brim {
            f.brim = true;
        }
        if self.ears {
            f.ears = true;
        }
        if let Some(add) = self.holes {
            f.hole_size = true;
            if let Some(mm) = add {
                f.hole_add = mm;
            }
        }
        if let Some(c) = self.orient {
            let names: Vec<String> = st.parts.keys().cloned().collect();
            orient_parts(st, names, c);
        }
    }
}

/// Sets the orientation `choice`, without quarter turns, for each part in
/// `names`.
pub fn orient_parts(st: &mut State, names: impl IntoIterator<Item = String>, choice: Choice) {
    for n in names {
        st.parts.entry(n).or_default().orientation = Orientation {
            choice,
            quarter_turns: 0,
        };
    }
}

/// The names that the print parts of `built` will most likely have: the
/// part names, the model name (multicolor), and the pieces of the stored
/// splits. Joined parts get other names; `optimize` finds them after the
/// first run.
fn likely_names(built: &Built, st: &State) -> Vec<String> {
    let mut out: Vec<String> = built.parts.iter().map(|p| p.name.clone()).collect();
    out.push(built.model_name.clone());
    for (name, p) in &st.parts {
        if let Some(sp) = &p.split {
            let n = sp.pieces();
            out.extend((1..=n).map(|i| format!("{name} {i}/{n}")));
            out.push(format!("{name} pin"));
        }
    }
    out
}

/// The result of `optimize`.
pub struct Prepared {
    /// The state after the options, as the pipeline used it.
    pub state: State,
    /// The model has an Optimize state in `models.json`.
    pub stored: bool,
    pub outcome: Outcome,
    /// Time of the pipeline.
    pub elapsed: Duration,
}

/// Reads the stored state of `file` (else a new state with the print area
/// of the settings), applies `opts` and runs the pipeline on `built`.
pub fn optimize(
    cfg: &AppSettings,
    file: &Path,
    built: &Built,
    opts: &Options,
    layers: Layers,
    cancel: &Arc<AtomicBool>,
) -> Result<Prepared> {
    let stored = stored_state(file, cfg.bed);
    let has_stored = stored.is_some();
    let mut state = stored.unwrap_or_else(|| State::new(cfg.bed));
    opts.apply(&mut state);
    if let Some(c) = opts.orient {
        let names = likely_names(built, &state);
        orient_parts(&mut state, names, c);
    }
    let t = Instant::now();
    let mut job = built.job(state, layers, Limits::default());
    let cache = Mutex::new(Cache::default());
    let mut outcome = pipeline::run(cfg, &job, &cache, cancel)?;
    if let Some(c) = opts.orient {
        // Joined parts have names that only the run knows. Run again for
        // them: the joins and splits come from the cache.
        let want = Orientation {
            choice: c,
            quarter_turns: 0,
        };
        let wrong: Vec<String> = (outcome.parts.iter())
            .filter(|p| p.state.orientation != want)
            .map(|p| p.name.clone())
            .collect();
        if !wrong.is_empty() {
            orient_parts(&mut job.state, wrong, c);
            outcome = pipeline::run(cfg, &job, &cache, cancel)?;
        }
    }
    check_only(&job.state, &outcome, has_stored && opts.only().is_none())?;
    Ok(Prepared {
        state: job.state,
        stored: has_stored,
        outcome,
        elapsed: t.elapsed(),
    })
}

/// An error when the state selects one part (`only`) and no print part has
/// that name. `stored`: the choice comes from the app, not from `--part`.
fn check_only(st: &State, o: &Outcome, stored: bool) -> Result<()> {
    let Some(only) = &st.only else {
        return Ok(());
    };
    let hit = o
        .parts
        .iter()
        .any(|p| p.name == *only || p.piece.as_ref().is_some_and(|(parent, _)| parent == only));
    if hit {
        return Ok(());
    }
    let mut names: Vec<&str> = Vec::new();
    for p in &o.parts {
        let n = p
            .piece
            .as_ref()
            .map_or(p.name.as_str(), |(parent, _)| parent.as_str());
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let from = if stored {
        " The app stored this choice. Use --part all to print all parts."
    } else {
        ""
    };
    bail!(
        "No print part has the name '{only}'.{from}\nThe print parts: {}",
        names.join(", ")
    )
}

// ------------------------------------------------------------------ output

/// The copies of each print part on the plate.
fn placed(o: &Outcome) -> Vec<usize> {
    let mut n = vec![0; o.parts.len()];
    for i in &o.instances {
        n[i.part] += 1;
    }
    n
}

/// `n` and the word for one or more.
fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

fn kind_label(k: Kind, n: usize) -> String {
    let (one, more) = match k {
        Kind::Overhang => ("overhang", "overhangs"),
        Kind::LongBridge => ("long bridge", "long bridges"),
        Kind::ThinWall => ("thin wall", "thin walls"),
        Kind::Arc => ("arc in a bridge", "arcs in bridges"),
        Kind::SmallIsland => ("small bed island", "small bed islands"),
        Kind::TooLarge => ("part too large", "parts too large"),
    };
    count(n, one, more)
}

fn size_text(m: &Mesh) -> String {
    let s = super::bounds_or_zero(m).size();
    format!("{:.1} x {:.1} x {:.1} mm", s.x, s.y, s.z)
}

/// The most skipped places that the report lists one by one.
const MAX_SKIPPED: usize = 20;

/// A short report of the print preparation: the print parts with their
/// copies, the plate, the fixes with the number of changed places, the
/// skipped places, the check problems of each kind and the errors. Each
/// line starts with a label of 12 characters, as the slice estimate.
pub fn report(built: &Built, p: &Prepared) -> String {
    let o = &p.outcome;
    let st = &p.state;
    let mut s = String::new();
    let refs = match (built.references.len(), built.found) {
        (0, _) => String::new(),
        (1, Found::Marks) => ", 1 part not printed (buy, cut, own or reference)".to_string(),
        (n, Found::Marks) => format!(", {n} parts not printed (buy, cut, own or reference)"),
        (1, _) => ", 1 reference part (not printed)".to_string(),
        (n, _) => format!(", {n} reference parts (not printed)"),
    };
    let _ = writeln!(
        s,
        "parts       {} from {}{refs}, found in {:.2} s",
        built.parts.len(),
        built.found.label(),
        built.parts_elapsed.as_secs_f32()
    );
    for w in &built.warnings {
        let _ = writeln!(s, "warning     {w}");
    }
    let _ = writeln!(
        s,
        "state       {}",
        if p.stored {
            "the Optimize values that the app stored for the model"
        } else {
            "the defaults (the app stored no Optimize values for the model)"
        }
    );
    let on = placed(o);
    let width = (o.parts.iter())
        .map(|q| q.name.chars().count())
        .max()
        .unwrap_or(0)
        .min(32);
    let _ = writeln!(s, "print parts {}", o.parts.len());
    for (k, q) in o.parts.iter().enumerate() {
        let what = if q.copies == 0 {
            "not printed".to_string()
        } else if !q.fits {
            let why = match &q.proposal {
                Some(sp) => format!(
                    " A split in {} pieces fits: split it in the Optimize tab.",
                    sp.pieces()
                ),
                None if split::fits(&q.model, &st.area) => {
                    " It fits in another orientation: select the bed face in the Optimize tab."
                        .to_string()
                }
                None if q.piece.is_none() => " No split across one axis makes it fit.".to_string(),
                None => String::new(),
            };
            format!(
                "x{}  {}: too large for the print area.{why}",
                on[k],
                size_text(&q.mesh)
            )
        } else {
            format!("x{}  {}", on[k], size_text(&q.mesh))
        };
        let _ = writeln!(s, "  {:<width$}  {what}", q.name);
    }
    let _ = writeln!(
        s,
        "plate       {} (print area {} x {} x {} mm)",
        count(o.instances.len(), "copy", "copies"),
        st.area.w,
        st.area.d,
        st.area.h
    );
    // A part that is too large has its own line above.
    if o.overflow && o.too_large().is_empty() {
        let _ = writeln!(
            s,
            "note        The parts do not fit on one bed. The slicer can arrange them on more plates."
        );
    }
    s.push_str(&fixes_line(st, o));
    // The same text of one part is one line with a count.
    let mut skipped: Vec<(String, usize)> = Vec::new();
    for q in &o.parts {
        for t in &q.report.skipped {
            let line = format!("{}: {t}", q.name);
            match skipped.iter_mut().find(|(l, _)| *l == line) {
                Some((_, n)) => *n += 1,
                None => skipped.push((line, 1)),
            }
        }
    }
    if !skipped.is_empty() {
        let total = skipped.iter().map(|(_, n)| n).sum();
        let _ = writeln!(s, "skipped     {}", count(total, "place", "places"));
        for (t, n) in skipped.iter().take(MAX_SKIPPED) {
            match n {
                1 => {
                    let _ = writeln!(s, "  {t}");
                }
                n => {
                    let _ = writeln!(s, "  {t} ({n} places)");
                }
            }
        }
        if skipped.len() > MAX_SKIPPED {
            let rest: usize = skipped[MAX_SKIPPED..].iter().map(|(_, n)| n).sum();
            let _ = writeln!(s, "  and {} more", count(rest, "place", "places"));
        }
    }
    let mut kinds: Vec<(Kind, usize)> = Vec::new();
    for i in o.parts.iter().flat_map(|q| &q.issues) {
        match kinds.iter_mut().find(|(k, _)| *k == i.kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((i.kind, 1)),
        }
    }
    if kinds.is_empty() {
        s.push_str("check       no problems\n");
    } else {
        let list: Vec<String> = kinds.iter().map(|&(k, n)| kind_label(k, n)).collect();
        let _ = writeln!(s, "check       {}", list.join(", "));
    }
    for e in &o.errors {
        let _ = writeln!(s, "error       {}", e.lines().next().unwrap_or(""));
    }
    let _ = writeln!(s, "optimized in {:.2} s", p.elapsed.as_secs_f32());
    s
}

/// The fixes that are on, with the number of places that they changed in
/// the print parts (not counting copies).
fn fixes_line(st: &State, o: &Outcome) -> String {
    let f = &st.fixes;
    if !f.any() {
        return "fixes       off\n".to_string();
    }
    let sum = |g: fn(&fixes::Report) -> usize| o.parts.iter().map(|q| g(&q.report)).sum::<usize>();
    let mut list = Vec::new();
    if f.chamfer {
        let n = o.parts.iter().filter(|q| q.report.chamfer).count();
        list.push(format!(
            "bed chamfer {} mm on {n} of {} parts",
            f.chamfer_mm,
            o.parts.len()
        ));
    }
    if f.teardrops {
        list.push(count(
            sum(|r| r.teardrops),
            "teardrop hole",
            "teardrop holes",
        ));
    }
    if f.bridges {
        list.push(format!(
            "{} (hole above: {})",
            count(sum(|r| r.bridges), "bridge", "bridges"),
            f.hole_above.name()
        ));
    }
    if f.brim {
        list.push(count(sum(|r| r.brims), "brim", "brims"));
    }
    if f.ears {
        list.push(count(sum(|r| r.ears), "mouse ear", "mouse ears"));
    }
    if f.hole_size {
        list.push(format!(
            "hole size +{} mm on {}",
            f.hole_add,
            count(sum(|r| r.holes), "hole", "holes")
        ));
    }
    format!("fixes       {}\n", list.join(", "))
}

/// A 3MF file of the plate: one object for each print part on the plate,
/// one build item for each copy.
pub fn plate_3mf(o: &Outcome, meta: &export::Meta) -> Result<Vec<u8>> {
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut objects: Vec<(String, &Mesh)> = Vec::new();
    let mut items = Vec::new();
    for (part, at) in o.on_plate() {
        let k = *index.entry(part).or_insert_with(|| {
            objects.push((o.parts[part].name.clone(), o.parts[part].mesh.as_ref()));
            objects.len() - 1
        });
        items.push((k, at));
    }
    export::plate_3mf_bytes(&objects, &items, meta)
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/optimize/headless.rs"]
mod tests;
