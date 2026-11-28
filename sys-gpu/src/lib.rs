//! The `wgpu` renderer of the 3D view.
//!
//! The renderer draws into its own texture (`Target`): own color, depth,
//! stencil and sample count. It needs no window. Thus the view, the
//! thumbnails, the snapshots and the MCP images use the same path. The app
//! shows the texture in egui.
//!
//! The parts of a frame:
//!
//! - A mesh library (`Renderer::add_mesh`): one vertex buffer for each
//!   different shape.
//! - Instances (`Renderer::set_instances`): a matrix, a color and flags for
//!   each copy of a mesh. A matrix can turn, move, scale and mirror.
//! - Lines (`Segment`) as thin quads with a width in pixels: grid, bounds
//!   box, axes, section outlines and the wireframe.
//! - A section cut in world space with cut faces (caps) from the stencil.
//! - An overlay (`Overlay`): toolpaths in steps, lines, labels, dimension
//!   lines and faces.
//! - A shadow map of one sun light.
//! - Picking on the CPU (`Renderer::pick`).
//! - Readback of the target to RGBA bytes (`Target::read_rgba`).
//! - The photo path tracer as a compute shader (`PathTracer`).
//!
//! The backends are Vulkan, Metal and DirectX 12. The OpenGL backend is not
//! compiled in.

#![forbid(unsafe_code)]

mod camera;
mod caps;
mod context;
mod draw;
mod encode;
mod grid;
mod instance;
mod lines;
mod mesh;
mod overlay;
mod pick;
mod pipelines;
mod renderer;
mod shadow;
mod target;
mod trace;

pub use camera::{OrbitCamera, Ray};
pub use context::{AdapterInfo, Gpu, GpuError, adapter_names, block_on};
pub use grid::{AXIS_X, AXIS_Y, AXIS_Z, Theme, axes, bed_grid, bounds_box, floor_grid};
pub use instance::{Flags, Instance};
pub use lines::Segment;
pub use mesh::{MeshData, MeshId, feature_edges};
pub use overlay::{Line, Overlay, OverlayItem, OverlayStep, Tube};
pub use pick::Hit;
pub use renderer::{Background, Frame, FrameInfo, LabelSpot, Renderer, Section, ShadowOptions};
pub use target::{COLOR_FORMAT, DEPTH_FORMAT, Target};
pub use trace::{PathTracer, TraceNode, TraceScene, TraceSky, TraceTri, TraceView};

/// The shaders take at most this number of section planes.
pub const MAX_PLANES: usize = 3;

/// The default part color, sRGB 0 to 1 (#ff9300).
pub const ORANGE: [f32; 3] = [1.0, 0.576, 0.0];
