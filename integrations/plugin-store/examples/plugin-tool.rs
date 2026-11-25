//! A small tool for the build scripts of the plugins.
//!
//! ```text
//! plugin-tool pack <plugin folder> <module.wasm | -> <out folder>
//!     Writes <out folder>/<id>-<version>.cgeocad-plugin and prints its path, size and SHA-256.
//! plugin-tool index <package folder>
//!     Writes <package folder>/index-1.json from the packages and their .minisig files.
//! plugin-tool check <package file>
//!     Reads a package and runs the content checks of the store, also the SCAD check.
//! ```
//!
//! `scripts/build-plugins.sh` and `scripts/make-plugin-index.sh` run it.

use cgeocad_plugin_sdk::hash::sha256_hex;
use cgeocad_plugin_store::dev::pack_folder;
use cgeocad_plugin_store::index::INDEX_FILE;
use cgeocad_plugin_store::local::index_from_folder;
use cgeocad_plugin_store::store::check_contents;
use cgeocad_plugin_store::{StoreError, read_package};
use std::path::Path;
use std::process::ExitCode;

fn run(args: &[String]) -> Result<(), StoreError> {
    let usage = || {
        StoreError::new(
            "usage",
            "plugin-tool pack DIR WASM|- OUT | index DIR | check FILE",
        )
    };
    match args {
        [cmd, dir, wasm, out] if cmd == "pack" => {
            let wasm = (wasm != "-").then(|| Path::new(wasm.as_str()));
            let (package, bytes) = pack_folder(Path::new(dir), wasm)?;
            std::fs::create_dir_all(out).map_err(|e| StoreError::new("io", e.to_string()))?;
            let path = Path::new(out).join(package.file_name());
            std::fs::write(&path, &bytes).map_err(|e| StoreError::new("io", e.to_string()))?;
            println!("{} {} {}", path.display(), bytes.len(), sha256_hex(&bytes));
            Ok(())
        }
        [cmd, dir] if cmd == "index" => {
            let index = index_from_folder(Path::new(dir))?;
            let path = Path::new(dir).join(INDEX_FILE);
            std::fs::write(&path, index.to_text())
                .map_err(|e| StoreError::new("io", e.to_string()))?;
            let unsigned = index
                .plugins
                .iter()
                .flat_map(|p| &p.versions)
                .filter(|v| v.signature.is_empty())
                .count();
            println!(
                "{} ({} plugins, {unsigned} unsigned versions)",
                path.display(),
                index.plugins.len()
            );
            Ok(())
        }
        [cmd, file] if cmd == "check" => {
            let bytes = std::fs::read(file).map_err(|e| StoreError::new("io", e.to_string()))?;
            let package = read_package(&bytes)?;
            check_contents(&package)?;
            println!(
                "{file}: {} {} ok",
                package.manifest.id, package.manifest.version
            );
            Ok(())
        }
        _ => Err(usage()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("plugin-tool: {e}");
            ExitCode::FAILURE
        }
    }
}
