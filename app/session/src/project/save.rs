//! Save, Save as and the autosave of a project in the window.
//!
//! The window writes each change of a project to its work file after a
//! short time (`autosave`), so that a crash loses little:
//!
//! - A temporary project (`cgeocad_store::temp_projects`) is its own work
//!   file. Save as writes a real project and removes the temporary project.
//! - A real project has a working copy in the folder of the temporary
//!   projects. Its `.cgeocad` file changes only on Save. Save and Discard
//!   remove the working copy. At the next open, `unsaved_work` finds a
//!   working copy with changes, and `restore_work` takes it.
//!
//! The writers of the data of a model (`cgeocad_store::definition`) change
//! the work file. `ensure_work` makes the file before such a write, and
//! `sync_models` reads the changed entries back into the project.

use crate::project::{ProjectSession, folder_of, relative_to, write_atomic};
use anyhow::{Context, Result, bail};
use cgeocad_scene::ops::Op;
use cgeocad_scene::{Nested, Project, Source};
use cgeocad_store::temp_projects::{self, Opened};
use std::path::{Path, PathBuf};

impl ProjectSession {
    /// Opens the temporary project of the `.scad` file `scad`. The first
    /// open makes it (see `temp_projects::open`).
    pub fn open_scad(scad: &Path) -> Result<(ProjectSession, Opened)> {
        let o = temp_projects::open(scad)?;
        let s = ProjectSession::open(&o.place.project)?;
        Ok((s, o))
    }

    /// True for a temporary project.
    pub fn is_temp(&self) -> bool {
        self.file.as_deref().is_some_and(temp_projects::is_temp)
    }

    /// The file that the autosave writes: the temporary project, or the
    /// working copy of a real project. `None` for a single model in memory.
    pub fn work_file(&self) -> Option<PathBuf> {
        let file = self.file.as_deref()?;
        if self.is_temp() {
            Some(file.to_path_buf())
        } else {
            temp_projects::work_path(file)
        }
    }

    /// The file that `sync_models` reads: the work file after the window
    /// wrote it, else the project file.
    pub fn data_file(&self) -> Option<PathBuf> {
        match self.work_text {
            Some(_) => self.work_file(),
            None => self.file.clone(),
        }
    }

    /// Writes the project file. Only the changed blocks are written, so
    /// the comments in the other blocks stay. With included plugins, the
    /// lock file is written too. The working copy goes away. A single
    /// model needs `save_as`.
    pub fn save(&mut self) -> Result<()> {
        let Some(file) = self.file.clone() else {
            bail!("a single model is not a project file: use Save as project");
        };
        let text = cgeocad_scene::save(self.saved_text.as_deref(), &self.project);
        write_atomic(&file, text.as_bytes())?;
        if self.is_temp() {
            self.work_text = Some(text.clone());
        } else {
            self.remove_work()?;
        }
        self.saved_text = Some(text);
        self.saved = self.project.clone();
        self.write_lock()?;
        Ok(())
    }

    /// "Save as project": writes the project to a new file. The relative
    /// paths of the objects and the keys of `models` change so that they
    /// point to the same files from the new folder. A temporary project
    /// gets the name of the new file as its title, and goes away. The
    /// working copy of a real project goes away.
    pub fn save_as(&mut self, file: &Path) -> Result<()> {
        let new_base = folder_of(file);
        let was_temp = self.is_temp();
        let old_work = (self.work_text.is_some())
            .then(|| self.work_file())
            .flatten();
        let mut p = self.project.clone();
        for o in &mut p.objects {
            if let Source::Scad { file } | Source::Mesh { file } = &mut o.source {
                *file = relative_to(&new_base, &self.path_of(file));
            }
        }
        let mut models = Nested::new();
        for (key, entry) in &p.models {
            let new_key = relative_to(&new_base, &self.path_of(key));
            if !models.contains_key(&new_key) {
                models.insert(new_key, entry.clone());
            }
        }
        p.models = models;
        if was_temp || (self.file.is_none() && p.title.is_none()) {
            p.title = file.file_stem().map(|s| s.to_string_lossy().into_owned());
        }
        let same = self.file.as_deref() == Some(file);
        self.project = p;
        self.base_dir = new_base;
        self.file = Some(file.to_path_buf());
        if !same {
            self.saved_text = None;
        }
        // The paths changed, so the keys of the builds can change too.
        self.cache.clear();
        self.work_text = None;
        self.save()?;
        if !same && let Some(old) = old_work {
            remove(&old)?;
        }
        Ok(())
    }

    /// Writes the project to the work file when it changed. A real project
    /// that equals its file has no working copy: the autosave removes it.
    pub fn autosave(&mut self) -> Result<()> {
        let Some(work) = self.work_file() else {
            return Ok(());
        };
        if self.is_temp() {
            self.write_work(&work)?;
            self.saved_text = self.work_text.clone();
            self.saved = self.project.clone();
            Ok(())
        } else if self.is_dirty() {
            self.write_work(&work)
        } else {
            self.remove_work()
        }
    }

    /// Makes sure that the work file has the project, before a writer of
    /// the data of a model changes it. Gives its path.
    pub fn ensure_work(&mut self) -> Result<PathBuf> {
        let work = self
            .work_file()
            .context("the model is not in a project file")?;
        if self.work_text.is_none() || !work.exists() {
            self.work_text = None;
            self.write_work(&work)?;
        }
        Ok(work)
    }

    /// Writes the project to `work`, with the comments of the text that it
    /// has. Nothing is written when the text is the same.
    fn write_work(&mut self, work: &Path) -> Result<()> {
        let base = self.work_text.as_deref().or(self.saved_text.as_deref());
        let text = cgeocad_scene::save(base, &self.project);
        if self.work_text.as_deref() == Some(text.as_str()) && work.exists() {
            return Ok(());
        }
        if let Some(dir) = work.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot make {}", dir.display()))?;
        }
        write_atomic(work, text.as_bytes())?;
        self.work_text = Some(text);
        Ok(())
    }

    /// Removes the working copy of a real project.
    fn remove_work(&mut self) -> Result<()> {
        if self.is_temp() {
            return Ok(());
        }
        self.work_text = None;
        match self.work_file() {
            Some(w) => remove(&w),
            None => Ok(()),
        }
    }

    /// Reads the `models` block again when the file changed on the disk:
    /// the work file after the window wrote it, else the project file. A
    /// writer of the data of a model or another program can change it. The
    /// changed entries go into the project as one undo step. The other
    /// blocks are not read. True when an entry changed.
    pub fn sync_models(&mut self) -> Result<bool> {
        let work = self.work_text.is_some().then(|| self.work_file()).flatten();
        let (path, known) = match &work {
            Some(w) => (w.clone(), self.work_text.as_deref()),
            None => match &self.file {
                Some(f) => (f.clone(), self.saved_text.as_deref()),
                None => return Ok(false),
            },
        };
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        if known == Some(text.as_str()) {
            return Ok(false);
        }
        let disk = cgeocad_scene::parse(&text)
            .map_err(|e| anyhow::anyhow!("{}: {}", path.display(), e.message))?
            .project;
        let ops = model_ops(&self.project, &disk);
        if work.is_some() {
            self.work_text = Some(text.clone());
        }
        if work.is_none() || self.is_temp() {
            self.saved_text = Some(text);
            self.saved.models = disk.models;
        }
        if ops.is_empty() {
            return Ok(false);
        }
        self.apply(Op::Batch(ops))?;
        Ok(true)
    }

    /// The working copy of a real project when it is newer than the project
    /// file and has changes: after a crash, or after a close without Save.
    /// The window offers it at the open.
    pub fn unsaved_work(&self) -> Option<PathBuf> {
        if self.is_temp() || self.work_text.is_some() {
            return None;
        }
        let (file, work) = (self.file.as_deref()?, self.work_file()?);
        let time = |p: &Path| p.metadata().and_then(|m| m.modified()).ok();
        if time(&work)? < time(file)? {
            return None;
        }
        let text = std::fs::read_to_string(&work).ok()?;
        let p = cgeocad_scene::parse(&text).ok()?.project;
        (p != self.saved).then_some(work)
    }

    /// What the working copy has that the project file does not have, as
    /// one line for the user: `2 changed objects, 1 new object`. `None`
    /// when the working copy does not read or has no difference.
    pub fn work_changes(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.work_file()?).ok()?;
        let p = cgeocad_scene::parse(&text).ok()?.project;
        let c = cgeocad_scene::changes::changes(&self.saved, &p);
        (!c.is_empty()).then(|| c.text())
    }

    /// The changes of the open project that its file does not have, as
    /// one line for the user. Empty when the project is the same as its
    /// file.
    pub fn unsaved_changes(&self) -> String {
        cgeocad_scene::changes::changes(&self.saved, &self.project).text()
    }

    /// Takes the project of the working copy (see `unsaved_work`). The
    /// project file does not change: the project is dirty until Save.
    pub fn restore_work(&mut self) -> Result<()> {
        let work = self.work_file().context("the project has no file")?;
        let text = std::fs::read_to_string(&work)
            .with_context(|| format!("cannot read {}", work.display()))?;
        let p = cgeocad_scene::parse(&text)
            .map_err(|e| anyhow::anyhow!("{}: {}", work.display(), e.message))?
            .project;
        self.history.clear();
        self.set_project(p);
        self.work_text = Some(text);
        Ok(())
    }

    /// Discard changes: the project of the file again, and no undo steps.
    /// The working copy goes away. A temporary project has no file to go
    /// back to.
    pub fn discard(&mut self) -> Result<()> {
        if self.is_temp() || self.file.is_none() {
            bail!("an unsaved project has no file to go back to");
        }
        self.history.clear();
        self.set_project(self.saved.clone());
        self.remove_work()
    }
}

/// The changes that give `now` the `models` block of `disk`: one
/// `SetModel` for each entry that differs.
fn model_ops(now: &Project, disk: &Project) -> Vec<Op> {
    let mut ops: Vec<Op> = (now.models.keys())
        .filter(|k| !disk.models.contains_key(*k))
        .map(|k| Op::SetModel {
            file: k.clone(),
            entry: None,
            index: None,
        })
        .collect();
    for (i, (k, e)) in disk.models.iter().enumerate() {
        if now.models.get(k) != Some(e) {
            ops.push(Op::SetModel {
                file: k.clone(),
                entry: Some(e.clone()),
                index: Some(i),
            });
        }
    }
    ops
}

/// Removes `file`. A file that does not exist is no error.
fn remove(file: &Path) -> Result<()> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("cannot remove {}", file.display()))
        }
        _ => Ok(()),
    }
}
