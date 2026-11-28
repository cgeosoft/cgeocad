//! Runs the OpenSCAD CLI to turn a .scad file and parameters into a mesh.
//!
//! CgeoCAD needs an OpenSCAD build with the Manifold backend: today a
//! development snapshot (nightly). `check` tells when the binary has no
//! Manifold, and `install_steps` tells how to get one.

use anyhow::{Result, bail};
use cgeocad_geom::mesh::{Mesh, read_stl};
use cgeocad_store::config::Config;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct RenderOutput {
    pub mesh: Mesh,
    pub log: String,
    pub elapsed: Duration,
}

/// How to run OpenSCAD with the settings.
pub trait Engine {
    /// The binary to run: `$OPENSCAD`, else the saved value, else the
    /// first OpenSCAD found with Manifold (nightly first), else the first
    /// OpenSCAD found, else `openscad`.
    fn binary(&self) -> String;
    /// All extra arguments, with `--backend=manifold` added. A `--backend`
    /// argument of the user stays and replaces it (see `cgal_arg`).
    fn args(&self) -> Vec<String>;
}

impl Engine for Config {
    fn binary(&self) -> String {
        match std::env::var("OPENSCAD") {
            Ok(b) if !b.is_empty() => b,
            _ if !self.binary.trim().is_empty() => self.binary.trim().to_string(),
            _ => detected(),
        }
    }

    fn args(&self) -> Vec<String> {
        let extra = std::env::var("OPENSCAD_ARGS").unwrap_or_else(|_| self.args.clone());
        with_backend(&extra)
    }
}

/// The arguments in `extra`, with `--backend=manifold` added when `extra`
/// has no `--backend` argument.
fn with_backend(extra: &str) -> Vec<String> {
    let mut args: Vec<String> = extra.split_whitespace().map(String::from).collect();
    if !args.iter().any(|a| a.starts_with("--backend")) {
        args.push("--backend=manifold".into());
    }
    args
}

/// True when the extra arguments `args` select the CGAL backend, as
/// `--backend=cgal` or `--backend cgal`. The settings then show a warning.
pub fn cgal_arg(args: &str) -> bool {
    let list: Vec<&str> = args.split_whitespace().collect();
    list.iter().enumerate().any(|(i, a)| {
        a.eq_ignore_ascii_case("--backend=cgal")
            || (*a == "--backend"
                && list
                    .get(i + 1)
                    .is_some_and(|v| v.eq_ignore_ascii_case("cgal")))
    })
}

/// The binary that the search found. `forget` clears it.
static FOUND: Mutex<Option<String>> = Mutex::new(None);
/// The probe of each binary. `forget` clears it.
static PROBES: Mutex<Option<HashMap<String, Probe>>> = Mutex::new(None);

/// Looks for OpenSCAD once (see `Config::binary`).
fn detected() -> String {
    let mut found = FOUND.lock().unwrap();
    found
        .get_or_insert_with(|| first_with_manifold(&candidates(), |b| probe(b).manifold))
        .clone()
}

/// Forgets the probes and the binary that the search found. The next call
/// probes again, for example after the user installs a snapshot.
pub fn forget() {
    *FOUND.lock().unwrap() = None;
    *PROBES.lock().unwrap() = None;
}

/// The first binary of `found` that has Manifold, else the first one, else
/// `openscad`.
fn first_with_manifold(found: &[String], manifold: impl Fn(&str) -> bool) -> String {
    found
        .iter()
        .find(|b| manifold(b))
        .or(found.first())
        .map_or_else(|| "openscad".to_string(), String::clone)
}

/// The OpenSCAD binaries on this computer, in search order: on the PATH
/// (`openscad-nightly` first), then in the usual install places.
fn candidates() -> Vec<String> {
    let mut out = Vec::new();
    // On Windows openscad.com is the console build: it reports errors.
    let exts: &[&str] = if cfg!(windows) {
        &[".com", ".exe"]
    } else {
        &[""]
    };
    let paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for name in ["openscad-nightly", "openscad"] {
        let hit = paths
            .iter()
            .find_map(|dir| (exts.iter()).find(|ext| dir.join(format!("{name}{ext}")).is_file()));
        if let Some(ext) = hit {
            out.push(format!("{name}{ext}"));
        }
    }
    {
        let known: &[&str] = if cfg!(windows) {
            &[
                r"C:\Program Files\OpenSCAD (Nightly)\openscad.com",
                r"C:\Program Files\OpenSCAD\openscad.com",
                r"C:\Program Files\OpenSCAD (Nightly)\openscad.exe",
                r"C:\Program Files\OpenSCAD\openscad.exe",
            ]
        } else if cfg!(target_os = "macos") {
            &[
                "/Applications/OpenSCAD (Nightly).app/Contents/MacOS/OpenSCAD",
                "/Applications/OpenSCAD.app/Contents/MacOS/OpenSCAD",
                "/opt/homebrew/bin/openscad",
                "/usr/local/bin/openscad",
            ]
        } else {
            &[]
        };
        out.extend(
            (known.iter())
                .filter(|p| Path::new(p).is_file())
                .map(|p| p.to_string()),
        );
    }
    out
}

/// The download page of the development snapshots.
pub const SNAPSHOTS_URL: &str = "https://openscad.org/downloads.html#snapshots";

/// One way to get an OpenSCAD development snapshot: a title and its steps.
/// A step has a text and an optional line to copy.
pub struct InstallWay {
    pub title: &'static str,
    pub steps: Vec<(&'static str, Option<&'static str>)>,
}

/// The ways to get an OpenSCAD development snapshot on this system. The
/// first way needs no terminal.
pub fn install_ways() -> Vec<InstallWay> {
    if cfg!(windows) {
        vec![InstallWay {
            title: "Install a development snapshot",
            steps: vec![
                (
                    "Download a development snapshot for Windows from the OpenSCAD download page.",
                    None,
                ),
                (
                    "Install it. CgeoCAD looks in C:\\Program Files\\OpenSCAD (Nightly) and \
                     C:\\Program Files\\OpenSCAD.",
                    None,
                ),
                ("Click Check again.", None),
            ],
        }]
    } else if cfg!(target_os = "macos") {
        vec![InstallWay {
            title: "Install a development snapshot",
            steps: vec![
                (
                    "Download a development snapshot for macOS from the OpenSCAD download page.",
                    None,
                ),
                ("Install it in the Applications folder.", None),
                ("Click Check again.", None),
            ],
        }]
    } else {
        vec![
            InstallWay {
                title: "Without a terminal: the AppImage file",
                steps: vec![
                    (
                        "Open the OpenSCAD download page. In Development Snapshots, download \
                         the AppImage file for Linux.",
                        None,
                    ),
                    (
                        "Allow the file to run as a program. Your file manager has this \
                         permission in the properties of the file.",
                        None,
                    ),
                    ("Click Select the program and select the file.", None),
                ],
            },
            InstallWay {
                title: "With a terminal: the package for Debian and Ubuntu",
                steps: vec![
                    (
                        "Add the OpenSCAD repository on download.opensuse.org (home:/t-paul). \
                         On Debian 13, the source line is below. Other releases use another \
                         folder name.",
                        Some(
                            "deb https://download.opensuse.org/repositories/home:/t-paul/Debian_13/ ./",
                        ),
                    ),
                    (
                        "Add the signing key of the repository, as the OpenSCAD download page \
                         shows.",
                        None,
                    ),
                    (
                        "Install the package openscad-nightly.",
                        Some("sudo apt update && sudo apt install openscad-nightly"),
                    ),
                    ("Click Check again.", None),
                ],
            },
        ]
    }
}

/// What the probe of `binary` found, for the user: the version, or why
/// there is none. `is_file` tells if `binary` is a file on this computer.
pub fn found_text(probe: &Probe, is_file: bool) -> String {
    match (probe.version.as_str(), is_file) {
        ("not found", true) => "The file does not run as a program".to_string(),
        ("not found", false) => "Not found".to_string(),
        (version, _) => version.to_string(),
    }
}

/// The short reason why CgeoCAD does not build with this probe, for the
/// status bar. `None` when the binary has the Manifold backend. `is_file`
/// tells if the binary is a file on this computer.
pub fn short_problem(probe: &Probe, is_file: bool) -> Option<&'static str> {
    match (probe.manifold, probe.version.as_str(), is_file) {
        (true, _, _) => None,
        (false, "not found", true) => Some("OpenSCAD does not run"),
        (false, "not found", false) => Some("OpenSCAD not found"),
        (false, _, _) => Some("OpenSCAD has no Manifold"),
    }
}

/// The problem when `probe` of `binary` has no Manifold backend. `None`
/// when it has one.
pub fn problem(binary: &str, probe: &Probe) -> Option<String> {
    if probe.manifold {
        return None;
    }
    Some(if probe.version == "not found" {
        format!("OpenSCAD was not found ({binary}).")
    } else {
        format!(
            "{} ({binary}) has no Manifold backend.",
            probe.version.trim()
        )
    })
}

/// A step of `install_ways` for the command line, which has no buttons.
pub fn cli_step(step: &str) -> String {
    step.replace("Click Check again.", "Run the command again.")
        .replace(
            "Click Select the program and select the file.",
            "Set $OPENSCAD to the path of the file. Then run the command again.",
        )
}

/// An error when the OpenSCAD binary of `cfg` has no Manifold backend. The
/// command line and `cgeocad mcp` stop with it.
pub fn check(cfg: &Config) -> Result<()> {
    let binary = cfg.binary();
    let Some(problem) = problem(&binary, &probe(&binary)) else {
        return Ok(());
    };
    let mut text = format!(
        "{problem}\nCgeoCAD needs an OpenSCAD development snapshot with the Manifold backend.\n"
    );
    for way in install_ways() {
        text.push_str(&format!("{}\n", way.title));
        for (i, (step, line)) in way.steps.iter().enumerate() {
            text.push_str(&format!("{}. {}\n", i + 1, cli_step(step)));
            if let Some(line) = line {
                text.push_str(&format!("   {line}\n"));
            }
        }
    }
    text.push_str(&format!(
        "Download page: {SNAPSHOTS_URL}\nTo use another binary, set $OPENSCAD or the binary in File > Settings > OpenSCAD."
    ));
    bail!(text)
}

/// A command that does not open a console window on Windows. It has the
/// library path of CgeoCAD in `OPENSCADPATH` (see `library`).
pub(crate) fn command(binary: &str) -> Command {
    let mut cmd = Command::new(binary);
    cmd.env("OPENSCADPATH", crate::library::openscad_path());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Absolute path without the Windows `\\?\` prefix, which OpenSCAD cannot read.
pub fn absolute(p: &Path) -> std::io::Result<PathBuf> {
    let full = p.canonicalize()?;
    let text = full.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => full,
    })
}

#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub version: String,
    pub manifold: bool,
}

/// Version and features of an OpenSCAD binary. Cached per binary.
pub fn probe(binary: &str) -> Probe {
    let mut cache = PROBES.lock().unwrap();
    let map = cache.get_or_insert_with(HashMap::new);
    if let Some(p) = map.get(binary) {
        return p.clone();
    }
    let run = |arg: &str| {
        command(binary)
            .arg(arg)
            .stdin(Stdio::null())
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout).into_owned()
                    + &String::from_utf8_lossy(&o.stderr)
            })
            .unwrap_or_default()
    };
    let version = run("--version")
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let help = run("--help");
    let p = Probe {
        version: if version.is_empty() {
            "not found".into()
        } else {
            version
        },
        manifold: help.contains("--backend") && help.to_lowercase().contains("manifold"),
    };
    map.insert(binary.to_string(), p.clone());
    p
}

fn temp_stl() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "cgeocad-{}-{}.stl",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Renders `file` with `-D` overrides. Returns early with an error when
/// `cancel` becomes true; the OpenSCAD process is killed then.
pub fn render(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<RenderOutput> {
    let start = Instant::now();
    let out = temp_stl();
    let log_path = out.with_extension("log");
    let log_file = std::fs::File::create(&log_path)?;

    let file = absolute(file)?;
    let binary = cfg.binary();
    let mut cmd = command(&binary);
    cmd.args(cfg.args())
        .arg("-o")
        .arg(&out)
        .arg("--export-format")
        .arg("binstl");
    for d in defines.iter().chain(&crate::library::model_defines(&file)) {
        cmd.arg("-D").arg(d);
    }
    cmd.arg(&file)
        .stdin(Stdio::null())
        .stdout(log_file.try_clone()?)
        .stderr(log_file);
    // Relative include<> and import() paths resolve from the file's folder.
    if let Some(dir) = file.parent() {
        cmd.current_dir(dir);
    }

    let mut child = cmd.spawn().map_err(|e| {
        anyhow::anyhow!(
            "cannot start '{binary}': {e}. Install OpenSCAD or set the binary in Settings."
        )
    })?;

    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out);
            let _ = std::fs::remove_file(&log_path);
            bail!("cancelled");
        }
        if let Some(s) = child.try_wait()? {
            break s;
        }
        std::thread::sleep(Duration::from_millis(15));
    };

    let log = std::fs::read_to_string(&log_path).unwrap_or_default();
    let _ = std::fs::remove_file(&log_path);
    let data = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);

    if !status.success() {
        // Lead with OpenSCAD's own reason when there is one.
        let reason = log
            .lines()
            .find(|l| l.starts_with("ERROR") || l.contains("top level object"))
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| format!("OpenSCAD failed ({status})"));
        bail!("{reason}\n{log}");
    }
    let data = match data {
        Ok(d) => d,
        Err(_) => bail!("OpenSCAD wrote no geometry. Is the top level object empty or 2D?\n{log}"),
    };
    let mesh = read_stl(&data)?;
    if mesh.is_empty() {
        bail!("The model has no 3D geometry.\n{log}");
    }
    Ok(RenderOutput {
        mesh,
        log,
        elapsed: start.elapsed(),
    })
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/integrations/openscad/src/run.rs"]
mod tests;
