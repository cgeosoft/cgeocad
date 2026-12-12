//! Runs MCP tool calls inside the window. `crate::mcp` receives them.
//!
//! Calls run on the UI thread in `App::poll`. A call that needs the mesh of a
//! finished build stays in the queue until the build ends or `WAIT` passes.
//! Slow work (exports, photos) runs on its own thread, which sends the reply.

use crate::app::*;
use crate::mcp::{Request, base64};
use objects::OBJECTS_WHEN_DONE;

mod objects;
mod params_export;
mod state;
mod steps;
mod view_render;
use serde_json::{Map, Value as Json, json};
use std::sync::mpsc::Sender;

/// Longest wait in the queue. MCP clients often give up after 60 seconds.
const WAIT: Duration = Duration::from_secs(45);
const PHOTO_WAIT: Duration = Duration::from_secs(40);
const MAX_IMAGE_SIDE: u64 = 7680;
/// Image results must stay small: clients limit the size of a tool result.
const MAX_VIEW_SIDE: u64 = 1024;
const MAX_SAMPLES: u64 = 4096;
const LOG_LINES: usize = 60;

/// Internal calls: send the state, the slice result or the Optimize state
/// when the work ends.
const STATE_WHEN_DONE: &str = "__state";
const SLICE_WHEN_DONE: &str = "__slice";
const OPTIMIZE_WHEN_DONE: &str = "__optimize";
const UNITS_WHEN_DONE: &str = "__units";

pub(crate) struct Pending {
    req: Request,
    deadline: Instant,
}

type Reply = Sender<Result<Json, String>>;
/// `None` means that the reply comes later.
type Outcome = Result<Option<Json>, String>;

pub(super) fn flag(args: &Json, name: &str, default: bool) -> bool {
    args[name].as_bool().unwrap_or(default)
}

pub(super) fn absolute(args: &Json) -> Result<PathBuf, String> {
    let s = args["path"].as_str().ok_or("path is required")?;
    let p = PathBuf::from(s);
    if p.is_absolute() {
        Ok(p)
    } else {
        Err(format!("path must be absolute, got {s}"))
    }
}

pub(super) fn has_ext(p: &std::path::Path, ext: &str) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// An absolute output path that may be written. A symbolic link is refused,
/// because it can point at a file that the caller did not name.
pub(super) fn output(args: &Json) -> Result<PathBuf, String> {
    let p = absolute(args)?;
    if p.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        return Err(format!("{} is a symbolic link", p.display()));
    }
    if p.exists() && !flag(args, "overwrite", false) {
        return Err(format!(
            "{} exists. Set overwrite to replace it.",
            p.display()
        ));
    }
    Ok(p)
}

pub(super) fn view_angles(args: &Json) -> Result<Option<(f32, f32)>, String> {
    let Some(name) = args["view"].as_str() else {
        return Ok(None);
    };
    VIEWS
        .iter()
        .find(|(l, _, _)| l.eq_ignore_ascii_case(name))
        .map(|(_, y, p)| Some((*y, *p)))
        .ok_or_else(|| format!("Unknown view {name}. Use iso, top, front or right."))
}

pub(super) fn side(args: &Json, name: &str, default: u64, max: u64) -> Result<usize, String> {
    match args[name].as_u64().unwrap_or(default) {
        v if (1..=max).contains(&v) => Ok(v as usize),
        v => Err(format!("{name} must be 1 to {max}, got {v}")),
    }
}

#[allow(unused_imports)]
pub(crate) use view_render::{parallel_of, projection_name};

impl App {
    /// Starts or stops the listener to match the saved setting.
    pub(crate) fn sync_server(&mut self, ctx: &egui::Context) {
        if !self.cfg.mcp {
            self.server = None;
            self.pending.clear();
        } else if self.server.is_none() {
            let ctx = ctx.clone();
            match crate::mcp::serve(move || ctx.request_repaint()) {
                Ok(s) => self.server = Some(s),
                Err(e) => {
                    self.toast = Some((format!("MCP server: {e}"), Instant::now()));
                    eprintln!("mcp: {e}");
                }
            }
        }
    }

    /// Takes new tool calls and runs those that are ready.
    pub(crate) fn run_commands(&mut self) {
        if let Some(server) = &self.server {
            while let Ok(req) = server.requests.try_recv() {
                self.pending.push(Pending {
                    req,
                    deadline: Instant::now() + WAIT,
                });
            }
        }
        for p in std::mem::take(&mut self.pending) {
            let busy = self.busy_for(&p.req.tool);
            if (busy || self.parts_wait(&p.req.tool)) && Instant::now() < p.deadline {
                self.pending.push(p);
                continue;
            }
            let Request { tool, args, reply } = p.req;
            let out = if busy && tool != STATE_WHEN_DONE && tool != OBJECTS_WHEN_DONE {
                Err("The app is still busy. Call get_state and try again later.".into())
            } else {
                self.exec(&tool, &args, &reply)
            };
            match out {
                Ok(Some(v)) => {
                    let _ = reply.send(Ok(v));
                }
                Ok(None) => {}
                Err(e) => {
                    let _ = reply.send(Err(e));
                }
            }
        }
    }

    pub(crate) fn rendering(&self) -> bool {
        self.job.is_some()
            || self.union_job.is_some()
            || (self.auto_render && self.dirty_since.is_some())
    }

    pub(crate) fn busy_for(&self, tool: &str) -> bool {
        match tool {
            SLICE_WHEN_DONE => {
                self.rendering()
                    || self.optimize_waits()
                    || self.slice_job.is_some()
                    || (self.opt.outcome.is_some() && self.sliced_for != self.plate_key())
            }
            OPTIMIZE_WHEN_DONE | "get_optimize" => self.rendering() || self.optimize_waits(),
            // The plate needs the parts.
            "export_model" => self.rendering() || self.parts_job.is_some(),
            // The selected object and the other objects of the scene.
            OBJECTS_WHEN_DONE => self.objects_busy(),
            steps::STEPS_WHEN_DONE => self.rendering(),
            STATE_WHEN_DONE | "save_photo" | "view_model" | "slice" | UNITS_WHEN_DONE
            | "get_parts_list" | "get_checks" | "get_units" | "set_unit" => self.rendering(),
            t if crate::mcp_plugins::is_plugin_tool(t) => self.rendering(),
            _ => false,
        }
    }

    /// A waiting tool call needs the Optimize outcome: the pipeline runs
    /// also outside the Optimize tab.
    pub(crate) fn tool_needs_outcome(&self) -> bool {
        self.pending.iter().any(|p| {
            matches!(
                p.req.tool.as_str(),
                "get_optimize" | OPTIMIZE_WHEN_DONE | SLICE_WHEN_DONE
            )
        })
    }

    /// A waiting tool call needs the slice of the plate.
    pub(crate) fn tool_needs_slice(&self) -> bool {
        self.pending.iter().any(|p| p.req.tool == SLICE_WHEN_DONE)
    }

    /// Images show the part colors and the explode of the window. While the
    /// parts of the mesh are not ready, they wait. After `WAIT`, they use
    /// the parts that the view shows.
    pub(crate) fn parts_wait(&self, tool: &str) -> bool {
        matches!(tool, "view_model" | "save_photo")
            && self.parts_job.is_some()
            && self.view3d.shows_parts()
    }

    pub(crate) fn later(&mut self, tool: &str, reply: &Reply) {
        self.pending.push(Pending {
            req: Request {
                tool: tool.to_string(),
                args: Json::Null,
                reply: reply.clone(),
            },
            deadline: Instant::now() + WAIT,
        });
    }

    pub(crate) fn state_after(&mut self, args: &Json, reply: &Reply) -> Outcome {
        if flag(args, "wait", true) {
            self.later(STATE_WHEN_DONE, reply);
            Ok(None)
        } else {
            Ok(Some(self.state()))
        }
    }

    pub(crate) fn note(&mut self, msg: String) {
        self.toast = Some((format!("MCP: {msg}"), Instant::now()));
    }

    pub(crate) fn exec(&mut self, tool: &str, args: &Json, reply: &Reply) -> Outcome {
        // Without Manifold, CgeoCAD does not build. The window shows the steps.
        let builds = matches!(
            tool,
            "build"
                | "render"
                | "set_params"
                | "reset_params"
                | "load_parameter_set"
                | "export_model"
                | "view_model"
                | "save_photo"
                | "slice"
                | "get_optimize"
                | "set_optimize"
                | "add_object"
                | "set_object"
                | "set_scene"
                | "add_step"
                | "set_step"
                | "remove_step"
        );
        if builds && let Some((binary, probe)) = &self.no_manifold {
            let problem = openscad::problem(binary, probe).unwrap_or_default();
            return Err(format!(
                "{problem} CgeoCAD needs an OpenSCAD development snapshot with the Manifold \
                 backend: {}. The CgeoCAD window shows the steps.",
                openscad::SNAPSHOTS_URL
            ));
        }
        match tool {
            "get_state" | STATE_WHEN_DONE => Ok(Some(self.state())),
            "get_params" => {
                self.need_model()?;
                let list: Vec<Json> = self.params.iter().map(params::describe).collect();
                Ok(Some(json!({ "params": list })))
            }
            "get_source" => {
                let file = self.need_model()?;
                let source = std::fs::read_to_string(&file)
                    .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
                Ok(Some(json!({ "file": file, "source": source })))
            }
            "open_model" => {
                let path = absolute(args)?;
                if !has_ext(&path, "scad") && !has_ext(&path, "cgeocad") {
                    return Err("The path must end in .scad or .cgeocad.".into());
                }
                if !path.is_file() {
                    return Err(format!("{} is not a file", path.display()));
                }
                self.open(path.clone());
                if let Some(id) = args["object"].as_str() {
                    let known =
                        (self.project.as_ref()).is_some_and(|s| s.project().object(id).is_some());
                    if !known {
                        return Err(format!("The project has no object {id}."));
                    }
                    self.select_object(id);
                }
                let name = self.project_name().unwrap_or_else(|| self.stem());
                self.note(format!("opened {name}"));
                self.state_after(args, reply)
            }
            "new_model" => {
                let path = absolute(args)?;
                if !has_ext(&path, "scad") {
                    return Err("The path must end in .scad.".into());
                }
                if path.exists() {
                    return Err(format!(
                        "{} exists. Use open_model to open it.",
                        path.display()
                    ));
                }
                let source = args["source"].as_str();
                let path = crate::app::start::write_new(&path, source)
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                self.open(path);
                self.note(format!("new model {}", self.stem()));
                self.state_after(args, reply)
            }
            "set_params" => self.set_params(args, reply),
            "reset_params" => self.reset_params(args, reply),
            // "render" is the name before 0.7.
            "build" | "render" => {
                self.need_model()?;
                if self.file.as_deref().and_then(mtime) != self.mtime {
                    self.reload();
                } else {
                    self.start_render();
                }
                self.state_after(args, reply)
            }
            "load_parameter_set" => self.load_set(args, reply),
            "save_parameter_set" => self.save_set(args),
            "export_model" => self.export_to(args, reply),
            "view_model" => self.view_image(args, reply),
            "save_photo" => self.save_photo_to(args, reply),
            "slice" => self.slice_now(args, reply),
            SLICE_WHEN_DONE => self.slice_result().map(Some),
            "get_optimize" | OPTIMIZE_WHEN_DONE => self.optimize_json().map(Some),
            "set_optimize" => self.set_optimize(args, reply),
            "set_view" => self.view_change(args),
            "get_parts_list" | "get_checks" | "get_units" | UNITS_WHEN_DONE => {
                self.marks_json(tool).map(Some)
            }
            "set_unit" => self.set_unit_tool(args, reply),
            "list_objects" | OBJECTS_WHEN_DONE => self.objects_json().map(Some),
            t if objects::TOOLS.contains(&t) => self.object_tool(t, args, reply),
            steps::STEPS_WHEN_DONE => Ok(Some(self.steps_json())),
            t if crate::mcp_steps::NAMES.contains(&t) => self.steps_tool(t, args, reply),
            t if crate::mcp_plugins::is_plugin_tool(t) => self.plugin_tool(t, args).map(Some),
            _ => Err(format!("Unknown tool {tool}.")),
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/remote.rs"]
mod tests;
