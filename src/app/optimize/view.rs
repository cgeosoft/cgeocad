use super::*;

impl App {
    /// The layer heights of the print settings.
    pub(crate) fn layers(&self) -> Layers {
        Layers {
            first: self.settings.first_layer,
            height: self.settings.layer_height,
            line_width: self.settings.line_width,
        }
    }

    /// The pipeline inputs, when the model has its final parts: no build
    /// and no parts job runs.
    pub(crate) fn opt_inputs(&self) -> Option<Inputs> {
        if self.job.is_some()
            || self.parts_job.is_some()
            || self.union_job.is_some()
            || (self.auto_render && self.dirty_since.is_some())
        {
            return None;
        }
        let names = crate::parts::names(&self.params);
        // A model with marks: only the print parts and the unmarked
        // geometry go to the plate.
        let print = self.marks.as_ref().and_then(|m| m.print.clone());
        Some(Inputs {
            assembly: print.or_else(|| self.assembly.clone())?,
            assembly_rev: self.assembly_rev,
            mesh: self.mesh.clone()?,
            // The parts of a multicolor part list are the colors of one object
            // when the model shows all of them.
            multicolor: !names.is_empty() && crate::parts::needs_render(&self.params),
            model_name: self.stem(),
            state: self.opt.state.clone(),
            layers: self.layers(),
            limits: self.opt.limits,
        })
    }

    /// True when the outcome (or the error) is for the current inputs.
    pub(crate) fn outcome_current(&self) -> bool {
        self.opt_inputs()
            .is_some_and(|i| self.opt.outcome_key == Some(i.key()))
    }

    /// True while a tool call waits for the outcome: the parts or the
    /// pipeline are not ready.
    pub(crate) fn optimize_waits(&self) -> bool {
        if self.parts_job.is_some() || self.union_job.is_some() {
            return true;
        }
        match self.opt_inputs() {
            Some(i) => self.opt.outcome_key != Some(i.key()),
            None => self.job.is_some(),
        }
    }

    /// A key of the plate that the view and the slice show.
    pub(crate) fn plate_key(&self) -> u64 {
        self.opt.outcome_rev
    }

    /// The bed of the model print area, as high as the plate, with the
    /// parts that are outside the bed. Fit shows all of it.
    pub(crate) fn bed_bounds(&self) -> Bounds {
        let a = self.opt.state.area;
        let plate = (self.opt.plate.as_ref()).and_then(|p| p.assembly.bounds(&[]));
        let top = plate.map_or(10.0, |b| b.max.z.max(10.0));
        let bed = Bounds {
            min: Vec3::ZERO,
            max: Vec3::new(a.w, a.d, top),
        };
        match plate {
            Some(b) => Bounds {
                min: bed.min.min(b.min),
                max: bed.max.max(b.max),
            },
            None => bed,
        }
    }

    /// Takes the result of a pipeline run, and starts a run when the
    /// Optimize tab or a tool call needs the outcome and an input changed.
    /// A change starts the run after `SETTLE`.
    pub(crate) fn poll_optimize(&mut self, ctx: &egui::Context) {
        if let Some(run) = &self.opt.run
            && let Ok((key, r, t)) = run.rx.try_recv()
        {
            self.opt.run = None;
            match r {
                Ok(o) => {
                    self.opt.outcome = Some(Arc::new(o));
                    self.opt.outcome_key = Some(key);
                    self.opt.outcome_rev += 1;
                    self.opt.error = None;
                    self.opt.time = Some(t);
                    self.opt.issue = None;
                }
                Err(e) if e == "cancelled" => {}
                Err(e) => {
                    self.opt.outcome = None;
                    self.opt.outcome_key = Some(key);
                    self.opt.outcome_rev += 1;
                    self.opt.error = Some(e);
                    self.opt.time = Some(t);
                }
            }
            ctx.request_repaint();
        }
        if !(self.tab_view() == TabView::Plate || self.tool_needs_outcome()) {
            return;
        }
        let Some(inputs) = self.opt_inputs() else {
            return;
        };
        let key = inputs.key();
        if self.opt.outcome_key == Some(key) {
            self.opt.cancel();
            self.opt.want = None;
            return;
        }
        if self.opt.run.as_ref().is_some_and(|r| r.key == key) {
            return;
        }
        match self.opt.want {
            Some((k, at)) if k == key => {
                if at.elapsed() >= SETTLE {
                    self.opt.want = None;
                    self.start_pipeline(inputs, key);
                } else {
                    ctx.request_repaint_after(SETTLE.saturating_sub(at.elapsed()));
                }
            }
            _ => {
                self.opt.want = Some((key, Instant::now()));
                ctx.request_repaint_after(SETTLE);
            }
        }
    }

    pub(crate) fn start_pipeline(&mut self, inputs: Inputs, key: u64) {
        self.opt.cancel();
        // The state is stored when it changes, so that the CLI and the next
        // start see it.
        let json = self.opt.state.to_json();
        if self.opt.saved.as_ref() != Some(&json) {
            self.opt.saved = Some(json);
            self.save_state();
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (c, cfg, cache) = (cancel.clone(), self.cfg.clone(), self.opt.cache.clone());
        std::thread::spawn(move || {
            let t = Instant::now();
            let job = inputs.job();
            let r = pipeline::run(&cfg, &job, &cache, &c).map_err(|e| format!("{e:#}"));
            let r = if c.load(Ordering::Relaxed) {
                Err("cancelled".to_string())
            } else {
                r
            };
            let _ = tx.send((key, r, t.elapsed()));
        });
        self.opt.run = Some(Run {
            rx,
            cancel,
            key,
            started: Instant::now(),
        });
    }

    /// The plate for an export: the outcome when it is current, else the
    /// inputs to run the pipeline in the export thread.
    pub(crate) fn plate_source(&self) -> Result<PlateSource, String> {
        let inputs = self.opt_inputs().ok_or(if self.parts_job.is_some() {
            "CgeoCAD is still finding the parts. Try again in a moment."
        } else {
            "The model has no current mesh. Build it first."
        })?;
        if self.opt.outcome_key == Some(inputs.key()) {
            if let Some(o) = &self.opt.outcome {
                return Ok(PlateSource::Ready(o.clone()));
            }
            if let Some(e) = &self.opt.error {
                return Err(e.clone());
            }
        }
        Ok(PlateSource::Run(
            Box::new(inputs),
            self.cfg.config.clone(),
            self.opt.cache.clone(),
        ))
    }

    /// The text about the export: the hover text of Export 3MF.
    pub(crate) fn export_summary(&self) -> String {
        if self.parts_job.is_some() {
            return "Finding the parts…".to_string();
        }
        if self.outcome_current()
            && let Some(o) = &self.opt.outcome
        {
            return summary(o);
        }
        if self.opt.running() {
            return "Preparing the plate…".to_string();
        }
        "STL and 3MF: the print plate. STEP: the model as built.".to_string()
    }

    /// The copies on the plate, when the outcome is current.
    pub(crate) fn plate_copies(&self) -> Option<usize> {
        (self.outcome_current())
            .then(|| self.opt.outcome.as_ref().map(|o| o.instances.len()))
            .flatten()
    }

    /// Builds the plate assembly when the outcome or the shown problems
    /// changed.
    pub(crate) fn ensure_plate(&mut self) {
        // A new print area: the camera fits the bed again.
        if self.opt.fit_area != Some(self.opt.state.area) {
            self.opt.fit_area = Some(self.opt.state.area);
            self.fit();
        }
        let Some(o) = self.opt.outcome.clone() else {
            if self.opt.plate.take().is_some() {
                self.opt.plate_rev += 1;
            }
            return;
        };
        let all = !self.card_closed("Check");
        let key = (self.opt.outcome_rev, all, self.opt.issue);
        if self.opt.plate.as_ref().is_some_and(|p| p.key == key) {
            return;
        }
        let (assembly, owners) = plate_assembly(&o, all, self.opt.issue);
        self.opt.plate = Some(PlateMesh {
            key,
            assembly: Arc::new(assembly),
            owners,
        });
        self.opt.plate_rev += 1;
    }

    /// The plate assembly for the renderer, and its revision.
    pub(crate) fn plate_mesh(&self) -> (Option<Arc<Assembly>>, u64) {
        (
            self.opt.plate.as_ref().map(|p| p.assembly.clone()),
            PLATE_REV + self.opt.plate_rev,
        )
    }

    /// The style of each part of the plate assembly.
    pub(crate) fn plate_styles(&self) -> Vec<PartStyle> {
        let (Some(p), Some(o)) = (&self.opt.plate, &self.opt.outcome) else {
            return Vec::new();
        };
        (p.owners.iter())
            .map(|w| {
                let Some(inst) = o.instances.get(w.instance) else {
                    return PartStyle::default();
                };
                let part = inst.part;
                match w.issue {
                    None => PartStyle {
                        color: part_color(part),
                        highlight: self.opt.selected.as_deref()
                            == o.parts.get(part).map(|p| p.name.as_str()),
                        ..PartStyle::default()
                    },
                    Some(j) => PartStyle {
                        color: WARN,
                        highlight: self.opt.issue == Some((part, j)),
                        ..PartStyle::default()
                    },
                }
            })
            .collect()
    }

    /// A click in the 3D view of the Optimize tab. A click on a part selects
    /// its print part. With "Select face" on for the selected part, a click
    /// on that part puts the face under the mouse on the bed.
    pub(crate) fn plate_click(&mut self, resp: &egui::Response, rect: egui::Rect) {
        if !resp.clicked() || self.opt.view != PlateView::Plate {
            return;
        }
        let Some(pos) = resp.interact_pointer_pos() else {
            return;
        };
        let (Some(plate), Some(o)) = (&self.opt.plate, self.opt.outcome.clone()) else {
            return;
        };
        let (origin, dir) = self.cam.screen_ray(rect, pos);
        // A click goes through the side that the Section bar removes.
        let planes = self
            .view3d
            .section
            .planes(crate::app::section::Space::Plate);
        let Some((ap, tri, _)) = plate.assembly.pick_triangle(origin, dir, &[], &planes, &[])
        else {
            self.opt.selected = None;
            self.opt.issue = None;
            return;
        };
        let owner = plate.owners[ap];
        let local = tri - plate.assembly.parts[ap].tris.start;
        let Some(inst) = o.instances.get(owner.instance).copied() else {
            return;
        };
        let pp = &o.parts[inst.part];
        let local = match owner.issue {
            None => local,
            Some(j) => pp.issues[j].tris.get(local).map_or(0, |t| *t as usize),
        };
        let face_mode = self.opt.selected.as_deref() == Some(pp.name.as_str())
            && matches!(
                self.opt.state.part(&pp.name).orientation.choice,
                orient::Choice::Face(_)
            );
        if face_mode {
            let n_print = orient::face_normal(&pp.mesh, local);
            let n_bed = Mat3::from_mat4(inst.at) * n_print;
            let down = model_normal(n_bed, inst.at, pp.matrix);
            if down != Vec3::ZERO {
                let name = pp.name.clone();
                self.opt.part_mut(&name).orientation.choice = orient::Choice::Face(down);
                self.toast = Some((format!("{name}: the face goes on the bed"), Instant::now()));
            }
        } else {
            self.opt.selected = Some(pp.name.clone());
            self.opt.issue = owner.issue.map(|j| (inst.part, j));
        }
    }

    /// The state of the plate at the top left of the 3D view, when there is
    /// something to tell. The Plate card shows a part that is too large.
    pub(crate) fn plate_status(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let text = if let Some(t) = self.opt.run_seconds() {
            format!("Preparing the plate…  {t:.1} s")
        } else if self.parts_job.is_some() {
            "Finding the parts…".to_string()
        } else {
            match self.opt.outcome.as_ref() {
                Some(o) if o.instances.is_empty() => "No part on the plate".to_string(),
                Some(o) if o.overflow => {
                    "Larger than the bed. The slicer arranges the parts.".to_string()
                }
                _ => return,
            }
        };
        let m = 16.0;
        ui::pill(
            ui.painter(),
            rect.left_top() + Vec2::new(m, m),
            egui::Align2::LEFT_TOP,
            &text,
            egui::FontId::proportional(13.5),
            ui::c().text,
            ui::glass(),
        );
    }
}
