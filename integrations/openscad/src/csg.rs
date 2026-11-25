//! OpenSCAD runs on CSG trees: the export of the tree of a model, and the
//! build of `.csg` texts in parallel. The parser of the tree is in the app.

use crate::Engine;
use anyhow::{Context, Result, bail};
use cgeocad_geom::mesh::Mesh;
use cgeocad_store::config::Config;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A temp file path that no other render uses.
pub fn temp_path(tag: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "cgeocad-split-{}-{}-{tag}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Removes the files when it goes out of scope.
pub struct TempFiles(pub Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Writes the CSG tree of `file` (an absolute path) to `out`.
pub fn export_csg(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    out: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<()> {
    let log_path = out.with_extension("log");
    let _cleanup = TempFiles(vec![log_path.clone()]);
    let log_file = std::fs::File::create(&log_path)?;
    let binary = cfg.binary();
    let mut cmd = crate::run::command(&binary);
    cmd.args(cfg.args()).arg("-o").arg(out);
    for d in defines.iter().chain(&crate::library::model_defines(file)) {
        cmd.arg("-D").arg(d);
    }
    cmd.arg(file)
        .stdin(Stdio::null())
        .stdout(log_file.try_clone()?)
        .stderr(log_file);
    // Relative include<> and import() paths resolve from the file's folder.
    if let Some(dir) = file.parent() {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("cannot start '{binary}'"))?;
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("cancelled");
        }
        if let Some(s) = child.try_wait()? {
            break s;
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    if !status.success() {
        let log = std::fs::read_to_string(&log_path).unwrap_or_default();
        bail!("the CSG export failed ({status})\n{log}");
    }
    Ok(())
}

/// The CSG tree of `file` as text, with the `-D` values `defines`.
pub fn tree_text(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<String> {
    let file = crate::absolute(file)?;
    let out = temp_path("tree.csg");
    let _cleanup = TempFiles(vec![out.clone()]);
    export_csg(cfg, &file, defines, &out, cancel)?;
    std::fs::read_to_string(&out).context("cannot read the CSG export")
}

/// True for the errors of `render` that mean the piece has no
/// 3D geometry, for example an empty or 2D piece.
pub fn is_empty_error(e: &anyhow::Error) -> bool {
    let first = e.to_string();
    let first = first.lines().next().unwrap_or("");
    [
        "top level object is empty",
        "not a 3D object",
        "no 3D geometry",
        "wrote no geometry",
    ]
    .iter()
    .any(|m| first.contains(m))
}

/// Builds each .csg text on its own, in parallel. `None` for a text
/// without 3D geometry. An error of one text fails the job.
pub fn build_texts(
    cfg: &Config,
    texts: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Option<Mesh>>> {
    let mut temp = TempFiles(Vec::new());
    build_all(cfg, texts, texts.len(), &mut temp, cancel)
}

/// Builds each .csg text on its own, in parallel. The result has one entry
/// for each text, `None` for a text without 3D geometry. An error of one of
/// the first `required` texts stops the job; an error of a later text
/// gives `None`. The piece files go into `temp`.
pub fn build_all(
    cfg: &Config,
    texts: &[String],
    required: usize,
    temp: &mut TempFiles,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Option<Mesh>>> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let mut jobs = Vec::with_capacity(texts.len());
    for (i, text) in texts.iter().enumerate() {
        let path = temp_path(&format!("piece{}.csg", i + 1));
        temp.0.push(path.clone());
        std::fs::write(&path, text)?;
        jobs.push(path);
    }

    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let results: Mutex<Vec<(usize, Result<Option<Mesh>>)>> = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(jobs.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if failed.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = jobs.get(i) else {
                        break;
                    };
                    let r = match crate::render(cfg, path, &[], cancel) {
                        Ok(out) => Ok(Some(out.mesh)),
                        Err(e) if is_empty_error(&e) || i >= required => Ok(None),
                        Err(e) => {
                            failed.store(true, Ordering::Relaxed);
                            Err(e)
                        }
                    };
                    results.lock().unwrap().push((i, r));
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        bail!("cancelled");
    }
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|(i, _)| *i);
    let mut out = Vec::with_capacity(jobs.len());
    for (i, r) in results {
        // `None`: an empty or 2D piece.
        out.push(r.map_err(|e| e.context(format!("piece {} of {}", i + 1, required)))?);
    }
    if out.len() < jobs.len() {
        bail!("a piece job stopped");
    }
    Ok(out)
}
