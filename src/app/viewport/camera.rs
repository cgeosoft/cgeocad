//! 3D camera projection, orbit/pan/zoom/fit, and clear-area framing.

use crate::app::*;

/// Named camera views: label, yaw, pitch.
pub(crate) const VIEWS: [(&str, f32, f32); 4] = [
    ("Iso", -0.9, 0.55),
    ("Top", -std::f32::consts::FRAC_PI_2, 1.5697),
    ("Front", -std::f32::consts::FRAC_PI_2, 0.0),
    ("Right", 0.0, 0.0),
];

/// The area of the 3D view that is clear of the controls: the view cube
/// with the view buttons at the top right, and the display buttons at the
/// bottom. The projection has its center at the center of this area, and a
/// fit uses its size. Thus a fitted model is not behind the controls, and
/// the camera turns around the middle of the free area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Clear {
    /// The center of the area from the center of the view: x to the right
    /// and y down, as parts of the width and the height of the view.
    pub(crate) center: Vec2,
    /// The width and the height of the area, as parts of the view.
    pub(crate) size: Vec2,
}

impl Clear {
    /// The full view.
    pub(crate) const ALL: Clear = Clear {
        center: Vec2::ZERO,
        size: Vec2::ONE,
    };

    /// The clear area of a view with the aspect `aspect`. The controls
    /// cover a block of the size `block` at the top right and a band of
    /// the height `bottom` at the bottom, all as parts of the view. The
    /// area is below the block or at the left of it: the one that shows a
    /// fitted model larger.
    pub(crate) fn of(aspect: f32, block: Vec2, bottom: f32) -> Clear {
        let block = block.clamp(Vec2::ZERO, Vec2::splat(0.7));
        let bottom = bottom.clamp(0.0, 0.2);
        let below = Clear {
            center: Vec2::new(0.0, (block.y - bottom) * 0.5),
            size: Vec2::new(1.0, 1.0 - block.y - bottom),
        };
        let beside = Clear {
            center: Vec2::new(-block.x * 0.5, -bottom * 0.5),
            size: Vec2::new(1.0 - block.x, 1.0 - bottom),
        };
        // A fit shows a sphere: the smaller side of the area limits it.
        let room = |c: &Clear| (c.size.x * aspect.max(0.05)).min(c.size.y);
        if room(&beside) > room(&below) {
            beside
        } else {
            below
        }
    }
}

pub(crate) struct Camera {
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) dist: f32,
    pub(crate) target: Vec3,
    /// Parallel projection instead of perspective. The visible size
    /// at the target is the same in both.
    pub(crate) ortho: bool,
    /// The width divided by the height of the 3D view.
    pub(crate) aspect: f32,
    /// The area of the view that is clear of the controls.
    pub(crate) clear: Clear,
    /// The point that the camera turns around, after a zoom to a point:
    /// the point of the zoom. `None`: the camera turns around its target.
    pub(crate) pivot: Option<Vec3>,
}

impl Camera {
    pub(crate) const FOV: f32 = 0.6;
    /// The aspect before the first frame of the 3D view.
    pub(crate) const ASPECT: f32 = 1.5;

    /// The distance at which a sphere of radius 1 fills a view of the
    /// aspect `aspect`, with a margin: the height or the width, whichever
    /// is less.
    pub(crate) fn fit_scale(aspect: f32) -> f32 {
        Self::fit_scale_in(aspect, Vec2::ONE)
    }

    /// `fit_scale` for a sphere that fills only the part `part` of the
    /// width and the height of the view.
    pub(crate) fn fit_scale_in(aspect: f32, part: Vec2) -> f32 {
        let tan = (Self::FOV * 0.5).tan();
        let half_v = (part.y.max(0.05) * tan).atan();
        let half_h = (part.x.max(0.05) * aspect.max(0.05) * tan).atan();
        1.1 / half_v.min(half_h).sin()
    }

    /// Sets the aspect of the 3D view. The distance changes so that the
    /// model has the same size in the new view, relative to a fit: a model
    /// that filled the view still fills it.
    pub(crate) fn set_aspect(&mut self, aspect: f32) {
        if !aspect.is_finite() || aspect <= 0.0 || (aspect - self.aspect).abs() < 1e-4 {
            return;
        }
        self.dist *= Self::fit_scale(aspect) / Self::fit_scale(self.aspect);
        self.aspect = aspect;
    }

    pub(crate) fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * cy, cp * sy, sp) * self.dist
    }

    pub(crate) fn matrix(&self, aspect: f32) -> Mat4 {
        let eye = self.eye();
        let proj = if self.ortho {
            let h = self.dist * (Self::FOV * 0.5).tan();
            let far = self.dist * 50.0;
            Mat4::orthographic_rh_gl(-h * aspect, h * aspect, -h, h, -far, far)
        } else {
            Mat4::perspective_rh_gl(Self::FOV, aspect, self.dist * 0.01, self.dist * 50.0)
        };
        // The target shows at the center of the clear area, not at the
        // center of the view.
        let c = self.clear.center;
        let shift = Mat4::from_translation(Vec3::new(2.0 * c.x, -2.0 * c.y, 0.0));
        shift * proj * Mat4::look_at_rh(eye, self.target, Vec3::Z)
    }

    /// The directions of the view: to the right, up and forward.
    pub(crate) fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let fwd = (self.target - self.eye()).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        (right, right.cross(fwd), fwd)
    }

    /// Zooms by the factor `k` to the point `p`: below 1 the camera comes
    /// nearer. The point stays at its place in the view, and the camera
    /// then turns around it.
    pub(crate) fn zoom_to(&mut self, p: Vec3, k: f32) {
        let k = (self.dist * k).clamp(0.5, 20_000.0) / self.dist;
        self.target = p + (self.target - p) * k;
        self.dist *= k;
        self.pivot = Some(p);
    }

    /// Turns the camera by the angles `yaw` and `pitch`. After a zoom to a
    /// point, it turns around that point: the point stays at its place in
    /// the view. Else it turns around the target.
    pub(crate) fn orbit(&mut self, yaw: f32, pitch: f32) {
        const UP: f32 = 1.5697;
        let Some(q) = self.pivot else {
            self.yaw += yaw;
            self.pitch = (self.pitch + pitch).clamp(-UP, UP);
            return;
        };
        // The place of the point in the frame of the camera stays.
        let (r, u, f) = self.basis();
        let o = q - self.eye();
        let (a, b, c) = (o.dot(r), o.dot(u), o.dot(f));
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(-UP, UP);
        let (r, u, f) = self.basis();
        let eye = q - (r * a + u * b + f * c);
        self.target = eye + f * self.dist;
    }

    /// The point of the ray from `origin` along `dir` on the plane through
    /// the target that faces the camera.
    pub(crate) fn on_target_plane(&self, origin: Vec3, dir: Vec3) -> Vec3 {
        let (_, _, fwd) = self.basis();
        let along = dir.dot(fwd);
        if along.abs() < 1e-6 {
            return self.target;
        }
        origin + dir * ((self.target - origin).dot(fwd) / along)
    }

    /// Shows all of `b` in the clear area of the view.
    pub(crate) fn fit(&mut self, b: &Bounds) {
        self.pivot = None;
        self.target = b.center();
        let r = (b.size().length() * 0.5).max(1.0);
        self.dist = r * Self::fit_scale_in(self.aspect, self.clear.size);
    }

    /// Turns around the center of `b`. The distance stays when it is
    /// sufficient to see all of `b`.
    pub(crate) fn pivot_on(&mut self, b: &Bounds) {
        let dist = self.dist;
        self.fit(b);
        self.dist = self.dist.max(dist);
    }

    pub(crate) fn pan(&mut self, d: Vec2, height_px: f32) {
        let eye = self.eye();
        let fwd = (self.target - eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(fwd);
        let scale = 2.0 * self.dist * (Self::FOV * 0.5).tan() / height_px.max(1.0);
        self.target += (-right * d.x + up * d.y) * scale;
    }
}

impl App {
    /// Clears the mesh, the parts, the slice and the view of the model
    /// before a new model shows.
    pub(crate) fn reset_model_view(&mut self) {
        self.mesh = None;
        self.info = None;
        self.sliced = None;
        self.mesh_rev += 1;
        self.cancel_parts();
        self.cancel_union();
        self.marks = None;
        self.set_assembly(None);
        self.view3d.new_model();
        self.collapsed.clear();
        let (area, preset) = (self.default_area(), self.cfg.bed_preset.clone());
        self.opt.new_model(area, &preset);
        self.sliced_for = u64::MAX;
        self.slice_for_rev = u64::MAX;
    }

    pub(crate) fn fit(&mut self) {
        self.no_fit_all();
        self.fit_view();
    }

    /// `fit` without the stop of the fit to all objects: the fit after the
    /// first build of a model.
    pub(crate) fn fit_view(&mut self) {
        if let Some(b) = self.focus_bounds().or_else(|| self.view_bounds()) {
            self.cam.fit(&b);
        }
    }

    /// Turns the camera to a standard view. While a part has the focus,
    /// fits that part. Else, with a selected part, the camera turns around
    /// the center of that part and the distance stays (it goes up only
    /// when the part is too large for it). Else it fits the model.
    pub(crate) fn set_view(&mut self, yaw: f32, pitch: f32) {
        self.no_fit_all();
        self.cam.yaw = yaw;
        self.cam.pitch = pitch;
        if self.focus_bounds().is_some() {
            self.fit();
        } else if let Some(b) = self.pivot_bounds() {
            self.cam.pivot_on(&b);
        } else {
            self.fit();
        }
    }
}

pub(crate) fn clear_area(view: egui::Rect, block: egui::Rect, bar: egui::Rect) -> Clear {
    let size = view.size().max(Vec2::splat(1.0));
    if !block.is_positive() || !bar.is_positive() {
        return Clear::ALL;
    }
    const GAP: f32 = 8.0;
    let block = Vec2::new(
        (view.right() - block.left() + GAP) / size.x,
        (block.bottom() - view.top() + GAP) / size.y,
    );
    let bottom = (view.bottom() - bar.top() + GAP) / size.y;
    Clear::of(size.x / size.y, block, bottom)
}

pub(crate) fn frame_clear(view: egui::Rect, size: (usize, usize)) -> Clear {
    let frame = photo_frame(view, size);
    let all = view.size().max(Vec2::splat(1.0));
    Clear {
        center: (frame.center() - view.center()) / all,
        size: frame.size() / all,
    }
}

/// The name of the frame that suits a model with the size `extent` on
/// the screen better than the frame of `size`: `Portrait` for a model
/// that is higher than wide in a wide frame, `Landscape` for the reverse.
/// `None` when the frame suits the model, or when the model is almost
/// square.
pub(crate) fn swap_offer(extent: Vec2, size: (usize, usize)) -> Option<&'static str> {
    const CLEAR: f32 = 1.5;
    if size.0 > size.1 && extent.y > extent.x * CLEAR {
        Some("Portrait")
    } else if size.1 > size.0 && extent.x > extent.y * CLEAR {
        Some("Landscape")
    } else {
        None
    }
}

pub(crate) fn photo_frame(view: egui::Rect, size: (usize, usize)) -> egui::Rect {
    let area = view.shrink(28.0);
    let aspect = size.0 as f32 / size.1.max(1) as f32;
    let (w, h) = if area.width() / area.height() > aspect {
        (area.height() * aspect, area.height())
    } else {
        (area.width(), area.width() / aspect)
    };
    egui::Rect::from_center_size(area.center(), Vec2::new(w, h))
}
