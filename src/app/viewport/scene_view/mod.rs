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

use crate::app::App;
use crate::mesh::{Bounds, Mesh};
use crate::render::SceneDraw;
use cgeocad_session::project::ProjectSession;
use cgeocad_session::project_build::SceneView;
use glam::{Mat4, Vec3, Vec4};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

mod interact;

use std::time::{Duration, Instant};

/// The time between two checks of the project for a new build.
pub(crate) const CHECK: Duration = Duration::from_millis(250);

/// The space in mm between a new object and the other objects.
pub(crate) const GAP: f32 = 100.0;

/// The inputs of one build of the scene.
#[derive(Clone, PartialEq)]
pub(crate) struct Key {
    pub(crate) project: cgeocad_scene::Project,
    pub(crate) scene: String,
    pub(crate) skip: String,
}

/// One mesh of another object, at its place in the world.
pub(crate) struct Item {
    pub(crate) object: String,
    pub(crate) mesh: Arc<Mesh>,
    pub(crate) world: Mat4,
    pub(crate) color: [f32; 3],
    /// The bounds of the mesh in its own frame.
    pub(crate) bounds: Option<Bounds>,
}

/// The result of a build on the other thread.
pub(crate) struct Built {
    pub(crate) builder: ProjectSession,
    pub(crate) view: SceneView,
    pub(crate) key: Key,
}

/// The state of the scene of the window.
#[derive(Default)]
pub(crate) struct Scene {
    /// The session of the builds, while no build runs.
    pub(crate) builder: Option<ProjectSession>,
    pub(crate) job: Option<(Receiver<Built>, Arc<AtomicBool>)>,
    /// The inputs of the last build that started.
    pub(crate) key: Option<Key>,
    pub(crate) checked: Option<Instant>,
    pub(crate) items: Vec<Item>,
    /// The objects that did not build, with the reason.
    pub(crate) errors: Vec<(String, String)>,
    /// The meshes of the other objects in the frame of the selected object.
    pub(crate) draw: Vec<SceneDraw>,
    /// The object of each entry of `draw`.
    pub(crate) draw_objects: Vec<String>,
    /// The bounds of `draw` in the frame of the selected object.
    pub(crate) bounds: Option<Bounds>,
    /// Changes when `draw` changes.
    pub(crate) rev: u64,
    /// The place of the selected object that `draw` uses.
    pub(crate) frame: Option<Mat4>,
    /// Fit the view to all objects when the first build of the scene and of
    /// the selected object end.
    pub(crate) fit_all: bool,
}

/// The corners of a box.
pub(crate) fn corners(b: &Bounds) -> [Vec3; 8] {
    std::array::from_fn(|k| {
        Vec3::new(
            if k & 1 == 0 { b.min.x } else { b.max.x },
            if k & 2 == 0 { b.min.y } else { b.max.y },
            if k & 4 == 0 { b.min.z } else { b.max.z },
        )
    })
}

/// The bounds of `b` moved by `m`.
pub(crate) fn moved(b: &Bounds, m: Mat4) -> Bounds {
    let pts = corners(b).map(|p| m.transform_point3(p));
    let (mut min, mut max) = (pts[0], pts[0]);
    for p in pts {
        min = min.min(p);
        max = max.max(p);
    }
    Bounds { min, max }
}

pub(crate) fn union(a: Option<Bounds>, b: Bounds) -> Bounds {
    match a {
        Some(a) => Bounds {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
        },
        None => b,
    }
}

/// The distance along the ray to the box, `None` when the ray misses it.
pub(crate) fn ray_box(origin: Vec3, dir: Vec3, b: &Bounds) -> Option<f32> {
    let inv = dir.recip();
    let t1 = (b.min - origin) * inv;
    let t2 = (b.max - origin) * inv;
    let near = t1.min(t2).max_element();
    let far = t1.max(t2).min_element();
    (far >= near.max(0.0)).then_some(near.max(0.0))
}

/// The turn about z of a place matrix, in radians, when it has no other
/// turn.
pub(crate) fn turn_z(m: Mat4) -> Option<f32> {
    let z = m.z_axis.truncate().normalize_or_zero();
    (z.abs_diff_eq(Vec3::Z, 1e-4)).then(|| m.x_axis.y.atan2(m.x_axis.x))
}

impl App {
    /// Drops the scene of the project that closes. The next project builds
    /// its own scene.
    pub(crate) fn scene_reset(&mut self) {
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
    pub(crate) fn view_frame(&self) -> Mat4 {
        (self.project.as_ref())
            .and_then(|s| s.place_of(&self.object))
            .unwrap_or(Mat4::IDENTITY)
    }

    /// Takes the result of a build, starts a new build when the project,
    /// the scene or the selection changed, and keeps the meshes in the
    /// frame of the selected object.
    pub(crate) fn poll_scene(&mut self) {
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
    pub(crate) fn scene_draw(&mut self) {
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
}
