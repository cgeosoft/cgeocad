//! The photo of the Render tab: its look, its job on the CPU or the GPU, the
//! view with the frame of the picture, and the save as PNG.

use crate::app::*;

impl App {
    pub(crate) fn photo_look(&self) -> pathtrace::Look {
        let p = &self.photo;
        let hex = (p.color[0] as u32) << 16 | (p.color[1] as u32) << 8 | p.color[2] as u32;
        pathtrace::Look {
            color: pathtrace::srgb(hex),
            roughness: pathtrace::finish_roughness(p.finish),
            layer_lines: if p.layer_lines {
                self.settings.layer_height
            } else {
                0.0
            },
            studio: p.studio,
            exposure: p.exposure,
        }
    }

    /// The queue of the GPU path tracer. The first call makes the tracer.
    /// `None` when the GPU cannot render: photos then render on the CPU.
    pub(crate) fn gpu_queue(&mut self) -> Option<pathtrace::gpu::Queue> {
        if matches!(self.gpu, Gpu::Untried) {
            let gpu = self.renderer.as_ref().map(|r| r.gpu.clone());
            self.gpu = match gpu.map(pathtrace::gpu::Queue::new) {
                Some(Ok(q)) => Gpu::Ready(q),
                Some(Err(e)) => {
                    eprintln!("gpu render: off, {e}");
                    Gpu::Off
                }
                None => Gpu::Off,
            };
        }
        match &self.gpu {
            Gpu::Ready(q) => Some(q.clone()),
            _ => None,
        }
    }

    /// Starts a photo render, on the GPU when it can.
    pub(crate) fn photo_job(
        &mut self,
        model: pathtrace::Model,
        cam: pathtrace::Camera,
        look: pathtrace::Look,
        size: (usize, usize),
        samples: u32,
    ) -> pathtrace::Job {
        let queue = self.gpu_queue();
        pathtrace::Job::start_with(queue.as_ref(), model, cam, look, size.0, size.1, samples)
    }

    /// Runs the photo render for the current view and draws it over the viewport.
    /// The Render tab opened. A model with marked parts starts with the
    /// colors of its parts and without print layer lines, when it has no
    /// stored settings: its parts are not one piece of plastic. A model
    /// that is not all in the frame of the photo is fitted.
    pub(crate) fn enter_photo(&mut self) {
        if std::mem::take(&mut self.photo_first) && self.marks.is_some() {
            self.view3d.part_colors = true;
            self.photo.layer_lines = false;
        }
        self.fit_if_cut();
    }

    /// Fits the model when a part of it is out of the clear area of the
    /// view.
    pub(crate) fn fit_if_cut(&mut self) {
        if let Some(b) = self.view_bounds()
            && !self.cam.sees(&b, self.cam.aspect)
        {
            self.fit_view();
        }
    }

    /// The width and the height of the model on the screen, in points of
    /// the 3D view `rect`.
    pub(crate) fn model_extent(&self, rect: egui::Rect) -> Option<Vec2> {
        let b = self.view_bounds()?;
        let m = self.cam.matrix(self.cam.aspect);
        let (mut min, mut max) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for k in 0..8 {
            let pick = |bit: usize, lo: f32, hi: f32| if k & bit == 0 { lo } else { hi };
            let p = Vec3::new(
                pick(1, b.min.x, b.max.x),
                pick(2, b.min.y, b.max.y),
                pick(4, b.min.z, b.max.z),
            );
            let c = m.project_point3(p);
            let at = Vec2::new(c.x * rect.width() * 0.5, c.y * rect.height() * 0.5);
            min = min.min(at);
            max = max.max(at);
        }
        Some(max - min)
    }

    pub(crate) fn photo_view(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if self.mesh.is_none() {
            return;
        }
        let size = (self.photo.width, self.photo.height);
        let frame = photo_frame(rect, size);
        // Same framing as the view: scale the field of view to the frame height.
        let fov = 2.0 * ((Camera::FOV * 0.5).tan() * frame.height() / rect.height()).atan();
        let key = PhotoKey {
            cam: pathtrace::Camera {
                eye: self.cam.eye(),
                target: self.cam.target,
                fov,
            },
            look: self.photo_look(),
            mesh_rev: self.mesh_rev,
            model: self.photo_model_key(),
            size,
            samples: self.photo.samples,
        };
        // A render that no longer matches the view or the settings stops,
        // and the frame shows the 3D view again.
        if self.photo_key.is_some_and(|k| k != key) {
            self.stop_photo();
            self.photo_job = None;
            self.photo_key = None;
            self.photo_tex = None;
        }
        if self.photo_on && self.photo_key.is_none() {
            // Wait until the camera and the settings rest, then start.
            match self.photo_want {
                Some((k, at)) if k == key => {
                    if at.elapsed() > Duration::from_millis(250)
                        && let Some(model) = self.photo_model()
                    {
                        self.photo_job =
                            Some(self.photo_job(model, key.cam, key.look, size, key.samples));
                        self.photo_key = Some(key);
                        self.photo_tex = None;
                        self.photo_started = Instant::now();
                        self.photo_done = None;
                        self.photo_want = None;
                    }
                }
                _ => self.photo_want = Some((key, Instant::now())),
            }
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        }
        if let Some(job) = &self.photo_job {
            let f = job.frame.lock().unwrap();
            let have = self.photo_tex.as_ref().map(|t| t.1).unwrap_or(0);
            if f.samples > have && !f.rgba.is_empty() {
                let img = egui::ColorImage::from_rgba_unmultiplied([f.width, f.height], &f.rgba);
                match &mut self.photo_tex {
                    Some((tex, n)) => {
                        tex.set(img, egui::TextureOptions::LINEAR);
                        *n = f.samples;
                    }
                    None => {
                        let tex = ui
                            .ctx()
                            .load_texture("photo", img, egui::TextureOptions::LINEAR);
                        self.photo_tex = Some((tex, f.samples));
                    }
                }
            }
            if f.samples < self.photo.samples {
                if self.photo_on {
                    ui.ctx().request_repaint_after(Duration::from_millis(120));
                }
            } else if self.photo_done.is_none() {
                self.photo_done = Some(self.photo_started.elapsed());
                self.photo_on = false;
            }
        }
        // Dim the view outside the frame, then draw the render into it.
        let shade = if ui::is_dark() {
            Color32::from_black_alpha(170)
        } else {
            Color32::from_black_alpha(90)
        };
        let p = ui.painter();
        for r in [
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, frame.min.y)),
            egui::Rect::from_min_max(egui::pos2(rect.min.x, frame.max.y), rect.max),
            egui::Rect::from_min_max(
                egui::pos2(rect.min.x, frame.min.y),
                egui::pos2(frame.min.x, frame.max.y),
            ),
            egui::Rect::from_min_max(
                egui::pos2(frame.max.x, frame.min.y),
                egui::pos2(rect.max.x, frame.max.y),
            ),
        ] {
            p.rect_filled(r, 0.0, shade);
        }
        if let (Some((tex, _)), Some(_)) = (&self.photo_tex, &self.photo_job) {
            p.image(
                tex.id(),
                frame,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        p.rect_stroke(
            frame,
            0.0,
            egui::Stroke::new(1.0_f32, ui::ACCENT.gamma_multiply(0.7)),
            egui::StrokeKind::Outside,
        );
        ui::pill(
            p,
            egui::pos2(frame.center().x, frame.top() - 6.0),
            egui::Align2::CENTER_BOTTOM,
            &format!("{} × {}", size.0, size.1),
            egui::FontId::proportional(12.5),
            ui::c().text,
            ui::glass(),
        );
        // A frame that does not suit the shape of the model has a button
        // that swaps its width and its height.
        if let Some(label) = self.model_extent(rect).and_then(|e| swap_offer(e, size)) {
            let tip = "Swap the width and the height of the photo, to suit the shape of the model";
            let mut swap = false;
            egui::Area::new(egui::Id::unique("photo_swap"))
                .order(egui::Order::Middle)
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .fixed_pos(egui::pos2(frame.right(), frame.top() - 4.0))
                .constrain_to(rect)
                .show(ui.ctx(), |ui| {
                    ui::glass_group(ui, |ui| {
                        swap = ui.add(ui::ghost(label, false)).on_hover_text(tip).clicked();
                    });
                });
            if swap {
                std::mem::swap(&mut self.photo.width, &mut self.photo.height);
            }
        }
    }

    /// Starts a new render of the view in the frame (the Render button).
    pub(crate) fn start_photo(&mut self) {
        self.photo_job = None;
        self.photo_key = None;
        self.photo_tex = None;
        self.photo_want = None;
        self.photo_done = None;
        self.photo_on = true;
    }

    /// Stops the render. The image keeps the samples that are done.
    pub(crate) fn stop_photo(&mut self) {
        self.photo_on = false;
        self.photo_want = None;
        if let Some(job) = &self.photo_job {
            job.stop();
        }
    }

    pub(crate) fn photo_samples(&self) -> u32 {
        self.photo_job
            .as_ref()
            .map(|j| j.frame.lock().unwrap().samples)
            .unwrap_or(0)
    }

    pub(crate) fn save_photo(&mut self) {
        let Some(job) = &self.photo_job else { return };
        let mut d = rfd::FileDialog::new()
            .add_filter("PNG image", &["png"])
            .set_file_name(format!("{}-photo.png", self.stem()));
        if let Some(dir) = self.export_dir() {
            d = d.set_directory(dir);
        }
        let Some(path) = d.save_file() else { return };
        recent::set_export_dir(&path);
        let f = job.frame.lock().unwrap();
        let msg = match pathtrace::save_png(&path, &f) {
            Ok(()) => {
                telemetry::event(Event::PhotoSaved { samples: f.samples });
                format!("Saved {} ({} samples)", path.display(), f.samples)
            }
            Err(e) => format!("Cannot save: {e}"),
        };
        drop(f);
        self.toast = Some((msg, Instant::now()));
    }
}

/// What a photo render depends on. A change restarts the render.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PhotoKey {
    pub(crate) cam: pathtrace::Camera,
    pub(crate) look: pathtrace::Look,
    pub(crate) mesh_rev: u64,
    /// Part colors and part moves (`App::photo_model_key`).
    pub(crate) model: u64,
    pub(crate) size: (usize, usize),
    pub(crate) samples: u32,
}

/// The GPU path tracer of the photo renders.
pub(crate) enum Gpu {
    /// Not made yet: the first photo makes it.
    Untried,
    Ready(pathtrace::gpu::Queue),
    /// The context cannot run it, or it failed. Photos render on the CPU.
    Off,
}

/// Photo render settings shown in the Render tab.
pub(crate) struct PhotoSettings {
    pub(crate) color: [u8; 3],
    pub(crate) finish: &'static str,
    pub(crate) layer_lines: bool,
    pub(crate) studio: pathtrace::Studio,
    pub(crate) samples: u32,
    /// Output image size in pixels.
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) exposure: f32,
}

pub(crate) const RESOLUTIONS: [(&str, usize, usize); 8] = [
    ("HD 720p", 1280, 720),
    ("Full HD 1080p", 1920, 1080),
    ("QHD 1440p", 2560, 1440),
    ("4K UHD", 3840, 2160),
    ("Site preview 4:3", 1600, 1200),
    ("Square 1:1", 1080, 1080),
    ("Portrait 4:5", 1080, 1350),
    ("Story 9:16", 1080, 1920),
];
