//! Undo and redo of project changes. Each `Op` is one step. The stack
//! keeps the inverse changes that `Op::apply` gives.

use anyhow::Result;
use cgeocad_scene::Project;
use cgeocad_scene::ops::Op;

/// The number of steps that the undo stack keeps.
pub const UNDO_LIMIT: usize = 200;

/// The undo and redo stacks.
#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<Op>,
    redo: Vec<Op>,
    limit: usize,
    /// True while the last step can take more changes (`apply_joined`).
    open: bool,
}

impl Default for History {
    fn default() -> Self {
        History::with_limit(UNDO_LIMIT)
    }
}

impl History {
    /// A stack that keeps `limit` steps (at least 1).
    pub fn with_limit(limit: usize) -> History {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            limit: limit.max(1),
            open: false,
        }
    }

    /// Applies `op` to `project` and keeps its inverse. A new change clears
    /// the redo stack. A change that fails changes nothing.
    pub fn apply(&mut self, project: &Project, op: Op) -> Result<Project> {
        let (p, inverse) = op.apply(project).map_err(|e| anyhow::anyhow!("{e}"))?;
        self.undo.push(inverse);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.open = false;
        Ok(p)
    }

    /// Applies `op` as `apply` does, and leaves the step open for more
    /// changes. With `join`, when the last step is open, `op` becomes a
    /// part of it: one undo takes both changes back. The caller joins
    /// only changes of the same values, for example the values of one
    /// slider while it moves: the inverse of the first change must take
    /// back the later ones too. Each other change closes the step.
    pub fn apply_joined(&mut self, project: &Project, op: Op, join: bool) -> Result<Project> {
        if join && self.open && !self.undo.is_empty() {
            let (p, _) = op.apply(project).map_err(|e| anyhow::anyhow!("{e}"))?;
            self.redo.clear();
            return Ok(p);
        }
        let p = self.apply(project, op)?;
        self.open = true;
        Ok(p)
    }

    /// The project before the last change, or `None`.
    pub fn undo(&mut self, project: &Project) -> Option<Project> {
        self.open = false;
        let op = self.undo.pop()?;
        match op.apply(project) {
            Ok((p, back)) => {
                self.redo.push(back);
                Some(p)
            }
            // The stack does not fit the project: forget it.
            Err(_) => {
                self.clear();
                None
            }
        }
    }

    /// The project after the last undone change, or `None`.
    pub fn redo(&mut self, project: &Project) -> Option<Project> {
        self.open = false;
        let op = self.redo.pop()?;
        match op.apply(project) {
            Ok((p, back)) => {
                self.undo.push(back);
                Some(p)
            }
            Err(_) => {
                self.clear();
                None
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The number of steps on the undo stack.
    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.open = false;
    }
}
