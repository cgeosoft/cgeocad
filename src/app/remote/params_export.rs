use super::*;

impl App {
    pub(crate) fn set_params(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.need_model()?;
        let values = args["values"]
            .as_object()
            .ok_or("values must be an object")?;
        if values.is_empty() {
            return Err("values is empty".into());
        }
        // Check all values first: a rejected call changes nothing.
        let mut fresh = Vec::with_capacity(values.len());
        let mut errors = Vec::new();
        for (name, v) in values {
            match self.params.iter().position(|p| p.name == *name) {
                Some(i) => match params::from_json(&self.params[i], v) {
                    Ok(value) => fresh.push((i, value)),
                    Err(e) => errors.push(format!("{name}: {e}")),
                },
                None => errors.push(format!("{name}: not a Customizer parameter")),
            }
        }
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        for (i, value) in fresh {
            self.params[i].value = value;
        }
        self.mark_set_edited();
        let names: Vec<&str> = values.keys().map(String::as_str).collect();
        self.note(format!("changed {}", names.join(", ")));
        // "render" is the name of the flag before 0.7.
        if flag(args, "build", flag(args, "render", true)) {
            self.start_render();
            self.state_after(args, reply)
        } else {
            self.dirty_since = Some(Instant::now());
            Ok(Some(self.state()))
        }
    }

    pub(crate) fn reset_params(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.need_model()?;
        match args["names"].as_array() {
            Some(names) => {
                let mut wanted = Vec::new();
                for n in names {
                    let n = n.as_str().ok_or("names must be strings")?;
                    if !self.params.iter().any(|p| p.name == n) {
                        return Err(format!("{n}: not a Customizer parameter"));
                    }
                    wanted.push(n);
                }
                for p in &mut self.params {
                    if wanted.contains(&p.name.as_str()) {
                        p.value = p.default.clone();
                    }
                }
            }
            None => {
                for p in &mut self.params {
                    p.value = p.default.clone();
                }
            }
        }
        self.mark_set_edited();
        self.note("reset parameters".into());
        self.start_render();
        self.state_after(args, reply)
    }

    pub(crate) fn load_set(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.need_model()?;
        self.flush_autosave();
        let name = args["name"].as_str().map(String::from);
        let mut skipped = Vec::new();
        match &name {
            None => {
                for p in &mut self.params {
                    p.value = p.default.clone();
                }
            }
            Some(n) => {
                self.reload_sets();
                if !self.sets.contains(n) {
                    return Err(format!("No parameter set named {n}."));
                }
                skipped = self.apply_named_set(n)?;
            }
        }
        self.set_active(name);
        if !skipped.is_empty() {
            self.note(format!("skipped {}", skipped.join(", ")));
        }
        self.start_render();
        self.state_after(args, reply)
    }

    pub(crate) fn save_set(&mut self, args: &Json) -> Outcome {
        self.need_model()?;
        let name = args["name"].as_str().unwrap_or("").trim().to_string();
        if name.is_empty() {
            return Err("name is required".into());
        }
        if self.sets.contains(&name) && !flag(args, "overwrite", false) {
            return Err(format!("Set {name} exists. Set overwrite to replace it."));
        }
        self.flush_autosave();
        let place = self.work_place()?;
        presets::save(&place, &name, &self.params).map_err(|e| format!("{e:#}"))?;
        self.load_def();
        self.set_active(Some(name.clone()));
        self.note(format!("saved set {name}"));
        let file = self.project.as_ref().and_then(|s| s.file());
        Ok(Some(json!({ "saved": name, "file": file })))
    }

    /// `export_model`: STL and 3MF write the plate as the window does, STEP
    /// writes the model, and `slicer` writes a multicolor 3MF.
    pub(crate) fn export_to(&mut self, args: &Json, reply: &Reply) -> Outcome {
        let mesh = self.current_mesh()?;
        let target = absolute(args)?;
        let fmt = Format::from_path(&target).ok_or("The path must end in .stl, .3mf or .step.")?;
        let meta = self.export_meta();
        let slicer = match args["slicer"].as_str() {
            Some(name) => Some(
                export::Slicer::from_name(name)
                    .ok_or_else(|| format!("slicer must be prusa or orca, got {name}"))?,
            ),
            None => None,
        };
        if !args["plate"].is_null() {
            return Err(
                "plate is not an argument now. CgeoCAD puts all parts on one plate, and the slicer \
                 arranges them on its plates."
                    .into(),
            );
        }
        let overwrite = flag(args, "overwrite", false);
        // The file must pass the checks of `output` again when the export
        // thread writes it.
        let check = move |p: &std::path::Path| -> Result<(), String> {
            if p.symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink())
            {
                return Err(format!("{} is a symbolic link", p.display()));
            }
            if p.exists() && !overwrite {
                return Err(format!(
                    "{} exists. Set overwrite to replace it.",
                    p.display()
                ));
            }
            Ok(())
        };
        output(args)?;
        let only = self.opt.state.only.clone();
        let source = match (slicer, fmt) {
            (Some(_), _) => None,
            (None, Format::Step) if only.is_none() => None,
            _ => Some(self.plate_source()?),
        };
        let job = match slicer {
            Some(_) if self.stepped => return Err(crate::app::steps::ONE_MESH.into()),
            Some(_) => {
                let file = self.file.clone().ok_or("No model is open.")?;
                Some((file, self.cfg.clone(), self.params.clone()))
            }
            None => None,
        };
        self.note(format!("exporting {}", target.display()));
        let reply = reply.clone();
        std::thread::spawn(move || {
            let mut too_large: Vec<String> = Vec::new();
            let written: Result<(), String> = match (job, slicer, source) {
                (Some((file, cfg, params)), Some(slicer), _) => {
                    let cancel = Arc::new(AtomicBool::new(false));
                    crate::parts::render(&cfg, &file, &params, &cancel)
                        .and_then(|parts| export::write_parts(&target, &parts, &meta, slicer))
                        .map_err(|e| e.to_string())
                }
                (_, _, None) => export::write(&target, &mesh, &meta).map_err(|e| e.to_string()),
                (_, _, Some(src)) if fmt == Format::Step => src.outcome().and_then(|o| {
                    let m = optimize_tab::only_mesh(&o, only.as_deref().unwrap_or_default())?;
                    export::write(&target, &m, &meta).map_err(|e| e.to_string())
                }),
                (_, _, Some(src)) => src.outcome().and_then(|o| {
                    optimize_tab::write_plate(&target, &o, &meta, check)?;
                    too_large = o.too_large().iter().map(|s| s.to_string()).collect();
                    Ok(())
                }),
            };
            let r = written.map(|()| {
                let bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
                let mut v = json!({ "path": target, "bytes": bytes });
                // Parts that are too large for the print area are in the
                // file, but the printer cannot print them.
                if !too_large.is_empty() {
                    v["too_large"] = json!(too_large);
                    v["note"] = json!("These print parts are too large for the print area. Split or turn them with set_optimize.");
                }
                v
            });
            let _ = reply.send(r);
        });
        Ok(None)
    }
}
