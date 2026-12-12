//! Command-line argument parsing, headless subcommands, and window launch.

pub mod batch;
pub mod commands;
pub mod gpu;
pub mod marks;
pub mod plugin_preview;
pub mod plugin_store;
pub mod plugins;
pub mod project;

use crate::{app, openscad, render, telemetry};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

/// The app id of the window and the name of its data folder.
pub const APP_ID: &str = "cgeocad";

pub const USAGE: &str =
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

/// True when the first CLI argument runs a terminal command rather than opening a window.
#[cfg(windows)]
pub fn needs_console(first: &str) -> bool {
    first.starts_with('-') && start_tab(first).is_none()
        || matches!(
            first,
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
}

/// Dispatches CLI arguments to subcommands, the MCP server, or the GUI window.
pub fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("-h" | "--help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("-V" | "--version") => {
            println!("cgeocad {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(_) if project::wants(args) => project::run(args),
        Some("params") => commands::cmd_params(&args[1..]),
        Some("sets") => commands::cmd_sets(&args[1..]),
        Some("plugin-preview") => plugin_preview::run(&args[1..]),
        Some("plugin") => plugins::cmd_plugin(&args[1..]),
        Some("gpu-test") => gpu::cmd_gpu_test(&args[1..]),
        Some(
            cmd @ ("mcp" | "export" | "slice" | "photo" | "parts-list" | "checks" | "run"
            | "documents"),
        ) => {
            openscad::check(&openscad::Config::load())?;
            match cmd {
                "mcp" => crate::mcp::run(),
                "export" => commands::cmd_export(&args[1..]),
                "slice" => commands::cmd_slice(&args[1..]),
                "parts-list" => marks::cmd_parts_list(&args[1..]),
                "checks" => marks::cmd_checks(&args[1..]),
                "run" => plugins::cmd_run(&args[1..]),
                "documents" => plugins::cmd_documents(&args[1..]),
                _ => commands::cmd_photo(&args[1..]),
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
            let (file, scene) = window_args(args)?;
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
    let is_project = |f: &PathBuf| {
        f.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cgeocad"))
    };
    if scene.is_some() && !file.as_ref().is_some_and(is_project) {
        bail!("--scene needs a project file (.cgeocad)");
    }
    Ok((file, scene))
}

/// The tab of a start flag. `--slice` and `--photo` are the names before 0.7.
pub fn start_tab(flag: &str) -> Option<&'static str> {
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
            .with_min_inner_size([900.0, 600.0])
            .with_app_id(APP_ID)
            .with_icon(window_icon())
            .with_title("CgeoCAD"),
        persist_window: true,
        multisampling: 4,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: render::wgpu_options(),
        ..Default::default()
    };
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

fn no_gpu() {
    eprintln!("{}", render::NO_GPU);
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("CgeoCAD")
        .set_description(render::NO_GPU)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// The app icon (`packaging/cgeocad.svg` at 256 px) for the title bar and the task bar.
fn window_icon() -> eframe::egui::IconData {
    let decode = || -> Option<eframe::egui::IconData> {
        let bytes = include_bytes!("../../assets/icon.png");
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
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

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/main/icon_tests.rs"]
mod icon_tests;
