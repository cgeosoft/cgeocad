use super::*;

impl App {
    /// `get_parts_list`, `get_checks` and `get_units`.
    /// A model without marks gives empty lists.
    pub(crate) fn marks_json(&self, tool: &str) -> Result<Json, String> {
        use cgeocad_session::marked::{checks_json, parts_list_json, units_json};
        self.need_model()?;
        let report = self.marks.as_ref().map(|m| &m.marks.report);
        let mut v = match (tool, report) {
            ("get_parts_list", Some(_)) => parts_list_json(&self.shown_list().unwrap_or_default()),
            ("get_parts_list", None) => json!({ "rows": [] }),
            ("get_checks", Some(_)) => checks_json(&self.shown_checks()),
            ("get_checks", None) => json!({ "findings": [] }),
            (_, Some(r)) => units_json(&r.model.units),
            (_, None) => json!({ "units": [] }),
        };
        if report.is_none() {
            v["note"] = json!("The model has no marks of the CgeoCAD library.");
        }
        Ok(v)
    }

    /// `set_unit`: one value of one unit. It goes to `units` in the data of the model
    /// file of the model, and the model builds again. The `.scad` file does
    /// not change. A null value removes it: the model takes its default.
    pub(crate) fn set_unit_tool(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.need_model()?;
        let unit = args["unit"].as_str().ok_or("unit must be a unit id")?;
        let key = args["key"]
            .as_str()
            .ok_or("key must be the key of a field")?;
        let value = match &args["value"] {
            Json::Null => None,
            v @ (Json::Number(_) | Json::Bool(_) | Json::String(_)) => Some(v.clone()),
            _ => return Err("value must be a number, a bool, a text or null".into()),
        };
        self.set_unit_value(unit, key, value)?;
        self.note(format!("unit {unit}: {key}"));
        if flag(args, "wait", true) {
            self.later(UNITS_WHEN_DONE, reply);
            Ok(None)
        } else {
            self.marks_json("get_units").map(Some)
        }
    }

    pub(crate) fn need_model(&self) -> Result<PathBuf, String> {
        self.file
            .clone()
            .ok_or_else(|| "No model is open. Call open_model first.".to_string())
    }

    /// The mesh for exports and images: it must match the current values.
    pub(crate) fn current_mesh(&self) -> Result<Arc<Mesh>, String> {
        self.need_model()?;
        if let Some(e) = &self.error {
            return Err(format!(
                "The last build failed, so the mesh is out of date: {e}"
            ));
        }
        if self.dirty_since.is_some() {
            return Err("The values changed after the last build. Call build first.".into());
        }
        self.mesh
            .clone()
            .ok_or_else(|| "The model has no mesh yet. Call build first.".to_string())
    }

    pub(crate) fn state(&self) -> Json {
        let status = if self.no_manifold.is_some() {
            "no openscad with manifold"
        } else if self.file.is_none() {
            "no model"
        } else if self.job.is_some() {
            "building"
        } else if self.error.is_some() {
            "failed"
        } else if self.dirty_since.is_some() {
            "needs build"
        } else if self.mesh.is_some() {
            "ready"
        } else {
            "idle"
        };
        let mesh = match (&self.mesh, &self.info) {
            (Some(m), Some(i)) => {
                let s = i.bounds.size();
                json!({
                    "size_mm": [s.x, s.y, s.z],
                    "min_mm": i.bounds.min.to_array(),
                    "max_mm": i.bounds.max.to_array(),
                    "volume_mm3": i.volume,
                    "triangles": m.triangles.len(),
                    "open_edges": i.open_edges,
                })
            }
            _ => Json::Null,
        };
        let changed: Map<String, Json> = self
            .params
            .iter()
            .filter(|p| p.changed())
            .map(|p| (p.name.clone(), params::to_json(&p.value)))
            .collect();
        let mode = crate::app::tabs::name_of(&self.tab);
        let lines: Vec<&str> = self.log.lines().collect();
        let log = lines[lines.len().saturating_sub(LOG_LINES)..].join("\n");
        let parts = self.assembly.as_ref().map_or(&[][..], |a| &a.parts[..]);
        let v = &self.view3d;
        let explode = if parts.is_empty() {
            json!({ "on": v.explode, "axis": v.explode_axis.name() })
        } else {
            let (distance, range) = v.explode_distance(parts);
            json!({
                "on": v.explode,
                "distance_mm": distance,
                "max_mm": range.max,
                "axis": v.explode_axis.name(),
            })
        };
        let project = self.project.as_ref().map(|s| {
            let objects: Vec<Json> = (s.objects().into_iter())
                .map(|v| json!({ "id": v.id, "name": v.label, "type": v.source.type_name() }))
                .collect();
            json!({
                "file": s.file(),
                "title": self.project_name(),
                "unsaved": s.is_temp(),
                "changed": !s.is_temp() && s.is_dirty(),
                "restore_offered": self.work_offer.is_some(),
                "object": self.object,
                "objects": objects,
                "scene": s.scene_id(),
                "all_objects": self.show_all,
                "scene_shown": self.scene_shown(),
                "not_built": self.scene.errors.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            })
        });
        json!({
            "file": self.file,
            "project": project,
            "status": status,
            "error": self.error,
            "build_seconds": self.last_time.map(|t| t.as_secs_f32()),
            "auto_build": self.auto_render,
            "mesh": mesh,
            "parameter_count": self.params.len(),
            "changed_params": changed,
            "parameter_sets": {
                "file": self.project.as_ref().and_then(|s| s.file()),
                "model": self.def_place.model,
                "names": self.sets,
                "active": self.active_set,
                "edited": self.set_edited,
                "active_description": self.active_set.as_deref()
                    .and_then(|n| self.def.set(n)).and_then(|s| s.description.clone()),
            },
            "definition": {
                "file": self.project.as_ref().and_then(|s| s.file()),
                "model": self.def_place.model,
                "exists": self.project.is_some(),
                "title": self.def.meta.title,
                "description": self.def.meta.description,
                "problems": self.def_notes,
            },
            "mode": mode,
            "wireframe": self.wireframe,
            "grid": self.grid,
            "projection": projection_name(self.ortho),
            "layers": self.opt.view == optimize_tab::PlateView::Layers,
            "parts": parts.iter().filter(|p| !p.reference).count(),
            "reference_parts": parts.iter().filter(|p| p.reference).count(),
            "part_colors": v.part_colors,
            "explode": explode,
            "section": v.section.to_json(self.section_space()),
            "plate_copies": self.plate_copies(),
            "render": {
                "running": self.photo_on,
                "samples": self.photo_samples(),
                "of": self.photo.samples,
            },
            "log": log,
        })
    }
}
