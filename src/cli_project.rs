//! The project commands of the command line:
//! `cgeocad project new / add / check`, and `parts-list`, `checks` and
//! `export` for a `.cgeocad` file. They call `cgeocad_session::project`.
//!
//! The plugins of a project are included only with
//! `--include-plugins`. Without it, a model that uses a plugin library does
//! not build, and the commands tell why.

use crate::{openscad, params};
use anyhow::{Context, Result, bail};
use cgeocad_model_tree::Level;
use cgeocad_scene::ops::Op;
use cgeocad_scene::{Object, Place, Source};
use cgeocad_session::marked::level_name;
use cgeocad_session::project::ProjectSession;
use serde_json::{Value as Json, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const USAGE: &str = "Project commands:
  cgeocad project new FILE.cgeocad [--title T]
                              Write a new empty project with one scene
  cgeocad project add FILE.cgeocad SOURCE [--id ID] [--name N] [--at x,y,z] [--turn x,y,z]
                    [--set NAME] [--material M] [-D name=value]...
                              Add an object and show it in the first scene.
                              SOURCE is a .scad, .stl or .3mf file, or box:WxDxH
  cgeocad project check FILE.cgeocad
                              Read the project, find its files, check the lock file.
                              The exit code is 1 when a problem is found
  cgeocad parts-list FILE.cgeocad [--scene ID] [--csv] [--include-plugins]
  cgeocad checks FILE.cgeocad [--scene ID] [--include-plugins]
                              The exit code is 1 when a check is a warning
  cgeocad export FILE.cgeocad -o OUT.glb|OUT.zip [--scene ID] [--include-plugins]
                              OUT.glb: the visible scene with materials (GLB).
                              OUT.zip: the project folder as one package

  --include-plugins  Include the plugins that the project lists. A project from
                     another person can run plugin code: use it only for files
                     that you trust.
";

fn is_project(a: &str) -> bool {
    a.to_ascii_lowercase().ends_with(".cgeocad")
}

/// True when the arguments are a project command.
pub fn wants(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some("project") => true,
        Some("parts-list" | "checks" | "export") => args[1..].iter().any(|a| is_project(a)),
        Some(a) => is_project(a),
        None => false,
    }
}

/// Runs a project command.
pub fn run(args: &[String]) -> Result<()> {
    #[cfg(windows)]
    crate::attach_console();
    let rest = &args[1..];
    match args[0].as_str() {
        "project" => match rest.first().map(String::as_str) {
            Some("new") => cmd_new(&rest[1..]),
            Some("add") => cmd_add(&rest[1..]),
            Some("check") => cmd_check(&rest[1..]),
            Some("-h" | "--help") | None => {
                print!("{USAGE}");
                Ok(())
            }
            Some(other) => bail!("unknown project command {other}\n\n{USAGE}"),
        },
        "parts-list" => cmd_parts_list(rest),
        "checks" => cmd_checks(rest),
        "export" => cmd_export(rest),
        file => bail!(
            "The window cannot open a project yet: {file}.\n\
             Use the command line for projects now:\n\n{USAGE}"
        ),
    }
}

/// The common options of the commands that build.
struct Common {
    file: PathBuf,
    scene: Option<String>,
    include: bool,
    csv: bool,
    out: Option<PathBuf>,
}

fn common(args: &[String]) -> Result<Common> {
    let mut c = Common {
        file: PathBuf::new(),
        scene: None,
        include: false,
        csv: false,
        out: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--scene" => c.scene = Some(it.next().context("--scene needs an id")?.clone()),
            "-o" => c.out = Some(PathBuf::from(it.next().context("-o needs a file")?)),
            "--include-plugins" => c.include = true,
            "--csv" => c.csv = true,
            s if s.starts_with('-') => bail!("unknown option {s}\n\n{USAGE}"),
            s if is_project(s) => c.file = PathBuf::from(s),
            s => bail!("unexpected argument {s}\n\n{USAGE}"),
        }
    }
    if c.file.as_os_str().is_empty() {
        bail!("missing FILE.cgeocad\n\n{USAGE}");
    }
    Ok(c)
}

/// Opens the project of the options, with the scene and the plugins.
fn open(c: &Common) -> Result<ProjectSession> {
    let mut s = ProjectSession::open(&c.file)?;
    if let Some(id) = &c.scene {
        s.set_scene(id)?;
    }
    if c.include {
        s.accept_plugins();
    } else if !s.project().plugins.is_empty() {
        eprintln!(
            "note: the plugins of the project are not included. Add --include-plugins for a file that you trust"
        );
    }
    for n in s.notes() {
        eprintln!("{}: {}", level_name(n.level), n.text);
    }
    Ok(s)
}

fn cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

fn cmd_new(args: &[String]) -> Result<()> {
    let mut title = None;
    let mut file = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--title" => title = Some(it.next().context("--title needs a text")?.clone()),
            s if s.starts_with('-') => bail!("unknown option {s}"),
            s => file = Some(PathBuf::from(s)),
        }
    }
    let file = file.context("missing FILE.cgeocad")?;
    if !is_project(&file.to_string_lossy()) {
        bail!("the project file must end in .cgeocad");
    }
    if file.exists() {
        bail!("{} exists already", file.display());
    }
    ProjectSession::new_project(&file, title.as_deref()).save()?;
    eprintln!("wrote {}", file.display());
    Ok(())
}

fn three(text: &str, what: &str) -> Result<[f64; 3]> {
    let v: Vec<f64> = text
        .split([',', 'x'])
        .map(|t| t.trim().parse::<f64>())
        .collect::<Result<_, _>>()
        .with_context(|| format!("{what} needs three numbers, got {text}"))?;
    match v.as_slice() {
        [a, b, c] => Ok([*a, *b, *c]),
        _ => bail!("{what} needs three numbers, got {text}"),
    }
}

/// A `-D name=value` as JSON. For a `.scad` file the value is checked
/// against the parameter.
fn define_value(scad: Option<&Path>, d: &str) -> Result<(String, Json)> {
    let (name, value) = d
        .split_once('=')
        .with_context(|| format!("expected name=value, got {d}"))?;
    let name = name.trim().to_string();
    if let Some(path) = scad {
        let src = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        let mut list = params::parse(&src);
        params::apply_define(&mut list, d)?;
        let p = list.iter().find(|p| p.name == name).context("parameter")?;
        return Ok((name, params::to_json(&p.value)));
    }
    let v = value.trim();
    let j = serde_json::from_str::<Json>(v).unwrap_or_else(|_| json!(v));
    Ok((name, j))
}

fn cmd_add(args: &[String]) -> Result<()> {
    let mut positional = Vec::new();
    let (mut id, mut name, mut set, mut material) = (None, None, None, None);
    let mut place = Place::default();
    let mut defs = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |n: &str| {
            it.next()
                .cloned()
                .with_context(|| format!("{n} needs a value"))
        };
        match a.as_str() {
            "--id" => id = Some(val(a)?),
            "--name" => name = Some(val(a)?),
            "--set" => set = Some(val(a)?),
            "--material" => material = Some(val(a)?),
            "--at" => place.at = three(&val(a)?, "--at")?,
            "--turn" => place.turn = three(&val(a)?, "--turn")?,
            "-D" => defs.push(val(a)?),
            s if s.starts_with('-') => bail!("unknown option {s}"),
            s => positional.push(s.to_string()),
        }
    }
    let [file, source] = positional.as_slice() else {
        bail!("usage: cgeocad project add FILE.cgeocad SOURCE [options]\n\n{USAGE}");
    };
    let mut s = ProjectSession::open(Path::new(file))?;
    let (src, scad) = if let Some(size) = source.strip_prefix("box:") {
        (
            Source::Box {
                size: three(size, "box:")?,
            },
            None,
        )
    } else {
        let path = PathBuf::from(source);
        if !path.is_file() {
            bail!("{source} is not a file");
        }
        let rel = s.relative_path(&path);
        let ext = (path.extension())
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "scad" => (Source::Scad { file: rel }, Some(path)),
            "stl" | "3mf" => (Source::Mesh { file: rel }, None),
            _ => bail!("SOURCE must be a .scad, .stl or .3mf file, or box:WxDxH"),
        }
    };
    if !defs.is_empty() && scad.is_none() {
        bail!("-D needs a .scad SOURCE");
    }
    let mut object = Object::new(id.as_deref().unwrap_or(""), src);
    object.name = name;
    object.set = set;
    object.material = material;
    object.place = place;
    for d in &defs {
        let (k, v) = define_value(scad.as_deref(), d)?;
        object.values.insert(k, v);
    }
    let before: Vec<String> = s.project().objects.iter().map(|o| o.id.clone()).collect();
    s.apply(Op::AddObject {
        index: None,
        object: Box::new(object),
    })?;
    let new_id = (s.project().objects.iter())
        .map(|o| o.id.clone())
        .find(|i| !before.contains(i))
        .context("the object was not added")?;
    if let Some(scene) = s.project().scenes.first().cloned() {
        let mut show = scene.show.clone();
        show.push(new_id.clone());
        s.apply(Op::SetSceneShow { id: scene.id, show })?;
    }
    s.save()?;
    eprintln!("added the object {new_id} to {file}");
    Ok(())
}

fn cmd_check(args: &[String]) -> Result<()> {
    let c = common(args)?;
    let r = cgeocad_session::project_check::check_project(&c.file);
    for l in &r.lines {
        println!("{l}");
    }
    if r.errors > 0 {
        bail!("the project has {} errors", r.errors);
    }
    Ok(())
}

fn cmd_parts_list(args: &[String]) -> Result<()> {
    let c = common(args)?;
    let cfg = openscad::Config::load();
    openscad::check(&cfg)?;
    let mut s = open(&c)?;
    let list = s.parts_list(&cfg, None, &cancel())?;
    for n in &list.notes {
        eprintln!("note: {n}");
    }
    if c.csv {
        print!("{}", cgeocad_parts_list::to_csv(&list.rows));
    } else {
        print!("{}", cgeocad_parts_list::to_markdown(&list.rows, None, ""));
    }
    Ok(())
}

fn cmd_checks(args: &[String]) -> Result<()> {
    let c = common(args)?;
    let cfg = openscad::Config::load();
    openscad::check(&cfg)?;
    let mut s = open(&c)?;
    let mut checks = s.checks(&cfg, &cancel());
    let compare = s.scene_warnings(&cfg, &cancel());
    checks.extend(
        compare
            .iter()
            .map(|n| cgeocad_session::project_results::ProjectCheck {
                object: n.object.clone(),
                source: "project".into(),
                finding: n.finding(),
            }),
    );
    // The notes of the session are on stderr already.
    let shown: Vec<_> = checks
        .iter()
        .filter(|c| c.source != "project" || c.object.is_some())
        .collect();
    for k in &shown {
        let obj = k
            .object
            .as_deref()
            .map(|o| format!("[{o}] "))
            .unwrap_or_default();
        println!(
            "{} {}: {obj}{}",
            level_name(k.finding.level),
            k.finding.code,
            k.finding.text
        );
    }
    let n = checks
        .iter()
        .filter(|k| k.finding.level == Level::Warning)
        .count();
    let notes = checks.len() - n;
    eprintln!("{n} warnings, {notes} notes");
    if n > 0 {
        bail!("the project has {n} warnings");
    }
    Ok(())
}

fn cmd_export(args: &[String]) -> Result<()> {
    let c = common(args)?;
    let out = c.out.clone().context("missing -o OUT.glb or -o OUT.zip")?;
    let ext = (out.extension())
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let cfg = openscad::Config::load();
    let mut s = open(&c)?;
    match ext.as_str() {
        "glb" => {
            openscad::check(&cfg)?;
            let r = s.glb(&cfg, &cancel())?;
            for (id, e) in &r.errors {
                eprintln!("warning: the object {id} does not build: {e}");
            }
            std::fs::write(&out, &r.bytes)
                .with_context(|| format!("cannot write {}", out.display()))?;
            eprintln!("{} shapes, {} nodes", r.shapes, r.nodes);
        }
        "zip" => {
            let list = s.write_package(&out)?;
            for w in &list.warnings {
                eprintln!("warning: {w}");
            }
            eprintln!("{} files", list.entries.len());
        }
        _ => bail!("OUT must end in .glb or .zip for a project"),
    }
    eprintln!("wrote {}", out.display());
    Ok(())
}
