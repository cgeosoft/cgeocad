//! The orbit camera of the 3D view. The math is the same as the camera of
//! the app (`src/app.rs`), but the projection maps depth to 0..1 as `wgpu`
//! needs.

use glam::{Mat4, Vec2, Vec3, Vec4Swizzles};

/// A camera that turns around a target point. Z is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    /// The turn around Z, in radians.
    pub yaw: f32,
    /// The angle above the XY plane, in radians.
    pub pitch: f32,
    /// The distance from the eye to the target.
    pub dist: f32,
    pub target: Vec3,
    /// Parallel projection instead of perspective. The visible size at the
    /// target is the same in both.
    pub ortho: bool,
}

impl Default for OrbitCamera {
    /// The iso view of the app.
    fn default() -> OrbitCamera {
        OrbitCamera {
            yaw: -0.9,
            pitch: 0.55,
            dist: 150.0,
            target: Vec3::ZERO,
            ortho: false,
        }
    }
}

/// A ray from `origin` along `dir`. `dir` is not always of length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    /// The point at parameter `t`.
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }

    /// The ray through pixel `px` (origin at the top left) of an image of
    /// `size` pixels, for the matrix `view_proj`.
    pub fn from_pixel(view_proj: Mat4, px: Vec2, size: Vec2) -> Ray {
        let inv = view_proj.inverse();
        let ndc = Vec2::new(
            px.x / size.x.max(1.0) * 2.0 - 1.0,
            1.0 - px.y / size.y.max(1.0) * 2.0,
        );
        let unproject = |z: f32| {
            let p = inv * ndc.extend(z).extend(1.0);
            p.xyz() / p.w
        };
        let a = unproject(0.0);
        let b = unproject(1.0);
        Ray {
            origin: a,
            dir: (b - a).normalize_or_zero(),
        }
    }
}

impl OrbitCamera {
    /// The vertical field of view of the perspective, in radians.
    pub const FOV: f32 = 0.6;

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * cy, cp * sy, sp) * self.dist
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, Vec3::Z)
    }

    /// The projection for `aspect` (width / height), depth 0..1.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        if self.ortho {
            let h = self.dist * (Self::FOV * 0.5).tan();
            let far = self.dist * 50.0;
            Mat4::orthographic_rh(-h * aspect, h * aspect, -h, h, -far, far)
        } else {
            Mat4::perspective_rh(Self::FOV, aspect, self.dist * 0.01, self.dist * 50.0)
        }
    }

    /// Projection times view.
    pub fn matrix(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// Looks at the center of the box. The bounding sphere fills the view.
    pub fn fit(&mut self, min: Vec3, max: Vec3) {
        self.target = (min + max) * 0.5;
        let r = ((max - min).length() * 0.5).max(1.0);
        self.dist = r / (Self::FOV * 0.5).sin() * 1.1;
    }

    /// Turns around the center of the box. The distance stays when it is
    /// sufficient to see all of the box.
    pub fn pivot_on(&mut self, min: Vec3, max: Vec3) {
        let dist = self.dist;
        self.fit(min, max);
        self.dist = self.dist.max(dist);
    }

    /// `fit`, then moves closer until the corners of the box fill `fill`
    /// of the half view (from the center to the edge). The thumbnails use
    /// it with 0.88.
    pub fn fit_tight(&mut self, min: Vec3, max: Vec3, aspect: f32, fill: f32) {
        self.fit(min, max);
        for _ in 0..3 {
            let m = self.matrix(aspect);
            let mut extent = 0.0f32;
            for i in 0..8 {
                let pick = |bit: usize, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
                let c = Vec3::new(
                    pick(1, min.x, max.x),
                    pick(2, min.y, max.y),
                    pick(4, min.z, max.z),
                );
                let p = m.project_point3(c);
                extent = extent.max(p.x.abs()).max(p.y.abs());
            }
            if !extent.is_finite() || extent <= 0.0 {
                break;
            }
            self.dist *= extent / fill;
        }
    }

    /// Moves the target by a drag of `d` pixels in a view `height_px` high.
    pub fn pan(&mut self, d: Vec2, height_px: f32) {
        let eye = self.eye();
        let fwd = (self.target - eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(fwd);
        let scale = 2.0 * self.dist * (Self::FOV * 0.5).tan() / height_px.max(1.0);
        self.target += (-right * d.x + up * d.y) * scale;
    }

    /// The ray through pixel `px` of a view of `size` pixels.
    pub fn ray(&self, px: Vec2, size: Vec2) -> Ray {
        Ray::from_pixel(self.matrix(size.x / size.y.max(1.0)), px, size)
    }
}
