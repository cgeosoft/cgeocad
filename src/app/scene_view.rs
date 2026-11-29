//! The other objects of the scene in the 3D view of the Model tab, when
//! All objects is on (`show_all`). Else the view shows only the selected
//! object.
//!
//! The window builds the selected object itself. The other visible objects
//! of the active scene build on another thread in a second session
//! (`ProjectSession::scene_builder`), with its own build cache: a new value
//! of one object builds only that object. They show at their places, in
//! the frame of the selected object: the view, the section, the parts and
//! the explode of the selected object stay in its own frame, as for a model
//! alone. A click on another object selects it, and the camera stays where
//! it is in the room.

use super::App;
use crate::mesh::{Bounds, Mesh};
use crate::render::SceneDraw;
use cgeocad_session::project::ProjectSession;
use cgeocad_session::project_build::SceneView;
use glam::{Mat4, Vec3, Vec4};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// The time between two checks of the project for a new build.
const CHECK: Duration = Duration::from_millis(250);

/// The space in mm between a new object and the other objects.
const GAP: f32 = 100.0;

/// The inputs of one build of the scene.
#[derive(Clone, PartialEq)]
struct Key {
    project: cgeocad_scene::Project,
    scene: String,
    skip: String,
}

/// One mesh of another object, at its place in the world.
struct Item {
    object: String,
    mesh: Arc<Mesh>,
    world: Mat4,
    color: [f32; 3],
    /// The bounds of the mesh in its own frame.
    bounds: Option<Bounds>,
}

/// The result of a build on the other thread.
struct Built {
    builder: ProjectSession,
    view: SceneView,
    key: Key,
}

/// The state of the scene of the window.
#[derive(Default)]
pub(super) struct Scene {
    /// The session of the builds, while no build runs.
    builder: Option<ProjectSession>,
    job: Option<(Receiver<Built>, Arc<AtomicBool>)>,
    /// The inputs of the last build that started.
    key: Option<Key>,
    checked: Option<Instant>,
    items: Vec<Item>,
    /// The objects that did not build, with the reason.
    pub(super) errors: Vec<(String, String)>,
    /// The meshes of the other objects in the frame of the selected object.
    pub(super) draw: Vec<SceneDraw>,
    /// The object of each entry of `draw`.
    draw_objects: Vec<String>,
    /// The bounds of `draw` in the frame of the selected object.
    pub(super) bounds: Option<Bounds>,
    /// Changes when `draw` changes.
    pub(super) rev: u64,
    /// The place of the selected object that `draw` uses.
    frame: Option<Mat4>,
    /// Fit the view to all objects when the first build of the scene and of
    /// the selected object end.
    fit_all: bool,
}

/// The corners of a box.
fn corners(b: &Bounds) -> [Vec3; 8] {
    std::array::from_fn(|k| {
        Vec3::new(
            if k & 1 == 0 { b.min.x } else { b.max.x },
            if k & 2 == 0 { b.min.y } else { b.max.y },
            if k & 4 == 0 { b.min.z } else { b.max.z },
        )
    })
}

/// The bounds of `b` moved by `m`.
fn moved(b: &Bounds, m: Mat4) -> Bounds {
    let pts = corners(b).map(|p| m.transform_point3(p));
    let (mut min, mut max) = (pts[0], pts[0]);
    for p in pts {
        min = min.min(p);
        max = max.max(p);
    }
    Bounds { min, max }
}

fn union(a: Option<Bounds>, b: Bounds) -> Bounds {
    match a {
        Some(a) => Bounds {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
        },
        None => b,
    }
}

/// The distance along the ray to the box, `None` when the ray misses it.
fn ray_box(origin: Vec3, dir: Vec3, b: &Bounds) -> Option<f32> {
    let inv = dir.recip();
    let t1 = (b.min - origin) * inv;
    let t2 = (b.max - origin) * inv;
    let near = t1.min(t2).max_element();
    let far = t1.max(t2).min_element();
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

/// The turn about z of a place matrix, in radians, when it has no other
/// turn.
fn turn_z(m: Mat4) -> Option<f32> {
    let z = m.z_axis.truncate().normalize_or_zero();
    (z.abs_diff_eq(Vec3::Z, 1e-4)).then(|| m.x_axis.y.atan2(m.x_axis.x))
}

impl App {
    /// Drops the scene of the project that closes. The next project builds
    /// its own scene.
    pub(super) fn scene_reset(&mut self) {
        if let Some((_, cancel)) = self.scene.job.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        let rev = self.scene.rev + 1;
        self.scene = Scene {
            rev,
            fit_all: true,
            ..Scene::default()
        };
    }

    /// The place of the selected object, the frame of the view.
    pub(super) fn view_frame(&self) -> Mat4 {
        (self.project.as_ref())
            .and_then(|s| s.place_of(&self.object))
            .unwrap_or(Mat4::IDENTITY)
    }

    /// Takes the result of a build, starts a new build when the project,
    /// the scene or the selection changed, and keeps the meshes in the
    /// frame of the selected object.
    pub(super) fn poll_scene(&mut self) {
        if let Some((rx, _)) = &self.scene.job
            && let Ok(b) = rx.try_recv()
        {
            self.scene.job = None;
            self.scene.builder = Some(b.builder);
            self.scene.errors = b.view.errors;
            let items: Vec<Item> = (b.view.items.into_iter())
                .map(|i| Item {
                    bounds: i.mesh.bounds(),
                    object: i.object,
                    mesh: i.mesh,
                    world: i.matrix,
                    color: [i.color[0], i.color[1], i.color[2]],
                })
                .collect();
            // A build from the cache gives the same meshes: the view keeps
            // them.
            let same = items.len() == self.scene.items.len()
                && (items.iter().zip(&self.scene.items)).all(|(a, b)| {
                    a.object == b.object
                        && Arc::ptr_eq(&a.mesh, &b.mesh)
                        && a.world == b.world
                        && a.color == b.color
                });
            if !same {
                self.scene.items = items;
                self.scene.frame = None;
            }
            self.scene.key = Some(b.key);
        }
        if self.scene.frame != Some(self.view_frame()) {
            self.scene_draw();
        }
        self.scene_fit_all();
        if self.scene.job.is_some() || self.scene.checked.is_some_and(|t| t.elapsed() < CHECK) {
            return;
        }
        self.scene.checked = Some(Instant::now());
        let Some(s) = &self.project else { return };
        let key = Key {
            project: s.project().clone(),
            scene: s.scene_id().to_string(),
            skip: self.object.clone(),
        };
        if self.scene.key.as_ref() == Some(&key) {
            return;
        }
        let mut builder = match self.scene.builder.take() {
            Some(mut b) => {
                b.follow(s);
                b
            }
            None => s.scene_builder(),
        };
        let cfg = self.cfg.config.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let c = cancel.clone();
        self.scene.key = Some(key.clone());
        std::thread::spawn(move || {
            let view = builder.scene_without(&cfg, Some(&key.skip), &c);
            let _ = tx.send(Built { builder, view, key });
        });
        self.scene.job = Some((rx, cancel));
    }

    /// Puts the meshes of the other objects into the frame of the selected
    /// object.
    fn scene_draw(&mut self) {
        let frame = self.view_frame();
        let to_view = frame.inverse();
        let show_all = self.show_all;
        let sc = &mut self.scene;
        sc.frame = Some(frame);
        sc.draw.clear();
        sc.draw_objects.clear();
        sc.bounds = None;
        sc.rev += 1;
        if !show_all {
            return;
        }
        for it in sc.items.iter().filter(|i| i.object != self.object) {
            let place = to_view * it.world;
            if let Some(b) = &it.bounds {
                sc.bounds = Some(union(sc.bounds, moved(b, place)));
            }
            sc.draw.push(SceneDraw {
                mesh: it.mesh.clone(),
                place,
                color: it.color,
            });
            sc.draw_objects.push(it.object.clone());
        }
    }

    /// Shows all objects of the scene (`on`), or only the selected object.
    /// The view fits the objects that show.
    pub(super) fn set_show_all(&mut self, on: bool) {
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
    pub(super) fn free_corner(&self) -> Option<Vec3> {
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
    pub(super) fn copy_shift(&self) -> [f64; 3] {
        let own = (self.info.as_ref()).map(|i| moved(&i.bounds, self.view_frame()));
        match (own, self.free_corner()) {
            (Some(b), Some(c)) => [(c.x - b.min.x) as f64, 0.0, 0.0],
            _ => [GAP as f64, 0.0, 0.0],
        }
    }

    /// Moves a new object after its first build, so that the corner of its
    /// bounds is at the point of `place_new`. A model that goes below the
    /// floor goes up to it.
    pub(super) fn place_new_object(&mut self) {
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
    fn scene_fit_all(&mut self) {
        if !self.show_all || (self.scene.fit_all && self.tab_view() != super::TabView::Model) {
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
    pub(super) fn scene_fit(&mut self) -> bool {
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
    pub(super) fn fit_all_soon(&mut self) {
        self.scene.fit_all = self.show_all;
    }

    /// The user moved the camera or fitted the view: the fit to all objects
    /// after the open does not come.
    pub(super) fn no_fit_all(&mut self) {
        self.scene.fit_all = false;
    }

    /// The bounds of the floor grid: the model and the other objects, down
    /// to the floor of the room (z = 0 of the world).
    pub(super) fn grid_bounds(&self) -> Option<Bounds> {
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
    pub(super) fn scene_hit(&self, origin: Vec3, dir: Vec3, planes: &[Vec4]) -> Option<(String, f32)> {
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
    pub(super) fn keep_camera(&mut self, old: Mat4, cam: (Vec3, f32, f32)) {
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
    pub(super) fn scene_shown(&self) -> Vec<String> {
        let mut ids = self.scene.draw_objects.clone();
        ids.dedup();
        ids
    }

    /// True when the meshes of the other objects are for the project, the
    /// scene and the selection of now.
    pub(super) fn scene_ready(&self) -> bool {
        if self.scene.job.is_some() {
            return false;
        }
        let Some(s) = &self.project else { return true };
        self.scene.key.as_ref().is_some_and(|k| {
            k.project == *s.project() && k.scene == s.scene_id() && k.skip == self.object
        })
    }

    /// True while the other objects build.
    pub(super) fn scene_busy(&self) -> bool {
        self.scene.job.is_some()
    }
}
