//! The MCP tools of the objects of the project in the window:
//! `list_objects`, `add_object`, `set_object`, `place_object`,
//! `remove_object` and `set_scene`. The changes go through the session
//! (`cgeocad_session::project_objects`), as the changes of the window, and
//! into the working copy of the project by the autosave.

use super::*;
use cgeocad_scene::{Object, Source};
use cgeocad_session::project_objects::ObjectChange;

/// The internal call that sends the objects when the builds end.
pub(crate) const OBJECTS_WHEN_DONE: &str = "__objects";

/// The tools of this file.
pub(crate) const TOOLS: [&str; 5] = [
    "add_object",
    "set_object",
    "place_object",
    "remove_object",
    "set_scene",
];

const NO_PROJECT: &str = "No project is open. Call open_model first.";

/// Three numbers of the argument `key`, `None` when it is missing.
fn three(args: &Json, key: &str) -> Result<Option<[f64; 3]>, String> {
    let Some(v) = args.get(key).filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let a = (v.as_array())
        .filter(|a| a.len() == 3)
        .ok_or_else(|| format!("{key} must be 3 numbers"))?;
    let n = |i: usize| {
        a[i].as_f64()
            .ok_or_else(|| format!("{key} must be 3 numbers"))
    };
    Ok(Some([n(0)?, n(1)?, n(2)?]))
}

/// A text or null of the argument `key`: `None` when it is missing,
/// `Some(None)` for null.
fn text_or_null(args: &Json, key: &str) -> Result<Option<Option<String>>, String> {
    match args.get(key) {
        None => Ok(None),
        Some(Json::Null) => Ok(Some(None)),
        Some(Json::String(s)) => Ok(Some(Some(s.clone()))),
        Some(_) => Err(format!("{key} must be a text or null")),
    }
}

/// The values of the argument `values`.
fn values_of(args: &Json) -> Result<Map<String, Json>, String> {
    match args.get("values") {
        None | Some(Json::Null) => Ok(Map::new()),
        Some(Json::Object(m)) => Ok(m.clone()),
        Some(_) => Err("values must be an object of parameter names and values".into()),
    }
}

fn required_id(args: &Json) -> Result<String, String> {
    (args["id"].as_str())
        .map(str::to_string)
        .ok_or_else(|| "id is required".into())
}

impl App {
    /// The objects of the project: `ProjectSession::objects_json`, with the
    /// selected object, the objects that did not build and the project
    /// file.
    pub(crate) fn objects_json(&self) -> Result<Json, String> {
        let s = self.project.as_ref().ok_or(NO_PROJECT)?;
        let mut v = s.objects_json();
        v["selected"] = json!(self.object);
        v["file"] = json!(s.file());
        v["unsaved"] = json!(s.is_temp());
        v["not_built"] = (self.scene.errors.iter())
            .map(|(id, e)| json!({ "id": id, "error": e }))
            .collect();
        Ok(v)
    }

    /// True when the scene in the view has the current project.
    pub(crate) fn objects_busy(&self) -> bool {
        self.rendering() || !self.scene_ready()
    }

    /// The objects now, or after the builds with `wait`.
    pub(crate) fn objects_after(&mut self, args: &Json, reply: &Reply) -> Outcome {
        if flag(args, "wait", true) {
            self.later(OBJECTS_WHEN_DONE, reply);
            Ok(None)
        } else {
            self.objects_json().map(Some)
        }
    }

    /// One of the `TOOLS`.
    pub(crate) fn object_tool(&mut self, tool: &str, args: &Json, reply: &Reply) -> Outcome {
        if self.project.is_none() {
            return Err(NO_PROJECT.into());
        }
        // The edits of the window go into the project first.
        self.flush_autosave();
        self.store_values();
        match tool {
            "add_object" => self.add_object_tool(args, reply),
            "set_object" => self.set_object_tool(args, reply),
            "place_object" => {
                let id = required_id(args)?;
                let (at, turn) = (three(args, "at")?, three(args, "turn")?);
                let s = self.project.as_mut().ok_or(NO_PROJECT)?;
                s.place_object(&id, at, turn)
                    .map_err(|e| format!("{e:#}"))?;
                self.work_at = Some(Instant::now());
                self.note(format!("placed {id}"));
                self.objects_json().map(Some)
            }
            "remove_object" => {
                let id = required_id(args)?;
                let s = self.project.as_mut().ok_or(NO_PROJECT)?;
                s.remove_object(&id).map_err(|e| format!("{e:#}"))?;
                self.work_at = Some(Instant::now());
                if id == self.object {
                    self.show_again();
                }
                self.note(format!("removed {id}"));
                self.objects_json().map(Some)
            }
            "set_scene" => {
                let id = required_id(args)?;
                let s = self.project.as_ref().ok_or(NO_PROJECT)?;
                if s.project().scene(&id).is_none() {
                    return Err(format!("The project has no scene {id}."));
                }
                self.switch_scene(&id);
                self.note(format!("scene {id}"));
                self.objects_after(args, reply)
            }
            _ => Err(format!("Unknown tool {tool}.")),
        }
    }

    pub(crate) fn add_object_tool(&mut self, args: &Json, reply: &Reply) -> Outcome {
        let s = self.project.as_mut().ok_or(NO_PROJECT)?;
        let source = match (args.get("file"), three(args, "box")?) {
            (Some(f), None) => {
                let path = PathBuf::from(f.as_str().ok_or("file must be a text")?);
                if !path.is_absolute() {
                    return Err(format!("file must be absolute, got {}", path.display()));
                }
                s.source_for(&path).map_err(|e| format!("{e:#}"))?
            }
            (None, Some(size)) if size.iter().all(|v| *v > 0.0) => Source::Box { size },
            (None, Some(_)) => return Err("box must be 3 numbers above 0".into()),
            _ => return Err("Give file or box.".into()),
        };
        let mut o = Object::new(args["id"].as_str().unwrap_or(""), source);
        o.name = args["name"].as_str().map(str::to_string);
        if let Some(at) = three(args, "at")? {
            o.place.at = at;
        }
        if let Some(turn) = three(args, "turn")? {
            o.place.turn = turn;
        }
        let change = ObjectChange {
            set: text_or_null(args, "set")?,
            material: text_or_null(args, "material")?,
            values: values_of(args)?,
            ..ObjectChange::default()
        };
        let id = s.add_object(o).map_err(|e| format!("{e:#}"))?;
        // A wrong set, material or value takes the object away again.
        if let Err(e) = s.change_object(&id, change) {
            s.undo();
            return Err(format!("{e:#}"));
        }
        self.work_at = Some(Instant::now());
        if flag(args, "select", true) {
            self.select_object(&id);
        }
        self.note(format!("added {id}"));
        self.objects_after(args, reply)
    }

    pub(crate) fn set_object_tool(&mut self, args: &Json, reply: &Reply) -> Outcome {
        let id = required_id(args)?;
        let change = ObjectChange {
            name: text_or_null(args, "name")?,
            set: text_or_null(args, "set")?,
            material: text_or_null(args, "material")?,
            values: values_of(args)?,
        };
        let s = self.project.as_mut().ok_or(NO_PROJECT)?;
        s.change_object(&id, change).map_err(|e| format!("{e:#}"))?;
        self.work_at = Some(Instant::now());
        if id == self.object {
            // The window shows the new set and values.
            self.show_again();
        } else if flag(args, "select", false) {
            self.select_object(&id);
        }
        self.note(format!("changed {id}"));
        self.objects_after(args, reply)
    }
}
