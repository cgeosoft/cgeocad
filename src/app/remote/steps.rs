//! The MCP tools of the mesh steps in the window (`crate::mcp_steps` has their definitions): `sculpt_guide`,
//! `list_steps`, `add_step`, `set_step` and `remove_step`. A change goes through the session as one undo step,
//! as a change in the Sculpt tab, and the object builds again. The answer comes after the build, with the
//! findings of the steps.
//!
//! An agent cannot include a plugin. A step of a plugin that the model does not include is saved, and the window
//! asks the user to include the plugin.

use super::*;
use cgeocad_scene::Step;

/// The internal call that sends the steps when the build ends.
pub(crate) const STEPS_WHEN_DONE: &str = "__steps";

/// The plugin of a step without a `plugin` key.
const DEFAULT_PLUGIN: &str = "sculpt";

fn index_of(args: &Json, key: &str, len: usize) -> Result<Option<usize>, String> {
    match args.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(v) => {
            let i = v
                .as_u64()
                .ok_or_else(|| format!("{key} must be a number from 0"))?
                as usize;
            if i >= len {
                return Err(format!(
                    "{key} must be below {len}: the object has {len} steps"
                ));
            }
            Ok(Some(i))
        }
    }
}

impl App {
    /// One of `crate::mcp_steps::NAMES`.
    pub(crate) fn steps_tool(&mut self, tool: &str, args: &Json, reply: &Reply) -> Outcome {
        if tool == "sculpt_guide" {
            return Ok(Some(guide()));
        }
        if self.project.is_none() {
            return Err("No project is open. Call open_model first.".into());
        }
        // The edits of the window go into the project first.
        self.flush_autosave();
        self.store_values();
        if let Some(id) = args.get("object").and_then(Json::as_str) {
            let s = self.project.as_ref().ok_or("No project is open.")?;
            let o = s
                .project()
                .object(id)
                .ok_or_else(|| format!("The project has no object {id}."))?;
            if !matches!(o.source, cgeocad_scene::Source::Scad { .. }) {
                return Err(format!(
                    "The object {id} is not an OpenSCAD object. Only an OpenSCAD object has steps."
                ));
            }
            self.select_object(id);
        }
        let mut steps = self.object_steps();
        match tool {
            "list_steps" => return self.steps_after(args, reply),
            "add_step" => {
                let step = step_of(args.get("step"), None, self.plugins.host.registry())?;
                let at = match args.get("at").and_then(Json::as_u64) {
                    Some(i) => (i as usize).min(steps.len()),
                    None => steps.len(),
                };
                steps.insert(at, step);
            }
            "set_step" => {
                let i = index_of(args, "index", steps.len())?.ok_or("index is required")?;
                if let Some(v) = args.get("step").filter(|v| !v.is_null()) {
                    steps[i] = step_of(Some(v), Some(&steps[i]), self.plugins.host.registry())?;
                }
                if let Some(to) = index_of(args, "at", steps.len())? {
                    let s = steps.remove(i);
                    steps.insert(to, s);
                }
            }
            "remove_step" => {
                let i = index_of(args, "index", steps.len())?.ok_or("index is required")?;
                steps.remove(i);
            }
            _ => return Err(format!("Unknown tool {tool}.")),
        }
        self.set_steps(steps)?;
        self.note(tool.replace('_', " "));
        self.steps_after(args, reply)
    }

    pub(crate) fn steps_after(&mut self, args: &Json, reply: &Reply) -> Outcome {
        if flag(args, "wait", true) {
            self.later(STEPS_WHEN_DONE, reply);
            Ok(None)
        } else {
            Ok(Some(self.steps_json()))
        }
    }

    /// The steps of the selected object with the results of the last build.
    pub(crate) fn steps_json(&self) -> Json {
        let host = &self.plugins.host;
        let state = host.step_state();
        let steps: Vec<Json> = (self.object_steps().iter().enumerate())
            .map(|(i, s)| {
                let mut v = s.to_json();
                v["index"] = json!(i);
                v
            })
            .collect();
        let mut parts: Vec<String> = Vec::new();
        for f in &host.input().facts {
            if let Some(n) = f.data.get("name").and_then(Json::as_str)
                && !n.is_empty()
                && !parts.iter().any(|p| p == n)
            {
                parts.push(n.to_string());
            }
        }
        let findings: Vec<&str> = (state.results.iter())
            .flat_map(|r| r.1.iter().map(|f| f.text.as_str()))
            .collect();
        let report: Map<String, Json> = (state.results.iter())
            .map(|(p, _, r)| (p.clone(), r.clone()))
            .collect();
        let mut missing: Vec<String> = Vec::new();
        for s in self.object_steps() {
            if !host.reshapes(&s.plugin) && !missing.contains(&s.plugin) {
                missing.push(s.plugin.clone());
            }
        }
        let mut v = json!({
            "object": self.object,
            "steps": steps,
            "parts": parts,
            "findings": findings,
            "report": report,
        });
        if !missing.is_empty() {
            let names: Vec<String> = missing.iter().map(|p| self.plugin_name(p)).collect();
            v["not_included"] = json!(missing);
            v["note"] = json!(format!(
                "The model does not include the plugin {}. The steps are saved, but they do not run. \
                 The window asks the user to include it: tell the user to click Include.",
                names.join(" and ")
            ));
        }
        v
    }
}

/// The text of the guide of the sculpt plugin.
fn guide() -> Json {
    let reg = cgeocad_plugin_host::Registry::builtin();
    let text = (cgeocad_plugin_host::prompts(&reg).into_iter())
        .find(|p| p.plugin == "sculpt")
        .map(|p| p.text)
        .unwrap_or_default();
    json!({ "guide": text })
}

/// A step from the argument `step`. With `old`, the keys of `step` replace the keys of the old step, and a key
/// with null removes it.
fn step_of(
    v: Option<&Json>,
    old: Option<&Step>,
    reg: &cgeocad_plugin_host::Registry,
) -> Result<Step, String> {
    let m = v
        .and_then(Json::as_object)
        .ok_or("step must be an object: name, on, detail and ops")?;
    let mut out = old.map_or_else(Map::new, |s| {
        s.to_json().as_object().cloned().unwrap_or_default()
    });
    for (k, x) in m {
        if x.is_null() {
            out.remove(k);
        } else {
            out.insert(k.clone(), x.clone());
        }
    }
    out.entry("plugin").or_insert_with(|| json!(DEFAULT_PLUGIN));
    out.remove("index");
    if let Some(ops) = out.get("ops")
        && !ops.is_array()
    {
        return Err(
            "ops must be a list of operations, for example [{ \"op\": \"smooth\" }]".into(),
        );
    }
    let plugin = out.get("plugin").and_then(Json::as_str).unwrap_or("");
    let known = reg.get(plugin).is_some_and(|p| p.manifest.reshape);
    if !known {
        return Err(format!("CgeoCAD has no plugin {plugin} with mesh steps."));
    }
    Step::from_json(&Json::Object(out)).ok_or_else(|| "the step needs a plugin".into())
}
