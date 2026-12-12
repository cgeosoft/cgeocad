//! Frame polling for background build, parts, union, slice, export, and update channels.

use crate::app::*;

impl App {
    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        self.poll_union();
        self.poll_unit_edit(ctx);
        if let Some(job) = &self.job
            && let Ok(r) = job.rx.try_recv()
        {
            let params = self.job.take().map(|j| j.params).unwrap_or_default();
            match r {
                Ok(out) => {
                    self.info = out.info;
                    self.mesh = Some(out.mesh);
                    self.mesh_rev += 1;
                    self.stepped = out.stepped;
                    self.share_steps(Some(out.step_results));
                    self.set_assembly(Some(out.assembly));
                    self.set_marks(out.marks);
                    if out.union_later {
                        self.log = "Building the whole model for the export…".into();
                    } else {
                        self.log = out.log;
                        // The module split matches the parts with the mesh
                        // of OpenSCAD, which the steps changed.
                        if !out.stepped {
                            self.color_parts(params, out.tree);
                        }
                    }
                    self.last_time = Some(out.elapsed);
                    self.error = None;
                    if self.fit_pending {
                        self.fit_view();
                        self.fit_pending = false;
                    }
                    self.place_new_object();
                }
                Err(e) if e == "cancelled" => {}
                Err(e) => {
                    // The view and the status bar tell the cause in the
                    // words of the user. The console has the text of
                    // OpenSCAD.
                    self.error = Some(openscad::plain_error(&e));
                    self.log = e;
                }
            }
        }
        if let Some(job) = &self.parts_job
            && let Ok(r) = job.rx.try_recv()
        {
            let rev = job.mesh_rev;
            self.parts_job = None;
            match r {
                Ok((assembly, notes)) if rev == self.mesh_rev => {
                    for n in notes {
                        if !self.log.trim_end().is_empty() {
                            self.log.push_str("\n\n");
                        }
                        self.log.push_str(&format!("{n}\n"));
                    }
                    if let Some(assembly) = assembly {
                        self.set_assembly(Some(assembly));
                        ctx.request_repaint();
                    }
                }
                // The main render worked, so a failed part render only goes
                // to the log. The shells stay.
                Err(e) if rev == self.mesh_rev && e != "cancelled" => {
                    if !self.log.trim_end().is_empty() {
                        self.log.push_str("\n\n");
                    }
                    self.log.push_str(&format!("The parts failed: {e}\n"));
                }
                // No parts, or an old mesh: the shells stay.
                _ => {}
            }
        }
        if let Some(rx) = &self.slice_job
            && let Ok((rev, sliced, t)) = rx.try_recv()
        {
            self.slice_job = None;
            if rev == self.plate_key() {
                let first = self.sliced.as_ref().is_none_or(|s| s.layers.is_empty());
                let n = sliced.layers.len();
                self.sliced = Some(Arc::new(sliced));
                self.sliced_for = rev;
                self.slice_rev += 1;
                self.slice_time = Some(t);
                if first || self.layer >= n {
                    self.layer = n.saturating_sub(1);
                }
            }
        }
        if let Some(rx) = &self.export_rx
            && let Ok(r) = rx.try_recv()
        {
            self.export_rx = None;
            match r {
                Ok((paths, note)) => {
                    if let Some(format) = paths.first().and_then(|p| Format::from_path(p)) {
                        telemetry::event(Event::ModelExported { format });
                    }
                    // The message has the name of the file, not its
                    // path: a long path does not fit in the view.
                    let what = self.export_what.take();
                    let name = |p: &PathBuf| {
                        (p.file_name().unwrap_or_default())
                            .to_string_lossy()
                            .into_owned()
                    };
                    let saved = match paths.as_slice() {
                        [] => "Nothing saved".to_string(),
                        [p] => match what {
                            Some(w) => format!("Saved {}: {w}", name(p)),
                            None => format!("Saved {}", name(p)),
                        },
                        [p, ..] => format!("Saved {} files: {} …", paths.len(), name(p)),
                    };
                    // The message has Show in folder for the first file. A
                    // note stays until the user closes it.
                    let text = match &note {
                        Some(n) => format!("{saved}. {n}"),
                        None => saved,
                    };
                    self.export_shown = paths.first().map(|p| (text.clone(), p.clone()));
                    if note.is_some() {
                        self.keep_message(text);
                    } else {
                        self.toast = Some((text, Instant::now()));
                    }
                }
                Err(e) => self.fail(format!("Export failed: {e}")),
            }
        }

        // Watch the file for outside edits.
        if self.last_poll.elapsed() > Duration::from_millis(700) {
            self.last_poll = Instant::now();
            // Another window can change consent.
            telemetry::reload_consent();
            if let Some(f) = &self.file {
                let m = mtime(f);
                if m.is_some() && m != self.mtime {
                    self.reload();
                }
                self.reload_sets();
            }
        }

        if self.auto_render && self.dirty_since.is_some_and(|t| t.elapsed() > DEBOUNCE) {
            self.start_render();
        }
        if self.autosave_at.is_some_and(|t| t.elapsed() > AUTOSAVE) {
            self.autosave();
        }
        self.poll_project();
        self.poll_scene();
        self.poll_optimize(ctx);
        if self.slice_dirty_since.is_some() && self.slice_wanted() {
            ctx.request_repaint_after(DEBOUNCE);
        }
        // The slice follows the plate, after the print settings settle.
        if self.slice_wanted()
            && self.slice_job.is_none()
            && self
                .slice_dirty_since
                .is_none_or(|t| t.elapsed() > DEBOUNCE)
            && self.opt.outcome.is_some()
            && self.outcome_current()
            && self.slice_for_rev != self.plate_key()
        {
            self.start_slice();
        }
        self.run_commands();
        if self.job.is_some()
            || self.slice_job.is_some()
            || self.parts_job.is_some()
            || self.export_rx.is_some()
            || self.opt.running()
            || !self.pending.is_empty()
            || self.scene_busy()
        {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if self.autosave_at.is_some() || self.work_at.is_some() {
            ctx.request_repaint_after(AUTOSAVE);
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}
