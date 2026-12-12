// Release builds on Windows open no console window; the CLI commands attach
// to the console that started them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// No unsafe code. The only exception is the console of Windows
// (`attach_console`).
#![cfg_attr(not(windows), forbid(unsafe_code))]
#![cfg_attr(windows, deny(unsafe_code))]

mod app;
mod cli;
mod engine;
mod mcp;
mod services;
mod ui;

pub(crate) use cgeocad_geom::mesh;
pub(crate) use cgeocad_http::telemetry;
pub(crate) use cgeocad_params::params;
pub(crate) use cgeocad_store::{recent, thumbs};
pub(crate) use engine::model::{assembly, csg_split, marks, part_param};
pub(crate) use engine::{optimize, pathtrace, printer, render, slicer};
pub(crate) use mcp::{plugins as mcp_plugins, steps as mcp_steps};
pub(crate) use services::{
    definition, examples, export, openscad, parts, plugin_setup, presets, settings, update,
};

fn main() -> anyhow::Result<()> {
    let copy = cgeocad_store::rename::first_start(
        eframe::storage_dir(cgeocad_store::rename::OLD_NAME),
        eframe::storage_dir(cli::APP_ID),
    );
    if let cgeocad_store::rename::Copy::Failed(e) = copy {
        eprintln!(
            "The settings of version 0.8 were not copied: {e}. CgeoCAD starts with the defaults."
        );
    }
    telemetry::set_app_version(env!("CARGO_PKG_VERSION"));
    plugin_setup::register();
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(windows)]
    if args.first().is_some_and(|a| cli::needs_console(a)) {
        attach_console();
    }
    cli::run(&args)
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn attach_console() {
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: plain Win32 call without pointers; failure only means no console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
