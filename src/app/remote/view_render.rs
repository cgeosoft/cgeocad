use super::*;

impl App {
    /// The model for images: the current mesh with the part colors and the
    /// explode of the window, as in the Render tab.
    pub(crate) fn current_model(&mut self) -> Result<pathtrace::Model, String> {
        let mesh = self.current_mesh()?;
        Ok(self.photo_model().unwrap_or_else(|| mesh.into()))
    }

    /// Starts a photo job that frames the whole model.
    pub(crate) fn photo_job_for(
        &mut self,
        model: pathtrace::Model,
        view: Option<(f32, f32)>,
        size: (usize, usize),
        samples: u32,
    ) -> pathtrace::Job {
        let (yaw, pitch) = view.unwrap_or((self.cam.yaw, self.cam.pitch));
        let aspect = size.0 as f32 / size.1 as f32;
        let cam = pathtrace::fit_camera(&model.mesh, yaw, pitch, aspect);
        let look = self.photo_look();
        self.photo_job(model, cam, look, size, samples)
    }

    pub(crate) fn view_image(&mut self, args: &Json, reply: &Reply) -> Outcome {
        let size = (
            side(args, "width", 640, MAX_VIEW_SIDE)?,
            side(args, "height", 480, MAX_VIEW_SIDE)?,
        );
        let samples = side(args, "samples", 24, MAX_SAMPLES)? as u32;
        let view = view_angles(args)?;
        let model = self.current_model()?;
        let job = self.photo_job_for(model, view, size, samples);
        let reply = reply.clone();
        std::thread::spawn(move || {
            let r = finish_photo(&job, samples).and_then(|n| {
                let f = job.frame.lock().unwrap();
                let png = pathtrace::png_bytes(&f).map_err(|e| e.to_string())?;
                Ok(json!({
                    "image": base64(&png),
                    "info": { "width": f.width, "height": f.height, "samples": n },
                }))
            });
            let _ = reply.send(r);
        });
        Ok(None)
    }

    pub(crate) fn save_photo_to(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.current_mesh()?;
        let path = output(args)?;
        if !has_ext(&path, "png") {
            return Err("The path must end in .png.".into());
        }
        let view = view_angles(args)?;
        let width = side(args, "width", self.photo.width as u64, MAX_IMAGE_SIDE)?;
        let height = side(args, "height", self.photo.height as u64, MAX_IMAGE_SIDE)?;
        let samples = side(args, "samples", self.photo.samples as u64, MAX_SAMPLES)? as u32;
        let color = match args["color"].as_str() {
            Some(c) => {
                let c = c.trim_start_matches('#');
                let n = u32::from_str_radix(c, 16)
                    .ok()
                    .filter(|_| c.len() == 6)
                    .ok_or_else(|| format!("color must be RRGGBB, got {c}"))?;
                Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
            }
            None => None,
        };
        let finish = match args["finish"].as_str() {
            None => None,
            Some("matte") => Some("matte"),
            Some("satin") => Some("satin"),
            Some("gloss") => Some("gloss"),
            Some(f) => return Err(format!("Unknown finish {f}. Use matte, satin or gloss.")),
        };
        let studio = match args["studio"].as_str() {
            None => None,
            Some("dark") => Some(pathtrace::Studio::Dark),
            Some("light") => Some(pathtrace::Studio::Light),
            Some(s) => return Err(format!("Unknown studio {s}. Use dark or light.")),
        };
        // Same values as the Render tab, so that the panel shows the result.
        let p = &mut self.photo;
        (p.width, p.height, p.samples) = (width, height, samples);
        p.color = color.unwrap_or(p.color);
        p.finish = finish.unwrap_or(p.finish);
        p.studio = studio.unwrap_or(p.studio);
        p.layer_lines = flag(args, "layer_lines", p.layer_lines);

        self.note(format!("rendering {}", path.display()));
        let model = self.current_model()?;
        let job = self.photo_job_for(model, view, (width, height), samples);
        let reply = reply.clone();
        std::thread::spawn(move || {
            let r = finish_photo(&job, samples).and_then(|n| {
                let f = job.frame.lock().unwrap();
                pathtrace::save_png(&path, &f).map_err(|e| e.to_string())?;
                Ok(json!({ "path": path, "width": f.width, "height": f.height, "samples": n }))
            });
            let _ = reply.send(r);
        });
        Ok(None)
    }

    pub(crate) fn slice_now(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.current_mesh()?;
        let mut s = self.settings;
        let num = |name: &str, min: f64, max: f64| -> Result<Option<f64>, String> {
            match args[name].as_f64() {
                Some(v) if (min..=max).contains(&v) => Ok(Some(v)),
                Some(v) => Err(format!("{name} must be {min} to {max}, got {v}")),
                None => Ok(None),
            }
        };
        s.layer_height = num("layer_height", 0.02, 2.0)?.map_or(s.layer_height, |v| v as f32);
        s.first_layer = num("first_layer", 0.02, 2.0)?.map_or(s.first_layer, |v| v as f32);
        s.line_width = num("line_width", 0.05, 3.0)?.map_or(s.line_width, |v| v as f32);
        s.walls = num("walls", 0.0, 50.0)?.map_or(s.walls, |v| v as u32);
        s.infill = num("infill", 0.0, 100.0)?.map_or(s.infill, |v| v as f32 / 100.0);
        s.solid_layers = num("solid_layers", 0.0, 100.0)?.map_or(s.solid_layers, |v| v as u32);
        s.speed = num("speed", 1.0, 1000.0)?.map_or(s.speed, |v| v as f32);
        if s != self.settings {
            self.settings = s;
            self.slice_for_rev = u64::MAX;
        }
        // The slice starts when the plate is ready (see `App::poll`).
        self.later(SLICE_WHEN_DONE, reply);
        Ok(None)
    }

    pub(crate) fn slice_result(&self) -> Result<Json, String> {
        if let Some(e) = &self.opt.error {
            return Err(format!("The print preparation failed: {e}"));
        }
        let r = self
            .sliced
            .as_ref()
            .filter(|_| self.sliced_for == self.plate_key() && self.outcome_current())
            .ok_or("The slice result is out of date. Call slice again.")?;
        let st = &r.stats;
        Ok(json!({
            "layers": st.layers,
            "path_m": st.path_mm / 1000.0,
            "filament_m": st.filament_m,
            "grams": st.grams,
            "print_minutes_rough": st.seconds / 60.0,
            "settings": {
                "layer_height": self.settings.layer_height,
                "first_layer": self.settings.first_layer,
                "line_width": self.settings.line_width,
                "walls": self.settings.walls,
                "infill": self.settings.infill * 100.0,
                "solid_layers": self.settings.solid_layers,
                "speed": self.settings.speed,
            },
        }))
    }

    /// `set_optimize`: merges a partial state into the Optimize state, then
    /// waits for the plate.
    pub(crate) fn set_optimize(&mut self, args: &Json, reply: &Reply) -> Outcome {
        self.need_model()?;
        let mut patch = args.as_object().cloned().unwrap_or_default();
        let wait = patch
            .remove("wait")
            .and_then(|w| w.as_bool())
            .unwrap_or(true);
        if patch.is_empty() {
            return Err(
                "Give one or more state keys: area, gap, only, fixes, parts, not_printed.".into(),
            );
        }
        self.apply_optimize(&Json::Object(patch))?;
        self.note("changed the Optimize values".into());
        if wait {
            self.later(OPTIMIZE_WHEN_DONE, reply);
            Ok(None)
        } else {
            Ok(Some(json!({ "state": self.opt.state.to_json() })))
        }
    }

    pub(crate) fn view_change(&mut self, args: &Json) -> Outcome {
        let mode = match args["mode"].as_str() {
            None => None,
            Some(m) => Some(
                crate::app::tabs::from_name(m)
                    .ok_or_else(|| format!("Unknown mode {m}. Use model, optimize or render."))?,
            ),
        };
        let tab_view = crate::app::tabs::view_of(mode.unwrap_or(self.tab.as_str()));
        let view = view_angles(args)?;
        let explode = match &args["explode"] {
            Json::Null => None,
            v => match v.as_f64() {
                Some(mm) if mm.is_finite() && mm >= 0.0 => Some(mm as f32),
                _ => {
                    return Err(format!(
                        "explode must be a distance in mm, 0 or more, got {v}"
                    ));
                }
            },
        };
        let axis = match args["explode_axis"].as_str() {
            None => None,
            Some(name) => Some(
                view3d::Axis::from_name(name)
                    .ok_or_else(|| format!("Unknown explode_axis {name}. Use all, x, y or z."))?,
            ),
        };
        // The section object replaces all cuts. The positions are in the
        // space of the tab: the bed in the Optimize tab, else the model.
        let mut section = self.view3d.section.clone();
        if !args["section"].is_null() {
            let space = crate::app::section::Space::of(tab_view);
            section.set_json(space, &args["section"])?;
        }
        // The Render tab starts no render by itself.
        let render = args["render"].as_bool();
        if render == Some(true) && tab_view != crate::app::tabs::TabView::Photo {
            return Err("render needs the Render tab. Give mode render too.".into());
        }
        if let Some(m) = mode {
            self.open_tab(m);
        }
        self.view3d.section = section;
        // As in the Explode card, a direction turns the explode on.
        if let Some(a) = axis {
            self.view3d.explode_axis = a;
            self.view3d.explode = true;
        }
        if let Some(mm) = explode {
            self.view3d.set_explode(mm);
        }
        if let Some((yaw, pitch)) = view {
            self.set_view(yaw, pitch);
        }
        if flag(args, "fit", false) {
            self.fit();
        }
        // After the fit: a turn on of All objects fits all objects when
        // the scene is built.
        if let Some(on) = args["all_objects"].as_bool() {
            self.set_show_all(on);
        }
        // After the view changes, so that the render is of the new view.
        match render {
            Some(true) => self.start_photo(),
            Some(false) => self.stop_photo(),
            None => {}
        }
        self.wireframe = flag(args, "wireframe", self.wireframe);
        self.grid = flag(args, "grid", self.grid);
        if let Some(name) = args["projection"].as_str() {
            self.ortho = parallel_of(name)?;
        }
        self.view3d.part_colors = flag(args, "part_colors", self.view3d.part_colors);
        if let Some(on) = args["layers"].as_bool() {
            self.opt.view = if on {
                optimize_tab::PlateView::Layers
            } else {
                optimize_tab::PlateView::Plate
            };
        }
        if let Some(l) = args["layer"].as_u64() {
            let top = self.sliced.as_ref().map_or(0, |s| s.layers.len());
            self.layer = (l as usize).clamp(1, top.max(1)) - 1;
        }
        Ok(Some(self.state()))
    }
}

/// Waits until the job has `samples`, or until `PHOTO_WAIT` passes.
/// Returns the samples in the frame.
pub(crate) fn finish_photo(job: &pathtrace::Job, samples: u32) -> Result<u32, String> {
    let until = Instant::now() + PHOTO_WAIT;
    loop {
        let n = job.frame.lock().unwrap().samples;
        if n >= samples || (n > 0 && Instant::now() >= until) {
            return Ok(n);
        }
        if Instant::now() >= until {
            return Err("The render made no sample in time. Use a smaller image.".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The name of the projection of the 3D view for the MCP tools.
pub(crate) fn projection_name(parallel: bool) -> &'static str {
    if parallel { "parallel" } else { "persp" }
}

/// True for the parallel projection, false for perspective. `iso` is the
/// old name of `parallel`: it is not the view `iso`, a direction of the
/// camera.
pub(crate) fn parallel_of(name: &str) -> Result<bool, String> {
    match name {
        "parallel" | "iso" => Ok(true),
        "persp" => Ok(false),
        other => Err(format!("unknown projection {other}: use parallel or persp")),
    }
}
