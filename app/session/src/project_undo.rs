//! Undo and redo of project changes (PLAN.md, section 13: undo for places,
//! values, units and project changes). Each `Op` is one step. The stack
//! keeps the inverse changes that `Op::apply` gives.

use anyhow::Result;
use cocad_scene::Project;
use cocad_scene::ops::Op;

/// The number of steps that the undo stack keeps.
pub const UNDO_LIMIT: usize = 200;

/// The undo and redo stacks.
#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<Op>,
    redo: Vec<Op>,
    limit: usize,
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
        Ok(p)
    }

    /// The project before the last change, or `None`.
    pub fn undo(&mut self, project: &Project) -> Option<Project> {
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
    }
}
