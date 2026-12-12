//! Shared batch flag parsing, model data loading, and headless OpenSCAD builds.

use crate::{definition, export, mesh, openscad, optimize, params, settings, slicer};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub struct PhotoArgs {
    pub size: (usize, usize),
    pub samples: u32,
    pub color: u32,
    pub finish: String,
    pub studio: String,
    pub layer_lines: bool,
}

impl Default for PhotoArgs {
    fn default() -> Self {
        PhotoArgs {
            size: (1600, 1200),
            samples: 128,
            color: 0xff9300,
            finish: "satin".into(),
            studio: "dark".into(),
            layer_lines: false,
        }
    }
}

/// Parsed command line for the batch commands.
pub struct Batch {
    pub photo: PhotoArgs,
    pub file: PathBuf,
    pub out: Option<PathBuf>,
    pub params: Vec<params::Param>,
    pub settings: slicer::Settings,
    pub target: Option<export::Slicer>,
    /// The print options of export and slice.
    pub print: optimize::headless::Options,
    /// The data of the model (see `model_place`).
    pub def: definition::Definition,
}

/// The place of the data of the model `file` for a command: the entry of
/// `file` in the project `project` (option `-p`), else its temporary
/// project, else the project in its folder that lists it.
pub fn model_place(file: &Path, project: Option<&Path>) -> Result<Option<definition::DefPlace>> {
    match project {
        Some(p) => cgeocad_store::temp_projects::place_in(p, file)
            .with_context(|| format!("{} does not list {}", p.display(), file.display()))
            .map(Some),
        None => Ok(cgeocad_store::temp_projects::find(file)),
    }
}

pub fn parse_batch(args: &[String]) -> Result<Batch> {
    let mut file = None;
    let mut out = None;
    let mut defs = Vec::new();
    let mut set = None;
    let mut set_file = None;
    let mut settings = slicer::Settings::default();
    let mut photo = PhotoArgs::default();
    let mut target = None;
    let mut print = optimize::headless::Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .cloned()
                .with_context(|| format!("{name} needs a value"))
        };
        if print.parse_flag(a, || val(a))? {
            continue;
        }
        match a.as_str() {
            "-o" => out = Some(PathBuf::from(val("-o")?)),
            "-D" => defs.push(val("-D")?),
            "-P" => set = Some(val("-P")?),
            "-p" => set_file = Some(PathBuf::from(val("-p")?)),
            "--for" => {
                let v = val(a)?;
                target = Some(
                    export::Slicer::from_name(&v)
                        .with_context(|| format!("--for must be prusa or orca, got {v}"))?,
                );
            }
            "--layer-height" => settings.layer_height = val(a)?.parse()?,
            "--first-layer" => settings.first_layer = val(a)?.parse()?,
            "--line-width" => settings.line_width = val(a)?.parse()?,
            "--infill" => settings.infill = val(a)?.parse::<f32>()? / 100.0,
            "--walls" => settings.walls = val(a)?.parse()?,
            "--solid-layers" => settings.solid_layers = val(a)?.parse()?,
            "--speed" => settings.speed = val(a)?.parse()?,
            "--size" => {
                let v = val(a)?;
                let (w, h) = v.split_once('x').context("--size needs WxH")?;
                photo.size = (w.parse()?, h.parse()?);
            }
            "--samples" => photo.samples = val(a)?.parse()?,
            "--color" => photo.color = u32::from_str_radix(val(a)?.trim_start_matches('#'), 16)?,
            "--finish" => photo.finish = val(a)?,
            "--studio" => photo.studio = val(a)?,
            "--layer-lines" => photo.layer_lines = true,
            s if s.starts_with('-') => bail!("unknown option {s}"),
            s => file = Some(PathBuf::from(s)),
        }
    }
    let file = file.context("missing FILE.scad")?;
    let src = std::fs::read_to_string(&file)
        .with_context(|| format!("cannot read {}", file.display()))?;
    let mut params = params::parse(&src);
    let place = model_place(&file, set_file.as_deref())?;
    let shown = place.as_ref().map(|p| p.label()).unwrap_or_default();
    let mut def = definition::Definition::default();
    match place.as_ref().map(definition::load).transpose() {
        Ok(d) => {
            def = d.unwrap_or_default();
            for w in def.warnings.iter().chain(&def.apply_parts(&mut params)) {
                eprintln!("warning: {shown}: {w}");
            }
            cgeocad_session::plugin_report::prepare_model(&file, &def);
        }
        Err(e) => eprintln!("warning: {e:#}"),
    }
    if let Some(name) = &set {
        let set = def
            .set(name)
            .with_context(|| format!("no parameter set '{name}' for {}", file.display()))?;
        for k in cgeocad_params::presets::apply_set(set, &mut params) {
            eprintln!("warning: set '{name}': skipped '{k}'");
        }
    }
    for d in &defs {
        params::apply_define(&mut params, d)?;
    }
    Ok(Batch {
        photo,
        file,
        out,
        params,
        settings,
        target,
        print,
        def,
    })
}

pub fn build(b: &Batch) -> Result<mesh::Mesh> {
    let cancel = Arc::new(AtomicBool::new(false));
    let out = openscad::render(
        &openscad::Config::load(),
        &b.file,
        &params::defines(&b.params),
        &cancel,
    )?;
    built_line(&out.mesh, out.elapsed);
    Ok(out.mesh)
}

/// The first line on stderr after the build.
pub fn built_line(mesh: &mesh::Mesh, elapsed: std::time::Duration) {
    let s = optimize::bounds_or_zero(mesh).size();
    eprintln!(
        "built {} triangles, {:.2} x {:.2} x {:.2} mm in {:.2} s",
        mesh.triangles.len(),
        s.x,
        s.y,
        s.z,
        elapsed.as_secs_f32()
    );
}

/// Builds the model and finds its printable parts.
pub fn build_parts(b: &Batch) -> Result<optimize::headless::Built> {
    let cancel = Arc::new(AtomicBool::new(false));
    let built = optimize::headless::inputs(&openscad::Config::load(), &b.file, &b.params, &cancel)?;
    built_line(&built.mesh, built.elapsed);
    Ok(built)
}

/// Builds the model, runs the print preparation with the print options and
/// prints the report on stderr.
pub fn prepare(b: &Batch) -> Result<(optimize::headless::Built, optimize::headless::Prepared)> {
    let built = build_parts(b)?;
    let cancel = Arc::new(AtomicBool::new(false));
    let layers = optimize::Layers {
        first: b.settings.first_layer,
        height: b.settings.layer_height,
        line_width: b.settings.line_width,
    };
    let p = optimize::headless::optimize(
        &settings::AppSettings::load(),
        &b.file,
        &built,
        &b.print,
        layers,
        &cancel,
    )?;
    eprint!("{}", optimize::headless::report(&built, &p));
    Ok((built, p))
}

/// Fails when no print part is on the plate.
pub fn need_plate(o: &optimize::pipeline::Outcome) -> Result<()> {
    if o.instances.is_empty() {
        bail!("Nothing to print: no print part is on the plate. See the report above.");
    }
    Ok(())
}

/// The part `name` of the model, in its model position.
pub fn model_part(b: &Batch, name: &str) -> Result<mesh::Mesh> {
    let built = build_parts(b)?;
    if let Some(p) = built.parts.iter().find(|p| p.name == name) {
        return Ok(p.mesh.as_ref().clone());
    }
    let names: Vec<&str> = built.parts.iter().map(|p| p.name.as_str()).collect();
    bail!(
        "The model has no part with the name '{name}'.\nThe parts: {}",
        names.join(", ")
    )
}
