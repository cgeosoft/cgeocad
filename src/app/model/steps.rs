//! The mesh steps of the selected object in the window (`cgeocad_session::steps`): the steps for the build job,
//! a change from a plugin tab or an MCP tool as one undo step, and the state of the steps for the plugin panels.

use crate::app::App;
use crate::app::marks_job::StepResults;
use cgeocad_plugin_host::{StepState, StepsChange};
use cgeocad_scene::{Source, Step};
use cgeocad_session::steps::steps_json;
use serde_json::json;
use std::time::Instant;

/// Why an object with steps has no export of each part: the parts build again without the steps.
pub(crate) const ONE_MESH: &str =
    "The sculpt steps change the whole object. Export it as one mesh.";

/// Puts the new steps of one plugin in place of its old steps. The steps of the other plugins keep their places.
/// More new steps go after the last old step of the plugin, or at the end.
pub(crate) fn merge_steps(old: &[Step], change: &StepsChange) -> Vec<Step> {
    let mut mine = (change.steps.iter())
        .filter_map(|v| {
            let mut v = v.clone();
            v["plugin"] = json!(change.plugin);
            Step::from_json(&v)
        })
        .collect::<Vec<_>>()
        .into_iter();
    let mut out = Vec::new();
    let mut after = None;
    for s in old {
        if s.plugin == change.plugin {
            if let Some(n) = mine.next() {
                out.push(n);
                after = Some(out.len());
            }
        } else {
            out.push(s.clone());
        }
    }
    let at = after.unwrap_or(out.len());
    out.splice(at..at, mine);
    out
}

impl App {
    /// The steps of the selected object. Only an OpenSCAD object has steps.
    pub(crate) fn object_steps(&self) -> Vec<Step> {
        (self.project.as_ref())
            .and_then(|s| s.project().object(&self.object))
            .filter(|o| matches!(o.source, Source::Scad { .. }))
            .map(|o| o.steps.clone())
            .unwrap_or_default()
    }

    /// Sets all steps of the selected object as one undo step, and builds it again.
    pub(crate) fn set_steps(&mut self, steps: Vec<Step>) -> Result<(), String> {
        self.flush_autosave();
        self.store_values();
        let s = self.project.as_mut().ok_or("No project is open.")?;
        s.set_steps(&self.object, steps)
            .map_err(|e| format!("{e:#}"))?;
        self.work_at = Some(Instant::now());
        self.share_steps(None);
        self.start_render();
        Ok(())
    }

    /// The new steps of a plugin from its tab.
    pub(crate) fn steps_from_panel(&mut self, change: StepsChange) {
        let steps = merge_steps(&self.object_steps(), &change);
        if let Err(e) = self.set_steps(steps) {
            self.fail(e);
        }
    }

    /// Gives the steps of the selected object to the plugins, with the results of a build (`None`: the results
    /// of the last build stay).
    pub(crate) fn share_steps(&mut self, results: Option<StepResults>) {
        let steps = steps_json(&self.object_steps());
        let host = &mut self.plugins.host;
        let results = results.unwrap_or_else(|| host.step_state().results.clone());
        host.set_steps(StepState { steps, results });
        self.plugins.panels.refresh();
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/steps.rs"]
mod tests;
