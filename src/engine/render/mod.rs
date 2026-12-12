//! The 3D view of the app on the `wgpu` renderer (`cgeocad-sys-gpu`). The
//! view draws into its own texture, and egui shows the texture. The
//! thumbnails use the same code without a window.
//!
//! The mesh is an `Assembly`: each part is one mesh of the renderer and one
//! instance. The style of each part (`PartStyle`) gives the color, the
//! movement (the instance matrix), the transparency and the highlight.
//!
//! The other objects of the scene of a project (`SceneDraw`) are more
//! meshes and instances, in the frame of the model. They do not explode and
//! have the id `SCENE_ID + i`.
//!
//! Section cut: the planes are in model space, before the part offset. The
//! renderer takes them as world planes, and each instance moves them by its
//! offset (`Instance::clip_shift`). Thus the cut moves with the part, as in
//! 0.8. The cut faces come from the stencil of the own target.

use crate::assembly::Assembly;
use cgeocad_sys_gpu as sg;
use glam::{Mat4, Vec3, Vec4};
use std::collections::HashMap;
use std::sync::Arc;

mod screen;

pub use screen::{NO_GPU, Screen, has_adapter, wgpu_options};
pub use sg::{Background, Gpu, ORANGE, Overlay, OverlayStep, Tube};

/// The samples of the own target: 4x MSAA, as the window of 0.8.
pub const SAMPLES: u32 = 4;

/// How to draw one part of the assembly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartStyle {
    /// sRGB, 0 to 1.
    pub color: [f32; 3],
    /// Movement of the part, in mm.
    pub offset: Vec3,
    /// 1 is opaque. Transparent parts draw after the opaque parts. 0 hides
    /// the part.
    pub alpha: f32,
    /// Brighter, with an accent rim.
    pub highlight: bool,
}

impl Default for PartStyle {
    fn default() -> PartStyle {
        PartStyle {
            color: ORANGE,
            offset: Vec3::ZERO,
            alpha: 1.0,
            highlight: false,
        }
    }
}

/// The instance id of the first object of the scene. The parts of the
/// model have the ids below it.
pub const SCENE_ID: u32 = 1 << 24;

/// One mesh of another object of the scene, in the frame of the model.
#[derive(Clone)]
pub struct SceneDraw {
    pub mesh: Arc<crate::mesh::Mesh>,
    /// The place in the frame of the model.
    pub place: Mat4,
    /// sRGB, 0 to 1.
    pub color: [f32; 3],
}

/// What to draw in one frame.
pub struct View {
    /// The view-projection matrix of the camera of the app (OpenGL depth
    /// from -1 to 1). `paint` changes it to the depth of `wgpu`.
    pub mvp: Mat4,
    pub eye: Vec3,
    pub show_mesh: bool,
    /// Transparency of the whole mesh (the ghost in the slice view). It
    /// multiplies the alpha of each part.
    pub mesh_alpha: f32,
    /// The style of each part of the assembly, in part order. A missing
    /// entry uses `PartStyle::default()`.
    pub parts: Vec<PartStyle>,
    pub wireframe: bool,
    pub grid: bool,
    /// Overlay preview (for example a slice): draw steps 0..=layer.
    pub layer: Option<usize>,
    pub section: Section,
    /// The background: the gradient of the view, or transparent for the
    /// thumbnails.
    pub background: sg::Background,
    /// The sun shadow on the parts and on the floor.
    pub shadow: bool,
    /// Pixels for each point of egui: the width of the lines.
    pub line_scale: f32,
    /// Draw the other objects of the scene (`set_scene`).
    pub scene: bool,
}

/// The section cut of one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// The planes in model space, before the part offset. A point p of a
    /// part stays when `plane.truncate().dot(p) + plane.w >= 0.0` for all
    /// planes. The renderer uses the first `sg::MAX_PLANES`.
    pub planes: Vec<Vec4>,
    /// Rectangles to show where the planes are, as 4 corners in view
    /// space (with the part offset).
    pub outlines: Vec<[Vec3; 4]>,
}

/// Changes the depth of an OpenGL projection (-1 to 1) to the depth of
/// `wgpu` (0 to 1).
const GL_TO_WGPU: Mat4 = Mat4::from_cols_array(&[
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 0.5, 0.0, //
    0.0, 0.0, 0.5, 1.0,
]);

/// The content of the grid lines.
#[derive(Clone, Copy, PartialEq)]
enum GridKey {
    None,
    /// The floor grid: the bounds (bits) and the theme.
    Floor([u32; 6], bool),
    /// The bed of the Optimize tab: width and depth (bits) and the theme.
    Bed(u32, u32, bool),
}

pub struct Renderer {
    gpu: Arc<Gpu>,
    r: sg::Renderer,
    /// The mesh of each part of the assembly and its place.
    parts: Vec<(sg::MeshId, Mat4)>,
    /// The meshes in the library, each one time.
    meshes: Vec<sg::MeshId>,
    mesh_rev: u64,
    /// The meshes of the other objects of the scene, their places and
    /// colors.
    scene: Vec<(sg::MeshId, Mat4, [f32; 3])>,
    /// The uploaded meshes of the scene. The `Arc` keeps the mesh, so that
    /// its address stays its key.
    scene_meshes: Vec<(Arc<crate::mesh::Mesh>, sg::MeshId)>,
    scene_rev: u64,
    slice_rev: u64,
    grid: Vec<sg::Segment>,
    grid_key: GridKey,
    target: Option<sg::Target>,
}

fn theme(dark: bool) -> sg::Theme {
    if dark {
        sg::Theme::Dark
    } else {
        sg::Theme::Light
    }
}

impl Renderer {
    pub fn new(gpu: Arc<Gpu>) -> Renderer {
        Renderer {
            r: sg::Renderer::new(&gpu),
            gpu,
            parts: Vec::new(),
            meshes: Vec::new(),
            mesh_rev: u64::MAX,
            scene: Vec::new(),
            scene_meshes: Vec::new(),
            scene_rev: u64::MAX,
            slice_rev: u64::MAX,
            grid: Vec::new(),
            grid_key: GridKey::None,
            target: None,
        }
    }

    /// Uploads the parts of `assembly` when `rev` changes. The colors and
    /// offsets come with each `View`.
    pub fn set_mesh(&mut self, assembly: Option<&Assembly>, rev: u64) {
        if rev == self.mesh_rev {
            return;
        }
        self.mesh_rev = rev;
        for id in self.meshes.drain(..) {
            self.r.remove_mesh(id);
        }
        self.parts.clear();
        let Some(a) = assembly else { return };
        let m = &a.mesh;
        // The copies of a marked model share the mesh of their shape.
        let mut shapes: HashMap<usize, sg::MeshId> = HashMap::new();
        for (i, p) in a.parts.iter().enumerate() {
            let copy = a.copies.get(i).copied().flatten();
            if let Some(&id) = copy.and_then(|(shape, _)| shapes.get(&shape)) {
                self.parts
                    .push((id, copy.map_or(Mat4::IDENTITY, |(_, place)| place)));
                continue;
            }
            let (id, place) = match copy {
                Some((shape, place)) if place.determinant().abs() > 1e-12 => {
                    // The shape in its own frame: the part moved back.
                    let local = part_mesh(a, i, place.inverse());
                    let id = self.r.add_mesh(&self.gpu, &local.data());
                    shapes.insert(shape, id);
                    (id, place)
                }
                _ => {
                    let id = self.r.add_mesh(
                        &self.gpu,
                        &sg::MeshData {
                            vertices: &m.vertices,
                            triangles: &m.triangles[p.tris.clone()],
                            edges: Some(&a.edges[p.edges.clone()]),
                        },
                    );
                    (id, Mat4::IDENTITY)
                }
            };
            self.meshes.push(id);
            self.parts.push((id, place));
        }
    }

    /// Takes the other objects of the scene when `rev` changes. Items with
    /// the same mesh share it. A mesh that was uploaded before stays, so a
    /// new place or a new selection uploads nothing.
    pub fn set_scene(&mut self, items: &[SceneDraw], rev: u64) {
        if rev == self.scene_rev {
            return;
        }
        self.scene_rev = rev;
        self.scene.clear();
        let mut keep: Vec<(Arc<crate::mesh::Mesh>, sg::MeshId)> = Vec::new();
        for it in items {
            let known = |list: &[(Arc<crate::mesh::Mesh>, sg::MeshId)]| {
                (list.iter())
                    .find(|(m, _)| Arc::ptr_eq(m, &it.mesh))
                    .map(|&(_, id)| id)
            };
            let id = match known(&keep) {
                Some(id) => id,
                None => {
                    let id = match known(&self.scene_meshes) {
                        Some(id) => id,
                        None => self.r.add_mesh(
                            &self.gpu,
                            &sg::MeshData {
                                vertices: &it.mesh.vertices,
                                triangles: &it.mesh.triangles,
                                edges: None,
                            },
                        ),
                    };
                    keep.push((it.mesh.clone(), id));
                    id
                }
            };
            self.scene.push((id, it.place, it.color));
        }
        for (m, id) in std::mem::replace(&mut self.scene_meshes, keep.clone()) {
            if !keep.iter().any(|(k, _)| Arc::ptr_eq(k, &m)) {
                self.r.remove_mesh(id);
            }
        }
    }

    /// Uploads the overlay that `overlay` makes, when `rev` is new.
    pub fn set_overlay(&mut self, rev: u64, overlay: impl FnOnce() -> Option<Overlay>) {
        if rev == self.slice_rev {
            return;
        }
        self.slice_rev = rev;
        let o = overlay();
        self.r.set_overlay(&self.gpu, o.as_ref());
    }

    /// Floor grid around the model: 10 mm cells, brighter every 50 mm, X/Y
    /// axes.
    pub fn set_grid(&mut self, min: Vec3, max: Vec3, dark: bool) {
        let bits = [min.x, min.y, min.z, max.x, max.y, max.z].map(f32::to_bits);
        let key = GridKey::Floor(bits, dark);
        if key != self.grid_key {
            self.grid_key = key;
            self.grid = sg::floor_grid(min, max, theme(dark));
        }
    }

    /// The bed of the Optimize tab: a grid from (0, 0) to (`w`, `d`) at
    /// z = 0, 10 mm cells, brighter every 50 mm, and the outline.
    pub fn set_bed(&mut self, w: f32, d: f32, dark: bool) {
        let key = GridKey::Bed(w.to_bits(), d.to_bits(), dark);
        if key != self.grid_key {
            self.grid_key = key;
            self.grid = sg::bed_grid(w, d, theme(dark));
        }
    }

    /// The instances and the frame of `view`.
    fn frame(&mut self, view: &View) -> sg::Frame {
        let instances: Vec<sg::Instance> = (self.parts.iter().enumerate())
            .map(|(i, &(mesh, place))| {
                let s = view.parts.get(i).copied().unwrap_or_default();
                let at = Mat4::from_translation(s.offset) * place;
                let mut inst = sg::Instance::new(mesh, at, s.color);
                inst.alpha = s.alpha;
                inst.clip_shift = s.offset;
                inst.id = i as u32;
                if s.highlight {
                    inst.flags = sg::Flags::SELECTED;
                }
                inst
            })
            .collect();
        let mut instances = instances;
        if view.scene {
            for (k, &(mesh, place, color)) in self.scene.iter().enumerate() {
                let mut inst = sg::Instance::new(mesh, place, color);
                inst.id = SCENE_ID + k as u32;
                instances.push(inst);
            }
        }
        if instances.as_slice() != self.r.instances() {
            self.r.set_instances(&instances);
        }
        let planes = &view.section.planes[..view.section.planes.len().min(sg::MAX_PLANES)];
        sg::Frame {
            view_proj: GL_TO_WGPU * view.mvp,
            eye: view.eye,
            background: view.background,
            show_mesh: view.show_mesh,
            mesh_alpha: view.mesh_alpha,
            wireframe: view.wireframe,
            lines: if view.grid {
                self.grid.clone()
            } else {
                Vec::new()
            },
            section: sg::Section {
                planes: planes.to_vec(),
                outlines: view.section.outlines.clone(),
            },
            caps: true,
            overlay_step: view.layer,
            shadow: view.shadow.then(|| sg::ShadowOptions {
                ground_z: self.grid_floor(),
                ..Default::default()
            }),
            line_scale: view.line_scale,
        }
    }

    /// The height of the floor: the grid, or the lowest point of the parts.
    fn grid_floor(&self) -> f32 {
        match self.grid_key {
            GridKey::Floor(b, _) => f32::from_bits(b[2]).min(0.0) - 0.01,
            _ => self.r.bounds().map_or(0.0, |(lo, _)| lo.z.min(0.0)),
        }
    }

    /// Draws `view` into the own target of `width` x `height` pixels.
    /// Returns the target and true when its texture is new (after a size
    /// change): the caller then gives the new texture to egui.
    pub fn paint(&mut self, view: &View, width: u32, height: u32) -> (&sg::Target, bool) {
        let frame = self.frame(view);
        let new = match &mut self.target {
            Some(t) if t.size() == (width.max(1), height.max(1)) => false,
            _ => {
                self.target = Some(sg::Target::new(&self.gpu, width, height, SAMPLES));
                true
            }
        };
        let target = self.target.as_ref().expect("made above");
        self.r.render(&self.gpu, target, &frame);
        (target, new)
    }

    /// Draws `view` with `assembly` into a square of `px` pixels and
    /// returns the RGBA pixels, top row first.
    pub fn snapshot(&mut self, assembly: &Assembly, view: &View, px: u32) -> Vec<u8> {
        self.mesh_rev = u64::MAX;
        self.set_mesh(Some(assembly), u64::MAX - 1);
        let frame = self.frame(view);
        self.r.snapshot(&self.gpu, &frame, px, px, SAMPLES)
    }
}

/// A part of an assembly as a mesh of its own, with its edges.
struct PartMesh {
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    edges: Vec<[u32; 2]>,
}

impl PartMesh {
    fn data(&self) -> sg::MeshData<'_> {
        sg::MeshData {
            vertices: &self.vertices,
            triangles: &self.triangles,
            edges: Some(&self.edges),
        }
    }
}

/// Part `i` of `a`, moved by `m`. A mirror keeps the faces outside.
fn part_mesh(a: &Assembly, i: usize, m: Mat4) -> PartMesh {
    let p = &a.parts[i];
    let mut index: HashMap<u32, u32> = HashMap::new();
    let mut vertices = Vec::new();
    let mut at = |v: u32| {
        *index.entry(v).or_insert_with(|| {
            vertices.push(m.transform_point3(a.mesh.vertices[v as usize]));
            vertices.len() as u32 - 1
        })
    };
    let flip = m.determinant() < 0.0;
    let triangles = (a.mesh.triangles[p.tris.clone()].iter())
        .map(|t| {
            let t = t.map(&mut at);
            if flip { [t[0], t[2], t[1]] } else { t }
        })
        .collect();
    let edges = (a.edges[p.edges.clone()].iter())
        .map(|e| e.map(&mut at))
        .collect();
    PartMesh {
        vertices,
        triangles,
        edges,
    }
}
