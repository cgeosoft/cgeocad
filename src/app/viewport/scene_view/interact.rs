use super::*;

impl App {
    /// Shows all objects of the scene (`on`), or only the selected object.
    /// The view fits the objects that show.
    pub(crate) fn set_show_all(&mut self, on: bool) {
        if on == self.show_all {
            return;
        }
        self.show_all = on;
        self.scene.frame = None;
        if on {
            // The fit comes when the scene is built.
            self.scene.fit_all = true;
        } else {
            self.no_fit_all();
            self.fit_view();
        }
    }

    /// The point of the world for the corner of a new object at the least
    /// x and y: `GAP` at the right of the built objects, at their front
    /// edge. `None` when no object is built.
    pub(crate) fn free_corner(&self) -> Option<Vec3> {
        let mut all = None;
        for it in &self.scene.items {
            if let Some(b) = &it.bounds {
                all = Some(union(all, moved(b, it.world)));
            }
        }
        if let Some(b) = self.info.as_ref().map(|i| i.bounds) {
            all = Some(union(all, moved(&b, self.view_frame())));
        }
        all.map(|b| Vec3::new(b.max.x + GAP, b.min.y, 0.0))
    }

    /// The move in mm that puts a copy of the selected object at the right
    /// of the built objects, `GAP` away from them. The copy keeps its y
    /// and its z. Without the bounds of the selected object, the move is
    /// `GAP` to the right.
    pub(crate) fn copy_shift(&self) -> [f64; 3] {
        let own = (self.info.as_ref()).map(|i| moved(&i.bounds, self.view_frame()));
        match (own, self.free_corner()) {
            (Some(b), Some(c)) => [(c.x - b.min.x) as f64, 0.0, 0.0],
            _ => [GAP as f64, 0.0, 0.0],
        }
    }

    /// Moves a new object after its first build, so that the corner of its
    /// bounds is at the point of `place_new`. A model that goes below the
    /// floor goes up to it.
    pub(crate) fn place_new_object(&mut self) {
        let Some((id, corner)) = self.place_new.clone() else {
            return;
        };
        if id != self.object {
            self.place_new = None;
            return;
        }
        let Some(b) = self.info.as_ref().map(|i| i.bounds) else {
            return;
        };
        self.place_new = None;
        let at = [
            (corner.x - b.min.x) as f64,
            (corner.y - b.min.y) as f64,
            (-b.min.z).max(0.0) as f64,
        ];
        let Some(s) = &mut self.project else { return };
        match s.place_object(&id, Some(at), None) {
            Ok(_) => self.work_at = Some(Instant::now()),
            Err(e) => self.fail(format!("{e:#}")),
        }
    }

    /// Fits the view to all objects one time after the open of a project,
    /// when the scene and the selected object are built. Only the Model tab
    /// shows the scene. A fit or a camera move of the user before it stops
    /// it (`no_fit_all`).
    pub(crate) fn scene_fit_all(&mut self) {
        if !self.show_all || (self.scene.fit_all && self.tab_view() != crate::app::TabView::Model) {
            self.scene.fit_all = false;
        }
        if !self.scene.fit_all || self.scene.key.is_none() || self.scene.job.is_some() {
            return;
        }
        // The build of the selected object must end first. When it failed,
        // its own fit does not come, and this fit is the only one.
        if self.job.is_some() {
            return;
        }
        self.scene.fit_all = false;
        self.fit_pending = false;
        if let Some(b) = self.scene.bounds {
            let all = union(self.view_bounds(), b);
            self.cam.fit(&all);
        }
    }

    /// Fits the view to the selected object and the other objects that
    /// show. False when no other object shows.
    pub(crate) fn scene_fit(&mut self) -> bool {
        let Some(b) = self.scene.bounds else {
            return false;
        };
        self.no_fit_all();
        let all = union(self.view_bounds(), b);
        self.cam.fit(&all);
        true
    }

    /// Fits the view to all objects when the scene and the selected object
    /// are built, as after the open of a project. Only with Show all.
    pub(crate) fn fit_all_soon(&mut self) {
        self.scene.fit_all = self.show_all;
    }

    /// The user moved the camera or fitted the view: the fit to all objects
    /// after the open does not come.
    pub(crate) fn no_fit_all(&mut self) {
        self.scene.fit_all = false;
    }

    /// The bounds of the floor grid: the model and the other objects, down
    /// to the floor of the room (z = 0 of the world).
    pub(crate) fn grid_bounds(&self) -> Option<Bounds> {
        let model = self.view_bounds();
        let Some(scene) = self.scene.bounds else {
            return model;
        };
        let mut b = union(model, scene);
        let floor = self.view_frame().inverse().transform_point3(Vec3::ZERO).z;
        b.min.z = b.min.z.min(floor);
        Some(b)
    }

    /// The other object under the point `ndc` of the view, and the distance
    /// to the hit. A part that the section cuts away is not hit.
    pub(crate) fn scene_hit(
        &self,
        origin: Vec3,
        dir: Vec3,
        planes: &[Vec4],
    ) -> Option<(String, f32)> {
        let sc = &self.scene;
        let mut best: Option<(usize, f32)> = None;
        for (k, d) in sc.draw.iter().enumerate() {
            let inv = d.place.inverse();
            let o = inv.transform_point3(origin);
            let v = inv.transform_vector3(dir);
            if let Some(b) = d.mesh.bounds()
                && ray_box(o, v, &b).is_none()
            {
                continue;
            }
            for t in &d.mesh.triangles {
                let tri = t.map(|i| d.mesh.vertices[i as usize]);
                let Some(s) = crate::assembly::ray_triangle(o, v, tri) else {
                    continue;
                };
                let p = d.place.transform_point3(o + v * s);
                let cut = planes.iter().any(|pl| pl.truncate().dot(p) + pl.w < 0.0);
                let dist = (p - origin).length();
                if !cut && best.is_none_or(|(_, b)| dist < b) {
                    best = Some((k, dist));
                }
            }
        }
        best.map(|(k, d)| (sc.draw_objects[k].clone(), d))
    }

    /// Keeps the camera where it is in the room after the selection changed
    /// from the frame `old` to the frame of the selected object. When one
    /// of the two places has a turn about x or y, the camera fits the new
    /// object.
    pub(crate) fn keep_camera(&mut self, old: Mat4, cam: (Vec3, f32, f32)) {
        let new = self.view_frame();
        let (Some(a), Some(b)) = (turn_z(old), turn_z(new)) else {
            return;
        };
        let (target, yaw, dist) = cam;
        // The point of the last zoom was in the frame of the other object.
        self.cam.pivot = None;
        self.cam.target = new.inverse().transform_point3(old.transform_point3(target));
        self.cam.yaw = yaw + a - b;
        self.cam.dist = dist;
        self.fit_pending = false;
        self.scene.frame = None;
    }

    /// The other objects that the 3D view shows, by id, in draw order.
    pub(crate) fn scene_shown(&self) -> Vec<String> {
        let mut ids = self.scene.draw_objects.clone();
        ids.dedup();
        ids
    }

    /// True when the meshes of the other objects are for the project, the
    /// scene and the selection of now.
    pub(crate) fn scene_ready(&self) -> bool {
        if self.scene.job.is_some() {
            return false;
        }
        let Some(s) = &self.project else { return true };
        self.scene.key.as_ref().is_some_and(|k| {
            k.project == *s.project() && k.scene == s.scene_id() && k.skip == self.object
        })
    }

    /// True while the other objects build.
    pub(crate) fn scene_busy(&self) -> bool {
        self.scene.job.is_some()
    }
}
