//! The store commands of `cgeocad plugin`:
//!
//! - `list [FILE.scad]`: the builtin and installed plugins, and the versions that a model uses.
//! - `install PACKAGE|ID --index FILE|DIR [--key FILE]`: from a local index or folder only.
//! - `update ID|--all FILE.scad [--back]`: the newest version that CgeoCAD has, for this model only.
//! - `remove ID [VERSION]`.
//! - `dev FOLDER [FILE.scad] [--wasm FILE]`: a plugin from a folder.
//!
//! An install never includes a plugin in a model: `update` changes only the version of a plugin that the
//! `.yml` of the model includes already.

use anyhow::{Context, Result, bail};
use cgeocad_plugin_host::{Package, register_package_source};
use cgeocad_plugin_sdk::hash::{hex, sha256};
use cgeocad_plugin_store::cli::{self, Source};
use cgeocad_plugin_store::dev::DevPlugin;
use cgeocad_plugin_store::index::INDEX_FILE;
use cgeocad_plugin_store::local::{FolderFetch, index_from_folder};
use cgeocad_plugin_store::{Expect, Index, PublicKey, Store};
use cgeocad_scene::{Version, VersionReq};
use cgeocad_session::plugin_store::{self as ps, Origin};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Takes `--name VALUE` out of `args`.
fn take(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let Some(i) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    if i + 1 >= args.len() {
        bail!("{name} needs a value");
    }
    let v = args.remove(i + 1);
    args.remove(i);
    Ok(Some(v))
}

fn store() -> Result<Store> {
    ps::store().context("this system has no data folder for plugins")
}

/// The plugins of a model `.yml`: id and version.
fn model_plugins(scad: &Path) -> Result<Vec<(String, String)>> {
    let yml = cgeocad_params::definition::path_for(scad);
    let text = std::fs::read_to_string(&yml).unwrap_or_default();
    Ok(cgeocad_params::definition::parse(&text, false)
        .with_context(|| format!("{} does not read", yml.display()))?
        .plugins)
}

/// `cgeocad plugin list [FILE.scad]`.
pub fn list(args: &[String]) -> Result<()> {
    let store = store()?;
    let mut ids: Vec<String> = cgeocad_plugin_host::BUILTINS
        .iter()
        .map(|b| b.id.to_string())
        .collect();
    for id in store.ids() {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    for id in &ids {
        let versions: Vec<String> = ps::available(id)
            .iter()
            .map(|a| match a.origin {
                Origin::Builtin => format!("{} (builtin)", a.version),
                Origin::Installed { .. } => format!("{} (installed)", a.version),
            })
            .collect();
        let name = ps::available(id)
            .last()
            .and_then(|a| ps::package_of(id, &a.version.to_string()))
            .map(|p| p.manifest.name.clone())
            .unwrap_or_default();
        println!("{id} ({name}): {}", versions.join(", "));
    }
    println!("Installed plugins: {}", store.root().display());
    if let Some(file) = args.first() {
        let file = PathBuf::from(file);
        let plugins = model_plugins(&file)?;
        if plugins.is_empty() {
            println!("{} includes no plugin.", file.display());
        }
        for (id, v) in plugins {
            let from = match ps::available(&id)
                .into_iter()
                .find(|a| a.version.to_string() == v)
            {
                Some(a) => match a.origin {
                    Origin::Builtin => "builtin".to_string(),
                    Origin::Installed { dir, .. } => format!("installed, {}", dir.display()),
                },
                None => "CgeoCAD does not have this version".to_string(),
            };
            println!("{} uses {id} {v} ({from})", file.display());
        }
    }
    Ok(())
}

/// The public key: `--key FILE`, else `<config>/plugin-key.pub`.
fn key(arg: Option<String>) -> Result<PublicKey> {
    let path = match arg {
        Some(p) => PathBuf::from(p),
        None => cgeocad_store::config_dir()
            .map(|c| c.join("plugin-key.pub"))
            .filter(|p| p.exists())
            .context("give the public key of the store with --key FILE (or put it in <config>/plugin-key.pub)")?,
    };
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    PublicKey::parse(&text).map_err(|e| anyhow::anyhow!("{e}"))
}

/// The index of `--index`: an index file, or a folder with `index-1.json` or with packages.
fn index(arg: &str) -> Result<(Index, PathBuf)> {
    let p = PathBuf::from(arg);
    if arg.contains("://") {
        bail!("this CgeoCAD installs only from a local index file or folder, not from a URL");
    }
    let (text, dir) = if p.is_dir() {
        let file = p.join(INDEX_FILE);
        if file.exists() {
            (std::fs::read_to_string(&file)?, p.clone())
        } else {
            let i = index_from_folder(&p).map_err(|e| anyhow::anyhow!("{e}"))?;
            return Ok((i, p));
        }
    } else {
        let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
        (
            std::fs::read_to_string(&p).with_context(|| format!("cannot read {arg}"))?,
            dir,
        )
    };
    Ok((
        Index::parse(&text).map_err(|e| anyhow::anyhow!("{e}"))?,
        dir,
    ))
}

/// `cgeocad plugin install PACKAGE|ID[@RANGE] --index FILE|DIR [--key FILE]`.
pub fn install(args: &[String]) -> Result<()> {
    let mut rest = args.to_vec();
    let index_arg = take(&mut rest, "--index")?.context("install needs --index FILE|DIR")?;
    let key = key(take(&mut rest, "--key")?)?;
    let Some(target) = rest.first() else {
        bail!("usage: cgeocad plugin install PACKAGE|ID --index FILE|DIR [--key FILE]");
    };
    let (index, dir) = index(&index_arg)?;
    let store = store()?;
    let installed = if Path::new(target).is_file() {
        let bytes = std::fs::read(target)?;
        let sha = hex(&sha256(&bytes));
        let (id, entry) = (index.plugins.iter())
            .find_map(|p| {
                p.versions
                    .iter()
                    .find(|v| v.sha256 == sha)
                    .map(|v| (p.id.clone(), v))
            })
            .with_context(|| format!("the index has no package with the SHA-256 of {target}"))?;
        store
            .install(
                &bytes,
                &Expect {
                    id: &id,
                    entry,
                    key: &key,
                },
            )
            .map_err(|e| anyhow::anyhow!("{e}"))?
    } else {
        let (id, range) = match target.split_once('@') {
            Some((i, r)) => (
                i,
                Some(r.parse::<VersionReq>().map_err(|e| anyhow::anyhow!(e))?),
            ),
            None => (target.as_str(), None),
        };
        let mut fetch = FolderFetch { dir };
        let mut source = Source {
            index: &index,
            index_url: INDEX_FILE,
            fetch: &mut fetch,
            key: &key,
        };
        cli::install(&store, &mut source, id, range.as_ref()).map_err(|e| anyhow::anyhow!("{e}"))?
    };
    println!(
        "Installed {} {} in {}",
        installed.id(),
        installed.version,
        installed.dir.display()
    );
    println!(
        "No model uses it yet. Use `cgeocad plugin update {} FILE.scad` for each model that must use it.",
        installed.id()
    );
    Ok(())
}

/// `cgeocad plugin update ID|--all FILE.scad [--back]`.
pub fn update(args: &[String]) -> Result<()> {
    let back = args.iter().any(|a| a == "--back");
    let rest: Vec<&String> = args.iter().filter(|a| *a != "--back").collect();
    let (ids, file): (Vec<String>, PathBuf) = match rest.as_slice() {
        [id, file] if id.as_str() != "--all" => (vec![id.to_string()], PathBuf::from(file)),
        [all, file] if all.as_str() == "--all" => {
            let f = PathBuf::from(file);
            (model_plugins(&f)?.into_iter().map(|(i, _)| i).collect(), f)
        }
        [file] => {
            let f = PathBuf::from(file);
            (model_plugins(&f)?.into_iter().map(|(i, _)| i).collect(), f)
        }
        _ => bail!("usage: cgeocad plugin update [ID] FILE.scad [--back]"),
    };
    let present = model_plugins(&file)?;
    for id in ids {
        let Some((_, now)) = present.iter().find(|(i, _)| *i == id) else {
            bail!(
                "{} does not include {id}. Include it in the window first",
                file.display()
            );
        };
        match ps::next_version(&id, now, back) {
            Some(v) => {
                let old = ps::set_model_version(&file, &id, &v)?;
                println!("{}: {id} {old} -> {v}", file.display());
            }
            None if back => println!(
                "{}: {id} {now}, CgeoCAD has no older version",
                file.display()
            ),
            None => println!(
                "{}: {id} {now} is the newest version that CgeoCAD has",
                file.display()
            ),
        }
    }
    Ok(())
}

/// `cgeocad plugin remove ID [VERSION]`.
pub fn remove(args: &[String]) -> Result<()> {
    let Some(id) = args.first() else {
        bail!("usage: cgeocad plugin remove ID [VERSION]");
    };
    let version = match args.get(1) {
        Some(v) => Some(v.parse::<Version>().map_err(|e| anyhow::anyhow!(e))?),
        None => None,
    };
    let removed =
        cli::remove(&store()?, id, version.as_ref()).map_err(|e| anyhow::anyhow!("{e}"))?;
    for v in removed {
        println!("Removed {id} {v}");
    }
    Ok(())
}

/// The folder of the state of `plugin dev` for one plugin folder.
fn dev_state_dir(folder: &Path) -> PathBuf {
    let abs = folder
        .canonicalize()
        .unwrap_or_else(|_| folder.to_path_buf());
    let key = hex(&sha256(abs.to_string_lossy().as_bytes()));
    cgeocad_store::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("plugin-dev")
        .join(&key[..16])
}

/// `cgeocad plugin dev FOLDER [FILE.scad] [--wasm FILE]`.
pub fn dev(args: &[String]) -> Result<()> {
    let mut rest = args.to_vec();
    let wasm = take(&mut rest, "--wasm")?.map(PathBuf::from);
    let Some(folder) = rest.first().map(PathBuf::from) else {
        bail!("usage: cgeocad plugin dev FOLDER [FILE.scad] [--wasm FILE]");
    };
    let dev = DevPlugin::open(&folder, wasm).map_err(|e| anyhow::anyhow!("{e}"))?;
    let manifest = dev.manifest().map_err(|e| anyhow::anyhow!("{e}"))?;
    let files = dev.files().map_err(|e| anyhow::anyhow!("{e}"))?;
    let state = dev_state_dir(&folder);
    let snap_file = state.join("files.json");
    let now: Map<String, Value> = (files.iter())
        .map(|(k, v)| (k.clone(), json!(hex(&sha256(v)))))
        .collect();
    match std::fs::read(&snap_file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Map<String, Value>>(&b).ok())
    {
        None => println!("{} {}: {} files", manifest.id, manifest.version, now.len()),
        Some(old) => {
            let mut changed: Vec<&String> = (now.iter())
                .filter(|(k, v)| old.get(*k) != Some(v))
                .map(|(k, _)| k)
                .chain(old.keys().filter(|k| !now.contains_key(*k)))
                .collect();
            changed.sort();
            if changed.is_empty() {
                println!("No changed files since the last call.");
            }
            for c in changed {
                println!("changed: {c}");
            }
        }
    }
    std::fs::create_dir_all(&state)?;
    std::fs::write(&snap_file, serde_json::to_vec(&now)?)?;
    for f in dev.scad_findings().map_err(|e| anyhow::anyhow!("{e}"))? {
        eprintln!("warning: {}:{}: {}", f.file, f.line, f.text);
    }
    let Some(model) = rest.get(1).map(PathBuf::from) else {
        return Ok(());
    };
    // The package of the folder, with a version that no other package has.
    let version = format!("{}-dev", manifest.version);
    let pkg_dir = state.join("package");
    let _ = std::fs::remove_dir_all(&pkg_dir);
    for (path, bytes) in &files {
        let to = pkg_dir.join(path);
        std::fs::create_dir_all(to.parent().unwrap_or(&pkg_dir))?;
        std::fs::write(&to, bytes)?;
    }
    let runtime = if files.contains_key("plugin.wasm") {
        "wasm"
    } else {
        "builtin"
    };
    let toml = String::from_utf8_lossy(&files["plugin.toml"]).into_owned();
    let toml: String = (toml.lines())
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with("runtime") && t.contains('=') {
                format!("runtime = \"{runtime}\"\n")
            } else if t.starts_with("version") && t.contains('=') {
                format!("version = \"{version}\"\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    std::fs::write(pkg_dir.join("plugin.toml"), toml)?;
    let (id, v, dir) = (manifest.id.clone(), version.clone(), pkg_dir.clone());
    register_package_source(Arc::new(move |i: &str, ver: &str| -> Option<Package> {
        (i == id && ver == v)
            .then(|| Package::from_dir(&dir).ok())
            .flatten()
    }));
    let def_path = cgeocad_params::definition::path_for(&model);
    let text = std::fs::read_to_string(&def_path).unwrap_or_default();
    let mut def = cgeocad_params::definition::parse(&text, false).unwrap_or_default();
    def.plugins.retain(|(i, _)| *i != manifest.id);
    def.plugins.push((manifest.id.clone(), version));
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let r = cgeocad_session::plugin_report::plugin_report(
        &crate::openscad::Config::load(),
        &model,
        &[],
        &def,
        &cancel,
    )?;
    let analysis = (r.host.analyses().iter()).find(|(i, _)| *i == manifest.id);
    let errors: Vec<String> = (r.host.errors().iter())
        .filter(|(i, _)| *i == manifest.id)
        .map(|(_, e)| e.to_string())
        .collect();
    let out = json!({
        "plugin": manifest.id,
        "runtime": runtime,
        "analysis": analysis.map(|(_, a)| serde_json::to_value(a).unwrap_or(Value::Null)),
        "errors": errors,
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}
