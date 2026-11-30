// Release builds on Windows open no console window; the CLI commands attach
// to the console that started them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// No unsafe code. The only exception is the console of Windows
// (`attach_console`).
#![cfg_attr(not(windows), forbid(unsafe_code))]
#![cfg_attr(windows, deny(unsafe_code))]

mod app;
mod assembly;
mod cli_gpu;
mod cli_marks;
mod cli_plugin_store;
mod cli_plugins;
mod cli_project;
mod csg_split;
mod examples;
mod export;
mod marks;
mod mcp;
mod mcp_plugins;
mod mcp_steps;
mod optimize;
mod part_param;
mod pathtrace;
mod plugin_preview;
mod plugin_setup;
mod printer;
mod render;
mod settings;
mod slicer;
mod ui;
mod update;

use cgeocad_geom::mesh;
use cgeocad_http::telemetry;
use cgeocad_params::params;
use cgeocad_store::{recent, thumbs};

/// The model definition: the format (`cgeocad_params`) and its file
/// (`cgeocad_store`).
mod definition {
    pub use cgeocad_params::definition::*;
    pub use cgeocad_store::definition::*;
}

/// Runs of the OpenSCAD program (`cgeocad_openscad`) and the settings folder.
mod openscad {
    pub use cgeocad_openscad::*;
    pub use cgeocad_store::config_dir;
}

/// Multicolor models: the part list (`cgeocad_params`), the parts and their
/// face colors (`cgeocad_export`) and the build of each part
/// (`cgeocad_openscad`).
mod parts {
    pub use cgeocad_export::parts::{Part, face_colors};
    pub use cgeocad_openscad::parts::render;
    pub use cgeocad_params::multicolor::*;
}

/// Parameter sets: apply a set (`cgeocad_params`), and the files
/// (`cgeocad_store`).
mod presets {
    pub use cgeocad_params::presets::*;
    pub use cgeocad_store::presets::*;
}

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const USAGE: &str =
    "CgeoCAD: view OpenSCAD models, edit Customizer parameters, export and preview slices.

Usage:
  cgeocad [--optimize|--render] [FILE.scad | FILE.cgeocad [--scene ID]]
                                               Open the window on a model or a project
                                               (start in the Optimize or Render tab;
                                               --slice and --photo also work). A model
                                               opens into its unsaved project
  cgeocad mcp                              Serve MCP on stdin and stdout, for Claude Desktop and
                                               other MCP clients. Controls the open window.
  cgeocad params FILE.scad                 List the Customizer parameters
  cgeocad sets FILE.scad [-p PROJECT]      List the parameter sets of the model
  cgeocad export FILE.scad -o OUT [-P SET] [-D name=value]... [PRINT OPTIONS] [--for prusa|orca]
                                               Build and write OUT (.stl, .3mf or .step).
                                               STL and 3MF get the print plate, STEP gets
                                               the model as built.
                                               --for writes a multicolor 3MF for that slicer.
  cgeocad slice FILE.scad [-P SET] [-D name=value]... [PRINT OPTIONS]
                    [--layer-height MM] [--first-layer MM] [--infill PCT] [--walls N]
                    [--line-width MM] [--solid-layers N] [--speed MM/S]
                                               Slice the plate and print estimates
  cgeocad photo FILE.scad -o OUT.png [-P SET] [-D name=value]... [--size WxH] [--samples N]
                    [--color RRGGBB] [--finish matte|satin|gloss] [--studio dark|light] [--layer-lines]
                                               Photo render (path traced) from the iso view
  cgeocad parts-list FILE.scad [-P SET] [-D name=value]... [--csv] [--mode net|buy]
                                               The parts list from the marks of the CgeoCAD
                                               library: the amounts in the groups buy, cut,
                                               print and own. Markdown, or CSV with --csv.
                                               --mode adds the prices of the price books:
                                               net (amount times unit price) or buy (whole
                                               packs), with the total
  cgeocad checks FILE.scad [-P SET] [-D name=value]...
                                               The checks of the model. The exit code is 1
                                               when a check is a warning
  cgeocad project --help                   Projects (.cgeocad): new, add, check, and
                                               parts-list, checks and export of a project
  cgeocad plugin list [FILE.scad]          List the builtin and installed plugins, and the
                                               versions that the model uses
  cgeocad plugin install PACKAGE|ID --index FILE|DIR [--key FILE]
                                               Install a plugin from a local index or folder.
                                               It checks the SHA-256 and the signature
  cgeocad plugin update [ID] FILE.scad [--back]
                                               Use the newest version that CgeoCAD has for this
                                               model only, or go back one version
  cgeocad plugin remove ID [VERSION]       Remove an installed plugin
  cgeocad plugin dev FOLDER [FILE.scad] [--wasm FILE]
                                               Load a plugin from a folder, tell the changed
                                               files and run its analysis on the model
  cgeocad run PLUGIN ACTION FILE.scad [--input JSON] [--json]
                                               Run an action of a plugin that the model
                                               includes and write its JSON answer
  cgeocad documents FILE.scad -o DIR       Write the documents of the included plugins
                                               (cut lists, sheet plans, panel drawings,
                                               shopping list) to DIR
  cgeocad gpu-test [-o OUT.png]            Draw a test scene without a window, check the picture
                                               and name the graphics adapter. Exit code 3:
                                               not tested (no adapter)

Parameter sets:
  -P SET      Apply a saved parameter set before the -D values
  -p PROJECT  Read the data of the model (sets, units, plugins) from the project file
              PROJECT.cgeocad. Default: the unsaved project of the model, else the
              project in the folder of the model that lists it

Print options (export and slice):
  CgeoCAD starts from the Optimize values that the app stored for the model, else
  from the defaults (all parts, Auto orientation, all fixes off). The options change them.
  --part NAME|all      Only this print part, or all print parts
  --bed WxDxH          Print area in mm (default: the stored value, else Settings > Plugins > Printer)
  --orient model|auto  Orientation of all parts: the model rotation, or the best face
  --chamfer[=MM]       Bed chamfer (0.4 mm by default; 0 turns it off)
  --teardrops          Teardrop holes
  --bridges[=sacrificial|stepped]
                       Bridge fixes, with the fix for a hole above a bridge
  --brim               Brim on small bed islands
  --ears               Mouse ears on the sharp bed corners of large parts
  --holes[=MM]         Hole size: vertical round holes get their diameter plus MM
                       (0.2 mm by default)
  --no-fixes           All stored fixes off. The fix options above still turn a fix on.
  --as-built           The model as built, without the print preparation (as before 0.7)

Environment:
  OPENSCAD       OpenSCAD binary (overrides the saved setting; default: openscad)
  OPENSCAD_ARGS  Extra OpenSCAD arguments (overrides the saved setting)

Settings are saved in $XDG_CONFIG_HOME/cgeocad/config (Settings window in the app).
CgeoCAD needs an OpenSCAD development snapshot with the Manifold backend, and adds
--backend=manifold. Get one at https://openscad.org/downloads.html#snapshots
";

/// The app id of the window and the name of its data folder.
const APP_ID: &str = "cgeocad";

fn main() -> Result<()> {
    // Before all else: the first start copies the settings of 0.8 (old name).
    let copy = cgeocad_store::rename::first_start(
        eframe::storage_dir(cgeocad_store::rename::OLD_NAME),
        eframe::storage_dir(APP_ID),
    );
    if let cgeocad_store::rename::Copy::Failed(e) = copy {
        eprintln!("The settings of version 0.8 were not copied: {e}. CgeoCAD starts with the defaults.");
    }
    telemetry::set_app_version(env!("CARGO_PKG_VERSION"));
    plugin_setup::register();
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if args.first().is_some_and(|a| {
        a.starts_with('-') && start_tab(a).is_none()
            || matches!(
                a.as_str(),
                "params"
                    | "sets"
                    | "export"
                    | "slice"
                    | "photo"
                    | "parts-list"
                    | "checks"
                    | "run"
                    | "documents"
                    | "plugin"
                    | "gpu-test"
            )
    }) {
        attach_console();
    }
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("-V" | "--version") => {
            println!("cgeocad {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        // Projects: `project`, and `parts-list`, `checks`, `export` of a `.cgeocad` file.
        Some(_) if cli_project::wants(&args) => cli_project::run(&args),
        // `params` does not run OpenSCAD, so it needs no check.
        Some("params") => cmd_params(&args[1..]),
        Some("sets") => cmd_sets(&args[1..]),
        Some("plugin-preview") => plugin_preview::run(&args[1..]),
        Some("plugin") => cli_plugins::cmd_plugin(&args[1..]),
        Some("gpu-test") => cli_gpu::cmd_gpu_test(&args[1..]),
        Some(
            cmd @ ("mcp" | "export" | "slice" | "photo" | "parts-list" | "checks" | "run"
            | "documents"),
        ) => {
            // These stop when OpenSCAD has no Manifold. The window shows a
            // notice instead.
            openscad::check(&openscad::Config::load())?;
            match cmd {
                "mcp" => mcp::run(),
                "export" => cmd_export(&args[1..]),
                "slice" => cmd_slice(&args[1..]),
                "parts-list" => cli_marks::cmd_parts_list(&args[1..]),
                "checks" => cli_marks::cmd_checks(&args[1..]),
                "run" => cli_plugins::cmd_run(&args[1..]),
                "documents" => cli_plugins::cmd_documents(&args[1..]),
                _ => cmd_photo(&args[1..]),
            }
        }
        Some(a) if start_tab(a).is_some() => {
            let (file, scene) = window_args(&args[1..])?;
            gui(file, scene, start_tab(a).unwrap_or("model"))
        }
        Some(a) if a.starts_with('-') && a != "--scene" => {
            bail!("unknown option {a}\n\n{USAGE}")
        }
        _ => {
            let (file, scene) = window_args(&args)?;
            gui(file, scene, "model")
        }
    }
}

/// The arguments of the window: `[FILE [--scene ID]]`. A second file is
/// not used. `--scene` needs a project file.
fn window_args(rest: &[String]) -> Result<(Option<PathBuf>, Option<String>)> {
    let (mut file, mut scene) = (None, None);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--scene" => scene = Some(it.next().context("--scene needs a scene id")?.clone()),
            o if o.starts_with('-') => bail!("unknown option {o}\n\n{USAGE}"),
            f if file.is_none() => file = Some(PathBuf::from(f)),
            _ => {}
        }
    }
    let project = |f: &PathBuf| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("cgeocad"));
    if scene.is_some() && !file.as_ref().is_some_and(project) {
        bail!("--scene needs a project file (.cgeocad)");
    }
    Ok((file, scene))
}

/// The tab of a start flag. `--slice` and `--photo` are the names before 0.7.
fn start_tab(flag: &str) -> Option<&'static str> {
    match flag {
        "--optimize" | "--slice" => Some("optimize"),
        "--render" | "--photo" => Some("render"),
        _ => None,
    }
}

fn gui(file: Option<PathBuf>, scene: Option<String>, mode: &str) -> Result<()> {
    let mode = mode.to_string();
    telemetry::install_panic_hook();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            // Less than half of a 1920 pixel screen, so that the window manager
            // can tile the window to the left or the right half (Super+Left).
            // The two side panels and the tab strip need 608 points.
            .with_min_inner_size([900.0, 600.0])
            .with_app_id(APP_ID)
            .with_icon(window_icon())
            .with_title("CgeoCAD"),
        // Window position and size, panel widths: ~/.local/share/cgeocad.
        persist_window: true,
        multisampling: 4,
        // The 3D view has its own depth, stencil and samples (render.rs).
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: render::wgpu_options(),
        ..Default::default()
    };
    // A computer without Vulkan, Metal or DirectX 12.
    if !render::has_adapter() {
        no_gpu();
        bail!("no graphics adapter with Vulkan, Metal or DirectX 12");
    }
    eframe::run_native(
        "CgeoCAD",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, file, &mode, scene)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

/// Tells the user that the computer has no graphics driver that CgeoCAD can
/// use: on the terminal and in a message window.
fn no_gpu() {
    eprintln!("{}", render::NO_GPU);
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("CgeoCAD")
        .set_description(render::NO_GPU)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// The app icon (packaging/cgeocad.svg at 256 px) for the title bar and the task bar.
fn window_icon() -> eframe::egui::IconData {
    let decode = || -> Option<eframe::egui::IconData> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(include_bytes!("../assets/icon.png")));
        dec.set_transformations(png::Transformations::EXPAND);
        let mut reader = dec.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).ok()?;
        if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
            return None;
        }
        buf.truncate(info.buffer_size());
        Some(eframe::egui::IconData {
            rgba: buf,
            width: info.width,
            height: info.height,
        })
    };
    decode().unwrap_or_default()
}

struct PhotoArgs {
    size: (usize, usize),
    samples: u32,
    color: u32,
    finish: String,
    studio: String,
    layer_lines: bool,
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
struct Batch {
    photo: PhotoArgs,
    file: PathBuf,
    out: Option<PathBuf>,
    params: Vec<params::Param>,
    settings: slicer::Settings,
    target: Option<export::Slicer>,
    /// The print options of export and slice.
    print: optimize::headless::Options,
    /// The data of the model (see `model_place`).
    def: definition::Definition,
}

/// The place of the data of the model `file` for a command: the entry of
/// `file` in the project `project` (option `-p`), else its temporary
/// project, else the project in its folder that lists it. `None`: the
/// model has no data.
fn model_place(file: &Path, project: Option<&Path>) -> Result<Option<definition::DefPlace>> {
    match project {
        Some(p) => cgeocad_store::temp_projects::place_in(p, file)
            .with_context(|| format!("{} does not list {}", p.display(), file.display()))
            .map(Some),
        None => Ok(cgeocad_store::temp_projects::find(file)),
    }
}

fn parse_batch(args: &[String]) -> Result<Batch> {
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
            // The unit values and settings of the data go to each run, and
            // the SCAD folders of its plugins to the library path.
            cgeocad_session::plugin_report::apply_model_libraries(&def);
            let def = cgeocad_session::plugin_report::settings_of(&def);
            cgeocad_session::report::register_values(&file, &def);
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

fn build(b: &Batch) -> Result<mesh::Mesh> {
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

/// The first line on stderr after the build. `scripts/test-models.sh`
/// reads the triangle count from it.
fn built_line(mesh: &mesh::Mesh, elapsed: std::time::Duration) {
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

/// Builds the model and finds its printable parts (see
/// `optimize::headless::inputs`).
fn build_parts(b: &Batch) -> Result<optimize::headless::Built> {
    let cancel = Arc::new(AtomicBool::new(false));
    let built = optimize::headless::inputs(&openscad::Config::load(), &b.file, &b.params, &cancel)?;
    built_line(&built.mesh, built.elapsed);
    Ok(built)
}

/// Builds the model, runs the print preparation with the print options and
/// prints the report on stderr.
fn prepare(b: &Batch) -> Result<(optimize::headless::Built, optimize::headless::Prepared)> {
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
fn need_plate(o: &optimize::pipeline::Outcome) -> Result<()> {
    if o.instances.is_empty() {
        bail!("Nothing to print: no print part is on the plate. See the report above.");
    }
    Ok(())
}

/// `cgeocad sets FILE.scad [-p PROJECT]`: the sets of the data of the
/// model (see `model_place`).
fn cmd_sets(args: &[String]) -> Result<()> {
    let mut file = None;
    let mut project = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-p" => project = Some(PathBuf::from(it.next().context("-p needs a value")?)),
            s if s.starts_with('-') => bail!("unknown option {s}"),
            s => file = Some(PathBuf::from(s)),
        }
    }
    let file = file.context("missing FILE.scad")?;
    let Some(place) = model_place(&file, project.as_deref())? else {
        return Ok(());
    };
    let def = definition::load(&place)?;
    for w in &def.warnings {
        eprintln!("warning: {}: {w}", place.label());
    }
    for s in &def.sets {
        match &s.description {
            Some(d) => println!("{}  // {d}", s.name),
            None => println!("{}", s.name),
        }
    }
    Ok(())
}

fn cmd_params(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    let mut group = String::new();
    for p in &b.params {
        if p.group != group {
            group = p.group.clone();
            println!("[{group}]");
        }
        let widget = match &p.widget {
            params::Widget::Plain => String::new(),
            params::Widget::Slider { min, max, step } => match step {
                Some(s) => format!("  [{min}:{s}:{max}]"),
                None => format!("  [{min}:{max}]"),
            },
            params::Widget::Dropdown(o) => {
                format!(
                    "  [{}]",
                    o.iter()
                        .map(|(v, l)| format!("{}:{l}", v.to_scad()))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }
            params::Widget::TextMax(n) => format!("  [max {n}]"),
        };
        let desc = if p.description.is_empty() {
            String::new()
        } else {
            format!("  // {}", p.description)
        };
        println!("  {} = {}{widget}{desc}", p.name, p.value.to_scad());
    }
    Ok(())
}

fn cmd_export(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    cli_plugins::check_unit_values(&b.file, &b.params, &b.def);
    let out = b.out.clone().context("missing -o OUT")?;
    let fmt = export::Format::from_path(&out).context("OUT must end in .stl, .3mf or .step")?;
    let title = b
        .file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let meta = export::Meta {
        title,
        params: b
            .params
            .iter()
            .map(|p| (p.name.clone(), p.value.to_scad()))
            .collect(),
    };
    let opts = &b.print;
    if let Some(target) = b.target {
        if opts.changes_print() || opts.part.is_some() || opts.as_built {
            eprintln!(
                "warning: --for writes all parts of the model as built. The print options do nothing."
            );
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let parts = parts::render(&openscad::Config::load(), &b.file, &b.params, &cancel)?;
        export::write_parts(&out, &parts, &meta, target)?;
        for (i, p) in parts.iter().enumerate() {
            eprintln!(
                "filament {}: {} ({} triangles)",
                i + 1,
                p.name,
                p.mesh.triangles.len()
            );
        }
        eprintln!("wrote {}", out.display());
        return Ok(());
    }
    if fmt == export::Format::Step || opts.as_built {
        // The model as built, or one part of it in its model position.
        if opts.changes_print() {
            let why = if opts.as_built {
                "--as-built writes the model as built"
            } else {
                "STEP gets the model as built"
            };
            eprintln!("warning: {why}. The print options do nothing.");
        }
        let mesh = match opts.only() {
            None => build(&b)?,
            Some(name) => model_part(&b, name)?,
        };
        export::write(&out, &mesh, &meta)?;
        eprintln!("wrote {}", out.display());
        return Ok(());
    }
    let (_, p) = prepare(&b)?;
    let o = &p.outcome;
    need_plate(o)?;
    match fmt {
        export::Format::ThreeMf => {
            let bytes = optimize::headless::plate_3mf(o, &meta)?;
            std::fs::write(&out, bytes)
                .with_context(|| format!("cannot write {}", out.display()))?;
        }
        _ => export::write(&out, &o.plate_mesh(), &meta)?,
    }
    eprintln!("wrote {}", out.display());
    if let Some(note) = o.too_large_note() {
        eprintln!("warning: {note}");
    }
    Ok(())
}

/// The part `name` of the model, in its model position. For STEP and
/// `--as-built` with `--part`.
fn model_part(b: &Batch, name: &str) -> Result<mesh::Mesh> {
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

/// Prints the slice estimate: the layers, the path, the filament and the
/// print time.
fn print_stats(st: &slicer::Stats) {
    println!("layers      {}", st.layers);
    println!("path        {:.1} m", st.path_mm / 1000.0);
    println!("filament    {:.2} m, {:.1} g", st.filament_m, st.grams);
    println!("print time  {:.0} min (rough)", st.seconds / 60.0);
}

fn cmd_slice(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    cli_plugins::check_unit_values(&b.file, &b.params, &b.def);
    if b.print.as_built {
        if b.print.changes_print() || b.print.part.is_some() {
            eprintln!(
                "warning: --as-built slices the model as built. The print options do nothing."
            );
        }
        let mesh = build(&b)?;
        let t = std::time::Instant::now();
        let r = slicer::slice(&mesh, &b.settings);
        print_stats(&r.stats);
        println!("sliced in   {} ms", t.elapsed().as_millis());
        return Ok(());
    }
    let (_, p) = prepare(&b)?;
    let o = &p.outcome;
    need_plate(o)?;
    let t = std::time::Instant::now();
    let st = slicer::slice(&o.plate_mesh(), &b.settings).stats;
    print_stats(&st);
    println!("sliced in   {} ms", t.elapsed().as_millis());
    Ok(())
}

fn cmd_photo(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    let out = b.out.clone().context("missing -o OUT.png")?;
    let mesh = std::sync::Arc::new(build(&b)?);
    let p = &b.photo;
    let look = pathtrace::Look {
        color: pathtrace::srgb(p.color),
        roughness: pathtrace::finish_roughness(&p.finish),
        layer_lines: if p.layer_lines {
            b.settings.layer_height
        } else {
            0.0
        },
        studio: if p.studio == "light" {
            pathtrace::Studio::Light
        } else {
            pathtrace::Studio::Dark
        },
        exposure: 1.0,
    };
    let cam = pathtrace::iso_camera(&mesh, p.size.0 as f32 / p.size.1 as f32);
    let t = std::time::Instant::now();
    // The CPU renders, as in 0.8. CGEOCAD_RENDER=gpu uses a GPU without a
    // window (CGEOCAD_GPU_ADAPTER selects it).
    let queue = (std::env::var("CGEOCAD_RENDER").as_deref() == Ok("gpu"))
        .then(render::Gpu::headless)
        .and_then(|g| g.map_err(|e| eprintln!("gpu render: off, {e}")).ok())
        .and_then(|g| pathtrace::gpu::Queue::new(std::sync::Arc::new(g)).ok());
    let job = pathtrace::Job::start_with(
        queue.as_ref(),
        mesh,
        cam,
        look,
        p.size.0,
        p.size.1,
        p.samples,
    );
    eprintln!("render on the {:?}", job.backend());
    loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let f = job.frame.lock().unwrap();
        if f.samples >= p.samples {
            pathtrace::save_png(&out, &f)?;
            break;
        }
    }
    eprintln!(
        "{} samples in {:.1} s, wrote {}",
        p.samples,
        t.elapsed().as_secs_f32(),
        out.display()
    );
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn attach_console() {
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: plain Win32 call without pointers; failure only means no console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../suite/inline/src/main/icon_tests.rs"]
mod icon_tests;
