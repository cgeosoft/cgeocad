//! `cgeocad project check`: reads a project, finds its files and checks the
//! plugins and the lock file, without a build.

use crate::project::ProjectSession;
use crate::project_plugins::PluginState;
use cgeocad_model_tree::Level;
use std::path::Path;

/// The result of `check_project`.
#[derive(Clone, Debug, Default)]
pub struct CheckReport {
    /// One line for each finding: `error: ...`, `warning: ...` or
    /// `note: ...`, then a summary line.
    pub lines: Vec<String>,
    /// The number of errors: a file that does not read, a missing object
    /// file, a plugin that is not available, a problem of the lock file.
    pub errors: usize,
}

/// Checks the project file `file`.
pub fn check_project(file: &Path) -> CheckReport {
    let mut r = CheckReport::default();
    let s = match ProjectSession::open(file) {
        Ok(s) => s,
        Err(e) => {
            r.lines.push(format!("error: {e:#}"));
            r.errors = 1;
            return r;
        }
    };
    let lock = s.lock_problems();
    for n in s.notes().into_iter().filter(|n| !lock.contains(&n.text)) {
        let level = match n.level {
            Level::Warning => "warning",
            Level::Note => "note",
        };
        r.lines.push(format!("{level}: {}", n.text));
    }
    let p = s.project();
    for o in &p.objects {
        if let Some(f) = o.source.file() {
            let path = s.path_of(f);
            if !path.is_file() {
                r.lines.push(format!(
                    "error: object `{}`: the file {} is missing",
                    o.id,
                    path.display()
                ));
                r.errors += 1;
            }
        }
    }
    for st in s.plugin_states() {
        if let PluginState::Unknown { id } | PluginState::OtherVersion { id, .. } = &st {
            r.lines.push(format!(
                "error: the plugin `{id}` is not available in a version that fits"
            ));
            r.errors += 1;
        }
    }
    if !p.plugins.is_empty() && !s.has_lock() {
        r.lines
            .push("note: no lock file yet. A save with included plugins writes it".into());
    }
    for l in lock {
        r.lines.push(format!("error: {l}"));
        r.errors += 1;
    }
    r.lines.push(format!(
        "{} objects, {} scenes, {} plugins, {} errors",
        p.objects.len(),
        p.scenes.len(),
        p.plugins.len(),
        r.errors
    ));
    r
}
