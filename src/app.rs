//! The egui application: parameter panel, 3D view, export and slice preview.

use crate::assembly::Assembly;
use crate::definition;
use crate::examples;
use cgeocad_plugin_api::quantity;
use crate::export::{self, Format, Meta, Slicer};
use crate::mesh::{Bounds, Mesh};
use crate::openscad::{self, Engine};
use crate::params::{self, Param, Value, Widget};
use cgeocad_params::unit::Unit;
use crate::pathtrace;
use crate::presets;
use crate::recent;
use crate::render::{self, View};
use crate::settings::AppSettings;
use crate::slicer::{self, Settings, Sliced};
use crate::telemetry::{self, Event, Source};
use crate::ui;
use crate::update;
use eframe::egui::{self, Color32, RichText, Vec2};
use glam::{Mat4, Vec3};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};
use tabs::{Owner, TabView};

mod close_ask;
mod dock;
mod docs;
mod drop_file;
mod fix_info;
mod fold;
mod left_tabs;
mod marks_job;
mod marks_ui;
mod measure;
mod message;
mod object_fields;
mod objects_card;
mod open_file;
mod optimize_tab;
mod part_card;
mod part_kinds;
mod plugin_mcp;
pub(crate) mod plugin_menu;
mod plugin_notices;
mod rename_notice;
mod plugin_requests;
pub(crate) mod plugin_tabs;
pub(crate) use plugin_requests::write_document;
mod plugins;
mod project_actions;
mod project_file;
mod project_menu;
mod project_panel;
mod project_values;
mod remote;
mod rename;
mod save_state;
mod scene_view;
mod scenes;
mod section;
mod select;
mod short_text;
mod start;
mod state;
mod tabs;
mod thumb;
mod tour;
mod tour_steps;
mod undo;
mod view_cube;
mod view3d;

/// The width of the list of sections of the Settings view, and the most
/// width of its pages.
const SETTINGS_NAV: f32 = 340.0;
const SETTINGS_PAGE: f32 = 760.0;

/// The least width of the 3D view with both side panels open. In a
/// narrower window, the panel at the right hides by itself.
const VIEW_MIN: f32 = 360.0;

const DEBOUNCE: Duration = Duration::from_millis(350);
/// Auto save writes the set when the values do not change for this time.
const AUTOSAVE: Duration = Duration::from_millis(600);

#[derive(PartialEq, Clone, Copy)]
enum Menu {
    File,
    Edit,
    Model,
    View,
    Plugins,
    Help,
}

const MENUS: [(Menu, &str); 6] = [
    (Menu::File, "File"),
    (Menu::Edit, "Edit"),
    (Menu::Model, "Model"),
    (Menu::View, "View"),
    (Menu::Plugins, "Plugins"),
    (Menu::Help, "Help"),
];

/// The exports of the Model menu and of the export menu of the bars: the
/// format, and true for the model as built (no plate).
const EXPORTS: [(Format, bool); 4] = [
    (Format::ThreeMf, false),
    (Format::Stl, false),
    (Format::Stl, true),
    (Format::Step, true),
];

/// The label of an export: the format and what the file has.
fn export_label(fmt: Format, built: bool) -> &'static str {
    match (fmt, built) {
        (Format::ThreeMf, _) => "3MF: the plate",
        (Format::Stl, false) => "STL: the plate",
        (Format::Stl, true) => "STL: the model as built",
        (Format::Step, _) => "STEP: the model as built",
    }
}

/// What an exported file has, for the message after the export.
fn export_content(built: bool) -> &'static str {
    if built {
        "the model as built"
    } else {
        "the plate of the Optimize tab"
    }
}

/// The tooltip of an export entry.
fn export_tip(fmt: Format, built: bool) -> String {
    let what = if built {
        "The model as OpenSCAD made it: no plate and no print fixes."
    } else {
        "The plate of the Optimize tab: the print parts in print position, with the print \
         fixes that are on."
    };
    format!("{what}\nFormat: {}", fmt.label())
}

/// Named camera views: label, yaw, pitch.
const VIEWS: [(&str, f32, f32); 4] = [
    ("Iso", -0.9, 0.55),
    ("Top", -std::f32::consts::FRAC_PI_2, 1.5697),
    ("Front", -std::f32::consts::FRAC_PI_2, 0.0),
    ("Right", 0.0, 0.0),
];

const REPO: &str = "https://github.com/cgeosoft/cgeocad";

const SHORTCUTS: [(&str, &str); 26] = [
    ("Ctrl+Shift+N", "New project"),
    ("Ctrl+N", "New model"),
    ("Ctrl+O", "Open a file"),
    ("Ctrl+S", "Save project"),
    ("Ctrl+Shift+S", "Save project as"),
    ("Ctrl+W", "Close the project and show the start page"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z, Ctrl+Y", "Redo"),
    ("Ctrl+,", "Settings"),
    ("Ctrl+Q", "Quit"),
    ("Alt+F, E, M, V, P, H", "Open a menu"),
    ("1, 2, 3, 4", "The tabs at the left: Project, Parameters, Parts, Checks"),
    ("F11", "Full screen"),
    ("F5", "Build now"),
    ("F, double click", "Fit the selected object"),
    ("W", "Wireframe"),
    ("E", "Explode the parts"),
    ("M", "Measure the distance between two points"),
    ("O", "Model or Optimize tab"),
    ("R", "Model or Render tab"),
    ("Up, Down, PgUp, PgDn", "Change the slice layer"),
    ("Left drag", "Orbit"),
    ("Right drag, Shift + left drag", "Pan"),
    ("Click", "Select a part, or another object"),
    ("Right click", "Part menu: focus, color"),
    ("Esc", "Clear the selection and the focus"),
];

/// What a photo render depends on. A change restarts the render.
#[derive(Clone, Copy, PartialEq)]
struct PhotoKey {
    cam: pathtrace::Camera,
    look: pathtrace::Look,
    mesh_rev: u64,
    /// Part colors and part moves (`App::photo_model_key`).
    model: u64,
    size: (usize, usize),
    samples: u32,
}

/// The GPU path tracer of the photo renders.
enum Gpu {
    /// Not made yet: the first photo makes it.
    Untried,
    Ready(pathtrace::gpu::Queue),
    /// The context cannot run it, or it failed. Photos render on the CPU.
    Off,
}

/// Pages of the Settings window.
#[derive(Clone, Copy, PartialEq)]
enum SettingsPage {
    Appearance,
    Sets,
    OpenScad,
    Printer,
    Mcp,
    Updates,
    Plugins,
    Privacy,
}

/// Photo render settings shown in the Render tab.
struct PhotoSettings {
    color: [u8; 3],
    finish: &'static str,
    layer_lines: bool,
    studio: pathtrace::Studio,
    samples: u32,
    /// Output image size in pixels.
    width: usize,
    height: usize,
    exposure: f32,
}

const RESOLUTIONS: [(&str, usize, usize); 8] = [
    ("HD 720p", 1280, 720),
    ("Full HD 1080p", 1920, 1080),
    ("QHD 1440p", 2560, 1440),
    ("4K UHD", 3840, 2160),
    ("Site preview 4:3", 1600, 1200),
    ("Square 1:1", 1080, 1080),
    ("Portrait 4:5", 1080, 1350),
    ("Story 9:16", 1080, 1920),
];

const SWATCHES: [(&str, [u8; 3]); 8] = [
    ("Orange", [0xff, 0x93, 0x00]),
    ("CgeoFab", [0xeb, 0x6f, 0x40]),
    ("Grey", [0x8d, 0x93, 0x9c]),
    ("Black", [0x26, 0x27, 0x2a]),
    ("White", [0xee, 0xee, 0xec]),
    ("Red", [0xc8, 0x2a, 0x2a]),
    ("Blue", [0x1f, 0x5f, 0xc8]),
    ("Green", [0x2e, 0x9e, 0x52]),
];

/// The area of the 3D view that is clear of the controls: the view cube
/// with the view buttons at the top right, and the display buttons at the
/// bottom. The projection has its center at the center of this area, and a
/// fit uses its size. Thus a fitted model is not behind the controls, and
/// the camera turns around the middle of the free area.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clear {
    /// The center of the area from the center of the view: x to the right
    /// and y down, as parts of the width and the height of the view.
    center: Vec2,
    /// The width and the height of the area, as parts of the view.
    size: Vec2,
}

impl Clear {
    /// The full view.
    const ALL: Clear = Clear {
        center: Vec2::ZERO,
        size: Vec2::ONE,
    };

    /// The clear area of a view with the aspect `aspect`. The controls
    /// cover a block of the size `block` at the top right and a band of
    /// the height `bottom` at the bottom, all as parts of the view. The
    /// area is below the block or at the left of it: the one that shows a
    /// fitted model larger.
    fn of(aspect: f32, block: Vec2, bottom: f32) -> Clear {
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

struct Camera {
    yaw: f32,
    pitch: f32,
    dist: f32,
    target: Vec3,
    /// Parallel projection instead of perspective. The visible size
    /// at the target is the same in both.
    ortho: bool,
    /// The width divided by the height of the 3D view.
    aspect: f32,
    /// The area of the view that is clear of the controls.
    clear: Clear,
    /// The point that the camera turns around, after a zoom to a point:
    /// the point of the zoom. `None`: the camera turns around its target.
    pivot: Option<Vec3>,
}

impl Camera {
    const FOV: f32 = 0.6;
    /// The aspect before the first frame of the 3D view.
    const ASPECT: f32 = 1.5;

    /// The distance at which a sphere of radius 1 fills a view of the
    /// aspect `aspect`, with a margin: the height or the width, whichever
    /// is less.
    fn fit_scale(aspect: f32) -> f32 {
        Self::fit_scale_in(aspect, Vec2::ONE)
    }

    /// `fit_scale` for a sphere that fills only the part `part` of the
    /// width and the height of the view.
    fn fit_scale_in(aspect: f32, part: Vec2) -> f32 {
        let tan = (Self::FOV * 0.5).tan();
        let half_v = (part.y.max(0.05) * tan).atan();
        let half_h = (part.x.max(0.05) * aspect.max(0.05) * tan).atan();
        1.1 / half_v.min(half_h).sin()
    }

    /// Sets the aspect of the 3D view. The distance changes so that the
    /// model has the same size in the new view, relative to a fit: a model
    /// that filled the view still fills it.
    fn set_aspect(&mut self, aspect: f32) {
        if !aspect.is_finite() || aspect <= 0.0 || (aspect - self.aspect).abs() < 1e-4 {
            return;
        }
        self.dist *= Self::fit_scale(aspect) / Self::fit_scale(self.aspect);
        self.aspect = aspect;
    }

    fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * cy, cp * sy, sp) * self.dist
    }

    fn matrix(&self, aspect: f32) -> Mat4 {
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
    fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let fwd = (self.target - self.eye()).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        (right, right.cross(fwd), fwd)
    }

    /// Zooms by the factor `k` to the point `p`: below 1 the camera comes
    /// nearer. The point stays at its place in the view, and the camera
    /// then turns around it.
    fn zoom_to(&mut self, p: Vec3, k: f32) {
        let k = (self.dist * k).clamp(0.5, 20_000.0) / self.dist;
        self.target = p + (self.target - p) * k;
        self.dist *= k;
        self.pivot = Some(p);
    }

    /// Turns the camera by the angles `yaw` and `pitch`. After a zoom to a
    /// point, it turns around that point: the point stays at its place in
    /// the view. Else it turns around the target.
    fn orbit(&mut self, yaw: f32, pitch: f32) {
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
    fn on_target_plane(&self, origin: Vec3, dir: Vec3) -> Vec3 {
        let (_, _, fwd) = self.basis();
        let along = dir.dot(fwd);
        if along.abs() < 1e-6 {
            return self.target;
        }
        origin + dir * ((self.target - origin).dot(fwd) / along)
    }

    /// Shows all of `b` in the clear area of the view.
    fn fit(&mut self, b: &Bounds) {
        self.pivot = None;
        self.target = b.center();
        let r = (b.size().length() * 0.5).max(1.0);
        self.dist = r * Self::fit_scale_in(self.aspect, self.clear.size);
    }

    /// Turns around the center of `b`. The distance stays when it is
    /// sufficient to see all of `b`.
    fn pivot_on(&mut self, b: &Bounds) {
        let dist = self.dist;
        self.fit(b);
        self.dist = self.dist.max(dist);
    }

    fn pan(&mut self, d: Vec2, height_px: f32) {
        let eye = self.eye();
        let fwd = (self.target - eye).normalize();
        let right = fwd.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(fwd);
        let scale = 2.0 * self.dist * (Self::FOV * 0.5).tan() / height_px.max(1.0);
        self.target += (-right * d.x + up * d.y) * scale;
    }
}

/// The result of a render job.
struct Rendered {
    mesh: Arc<Mesh>,
    info: Option<MeshInfo>,
    /// The shells of the mesh, or the parts of the marks.
    assembly: Assembly,
    log: String,
    elapsed: Duration,
    /// The marks of the model, when its tree has marks.
    marks: Option<crate::marks::Marks>,
    /// The text of the tree without marks, for the parts job.
    tree: Option<String>,
    /// The mesh is the view of the marks. The union build comes later
    /// (`marks_job::UnionJob`).
    union_later: bool,
}

struct RenderJob {
    rx: Receiver<Result<Rendered, String>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
    /// The parameter values of this render.
    params: Vec<Param>,
}

/// Background render of each part, for the parts of the 3D view.
type PartsResult = Result<(Option<Assembly>, Vec<String>), String>;

struct PartsJob {
    /// `None`: the model has no parts, and the shells of the mesh stay.
    /// The notes go to the OpenSCAD output.
    rx: Receiver<PartsResult>,
    cancel: Arc<AtomicBool>,
    /// The mesh revision that the parts are for.
    mesh_rev: u64,
    /// The Parts card shows this while the job runs.
    note: &'static str,
}

struct MeshInfo {
    bounds: Bounds,
    volume: f32,
    open_edges: usize,
}

impl MeshInfo {
    fn of(m: &Mesh) -> Option<MeshInfo> {
        m.bounds().map(|bounds| MeshInfo {
            bounds,
            volume: m.volume().abs(),
            open_edges: m.open_edges(),
        })
    }

    /// The figures of the view of a model with marks. The open edges of
    /// separate parts mean nothing: the union build gives them later.
    fn of_view(m: &Mesh) -> Option<MeshInfo> {
        m.bounds().map(|bounds| MeshInfo {
            bounds,
            volume: m.volume().abs(),
            open_edges: 0,
        })
    }
}

/// The files that an export wrote, and a note (for example the parts that
/// it left out).
type Exported = (Vec<PathBuf>, Option<String>);

pub struct App {
    file: Option<PathBuf>,
    mtime: Option<SystemTime>,
    last_poll: Instant,
    params: Vec<Param>,
    auto_render: bool,
    dirty_since: Option<Instant>,
    job: Option<RenderJob>,
    log: String,
    error: Option<String>,
    last_time: Option<Duration>,

    mesh: Option<Arc<Mesh>>,
    mesh_rev: u64,
    /// The parts of the mesh for the 3D view and the photo.
    assembly: Option<Arc<Assembly>>,
    assembly_rev: u64,
    parts_job: Option<PartsJob>,
    /// The union build of a model whose view comes from its marks.
    union_job: Option<marks_job::UnionJob>,
    /// The marks of the model: the parts list, the checks and the units.
    marks: Option<marks_job::MarkState>,
    /// A change of a unit value that is not saved yet.
    unit_edit: Option<marks_ui::UnitEdit>,
    view3d: view3d::View3d,
    info: Option<MeshInfo>,
    fit_pending: bool,
    /// The Model tab shows all objects of the scene at their places, not
    /// only the selected object (`scene_view.rs`).
    show_all: bool,
    /// The 3D view in the last frame.
    view_rect: egui::Rect,
    /// The area of the view cube and the view buttons at the top right of
    /// the 3D view, in the last frame.
    view_block: egui::Rect,
    /// The state of Explode in the last frame, to fit when it goes on.
    explode_seen: bool,
    /// The measure tool of the 3D view (`measure.rs`).
    measure: measure::Measure,
    /// The place of the pointer at the last zoom with the wheel, and the
    /// point of the model below it.
    zoom_at: Option<(egui::Pos2, Vec3)>,
    /// True when the Render tab showed in the last frame, and the size of
    /// the photo then: the view fits the model when the tab opens and when
    /// the frame changes.
    photo_seen: bool,
    photo_size_seen: (usize, usize),
    /// True for a model that opened without stored settings, until the
    /// Render tab opens: the tab then selects the photo settings.
    photo_first: bool,
    /// A new object, and the point of the world for the corner of its
    /// bounds at the least x and y: its place changes after its first
    /// build (`scene_view.rs`).
    place_new: Option<(String, Vec3)>,

    /// The id of the open tab (`tabs.rs`). The console shows over it.
    tab: String,
    settings: Settings,
    sliced: Option<Arc<Sliced>>,
    slice_rev: u64,
    slice_for_rev: u64,
    slice_dirty_since: Option<Instant>,
    slice_job: Option<Receiver<(u64, Sliced, Duration)>>,
    /// The plate key (`plate_key`) of `sliced`.
    sliced_for: u64,
    slice_time: Option<Duration>,
    layer: usize,
    ghost: bool,

    cam: Camera,
    wireframe: bool,
    grid: bool,
    /// The sun shadow in the 3D view.
    shadow: bool,
    /// The parallel projection of the 3D view (the Parallel button). The
    /// Render tab uses perspective, as the photo does.
    ortho: bool,
    show_log: bool,
    photo: PhotoSettings,
    photo_job: Option<pathtrace::Job>,
    photo_key: Option<PhotoKey>,
    /// The user clicked Render. The render starts when the view rests.
    photo_on: bool,
    /// Wanted key and when it last changed; the render starts when it settles.
    photo_want: Option<(PhotoKey, Instant)>,
    photo_tex: Option<(egui::TextureHandle, u32)>,
    photo_started: Instant,
    /// The time of the render when it got all its samples.
    photo_done: Option<Duration>,
    themed: bool,
    /// The text size that the window has now (`Config::text_size`). `None`
    /// before the first frame.
    text_size: Option<cgeocad_store::config::TextSize>,
    /// The window title that was sent last. A title command asks for a repaint.
    title: String,
    /// The open project: a temporary project of a `.scad` file, or a
    /// project file (`project_file.rs`).
    project: Option<cgeocad_session::project::ProjectSession>,
    /// The id of the selected object, which the window shows. For a `scad`
    /// object, `file` is its `.scad` file. Empty for a project without
    /// objects.
    object: String,
    /// The `.scad` file that the open temporary project is for. It names
    /// the project in the recent list and in the state of the window.
    temp_scad: Option<PathBuf>,
    /// The other objects of the scene in the 3D view (`scene_view.rs`).
    scene: scene_view::Scene,
    /// Time of the last change of the project that the autosave has not
    /// written yet.
    work_at: Option<Instant>,
    /// The working copy of the project with changes that are not in its
    /// file, while the window offers it.
    work_offer: Option<PathBuf>,
    /// The last change of values that went to the project: its time, its
    /// object and the names of the values. A change of the same values
    /// in a short time joins its undo step (`store_values`).
    value_step: Option<(Instant, String, Vec<String>)>,
    /// The last change of a place that went to the project: its time and
    /// its object. A change of the same place in a short time joins its
    /// undo step (`object_fields.rs`).
    place_step: Option<(Instant, String)>,
    /// The text of the name field of the Object card while it has the
    /// focus, with the id of its object.
    name_edit: Option<(String, String)>,
    /// The field that gives a new name to an object or to a scene, while
    /// it is open (`rename.rs`).
    rename: Option<rename::Rename>,
    /// True while the menu of the Scene row of the project card is open.
    scene_menu: bool,
    /// The scene that was active before the last scene came or went. An
    /// undo of that step shows it again (`undo.rs`).
    scene_before: Option<String>,
    /// True while the tab strips show the names of their tabs: the setting
    /// is on and the window has the room (`ui::strip_names_fit`).
    strip_names: bool,
    /// File > New model waits for the answer: into the project or alone
    /// (`start.rs`).
    new_model_ask: bool,
    /// A dropped `.scad` file that waits for the answer: into the project
    /// or alone (`drop_file.rs`).
    dropped_model: drop_file::Dropped,
    /// What the file of the running export has, for the message after it.
    export_what: Option<&'static str>,
    /// True while the Settings view draws the tab strip: its gear is on.
    settings_shown: bool,
    /// A click on a tab of the strip, or on the gear again, while the
    /// Settings view shows: the view closes.
    settings_leave: bool,
    /// The text of the message that has the Undo button (`undo.rs`).
    undo_offer: Option<String>,
    /// The question at the close of a project with changes
    /// (`close_ask.rs`): what goes on after the answer.
    close_question: Option<close_ask::CloseTo>,
    /// The box "Do not ask again" of the question.
    close_ask_off: bool,
    /// The window can close: the question has its answer.
    close_ok: bool,
    /// What the offered working copy has that the project file does not
    /// have, as one line.
    work_changes: Option<String>,
    /// The message that tells a failure (`message.rs`).
    failure: Option<String>,
    /// The message that stays until the user closes it.
    kept: Option<String>,
    /// The message of the last export, with its first file: the message
    /// has Show in folder.
    export_shown: Option<(String, PathBuf)>,
    /// The list of recent files before Clear list, while its message has
    /// the Undo button.
    recent_undo: Option<Vec<PathBuf>>,
    /// File > Discard changes waits for the answer of the user.
    discard_ask: bool,
    /// The window that offers a working copy asks again before a discard.
    work_discard_ask: bool,
    /// A click on the Undo button of a message: the undo runs at the
    /// start of the next frame.
    undo_wanted: bool,
    /// The project in the folder of the model that lists it, while its
    /// notice shows.
    listed_in: Option<PathBuf>,
    /// The data of the model: text, parts and parameter sets. It is the
    /// entry of the `.scad` file of the object in `models` of the project.
    def: definition::Definition,
    /// The entry of `def` in the work file of the project.
    def_place: definition::DefPlace,
    /// The time of the file that `def` was read from.
    def_mtime: Option<SystemTime>,
    /// The names of the parameter sets of `def`.
    sets: Vec<String>,
    /// Problems of the definition, for the console.
    def_notes: Vec<String>,
    active_set: Option<String>,
    set_edited: bool,
    /// Name being typed for a new set.
    new_set: Option<String>,
    confirm_delete: bool,
    /// Time of the last edit that auto save has not written yet.
    autosave_at: Option<Instant>,
    /// The menu of the gear button in the sets card, while it is open.
    sets_menu: bool,
    collapsed: std::collections::HashSet<String>,
    /// The open state of each card of a side panel tab in its last pass,
    /// by tab (`fold.rs`).
    fold_states: std::collections::HashMap<String, Vec<bool>>,
    /// The width and the open state of the panel at the left: the tabs
    /// Project, Parameters, Parts list and Checks.
    params_dock: dock::Dock,
    /// The width and the open state of the tab panel at the right.
    side_dock: dock::Dock,
    cfg: AppSettings,
    cfg_edit: Option<AppSettings>,
    /// The changes of the Plugins page of the Settings view that wait for
    /// Save.
    plugin_edit: Vec<cgeocad_plugin_host::SettingChange>,
    settings_page: SettingsPage,
    /// The OpenSCAD binary and its probe, while it has no Manifold
    /// backend. The window then shows a notice and CgeoCAD does not build.
    no_manifold: Option<(String, openscad::Probe)>,
    /// The notice of the copy of the settings of version 0.8, one time.
    copy_notice: Option<Result<(), String>>,
    /// The 3D view, the thumbnails and the GPU path tracer on the device
    /// of the window.
    renderer: Option<render::Screen>,
    gpu: Gpu,
    toast: Option<(String, Instant)>,
    /// A running export: the written files, or the error.
    export_rx: Option<Receiver<Result<Exported, String>>>,
    /// The Optimize tab: its state, the pipeline and the plate view.
    opt: optimize_tab::Opt,
    menu: Option<Menu>,
    menu_at: egui::Pos2,
    menu_bar_rect: egui::Rect,
    /// The row whose submenu is open, and its menu: Examples in the File
    /// menu, a plugin in the Plugins menu.
    sub_row: Option<(Menu, egui::Rect)>,
    /// The plugin whose submenu is open in the Plugins menu.
    sub_plugin: Option<String>,
    /// Height of the start page content in the last frame, to center it.
    start_height: f32,
    /// The tab of the start page card that the user picked.
    start_tab: Option<start::StartTab>,
    recent: Vec<PathBuf>,
    show_about: bool,
    /// Welcome tour, while it is open.
    tour: Option<tour::Tour>,
    /// The info window of a print fix, while it is open.
    fix_info: Option<fix_info::FixInfo>,
    /// Privacy question, while it is open.
    consent: Option<ConsentPrompt>,
    /// Privacy card of the Settings window.
    privacy: PrivacyEdit,
    /// Listener for MCP tool calls, when the option is on.
    server: Option<crate::mcp::Server>,
    pending: Vec<remote::Pending>,
    update: update::Checker,
    /// The window with the changes of the new versions, while it is open.
    show_changes: bool,
    /// The model opened and needs a thumbnail after its first build.
    thumb_due: bool,
    /// Thumbnails to draw in the next frame.
    thumb_jobs: Vec<thumb::Job>,
    /// Thumbnails and titles of the start page.
    start_cache: thumb::StartCache,
    /// The plugins of the open model.
    plugins: plugins::Plugins,
}

/// The boxes of the privacy question.
struct ConsentPrompt {
    analytics: bool,
    errors: bool,
    source: Source,
}

/// The privacy card of the Settings window. `saved` is the record when the
/// window opened. Consent has its own file, so this is not part of `Config`.
#[derive(Default)]
struct PrivacyEdit {
    analytics: bool,
    errors: bool,
    saved: (bool, bool),
    id: Option<String>,
    confirm_reset: bool,
}

impl PrivacyEdit {
    fn current() -> PrivacyEdit {
        let record = telemetry::load_consent().record;
        let (analytics, errors) = (record.analytics.granted, record.errors.granted);
        PrivacyEdit {
            analytics,
            errors,
            saved: (analytics, errors),
            id: telemetry::install_id(),
            confirm_reset: false,
        }
    }

    fn dirty(&self) -> bool {
        (self.analytics, self.errors) != self.saved
    }
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        file: Option<PathBuf>,
        mode: &str,
        scene: Option<String>,
    ) -> App {
        ui::fonts(&cc.egui_ctx);
        let renderer = render::Screen::new(cc);
        let cfg = AppSettings::load();
        let (cfg_bed, cfg_preset) = (cfg.bed, cfg.bed_preset.clone());
        let start_tab = tabs::from_name(mode).unwrap_or(tabs::MODEL);
        let consent = telemetry::load_consent();
        telemetry::event(Event::AppStarted {
            view: tabs::screen_of(start_tab),
            first_run: false,
        });
        let mut app = App {
            file: None,
            mtime: None,
            last_poll: Instant::now(),
            params: Vec::new(),
            auto_render: true,
            dirty_since: None,
            job: None,
            log: String::new(),
            error: None,
            last_time: None,
            mesh: None,
            mesh_rev: 0,
            assembly: None,
            assembly_rev: 0,
            parts_job: None,
            union_job: None,
            marks: None,
            unit_edit: None,
            view3d: Default::default(),
            info: None,
            fit_pending: true,
            show_all: false,
            view_rect: egui::Rect::NOTHING,
            view_block: egui::Rect::NOTHING,
            explode_seen: false,
            measure: Default::default(),
            zoom_at: None,
            photo_seen: false,
            photo_size_seen: (0, 0),
            photo_first: false,
            place_new: None,
            tab: start_tab.to_string(),
            settings: Settings::default(),
            sliced: None,
            slice_rev: 0,
            slice_for_rev: u64::MAX,
            slice_dirty_since: None,
            slice_job: None,
            sliced_for: u64::MAX,
            slice_time: None,
            layer: 0,
            ghost: false,
            cam: Camera {
                yaw: -0.9,
                pitch: 0.55,
                dist: 150.0,
                target: Vec3::ZERO,
                ortho: false,
                aspect: Camera::ASPECT,
                clear: Clear::ALL,
                pivot: None,
            },
            wireframe: false,
            grid: true,
            shadow: false,
            ortho: false,
            show_log: false,
            photo: PhotoSettings {
                color: [0xff, 0x93, 0x00],
                finish: "satin",
                layer_lines: true,
                studio: pathtrace::Studio::Dark,
                samples: 256,
                width: 1920,
                height: 1080,
                exposure: 1.0,
            },
            photo_job: None,
            photo_key: None,
            photo_on: false,
            photo_want: None,
            photo_tex: None,
            photo_started: Instant::now(),
            photo_done: None,
            themed: false,
            text_size: None,
            title: String::new(),
            project: None,
            object: String::new(),
            work_at: None,
            work_offer: None,
            value_step: None,
            strip_names: false,
            settings_shown: false,
            settings_leave: false,
            export_what: None,
            new_model_ask: false,
            dropped_model: None,
            place_step: None,
            name_edit: None,
            rename: None,
            scene_menu: false,
            scene_before: None,
            undo_offer: None,
            close_question: None,
            close_ask_off: false,
            close_ok: false,
            work_changes: None,
            failure: None,
            kept: None,
            export_shown: None,
            recent_undo: None,
            discard_ask: false,
            work_discard_ask: false,
            undo_wanted: false,
            listed_in: None,
            temp_scad: None,
            scene: scene_view::Scene::default(),
            def: definition::Definition::default(),
            def_place: definition::DefPlace::default(),
            def_mtime: None,
            sets: Vec::new(),
            def_notes: Vec::new(),
            active_set: None,
            set_edited: false,
            new_set: None,
            confirm_delete: false,
            autosave_at: None,
            sets_menu: false,
            collapsed: Default::default(),
            fold_states: Default::default(),
            params_dock: dock::Dock::new("params", dock::Side::Left, 340.0),
            side_dock: dock::Dock::new("side", dock::Side::Right, 320.0),
            consent: consent
                .prompt
                .filter(|_| telemetry::available())
                .map(|source| ConsentPrompt {
                    analytics: consent.record.analytics.granted,
                    errors: consent.record.errors.granted,
                    source,
                }),
            privacy: PrivacyEdit::default(),
            cfg,
            cfg_edit: None,
            plugin_edit: Vec::new(),
            settings_page: SettingsPage::Appearance,
            no_manifold: None,
            copy_notice: cgeocad_store::rename::take_notice(),
            renderer,
            gpu: Gpu::Untried,
            toast: None,
            export_rx: None,
            opt: optimize_tab::Opt::new(cfg_bed, &cfg_preset),
            menu: None,
            menu_at: egui::Pos2::ZERO,
            menu_bar_rect: egui::Rect::NOTHING,
            sub_row: None,
            sub_plugin: None,
            start_height: 0.0,
            start_tab: None,
            recent: recent::load(),
            show_about: false,
            tour: tour::first_start().then(tour::Tour::new),
            fix_info: None,
            server: None,
            pending: Vec::new(),
            update: update::Checker::new(),
            show_changes: false,
            thumb_due: false,
            thumb_jobs: Vec::new(),
            start_cache: thumb::StartCache::default(),
            plugins: plugins::Plugins::default(),
        };
        app.sync_server(&cc.egui_ctx);
        app.check_openscad();
        if let Some(f) = file {
            app.open_in(f, scene.as_deref());
        }
        app
    }

    /// Clears the mesh, the parts, the slice and the view of the model
    /// before a new model shows.
    fn reset_model_view(&mut self) {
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

    /// Starts the first build of a model that shows. The open of a project
    /// sends the event of the open (`open_in`), a selection does not.
    fn model_opened(&mut self) {
        self.slice_rev += 1;
        self.fit_pending = true;
        self.thumb_due = true;
        self.error = None;
        self.start_render();
    }

    /// Re-reads the file after an outside change and keeps edited values.
    fn reload(&mut self) {
        let Some(path) = self.file.clone() else {
            return;
        };
        let Ok(src) = std::fs::read_to_string(&path) else {
            return;
        };
        let mut fresh = params::parse(&src);
        self.def.apply_parts(&mut fresh);
        for p in &mut fresh {
            if let Some(old) = self.params.iter().find(|o| o.name == p.name && o.changed())
                && std::mem::discriminant(&old.value) == std::mem::discriminant(&p.value)
            {
                p.value = old.value.clone();
            }
        }
        self.params = fresh;
        self.plugins.feeds = plugins::plugin_feeds(&src, &self.plugins.host);
        self.reload_sets();
        self.store_values();
        self.mtime = mtime(&path);
        self.start_render();
    }

    /// The time of the file that the data comes from.
    fn def_source_mtime(&self) -> Option<SystemTime> {
        self.data_file().and_then(|f| mtime(&f))
    }

    /// Reads the data of the model from the project, and gives its parts
    /// to the part parameter. The project takes the entries of its file
    /// first, when a writer or another program changed it. A file that
    /// cannot be read keeps the data of the project. The problems go to
    /// the console, and a new problem to a message.
    fn load_def(&mut self) {
        let name = self.data_label();
        let mut notes = Vec::new();
        let entry = match &mut self.project {
            Some(s) => {
                if let Err(e) = s.sync_models() {
                    notes.push(format!("{e:#}"));
                }
                (s.project().model(&self.def_place.model).cloned()).unwrap_or_default()
            }
            None => Default::default(),
        };
        self.def_mtime = self.def_source_mtime();
        self.def = definition::parse_entry(&entry);
        let warnings = self.def.warnings.clone();
        notes.extend(
            (warnings.into_iter())
                .chain(self.def.apply_parts(&mut self.params))
                .map(|w| format!("{name}: {w}")),
        );
        if notes != self.def_notes
            && let Some(first) = notes.first()
        {
            self.toast = Some((first.clone(), Instant::now()));
        }
        self.def_notes = notes;
        self.sets = self.def.set_names();
        self.plugins_open();
    }

    /// Re-reads the definition after a change. The parts follow it. The
    /// active set takes the new values, unless it has edits. A file that
    /// cannot be parsed, for example during a write, stays unread and the
    /// next poll tries it again.
    fn reload_sets(&mut self) {
        let m = self.def_source_mtime();
        if m == self.def_mtime {
            return;
        }
        let Some(file) = self.data_file() else { return };
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if cgeocad_scene::parse(&text).is_err() {
            return;
        }
        let parts = |params: &[Param]| {
            crate::part_param::selector(params).map(|(p, l)| (p.name.clone(), l.clone()))
        };
        let before = parts(&self.params);
        self.load_def();
        if parts(&self.params) != before {
            self.dirty_since = Some(Instant::now());
        }
        let Some(name) = self.active_set.clone() else {
            return;
        };
        if !self.sets.contains(&name) {
            self.active_set = None;
            self.set_edited = false;
            self.confirm_delete = false;
            self.toast = Some((format!("Set {name} is not in the file"), Instant::now()));
        } else if !self.set_edited {
            let before: Vec<_> = self.params.iter().map(|p| p.value.clone()).collect();
            let skipped = self.apply_named_set(&name);
            if self.params.iter().map(|p| &p.value).ne(before.iter()) {
                let text = match skipped {
                    Ok(s) if !s.is_empty() => format!("Skipped: {}", s.join(", ")),
                    Ok(_) => format!("Set {name} reloaded"),
                    Err(e) => e,
                };
                self.toast = Some((text, Instant::now()));
                self.dirty_since = Some(Instant::now());
            }
        }
        self.store_values();
    }

    /// Loads a set of the definition when a model opens: the set that was
    /// active last, else the first set. See `presets::autoload`.
    fn autoload_set(&mut self, scad: &Path) {
        let Some(name) = presets::autoload(scad, &self.sets) else {
            return;
        };
        let text = match self.apply_named_set(&name) {
            Ok(skipped) if !skipped.is_empty() => {
                format!("Loaded set {name}. Skipped: {}", skipped.join(", "))
            }
            Ok(_) => format!("Loaded set {name}"),
            Err(e) => {
                self.fail(e);
                return;
            }
        };
        self.toast = Some((text, Instant::now()));
        self.active_set = Some(name);
    }

    /// Makes `name` the active set with no edits, and writes it to the
    /// object. `None` is Model defaults.
    fn set_active(&mut self, name: Option<String>) {
        self.active_set = name;
        self.set_edited = false;
        self.confirm_delete = false;
        self.autosave_at = None;
        self.store_values();
    }

    /// Call after a value change. The values go to the object. The active
    /// set then has edits, and auto save writes them to the set when the
    /// values stop changing.
    fn mark_set_edited(&mut self) {
        self.set_edited = self.active_set.is_some();
        self.autosave_at = self.set_edited.then(Instant::now);
        self.store_values();
    }

    /// Writes the edits to the active set when auto save is on.
    fn autosave(&mut self) {
        self.autosave_at = None;
        if !self.cfg.autosave_sets || !self.set_edited {
            return;
        }
        let Some(name) = self.active_set.clone() else {
            return;
        };
        let saved = self
            .work_place()
            .and_then(|place| presets::save(&place, &name, &self.params).map_err(|e| e.to_string()));
        match saved {
            Ok(()) => {
                self.set_edited = false;
                self.load_def();
                self.store_values();
            }
            Err(e) => {
                self.toast = Some((format!("Cannot save set {name}: {e}"), Instant::now()));
            }
        }
    }

    /// Writes the waiting auto save now, before the active set or the model
    /// changes.
    fn flush_autosave(&mut self) {
        if self.autosave_at.is_some() {
            self.autosave();
        }
    }

    /// Probes the OpenSCAD binary again. Without Manifold, the notice
    /// shows. With it, a model without a mesh builds.
    fn check_openscad(&mut self) {
        openscad::forget();
        let binary = self.cfg.binary();
        let probe = openscad::probe(&binary);
        let was_missing = self.no_manifold.is_some();
        self.no_manifold = (!probe.manifold).then_some((binary, probe));
        if was_missing && self.no_manifold.is_none() && self.mesh.is_none() {
            self.start_render();
        }
    }

    fn start_render(&mut self) {
        let Some(file) = self.file.clone() else {
            return;
        };
        // CgeoCAD needs Manifold. The notice tells how to get it.
        if self.no_manifold.is_some() {
            return;
        }
        if let Some(j) = self.job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(j) = self.parts_job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
        self.cancel_union();
        self.dirty_since = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let (utx, urx) = channel();
        let input = marks_job::BuildInput {
            cfg: self.cfg.clone(),
            file,
            params: self.params.clone(),
            def: self.plugins_def(),
        };
        let c = cancel.clone();
        // The shells and the checks can take a moment for a large mesh.
        std::thread::spawn(move || marks_job::run(input, tx, utx, c));
        self.union_job = Some(marks_job::UnionJob {
            rx: urx,
            cancel: cancel.clone(),
        });
        self.job = Some(RenderJob {
            rx,
            cancel,
            started: Instant::now(),
            params: self.params.clone(),
        });
    }

    fn cancel_parts(&mut self) {
        if let Some(j) = self.parts_job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn cancel_union(&mut self) {
        if let Some(j) = self.union_job.take() {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn set_assembly(&mut self, assembly: Option<Assembly>) {
        self.assembly = assembly.map(Arc::new);
        self.assembly_rev += 1;
        let parts = self.assembly.as_ref().and_then(|a| a.bounds(&[]));
        (self.view3d.section).set_bounds(section::Space::Model, parts);
    }

    /// Finds the parts of the new mesh in the background, with
    /// `csg_split::find_parts`: a multicolor part list, a part list or the
    /// module split. The parts then replace the shells of the mesh. A model
    /// that shows one part of its multicolor list keeps the shells,
    /// in the color of that part. Call it after `self.log` has the log of
    /// the build.
    fn color_parts(&mut self, params: Vec<Param>, tree: Option<String>) {
        self.cancel_parts();
        let Some(file) = self.file.clone() else {
            return;
        };
        let cfg = self.cfg.clone();
        // The same values as the main build.
        let defines = params::defines(&params);
        let paint = crate::parts::shown_color(&params, &self.log);
        let note = if crate::parts::needs_render(&params) {
            "Building the named parts…"
        } else if crate::part_param::needs_render(&params) {
            "Building the parts…"
        } else {
            "Finding the parts…"
        };
        self.start_parts_job(paint, note, move |cancel| {
            crate::csg_split::find_parts_in(&cfg, &file, &params, &defines, tree.as_deref(), cancel)
        });
    }

    /// Starts a background job that renders the parts of the current mesh
    /// one by one. When it is done, its parts replace the shells of the mesh
    /// in the 3D view (see `Assembly::assemble`). When `render` gives
    /// `None`, the shells stay. `paint` gives all printed parts one color. A
    /// new build or file cancels the job. The Parts card shows `note` while
    /// the job runs.
    fn start_parts_job(
        &mut self,
        paint: Option<[u8; 3]>,
        note: &'static str,
        render: impl FnOnce(&Arc<AtomicBool>) -> anyhow::Result<Option<crate::csg_split::Split>>
        + Send
        + 'static,
    ) {
        self.cancel_parts();
        let Some(mesh) = self.mesh.clone() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let c = cancel.clone();
        std::thread::spawn(move || {
            let r = render(&c)
                .map(|found| match found {
                    Some(s) => {
                        let mut a = Assembly::from_split(&mesh, &s);
                        if let Some(color) = paint {
                            a.paint_all(color);
                        }
                        (Some(a), s.notes)
                    }
                    None => (None, Vec::new()),
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(r);
        });
        self.parts_job = Some(PartsJob {
            rx,
            cancel,
            mesh_rev: self.mesh_rev,
            note,
        });
    }

    /// Slices the plate in the background.
    fn start_slice(&mut self) {
        let Some(o) = self.opt.outcome.clone() else {
            return;
        };
        self.slice_dirty_since = None;
        let (tx, rx) = channel();
        let s = self.settings;
        let rev = self.plate_key();
        std::thread::spawn(move || {
            let t = Instant::now();
            let mesh = o.plate_mesh();
            let r = slicer::slice(&mesh, &s);
            let _ = tx.send((rev, r, t.elapsed()));
        });
        self.slice_for_rev = rev;
        self.slice_job = Some(rx);
    }

    /// True when the slice preview must follow the plate: in the Optimize
    /// tab, or for a tool call.
    fn slice_wanted(&self) -> bool {
        self.tab_view() == TabView::Plate || self.tool_needs_slice()
    }

    fn poll(&mut self, ctx: &egui::Context) {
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
                    self.set_assembly(Some(out.assembly));
                    self.set_marks(out.marks);
                    if out.union_later {
                        self.log = "Building the whole model for the export…".into();
                    } else {
                        self.log = out.log;
                        self.color_parts(params, out.tree);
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

    /// Fits the model in the view. While a part has the focus, fits that
    /// part.
    fn fit(&mut self) {
        self.no_fit_all();
        self.fit_view();
    }

    /// `fit` without the stop of the fit to all objects: the fit after the
    /// first build of a model.
    fn fit_view(&mut self) {
        if let Some(b) = self.focus_bounds().or_else(|| self.view_bounds()) {
            self.cam.fit(&b);
        }
    }

    /// Turns the camera to a standard view. While a part has the focus,
    /// fits that part. Else, with a selected part, the camera turns around
    /// the center of that part and the distance stays (it goes up only
    /// when the part is too large for it). Else it fits the model.
    fn set_view(&mut self, yaw: f32, pitch: f32) {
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

    fn stem(&self) -> String {
        self.file
            .as_ref()
            .and_then(|f| f.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "model".into())
    }

    /// Start folder of the export and photo dialogs: the folder of the last
    /// export, else the folder of the model.
    fn export_dir(&self) -> Option<PathBuf> {
        recent::export_dir().or_else(|| self.file.as_ref()?.parent().map(PathBuf::from))
    }

    /// The parameter values for the 3MF and STEP headers.
    fn export_meta(&self) -> Meta {
        Meta {
            title: self.stem(),
            params: self
                .params
                .iter()
                .map(|p| (p.name.clone(), p.value.to_scad()))
                .collect(),
        }
    }

    /// Exports to a file of the format `fmt`. With `built`, the file has
    /// the model as OpenSCAD made it: no plate, no print fixes. Without
    /// it, the file has the plate of the Optimize tab. A 3MF file always
    /// has the plate. With one print part selected in the Plate card, STEP
    /// writes only that part. When the plate is not ready, the export
    /// thread prepares it first. The message after the export tells what
    /// the file has.
    fn export_as(&mut self, fmt: Format, built: bool) {
        let Some(mesh) = self.mesh.clone() else {
            return;
        };
        let built = built && fmt != Format::ThreeMf;
        let only = self.opt.state.only.clone();
        let source = if !built || (fmt == Format::Step && only.is_some()) {
            match self.plate_source() {
                Ok(s) => Some(s),
                Err(e) => {
                    self.toast = Some((format!("Cannot export: {e}"), Instant::now()));
                    return;
                }
            }
        } else {
            None
        };
        let name = export::suggested_name(&self.stem(), self.active_set.as_deref(), fmt);
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter(fmt.label(), &[fmt.ext()]);
        if let Some(dir) = self.export_dir() {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        recent::set_export_dir(&path);
        self.export_what = Some(export_content(built));
        let meta = self.export_meta();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = match (fmt, source) {
                // The model as built: STEP, or STL without the plate.
                (Format::Step | Format::Stl, None) => export::write(&path, &mesh, &meta)
                    .map(|_| (vec![path], None))
                    .map_err(|e| e.to_string()),
                (Format::Step, Some(src)) => src.outcome().and_then(|o| {
                    let m = optimize_tab::only_mesh(&o, only.as_deref().unwrap_or_default())?;
                    export::write(&path, &m, &meta)
                        .map(|_| (vec![path], None))
                        .map_err(|e| e.to_string())
                }),
                (_, Some(src)) => src.outcome().and_then(|o| {
                    optimize_tab::write_plate(&path, &o, &meta, |_| Ok(()))?;
                    Ok((vec![path], o.too_large_note()))
                }),
                (_, None) => Err("no plate".to_string()),
            };
            let _ = tx.send(r);
        });
        self.export_rx = Some(rx);
    }

    /// Renders each part, then writes a multicolor 3MF for `slicer`.
    fn export_parts(&mut self, slicer: Slicer) {
        let Some(file) = self.file.clone() else {
            return;
        };
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(export::suggested_name(
                &self.stem(),
                self.active_set.as_deref(),
                Format::ThreeMf,
            ))
            .add_filter(slicer.label(), &["3mf"]);
        if let Some(dir) = self.export_dir() {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        recent::set_export_dir(&path);
        let meta = self.export_meta();
        let (cfg, params) = (self.cfg.clone(), self.params.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let cancel = Arc::new(AtomicBool::new(false));
            let _ = tx.send(
                crate::parts::render(&cfg, &file, &params, &cancel)
                    .and_then(|parts| export::write_parts(&path, &parts, &meta, slicer))
                    .map(|_| (vec![path], None))
                    .map_err(|e| e.to_string()),
            );
        });
        self.export_rx = Some(rx);
    }

    fn pick_file(&mut self) {
        let mut d = rfd::FileDialog::new()
            .add_filter("OpenSCAD model or CgeoCAD project", &["scad", "cgeocad"])
            .add_filter("OpenSCAD", &["scad"])
            .add_filter("CgeoCAD project", &["cgeocad"]);
        if let Some(dir) = self.file.as_ref().and_then(|f| f.parent()) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            self.open(p);
        }
    }

    /// True when the model of a `scad` object is built and no job runs.
    /// A `mesh` or `box` object has no export in the window.
    fn can_export(&self) -> bool {
        self.file.is_some()
            && self.mesh.is_some()
            && self.job.is_none()
            && self.union_job.is_none()
            && self.export_rx.is_none()
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        self.menu_bar_rect = ui.max_rect();
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
            ui::paint_app_mark(ui.painter(), r);
            ui.add_space(6.0);
            for (menu, label) in MENUS {
                let open = self.menu == Some(menu);
                let r = ui::menu_trigger(ui, label, open);
                if r.clicked() {
                    self.menu = if open { None } else { Some(menu) };
                } else if r.hovered() && self.menu.is_some() {
                    self.menu = Some(menu);
                }
                if self.menu == Some(menu) {
                    self.menu_at = r.rect.left_bottom();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.menu_bar_title(ui);
            });
        });
    }

    /// The open dropdown. A click on a row or outside it closes the menu.
    fn menu_popup(&mut self, ctx: &egui::Context) {
        let Some(menu) = self.menu else {
            return;
        };
        let area = egui::Area::new(egui::Id::unique("menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(self.menu_at + Vec2::new(0.0, 4.0))
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame(ui, |ui| match menu {
                        Menu::File => self.file_menu(ui),
                        Menu::Edit => self.edit_menu(ui),
                        Menu::Model => self.model_menu(ui),
                        Menu::View => self.view_menu(ui),
                        Menu::Plugins => self.plugins_menu(ui),
                        Menu::Help => self.help_menu(ui),
                    })
                })
            });
        if self.sub_row.is_some_and(|(m, _)| m != menu) {
            self.sub_row = None;
        }
        let sub_rect = self.sub_row.map(|(_, row)| {
            // The submenu touches the menu, so the pointer can move across.
            let at = egui::pos2(area.response.rect.right() - 2.0, row.top() - 7.0);
            match menu {
                Menu::Plugins => self.plugin_submenu(ctx, at),
                _ => self.examples_popup(ctx, at),
            }
        });
        let (pos, pressed, clicked, esc) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.any_pressed(),
                i.pointer.any_click(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let on_menu = pos.is_some_and(|p| area.response.rect.contains(p));
        let on_bar = pos.is_some_and(|p| self.menu_bar_rect.contains(p));
        let on_sub = pos.is_some_and(|p| sub_rect.is_some_and(|r| r.contains(p)));
        // The row spans the menu height only, so its margin keeps the submenu open.
        let on_row = pos.is_some_and(|p| {
            self.sub_row
                .is_some_and(|(_, r)| on_menu && r.y_range().contains(p.y))
        });
        if on_menu && !on_row {
            self.sub_row = None;
        }
        let picked = clicked && (on_sub || (on_menu && !on_row));
        if esc || (pressed && !on_menu && !on_bar && !on_sub) || picked {
            self.menu = None;
            self.sub_row = None;
        }
    }

    /// The Examples submenu at `at`. Returns its rectangle.
    fn examples_popup(&mut self, ctx: &egui::Context, at: egui::Pos2) -> egui::Rect {
        egui::Area::new(egui::Id::unique("examples_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ctx, |ui| {
                ui::dark_scope(ui, |ui| {
                    ui::menu_frame(ui, |ui| {
                        for project in &examples::PROJECTS {
                            ui::menu_header(ui, project.title);
                            for (label, file) in project.models {
                                if ui::menu_item(ui, label, "", true, false).clicked() {
                                    self.open_example(file);
                                }
                            }
                        }
                    })
                })
            })
            .response
            .rect
    }

    /// Opens the example project of the model `file` and shows the object
    /// of that model.
    fn open_example(&mut self, file: &str) {
        match examples::extract(file) {
            Ok(path) => match Self::example_project(&path) {
                Some(project) => self.open_with(project, None, Some(&path)),
                None => self.open(path),
            },
            Err(e) => self.error = Some(format!("cannot write the examples: {e}")),
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "New project…", "Ctrl+Shift+N", true, false).clicked() {
            self.new_project();
        }
        if ui::menu_item(ui, "New model…", "Ctrl+N", true, false).clicked() {
            self.new_model();
        }
        if ui::menu_item(ui, "Open…", "Ctrl+O", true, false).clicked() {
            self.pick_file();
        }
        let has = self.project.is_some();
        if ui::menu_item(ui, "Add object…", "", has, false)
            .on_hover_text("Add a .scad, STL or 3MF file to the project")
            .clicked()
        {
            self.add_object_file();
        }
        let scene_tip = if has && self.single_model() {
            "A model that is open alone has no scenes. Save it as a project first"
        } else {
            "Add a scene. A scene has its own list of the objects that show. \
             The Project tab then has the list of the scenes"
        };
        if ui::menu_item(ui, "New scene", "", self.can_add_scene(), false)
            .on_hover_text(scene_tip)
            .clicked()
        {
            self.open_left_tab(ui.ctx(), 0);
            self.new_scene();
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Save project", "Ctrl+S", has, false).clicked() {
            self.save_project();
        }
        if ui::menu_item(ui, "Save project as…", "Ctrl+Shift+S", has, false).clicked() {
            self.save_project_as();
        }
        if ui::menu_item(ui, "Discard changes…", "", self.can_discard(), false)
            .on_hover_text("Open the project as its file has it. A window asks first")
            .clicked()
        {
            self.discard_ask = true;
        }
        if ui::menu_item(ui, "Close project", "Ctrl+W", has, false)
            .on_hover_text("Show the start page. Changes that are not saved stay in a working copy")
            .clicked()
        {
            self.close_to_start();
        }
        ui::menu_separator(ui);
        let examples = ui::menu_item(ui, "Examples", "\u{25B6}", true, false);
        if examples.hovered() {
            self.sub_row = Some((Menu::File, examples.rect));
        }
        ui::menu_header(ui, "Recent");
        if self.recent.is_empty() {
            ui::menu_item(ui, "No recent projects", "", false, false);
        }
        // The list is newest first, so the first entry is the open project.
        for (i, path) in self.recent.clone().into_iter().enumerate() {
            if recent_row(ui, &path, i == 0 && self.project.is_some()) {
                self.open(path);
            }
        }
        if !self.recent.is_empty() && ui::menu_item(ui, "Clear list", "", true, false).clicked() {
            self.clear_recent();
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Settings", "Ctrl+,", true, false).clicked() {
            self.open_settings();
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Quit", "Ctrl+Q", true, false).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn model_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "Build now", "F5", self.file.is_some(), false).clicked() {
            self.start_render();
        }
        if ui::menu_item(ui, "Auto build", "", true, self.auto_render).clicked() {
            self.auto_render = !self.auto_render;
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Edit source", "", self.file.is_some(), false)
            .on_hover_text("Open the .scad file in a text editor")
            .clicked()
        {
            self.edit_source();
        }
        let has_file = self.file.is_some() || self.project.is_some();
        if ui::menu_item(ui, "Show in folder", "", has_file, false)
            .on_hover_text("Show the file in the file manager")
            .clicked()
        {
            self.show_in_folder();
        }
        ui::menu_separator(ui);
        let can_export = self.can_export();
        // The same words as the export menu of the bars: each entry tells
        // what the file has.
        for (fmt, built) in EXPORTS {
            let label = format!("Export {}", export_label(fmt, built));
            if ui::menu_item(ui, &label, "", can_export, false)
                .on_hover_text(export_tip(fmt, built))
                .clicked()
            {
                self.export_as(fmt, built);
            }
        }
        if !crate::parts::names(&self.params).is_empty() {
            for slicer in Slicer::ALL {
                let label = format!("Export multicolor 3MF for {}", slicer.label());
                if ui::menu_item(ui, &label, "", can_export, false).clicked() {
                    self.export_parts(slicer);
                }
            }
        }
    }

    /// The tabs of the tab strip: the standard tabs and the tabs of the
    /// plugins that the models of the project include.
    fn tabs(&self) -> Vec<tabs::Entry> {
        tabs::registry(&plugin_tabs::plugin_tabs(
            &self.plugins.host,
            &self.plugins.project_ids,
        ))
    }

    /// The entry of the open tab. A tab that is not in the registry gives
    /// the Model tab.
    fn open_entry(&self) -> tabs::Entry {
        let mut all = self.tabs();
        match all.iter().position(|e| e.id == self.tab) {
            Some(i) => all.swap_remove(i),
            None => all.swap_remove(0),
        }
    }

    /// The id of the tab that the tab strip shows. `None` while the console
    /// shows: the console is not in the registry.
    fn shown_tab(&self) -> Option<&str> {
        (!self.show_log).then_some(self.tab.as_str())
    }

    /// What the 3D view shows: the view of the open tab, also while the
    /// console shows.
    fn tab_view(&self) -> TabView {
        tabs::view_of(&self.tab)
    }

    fn view_menu(&mut self, ui: &mut egui::Ui) {
        for e in self.tabs().into_iter().filter(|e| e.standard) {
            let key = e.key.map_or("", |k| k.name());
            let shown = self.shown_tab() == Some(e.id.as_str());
            if ui::menu_item(ui, &e.label, key, true, shown).clicked() {
                self.open_tab(&e.id);
            }
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Fit", "F", self.mesh.is_some(), false).clicked() {
            self.fit();
        }
        for (label, yaw, pitch) in VIEWS {
            if ui::menu_item(ui, label, "", true, false).clicked() {
                self.set_view(yaw, pitch);
            }
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "Wireframe", "W", true, self.wireframe).clicked() {
            self.wireframe = !self.wireframe;
        }
        if ui::menu_item(ui, "Grid", "", true, self.grid).clicked() {
            self.grid = !self.grid;
        }
        if ui::menu_item(ui, "Shadow", "", true, self.shadow).clicked() {
            self.shadow = !self.shadow;
        }
        let parts = self.assembly.as_ref().map_or(0, |a| a.parts.len());
        let explode = self.view3d.explode;
        if ui::menu_item(ui, "Explode", "E", parts >= 2, explode).clicked() {
            self.toggle_explode();
        }
        let has_project = self.project.is_some();
        if ui::menu_item(ui, "All objects", "", has_project, self.show_all)
            .on_hover_text("Show all objects of the scene, not only the selected object")
            .clicked()
        {
            self.set_show_all(!self.show_all);
        }
        // The console is a tab of the tab strip, which shows only with a model.
        let has_model = self.file.is_some();
        if ui::menu_item(ui, "OpenSCAD console", "", has_model, self.show_log).clicked() {
            self.show_log = !self.show_log;
            self.side_dock.set_open(true);
        }
        if ui::menu_item(ui, "Tab names", "", true, self.cfg.tab_names)
            .on_hover_text(
                "Show the name of each tab below its icon. A small window shows only the icons",
            )
            .clicked()
        {
            self.cfg.tab_names = !self.cfg.tab_names;
            if let Some(edit) = &mut self.cfg_edit {
                edit.tab_names = self.cfg.tab_names;
            }
            if let Err(e) = self.cfg.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
        }
        ui::menu_separator(ui);
        let full = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
        if ui::menu_item(ui, "Full screen", "F11", true, full).clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
    }

    fn help_menu(&mut self, ui: &mut egui::Ui) {
        if ui::menu_item(ui, "Welcome tour", "", true, false).clicked() {
            self.tour = Some(tour::Tour::new());
        }
        if ui::menu_item(ui, "Documentation", "", true, false)
            .on_hover_text("Open the wiki in the browser: the pages for each tab, the examples and the answers")
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(docs::WIKI));
        }
        if ui::menu_item(ui, "GitHub page", "", true, false).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPO));
        }
        ui::menu_separator(ui);
        if ui::menu_item(ui, "About and shortcuts", "", true, false).clicked() {
            self.show_about = true;
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.cfg_edit = Some(self.cfg.clone());
        self.privacy = PrivacyEdit::current();
        // The changes of the Plugins page that did not get a Save.
        self.plugin_edit.clear();
    }

    /// Asks at the first start and when the notice changes. At the first start
    /// both boxes are clear, and a clear box is a valid answer. The window has
    /// no close button, so that the user makes a choice. Each answer goes through
    /// the same button, so yes and no have the same weight.
    fn consent_window(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.consent.take() else {
            return;
        };
        let mut save = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        egui::Modal::new(egui::Id::unique("consent"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("Your privacy");
                ui.add_space(6.0);
                ui.label(
                    "CgeoCAD can send two kinds of data. Both are optional. Each one stays \
                     off until you select it. CgeoCAD never sends your models, file names or \
                     parameter values.",
                );
                if prompt.source == Source::UpdatePrompt {
                    ui.add_space(6.0);
                    ui.label(UPDATE_NOTE);
                }
                ui.add_space(12.0);
                ui.checkbox(&mut prompt.analytics, "Send usage analytics");
                ui.indent("analytics_note", |ui| {
                    ui.label(ui::dim(ANALYTICS_NOTE).size(12.5))
                });
                ui.add_space(10.0);
                ui.checkbox(&mut prompt.errors, "Send error reports");
                ui.indent("errors_note", |ui| {
                    ui.label(ui::dim(ERRORS_NOTE).size(12.5))
                });
                ui.add_space(12.0);
                ui.label(ui::dim(VENDOR_NOTE).size(12.5));
                ui.label(ui::dim("You can change this at any time in File > Settings.").size(12.5));
                ui.hyperlink_to("Privacy Notice", telemetry::PRIVACY_URL);
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    save = ui.add(ui::primary("Save choice")).clicked();
                });
            });
        if !save {
            self.consent = Some(prompt);
            return;
        }
        if let Err(e) = telemetry::set_consent(prompt.analytics, prompt.errors, prompt.source) {
            self.toast = Some((format!("Cannot save your choice: {e}"), Instant::now()));
        }
        telemetry::event(Event::AppStarted {
            view: tabs::screen_of(&self.tab),
            first_run: prompt.source == Source::Setup,
        });
    }

    /// The notice when the OpenSCAD binary has no Manifold backend: what
    /// CgeoCAD found and how to get a development snapshot. CgeoCAD does not
    /// build while it shows. It waits while the Settings window is open.
    fn openscad_notice(&mut self, ctx: &egui::Context) {
        let Some((binary, probe)) = self.no_manifold.clone() else {
            return;
        };
        if self.cfg_edit.is_some() {
            return;
        }
        let (mut settings, mut again, mut pick) = (false, false, false);
        let missing = probe.version == "not found";
        let is_file = Path::new(&binary).is_file();
        // The variable of the system wins over the program of the settings.
        let from_env = std::env::var("OPENSCAD").is_ok_and(|b| !b.is_empty());
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let room = (ctx.content_rect().height() - 330.0).max(120.0);
        egui::Modal::new(egui::Id::unique("openscad_notice"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.heading(match (missing, is_file) {
                    (true, true) => "CgeoCAD cannot run OpenSCAD",
                    (true, false) => "CgeoCAD did not find OpenSCAD",
                    (false, _) => "CgeoCAD needs OpenSCAD with Manifold",
                });
                ui.add_space(6.0);
                ui.label(
                    "CgeoCAD builds the models with the Manifold backend of OpenSCAD. The \
                     development snapshots (nightly builds) of OpenSCAD have it. The release \
                     2021.01 does not. CgeoCAD does not build a model until it finds a snapshot.",
                );
                ui.add_space(8.0);
                info_row(ui, "Found", &openscad::found_text(&probe, is_file));
                info_row(ui, "Binary", &binary);
                if from_env {
                    ui.label(ui::dim(
                        "The variable $OPENSCAD of your system sets this binary. Remove the \
                         variable to select another program here.",
                    ));
                }
                ui.add_space(8.0);
                // The ways to get a snapshot. The first one needs no terminal.
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        ui::bar_room(ui, |ui| {
                            for way in openscad::install_ways() {
                                ui::section(ui, way.title);
                                for (i, (step, line)) in way.steps.into_iter().enumerate() {
                                    install_step(ui, i + 1, step, line);
                                }
                                ui.add_space(6.0);
                            }
                        });
                    });
                ui.add_space(4.0);
                ui.hyperlink_to(
                    "OpenSCAD downloads: development snapshots",
                    openscad::SNAPSHOTS_URL,
                );
                ui.add_space(12.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    again = ui.add(ui::primary("Check again")).clicked();
                    pick = ui
                        .add_enabled(!from_env, ui::secondary("Select the program…"))
                        .on_hover_text("Select the OpenSCAD program or its AppImage file")
                        .on_disabled_hover_text("The variable $OPENSCAD sets the binary")
                        .clicked();
                    settings = ui
                        .add(ui::secondary("OpenSCAD settings"))
                        .on_hover_text("Set the binary and its arguments")
                        .clicked();
                });
            });
        if settings {
            self.open_settings();
            self.settings_page = SettingsPage::OpenScad;
        }
        if pick && let Some(p) = rfd::FileDialog::new().pick_file() {
            // The selected program is the binary of the settings from now on.
            self.cfg.binary = p.display().to_string();
            if let Err(e) = self.cfg.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
            again = true;
        }
        if again {
            self.check_openscad();
            if self.no_manifold.is_some() {
                self.toast = Some(("No OpenSCAD with Manifold yet".to_string(), Instant::now()));
            }
        }
    }

    /// A small notice at the bottom right. A click opens the list of changes.
    /// It waits while another window covers the app.
    fn update_notice(&mut self, ctx: &egui::Context) {
        let covered = self.consent.is_some()
            || self.no_manifold.is_some()
            || self.copy_notice.is_some()
            || self.tour.is_some()
            || self.cfg_edit.is_some()
            || self.show_changes
            || self.view3d.colors_open;
        if covered || !self.cfg.update_check {
            return;
        }
        let Some(latest) = self.update.offer() else {
            return;
        };
        let mut dismiss = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .stroke(egui::Stroke::new(1.5_f32, ui::ACCENT))
            .shadow(ctx.global_style().visuals.popup_shadow);
        let notice = egui::Area::new(egui::Id::unique("update_notice"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-14.0, -40.0])
            .sense(egui::Sense::click())
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = format!("CgeoCAD {latest} is available");
                            ui.add(egui::Label::new(title).selectable(false));
                            let hint = ui::dim("Click to see the changes").size(12.5);
                            ui.add(egui::Label::new(hint).selectable(false));
                        });
                        ui.add_space(10.0);
                        let close = RichText::new("×").size(18.0).color(ui::c().dim);
                        dismiss = ui
                            .add(egui::Button::new(close).frame(false))
                            .on_hover_text("Do not show this version again")
                            .clicked();
                    });
                });
            });
        let notice = notice
            .response
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if dismiss {
            self.update.dismiss();
        } else if notice.clicked() {
            self.show_changes = true;
        }
    }

    /// Lists the new versions. The button opens the download part of the website.
    fn changes_window(&mut self, ctx: &egui::Context) {
        if !self.show_changes {
            return;
        }
        let installed = update::current();
        let mut close = false;
        let mut download = false;
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let height = (ctx.content_rect().height() - 170.0).clamp(120.0, 420.0);
        let modal = egui::Modal::new(egui::Id::unique("changes"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.heading("A new version is available");
                ui.add_space(4.0);
                ui.label(ui::dim(format!("You have version {installed}.")));
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui::bar_room(ui, |ui| {
                            for release in self.update.releases() {
                                let mut title = release.version.to_string();
                                if release.version == installed {
                                    title.push_str(" (installed)");
                                }
                                ui.label(RichText::new(title).strong());
                                for change in &release.changes {
                                    ui.label(format!("•  {change}"));
                                }
                                if release.changes.is_empty() {
                                    ui.label(ui::dim("No notes for this version."));
                                }
                                ui.add_space(10.0);
                            }
                        });
                    });
                ui.add_space(8.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    download = ui.add(ui::primary("Go to downloads")).clicked();
                    close = ui.add(ui::secondary("Close")).clicked();
                });
            });
        if download {
            ctx.open_url(egui::OpenUrl::new_tab(update::DOWNLOAD_URL));
        }
        if download || close || modal.should_close() {
            self.show_changes = false;
        }
    }

    fn about_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_about;
        egui::Window::new("About CgeoCAD")
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label(ui::dim("MIT license"));
                ui.hyperlink(REPO);
                ui.add_space(8.0);
                ui::section(ui, "Shortcuts");
                // The list is long: it scrolls in a low window.
                let room = (ui.ctx().content_rect().height() - 220.0).max(160.0);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        ui::bar_room(ui, |ui| {
                            egui::Grid::new("shortcuts")
                                .num_columns(2)
                                .spacing([24.0, 6.0])
                                .show(ui, |ui| {
                                    for (key, what) in SHORTCUTS {
                                        let key = RichText::new(key).monospace();
                                        ui.label(key.color(ui::c().dim));
                                        ui.label(what);
                                        ui.end_row();
                                    }
                                });
                        });
                    });
            });
        self.show_about = open;
    }

    /// True when the user closed the right panel card `name`.
    fn card_closed(&self, name: &str) -> bool {
        self.cfg.closed_cards.contains(name)
    }

    /// The header of the right panel card `name`. A click opens or closes
    /// the card, and the config file keeps the choice for all models.
    /// `note` shows in the header while the card is closed. Returns true
    /// when the card is open.
    fn card_head(&mut self, ui: &mut egui::Ui, name: &str, note: &str) -> bool {
        self.card_head_info(ui, name, note, "")
    }

    /// `card_head` with an info icon after the name. The icon shows `info`
    /// on hover.
    fn card_head_info(&mut self, ui: &mut egui::Ui, name: &str, note: &str, info: &str) -> bool {
        self.card_fold(ui, name, name, note, info, false)
    }

    /// Closes (`closed`) or opens the cards `names` and saves the choice.
    fn set_cards_closed(&mut self, names: &[&str], closed: bool) {
        for n in names {
            if closed {
                self.cfg.closed_cards.insert(n.to_string());
            } else {
                self.cfg.closed_cards.remove(*n);
            }
        }
        if let Some(edit) = &mut self.cfg_edit {
            edit.closed_cards = self.cfg.closed_cards.clone();
        }
        if let Err(e) = self.cfg.save() {
            self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
        }
    }

    /// The default print area from Settings > Printer, for a model that
    /// has no print area of its own yet.
    pub(crate) fn default_area(&self) -> crate::optimize::Area {
        self.cfg.bed
    }

    /// The bar at the bottom of the Parameters tab: the figures of the
    /// mesh, then Auto build, Build and Export for a model. With Auto
    /// build on, the model is always built: Export is the main button and
    /// Build is a small one. With Auto build off, Build is the wide button
    /// above Export.
    pub(super) fn model_bar(&mut self, ui: &mut egui::Ui) {
        self.mesh_stats(ui);
        if self.file.is_none() {
            return;
        }
        let note = if self.job.is_some() {
            "Building".to_string()
        } else if self.error.is_some() {
            "Error".to_string()
        } else {
            self.last_time
                .map(|t| format!("Built in {:.2} s", t.as_secs_f32()))
                .unwrap_or_default()
        };
        let auto = self.auto_render;
        let mut build = false;
        ui.horizontal(|ui| {
            ui.label("Auto build");
            ui::toggle(ui, &mut self.auto_render)
                .on_hover_text("Build when a parameter changes");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if auto {
                    build = ui
                        .add(ui::secondary("Build"))
                        .on_hover_text("Build the model now (F5)")
                        .clicked();
                }
                ui.label(ui::dim(note));
            });
        });
        ui.add_space(4.0);
        if !auto {
            let size = Vec2::new(ui.available_width(), 34.0);
            build = ui
                .add_sized(size, ui::primary("Build"))
                .on_hover_text("Build the model now (F5)")
                .clicked();
            ui.add_space(6.0);
        }
        if build {
            self.start_render();
        }
        self.export_buttons(ui);
    }

    /// The figures of the mesh: the size, the volume and the triangles.
    fn mesh_stats(&mut self, ui: &mut egui::Ui) {
        let (Some(i), Some(mesh)) = (&self.info, &self.mesh) else {
            return;
        };
        let size = i.bounds.size();
        let main = quantity::size(&[size.x as f64, size.y as f64, size.z as f64]);
        let sub = format!(
            "{}  ·  {} triangles",
            quantity::volume(i.volume as f64),
            quantity::count(mesh.triangles.len() as u64)
        );
        stats(ui, &main, &sub);
        if i.open_edges > 0 {
            ui.label(
                RichText::new(format!("{} open edges", i.open_edges))
                    .size(12.5)
                    .color(ui::c().warning),
            )
            .on_hover_text("The mesh is not closed. Slicing and STEP export may be wrong.");
        }
        ui.add_space(8.0);
    }

    /// The figures of the plate at the top of the Optimize bar: the copies,
    /// and with a slice the layers, the print time and the filament. While
    /// a new plate or slice comes, the last figures stay, dim, so that the
    /// bar keeps its height.
    fn plate_stats(&mut self, ui: &mut egui::Ui) {
        let Some(o) = self.opt.outcome.clone() else {
            return;
        };
        let slice_current = self.sliced_for == self.plate_key();
        let stale = !self.outcome_current() || (!slice_current && self.slice_pending());
        let mut sub = vec![plural_of(o.instances.len(), "copy", "copies")];
        let sliced = (self.sliced.as_ref())
            .filter(|s| (slice_current || stale) && !s.layers.is_empty());
        let main = match sliced {
            Some(sl) => {
                sub.push(format!("{} layers", sl.layers.len()));
                format!(
                    "{}  ·  {:.1} g",
                    fmt_duration(sl.stats.seconds),
                    sl.stats.grams
                )
            }
            None => sub.remove(0),
        };
        if let Some(t) = self.opt.time {
            sub.push(if t.as_secs_f32() < 1.0 {
                format!("prepared in {} ms", t.as_millis())
            } else {
                format!("prepared in {:.1} s", t.as_secs_f32())
            });
        }
        ui.scope(|ui| {
            if stale {
                ui.multiply_opacity(optimize_tab::STALE_OPACITY);
            }
            stats(ui, &main, &sub.join("  ·  "));
        });
        ui.add_space(6.0);
    }

    /// The bar at the bottom of the Optimize tab: the figures of the plate
    /// and the export buttons.
    fn export_bar(&mut self, ui: &mut egui::Ui) {
        self.plate_stats(ui);
        self.export_buttons(ui);
    }

    /// The export buttons of the Optimize tab and of the Parameters tab.
    /// Export 3MF writes the plate; the arrow opens a menu above it with
    /// the other exports.
    fn export_buttons(&mut self, ui: &mut egui::Ui) {
        let copies = self.plate_copies();
        let parts_ready = self.parts_job.is_none();
        let can_export = self.can_export();
        let plate_ok = can_export && parts_ready && copies != Some(0);
        let why = if !parts_ready {
            "CgeoCAD is still finding the parts"
        } else if copies == Some(0) {
            "No part is on the plate"
        } else {
            "Build the model first"
        };
        let multicolor = !crate::parts::names(&self.params).is_empty();
        let summary = self.export_summary();
        let mut pick: Option<(Format, bool)> = None;
        let mut slicer_pick = None;
        ui.scope(|ui| {
            let (main, arrow) = ui::split_button(ui, "Export 3MF", plate_ok, can_export);
            let main = if plate_ok {
                main.on_hover_text(format!(
                    "The plate as 3MF: one object for each part.\n{summary}"
                ))
            } else {
                main.on_disabled_hover_text(why)
            };
            if main.clicked() {
                pick = Some((Format::ThreeMf, false));
            }
            let arrow = arrow.on_hover_text("More exports");
            // The state of the menu is in the memory of this bar. The popup
            // memory of egui closes a popup that egui does not draw itself.
            let id = ui.make_persistent_id("export_menu");
            let toggled = arrow.clicked();
            let was_open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            let open = was_open != toggled;
            ui.data_mut(|d| d.insert_temp(id, open));
            if !open {
                return;
            }
            // The menu opens above the button group. It is at least 300 px
            // wide and grows to the left, so that the labels fit.
            let group = main.rect.union(arrow.rect);
            let width = group.width().max(300.0);
            let area = egui::Area::new(id.with("area"))
                .kind(egui::UiKind::Popup)
                .order(egui::Order::Foreground)
                .fixed_pos(group.right_top() - Vec2::new(0.0, 4.0))
                .pivot(egui::Align2::RIGHT_BOTTOM)
                .constrain(true)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(width - 16.0);
                        // The main button writes the 3MF. The menu has the
                        // other entries of `EXPORTS`.
                        for (fmt, built) in EXPORTS {
                            if fmt == Format::ThreeMf {
                                continue;
                            }
                            let ok = if built { can_export } else { plate_ok };
                            if ui::menu_item(ui, export_label(fmt, built), "", ok, false)
                                .on_hover_text(export_tip(fmt, built))
                                .clicked()
                            {
                                pick = Some((fmt, built));
                            }
                        }
                        if multicolor {
                            for slicer in Slicer::ALL {
                                let label = format!("Multicolor 3MF: {}", slicer.label());
                                if ui::menu_item(ui, &label, "", can_export, false).clicked() {
                                    slicer_pick = Some(slicer);
                                }
                            }
                        }
                    });
                });
            // A choice, Escape or a click outside the menu closes it.
            let outside = !toggled
                && ui.input(|i| i.pointer.any_click())
                && !area.response.contains_pointer();
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if pick.is_some() || slicer_pick.is_some() || outside || escape {
                ui.data_mut(|d| d.insert_temp(id, false));
            }
        });
        if let Some((fmt, built)) = pick {
            self.export_as(fmt, built);
        }
        if let Some(slicer) = slicer_pick {
            self.export_parts(slicer);
        }
    }

    /// Opens tab `id` of the registry and closes the console.
    fn open_tab(&mut self, id: &str) {
        let screen = tabs::screen_of(id);
        if screen != tabs::screen_of(&self.tab) {
            telemetry::event(Event::ViewChanged { view: screen });
        }
        let plate = |v: TabView| v == TabView::Plate;
        let refit = plate(tabs::view_of(id)) != plate(self.tab_view());
        self.tab = id.to_string();
        self.show_log = false;
        self.side_dock.set_open(true);
        // The Optimize tab shows the bed, the other tabs the model.
        if refit {
            self.fit();
        }
    }

    fn param_panel(&mut self, ui: &mut egui::Ui) {
        // The scroll area goes to the edges of the panel, so that its scroll
        // bar is in the side margin and not on the cards. The rows above it
        // get the side margin here.
        let has_model = egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(ui::PANEL_PAD, 0))
            .show(ui, |ui| self.param_head(ui))
            .inner;
        if !has_model {
            return;
        }
        let mut changed = false;
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            let mut groups: Vec<String> = Vec::new();
            for p in &self.params {
                if !groups.contains(&p.group) {
                    groups.push(p.group.clone());
                }
            }
            for g in groups {
                // Open all or Close all in the header of the panel.
                if let Some(closed) = fold::command(ui.ctx()) {
                    if closed {
                        self.collapsed.insert(g.clone());
                    } else {
                        self.collapsed.remove(&g);
                    }
                }
                let open = !self.collapsed.contains(&g);
                let edited = self
                    .params
                    .iter()
                    .filter(|p| p.group == g && p.changed())
                    .count();
                // The plugins whose modules get a value of the group.
                let users: Vec<String> = (self.plugins.feeds.iter())
                    .filter(|(_, names)| {
                        (self.params.iter()).any(|p| p.group == g && names.contains(&p.name))
                    })
                    .map(|(name, _)| name.clone())
                    .collect();
                ui::card(ui, |ui| {
                    if ui::group_header(ui, &g, open, edited, &users).clicked() {
                        if open {
                            self.collapsed.insert(g.clone());
                        } else {
                            self.collapsed.remove(&g);
                        }
                    }
                    fold::seen(ui.ctx(), !self.collapsed.contains(&g));
                    if open {
                        ui.add_space(6.0);
                        for p in self.params.iter_mut().filter(|p| p.group == g) {
                            changed |= param_row(ui, p);
                        }
                    }
                });
                ui.add_space(4.0);
            }

            let defs = params::defines(&self.params);
            if !defs.is_empty() && ui.add(ui::secondary("Copy as -D arguments")).clicked() {
                let s: Vec<String> = defs.iter().map(|d| format!("-D '{d}'")).collect();
                ui.ctx().copy_text(s.join(" "));
                self.toast = Some(("Copied -D arguments".into(), Instant::now()));
            }
            ui.add_space(12.0);
        });
        if changed {
            self.dirty_since = Some(Instant::now());
            self.mark_set_edited();
        }
    }

    /// The rows above the parameter groups: the object of a project with
    /// two or more objects, and the parameter sets. False when no model
    /// shows.
    fn param_head(&mut self, ui: &mut egui::Ui) -> bool {
        if self.project.is_none() {
            ui::card(ui, |ui| {
                ui.label("Open a .scad file, or drop one on the window.");
                if ui.add(ui::primary("Open file")).clicked() {
                    self.pick_file();
                }
            });
            return false;
        }
        self.object_picker(ui);
        if self.file.is_none() {
            self.no_params_card(ui);
            return false;
        }
        self.listed_notice(ui);
        // The notices of the model: a plugin that the model can use, the
        // line of the core library. A plugin that the model needs shows
        // above each tab (`left_panel`).
        self.offer_notices(ui);
        self.core_use_card(ui);
        if !self.params.is_empty() {
            self.sets_bar(ui);
            ui.add_space(4.0);
        }
        if self.params.is_empty() {
            // The text tells how the file gets a parameter.
            ui::card(ui, |ui| {
                let text = "This file has no parameters. A value at the top of the file is a \
                            parameter, for example:\nwidth = 40; // [10:100]\nModel > Edit \
                            source opens the file.";
                ui.add(egui::Label::new(ui::dim(text)).wrap())
            });
        }
        true
    }

    /// Sets all values back to the model defaults.
    fn reset_all_button(&mut self, ui: &mut egui::Ui, size: f32) {
        let any = self.params.iter().any(|p| p.changed());
        let reset = ui
            .add_enabled_ui(any, |ui| {
                ui::icon_button(ui, ui::Icon::Reset, size, false)
                    .on_hover_text("Reset all: set all values back to the model defaults")
            })
            .inner;
        if reset.clicked() {
            for p in &mut self.params {
                p.value = p.default.clone();
            }
            self.dirty_since = Some(Instant::now());
            self.mark_set_edited();
        }
    }

    /// One box with the set list, its buttons (Save, Reset all
    /// and the set menu) and the description of the active set. The box
    /// sits directly above the parameter groups, because the set gives their
    /// values. The sets are in the data of the model in its project.
    fn sets_bar(&mut self, ui: &mut egui::Ui) {
        if self.file.is_none() {
            return;
        }
        let place_label = self.data_label();
        let mut msg: Option<String> = None;
        let mut gear_rect = egui::Rect::NOTHING;
        let mut pick: Option<Option<String>> = None;
        let mut new_set = false;
        let description = (self.active_set.as_deref())
            .and_then(|n| self.def.set(n))
            .and_then(|s| s.description.clone());
        egui::Frame::NONE
            .fill(ui::c().card)
            .corner_radius(12)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let label = match &self.active_set {
                        Some(n) if self.set_edited => format!("{n} (edited)"),
                        Some(n) => n.clone(),
                        None => "Model defaults".into(),
                    };
                    // Height of a button row. Save and the menu are squares of this size.
                    let sp = ui.spacing();
                    let row = (ui.text_style_height(&egui::TextStyle::Button)
                        + 2.0 * sp.button_padding.y)
                        .max(sp.interact_size.y);
                    // Show 4.5 rows. The half row tells the user that the list scrolls.
                    let list_height = 4.0 * (row + sp.item_spacing.y) + 0.5 * row;
                    // Save, the set menu and Reset all are squares.
                    let width = ui.available_width() - 3.0 * (row + sp.item_spacing.x);
                    // egui keeps the popup size of the first open. A new id for each
                    // number of sets lets the popup take the new size.
                    // egui 0.37 makes the text a few pixels wider. Less padding
                    // keeps the width of 0.8, so that the panel does not grow.
                    let (pad, gap) = (sp.button_padding, sp.icon_spacing);
                    ui.spacing_mut().button_padding.x = pad.x - 2.0;
                    ui.spacing_mut().icon_spacing = gap - 1.0;
                    egui::ComboBox::from_id_salt(("sets", self.sets.len()))
                        .selected_text(label)
                        .width(width)
                        .truncate()
                        .height(list_height)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.active_set.is_none(), "Model defaults")
                                .clicked()
                            {
                                pick = Some(None);
                            }
                            for n in &self.sets {
                                if ui
                                    .selectable_label(self.active_set.as_ref() == Some(n), n)
                                    .clicked()
                                {
                                    pick = Some(Some(n.clone()));
                                }
                            }
                        })
                        .response
                        .on_hover_text(format!("Parameter sets in {place_label}"));
                    ui.spacing_mut().button_padding = pad;
                    ui.spacing_mut().icon_spacing = gap;
                    let edited = self.set_edited && self.active_set.is_some();
                    let save =
                        ui::icon_button(ui, ui::Icon::Save, row, edited).on_hover_text(match &self
                            .active_set
                        {
                            Some(n) => format!("Save the values to {n}"),
                            None => "Save the values as a new set".into(),
                        });
                    if save.clicked() {
                        match self.active_set.clone() {
                            Some(n) => match self.save_set_values(&n) {
                                Ok(()) => {
                                    self.set_edited = false;
                                    self.autosave_at = None;
                                    msg = Some(format!("Saved {n}"));
                                }
                                Err(e) => msg = Some(e),
                            },
                            None => new_set = true,
                        }
                    }
                    self.reset_all_button(ui, row);
                    let gear = ui::icon_button(ui, ui::Icon::Gear, row, self.sets_menu)
                        .on_hover_text("New set, delete set");
                    if gear.clicked() {
                        self.sets_menu = !self.sets_menu;
                    }
                    gear_rect = gear.rect;
                });
                if let Some(d) = description {
                    ui.add_space(2.0);
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(4, 2))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(d).size(12.5).color(ui::c().dim))
                                    .wrap(),
                            );
                        });
                }
            });

        // The set menu, under the gear button, right aligned.
        let mut delete = false;
        if self.sets_menu {
            let ctx = ui.ctx().clone();
            let area = egui::Area::new(egui::Id::unique("sets_menu"))
                .order(egui::Order::Foreground)
                .pivot(egui::Align2::RIGHT_TOP)
                .fixed_pos(gear_rect.right_bottom() + Vec2::new(0.0, 4.0))
                .show(&ctx, |ui| {
                    ui::menu_frame_width(ui, 200.0, |ui| {
                        new_set |= ui::menu_item(ui, "New set…", "", true, false)
                            .on_hover_text("Save the values as a new set")
                            .clicked();
                        ui::menu_separator(ui);
                        let (text, on) = match &self.active_set {
                            Some(n) => (format!("Delete {n}…"), true),
                            None => ("Delete set…".to_string(), false),
                        };
                        delete = ui::menu_item(ui, &text, "", on, false)
                            .on_disabled_hover_text("Select a set first")
                            .clicked();
                    })
                });
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !area.response.rect.contains(p) && !gear_rect.contains(p))
            });
            let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if new_set || delete || outside || escape {
                self.sets_menu = false;
            }
        }

        let mut loaded = None;
        if let Some(choice) = pick {
            self.flush_autosave();
            loaded = Some(match &choice {
                Some(n) => format!("Loaded set {n}"),
                None => "Loaded the model defaults".to_string(),
            });
            match &choice {
                None => {
                    for p in &mut self.params {
                        p.value = p.default.clone();
                    }
                }
                Some(n) => match self.apply_named_set(n) {
                    Ok(skipped) if !skipped.is_empty() => {
                        msg = Some(format!("Skipped: {}", skipped.join(", ")));
                    }
                    Ok(_) => {}
                    Err(e) => msg = Some(e),
                },
            }
            self.set_active(choice);
            self.dirty_since = Some(Instant::now());
        }
        if new_set {
            self.flush_autosave();
            self.new_set = Some(String::new());
            self.confirm_delete = false;
        }
        if delete {
            self.confirm_delete = true;
            self.new_set = None;
        }
        if msg.is_some() {
            self.load_def();
            self.store_values();
        }
        if let Some(m) = msg {
            self.toast = Some((m, Instant::now()));
        } else if let Some(text) = loaded {
            self.offer_undo(text);
        }
    }

    /// Saves all parameter values as the set `name` in the data of the
    /// model.
    fn save_set_values(&mut self, name: &str) -> Result<(), String> {
        let place = self.work_place()?;
        presets::save(&place, name, &self.params).map_err(|e| format!("{e:#}"))
    }

    /// The frame of a small modal window.
    fn dialog_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
    }

    /// The window that asks for the name of a new set.
    fn new_set_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut name) = self.new_set.take() else {
            return;
        };
        let file = self.data_label();
        let mut submit = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("new_set"))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("New parameter set");
                ui.add_space(4.0);
                ui.label(ui::dim(format!("Saves the current values in {file}.")));
                ui.add_space(10.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text("Name of the set")
                        .desired_width(f32::INFINITY)
                        .margin(Vec2::new(10.0, 7.0)),
                );
                // Enter takes the focus away. Read that before the focus
                // request, which gives the focus back.
                submit = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !submit && ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                let trimmed = name.trim();
                if self.sets.iter().any(|s| s == trimmed) {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("A set {trimmed} exists. Save replaces it."))
                            .color(ui::c().warning)
                            .size(12.5),
                    );
                }
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    submit |= ui
                        .add_enabled(!trimmed.is_empty(), ui::primary("Save"))
                        .clicked();
                    cancel |= ui.add(ui::secondary("Cancel")).clicked();
                });
            });
        cancel |= modal.should_close();
        let name = name.trim().to_string();
        if submit && !name.is_empty() {
            match self.save_set_values(&name) {
                Ok(()) => {
                    self.load_def();
                    self.toast = Some((format!("Saved {name}"), Instant::now()));
                    self.set_active(Some(name));
                }
                Err(e) => self.fail(e),
            }
        } else if !cancel {
            self.new_set = Some(name);
        }
    }

    /// The window that confirms the delete of the active set.
    fn delete_set_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_delete {
            return;
        }
        let Some(n) = self.active_set.clone() else {
            self.confirm_delete = false;
            return;
        };
        let file = self.data_label();
        let mut delete = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("delete_set"))
            .frame(Self::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("Delete parameter set");
                ui.add_space(4.0);
                ui.label(format!("Delete {n} from {file}? You cannot undo this."));
                ui.add_space(12.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    let b = egui::Button::new(RichText::new("Delete").color(Color32::BLACK))
                        .fill(ui::c().danger)
                        .corner_radius(8);
                    delete = ui.add(b).clicked();
                    cancel = ui.add(ui::secondary("Cancel")).clicked();
                });
            });
        cancel |= modal.should_close();
        if delete {
            let deleted = self
                .work_place()
                .and_then(|place| presets::delete(&place, &n).map_err(|e| format!("{e:#}")));
            match deleted {
                Ok(()) => {
                    self.load_def();
                    self.toast = Some((format!("Deleted {n}"), Instant::now()));
                    self.set_active(None);
                }
                Err(e) => {
                    self.fail(e);
                    self.confirm_delete = false;
                }
            }
        } else if cancel {
            self.confirm_delete = false;
        }
    }

    /// Thin bar at the bottom. At the left: the app name and version, and
    /// the parameter set. At the right: open edges and the build state. The
    /// popup of the build state shows the OpenSCAD version.
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let small = |t: String| RichText::new(t).size(12.5);
        let dim = |t: String| RichText::new(t).size(12.5).color(ui::c().dim);
        let sep = |ui: &mut egui::Ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(1.0, 14.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 0.0, ui::c().line);
        };
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // App name and version.
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(small("CgeoCAD".into()));
                ui.label(dim(format!("v{}", env!("CARGO_PKG_VERSION"))));
            });
            if let Some(n) = &self.active_set {
                sep(ui);
                ui.label(dim(format!(
                    "Set: {n}{}",
                    if self.set_edited { " (edited)" } else { "" }
                )));
            }

            // From the right edge to the left: build state, open edges.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // The OpenSCAD binary. It shows in a popup on the build state.
                let binary = self.cfg.binary();
                let probe = openscad::probe(&binary);
                let engine = |ui: &mut egui::Ui| {
                    let version = probe.version.trim_start_matches("OpenSCAD version ");
                    ui.label(small(format!("OpenSCAD {version}")).strong());
                    ui.label(dim(binary.clone()));
                    if probe.manifold {
                        ui.label(dim("Manifold backend".into()));
                    } else {
                        ui.label(small("No Manifold backend".into()).color(ui::c().danger));
                    }
                };

                // Render state. The layout goes to the left, so the text
                // comes before its spinner or dot. An error has its own
                // popup: a click on it opens the OpenSCAD output.
                let state = if let Some(job) = &self.job {
                    let text = ui.label(
                        small(format!(
                            "Building {:.1} s",
                            job.started.elapsed().as_secs_f32()
                        ))
                        .color(ui::ACCENT),
                    );
                    Some(text.union(ui.add(egui::Spinner::new().size(12.0).color(ui::ACCENT))))
                } else if let Some(e) = &self.error {
                    // A model that needs a plugin says so: the text of
                    // OpenSCAD does not name the plugin.
                    let text = match self.needed_plugin() {
                        Some((_, name)) => format!("Not built: the model needs the plugin {name}"),
                        None => e.clone(),
                    };
                    let r = ui.add(
                        egui::Label::new(small(text).color(ui::c().danger))
                            .truncate()
                            .sense(egui::Sense::click()),
                    );
                    if r.on_hover_text("Show the OpenSCAD output").clicked() {
                        self.show_log = true;
                        self.side_dock.set_open(true);
                    }
                    None
                } else if let Some((binary, probe)) = &self.no_manifold {
                    // The reason: the binary is not there, it does not run,
                    // or it is an old release.
                    let is_file = Path::new(binary).is_file();
                    let why = openscad::short_problem(probe, is_file).unwrap_or_default();
                    Some(ui.label(small(format!("Not built: {why}")).color(ui::c().danger)))
                } else if self.dirty_since.is_some() && !self.auto_render {
                    Some(ui.label(small("Parameters changed. Press F5.".into()).color(ui::ACCENT)))
                } else if self.file.is_some() || self.mesh.is_some() {
                    let t = self
                        .last_time
                        .map(|t| format!("Ready  ·  {:.2} s", t.as_secs_f32()))
                        .unwrap_or("Ready".into());
                    let text = ui.label(small(t));
                    let (r, dot) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, ui::GOOD);
                    Some(text.union(dot))
                } else {
                    Some(ui.label(dim("No file".into())))
                };
                if let Some(r) = state {
                    r.on_hover_ui(engine);
                }

                // A mesh that is not closed. The Model tab shows the figures.
                if let Some(i) = self.info.as_ref().filter(|i| i.open_edges > 0) {
                    sep(ui);
                    ui.label(small(format!("{} open edges", i.open_edges)).color(ui::c().warning))
                        .on_hover_text(
                            "The mesh is not closed. Slicing and STEP export may be wrong.",
                        );
                }
            });
        });
    }

    fn photo_look(&self) -> pathtrace::Look {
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
    fn gpu_queue(&mut self) -> Option<pathtrace::gpu::Queue> {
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
    pub(super) fn photo_job(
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
    fn enter_photo(&mut self) {
        if std::mem::take(&mut self.photo_first) && self.marks.is_some() {
            self.view3d.part_colors = true;
            self.photo.layer_lines = false;
        }
        self.fit_if_cut();
    }

    /// Fits the model when a part of it is out of the clear area of the
    /// view.
    fn fit_if_cut(&mut self) {
        if let Some(b) = self.view_bounds()
            && !self.cam.sees(&b, self.cam.aspect)
        {
            self.fit_view();
        }
    }

    /// The width and the height of the model on the screen, in points of
    /// the 3D view `rect`.
    fn model_extent(&self, rect: egui::Rect) -> Option<Vec2> {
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

    fn photo_view(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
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
    fn start_photo(&mut self) {
        self.photo_job = None;
        self.photo_key = None;
        self.photo_tex = None;
        self.photo_want = None;
        self.photo_done = None;
        self.photo_on = true;
    }

    /// Stops the render. The image keeps the samples that are done.
    fn stop_photo(&mut self) {
        self.photo_on = false;
        self.photo_want = None;
        if let Some(job) = &self.photo_job {
            job.stop();
        }
    }

    fn photo_samples(&self) -> u32 {
        self.photo_job
            .as_ref()
            .map(|j| j.frame.lock().unwrap().samples)
            .unwrap_or(0)
    }

    fn save_photo(&mut self) {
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

    /// The bar at the bottom of the Render tab: the progress, Render and
    /// Save PNG. The tab starts no render by itself.
    fn render_bar(&mut self, ui: &mut egui::Ui) {
        let samples = self.photo_samples();
        let target = self.photo.samples;
        let built = self.mesh.is_some();
        let running = self.photo_on;
        // The samples and the state of the render on one row. The image
        // size is in the header of the Quality card.
        let status = if !built {
            String::new()
        } else if running && self.photo_job.is_none() {
            "Waiting for the view to rest".to_string()
        } else if running {
            format!("{:.0} s", self.photo_started.elapsed().as_secs_f32())
        } else if let Some(t) = self.photo_done.filter(|_| self.photo_job.is_some()) {
            format!("Done in {:.0} s", t.as_secs_f32())
        } else if self.photo_job.is_some() {
            "Stopped".to_string()
        } else {
            String::new()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{samples}")).size(22.0));
            ui.label(ui::dim(format!("of {target} samples")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(ui::dim(status));
            });
        });
        ui.add(
            egui::ProgressBar::new(samples as f32 / target.max(1) as f32)
                .desired_height(6.0)
                .fill(ui::ACCENT),
        );
        let on = match self.photo_job.as_ref().map(|j| j.backend()) {
            Some(pathtrace::Backend::Gpu) => "GPU  ·  ",
            Some(pathtrace::Backend::Cpu) => "CPU  ·  ",
            None => "",
        };
        ui.label(ui::dim(format!(
            "{on}{} × {} px",
            self.photo.width, self.photo.height
        )));
        ui.add_space(4.0);
        let w = ui.available_width();
        let size = Vec2::new(w, 34.0);
        let (label, hover) = if running {
            (
                "Stop",
                "Stop the render. You can save the samples that are done.",
            )
        } else {
            (
                "Render",
                "Path-trace the view in the frame on all CPU cores",
            )
        };
        let go = ui
            .add_enabled_ui(built, |ui| ui.add_sized(size, ui::primary(label)))
            .inner;
        if go
            .on_hover_text(hover)
            .on_disabled_hover_text("Build the model first")
            .clicked()
        {
            if running {
                self.stop_photo();
            } else {
                self.start_photo();
            }
        }
        let save = ui
            .add_enabled_ui(samples > 0, |ui| {
                ui.add_sized(size, egui::Button::new("Save PNG").corner_radius(8))
            })
            .inner;
        if save
            .on_hover_text("Save the image at its full size")
            .clicked()
        {
            self.save_photo();
        }
    }

    /// The "Material" card of the Render tab: the color and the finish. A
    /// model with two or more parts has one color for all parts, or a color
    /// for each part. The second choice is the "Part colors" switch of the
    /// Parts card in the Model tab.
    fn material_card(&mut self, ui: &mut egui::Ui) {
        let parts =
            (self.assembly.clone()).filter(|a| a.parts.iter().filter(|p| !p.reference).count() > 1);
        let each = parts.is_some() && self.view3d.part_colors;
        let finish = match self.photo.finish {
            "matte" => "Matte",
            "gloss" => "Gloss",
            _ => "Satin",
        };
        let note = if each {
            format!("{finish}, part colors")
        } else {
            let name =
                (SWATCHES.iter().find(|s| s.1 == self.photo.color)).map_or("custom color", |s| s.0);
            format!("{finish}, {}", name.to_lowercase())
        };
        ui::card(ui, |ui| {
            let info = if parts.is_some() {
                "One color: all parts have the same color.\n\nEach part: each part has its own \
                 color. Click a row or a part in the view to select it, then click a swatch. With \
                 no part selected, a swatch sets all parts.\n\nThe finish is the same for all \
                 parts. The colors are for the view and the photo. The export does not change."
            } else {
                "The color and the finish of the plastic in the photo. The export does not change."
            };
            if !self.card_head_info(ui, "Material", &note, info) {
                return;
            }
            if let Some(a) = &parts {
                ui.label("Color");
                let mut on = self.view3d.part_colors;
                ui::segmented(ui, &mut on, &[(false, "One color"), (true, "Each part")]);
                self.view3d.part_colors = on;
                ui.add_space(6.0);
                if on {
                    self.part_color_list(ui, a);
                } else if let Some(c) = swatch_row(ui, Some(self.photo.color)) {
                    self.photo.color = c;
                }
            } else if let Some(c) = swatch_row(ui, Some(self.photo.color)) {
                self.photo.color = c;
            }
            ui.add_space(6.0);
            let p = &mut self.photo;
            ui.label("Finish");
            let mut finish = p.finish;
            ui::segmented(
                ui,
                &mut finish,
                &[("matte", "Matte"), ("satin", "Satin"), ("gloss", "Gloss")],
            );
            p.finish = finish;
            ui.horizontal(|ui| {
                ui.label("Print layer lines");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui::toggle(ui, &mut p.layer_lines);
                });
            });
        });
        ui.add_space(4.0);
    }

    /// The colors of the parts in the Material card: the swatches for the
    /// row of the selected part, or for all parts when no part is selected,
    /// and a list with one row for each kind of equal parts and for each
    /// part without a kind. A click on a row selects its parts.
    fn part_color_list(&mut self, ui: &mut egui::Ui, a: &crate::assembly::Assembly) {
        let v = &mut self.view3d;
        let rows = part_kinds::color_rows(&v.kinds, &a.parts);
        let sel = v.sel.part().map(str::to_string);
        let target = sel
            .as_deref()
            .and_then(|n| a.parts.iter().position(|p| p.name == n))
            .and_then(|i| rows.iter().position(|r| r.parts.contains(&i)));
        let current = target.map(|t| v.row_color(&rows[t], &a.parts));
        let hint = match target {
            Some(t) => format!("Swatches set: {}", rows[t].label),
            None => "Swatches set: all parts".to_string(),
        };
        ui.add(egui::Label::new(ui::dim(hint)).truncate());
        if let Some(c) = swatch_row(ui, current) {
            for (k, r) in rows.iter().enumerate() {
                if target.is_none_or(|t| t == k) {
                    v.set_row_color(r, &a.parts, c);
                }
            }
        }
        ui.add_space(6.0);
        const ROW: f32 = 28.0;
        egui::Frame::NONE
            .fill(ui::c().input.gamma_multiply(0.5))
            .corner_radius(8)
            // No margin at the right: the rows leave room for the scroll bar.
            .inner_margin(egui::Margin {
                right: 0,
                ..egui::Margin::same(8)
            })
            .show(ui, |ui| {
                // show_rows counts the item spacing in the row height.
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical()
                    .id_salt("part_color_list")
                    .max_height(ROW * 8.0)
                    .auto_shrink([false, true])
                    .show_rows(ui, ROW, rows.len(), |ui, range| {
                        ui::bar_room(ui, |ui| {
                            for k in range {
                                let r = &rows[k];
                                let size = Vec2::new(ui.available_width(), ROW);
                                let (rect, resp) =
                                    ui.allocate_exact_size(size, egui::Sense::click());
                                let picked = target == Some(k);
                                if picked {
                                    ui.painter().rect_filled(rect, 6.0, ui::c().selection);
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(rect, 6.0, ui::c().input);
                                }
                                let mut row = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(rect.shrink2(Vec2::new(8.0, 0.0)))
                                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                                );
                                row.spacing_mut().interact_size = Vec2::new(28.0, 18.0);
                                let mut color = v.row_color(r, &a.parts);
                                if row.color_edit_button_srgb(&mut color).changed() {
                                    v.set_row_color(r, &a.parts, color);
                                }
                                row.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if v.row_has_custom(r, &a.parts)
                                            && ui
                                                .add(ui::secondary("Reset"))
                                                .on_hover_text("Use the default color")
                                                .clicked()
                                        {
                                            v.reset_row(r, &a.parts);
                                        }
                                        // The name gets the room that is left.
                                        let ltr = egui::Layout::left_to_right(egui::Align::Center);
                                        ui.with_layout(ltr, |ui| {
                                            let name = egui::Label::new(&r.label);
                                            ui.add(name.truncate().selectable(false));
                                        });
                                    },
                                );
                                if resp.clicked() {
                                    // A second click on the row clears the selection.
                                    let names: Vec<String> = (r.parts.iter())
                                        .filter(|_| !picked)
                                        .map(|&i| a.parts[i].name.clone())
                                        .collect();
                                    v.sel.select_group(names);
                                }
                            }
                        });
                    });
            });
        if v.any_custom() && ui.add(ui::secondary("Reset all")).clicked() {
            v.reset_colors();
        }
    }

    fn render_panel(&mut self, ui: &mut egui::Ui) {
        ui::scroll(ui, ui::PANEL_PAD, |ui| {
            self.material_card(ui);
            ui::card(ui, |ui| {
                let note = match self.photo.studio {
                    pathtrace::Studio::Light => "Light studio",
                    pathtrace::Studio::Dark => "Dark studio",
                };
                if !self.card_head(ui, "Scene", note) {
                    return;
                }
                let p = &mut self.photo;
                ui.label("Studio");
                let mut studio = p.studio;
                ui::segmented(
                    ui,
                    &mut studio,
                    &[
                        (pathtrace::Studio::Dark, "Dark"),
                        (pathtrace::Studio::Light, "Light"),
                    ],
                );
                p.studio = studio;
                ui.add_space(4.0);
                setting(ui, "Exposure", &mut p.exposure, 0.3..=3.0, 0.05, "");
            });
            ui.add_space(4.0);
            ui::card(ui, |ui| {
                let note = format!("{} × {}", self.photo.width, self.photo.height);
                let info = "More samples give a cleaner image and take more time. The render \
                            uses all CPU cores. A change of the view or of a setting stops it.";
                if !self.card_head_info(ui, "Quality", &note, info) {
                    return;
                }
                let p = &mut self.photo;
                setting(ui, "Samples", &mut p.samples, 16..=2048, 16.0, "");
                ui.add_space(4.0);
                ui.label("Resolution");
                let current = RESOLUTIONS
                    .iter()
                    .find(|r| r.1 == p.width && r.2 == p.height)
                    .map_or("Custom".to_string(), |r| r.0.to_string());
                egui::ComboBox::from_id_salt("resolution")
                    .selected_text(current)
                    .width(ui.available_width())
                    .truncate()
                    .show_ui(ui, |ui| {
                        for (name, w, h) in RESOLUTIONS {
                            let sel = p.width == w && p.height == h;
                            if ui
                                .selectable_label(sel, format!("{name}   {w} × {h}"))
                                .clicked()
                            {
                                p.width = w;
                                p.height = h;
                            }
                        }
                    });
                ui.horizontal(|ui| {
                    // Less space, so that the row fits the default panel width.
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(
                        egui::DragValue::new(&mut p.width)
                            .range(64..=8192)
                            .speed(8)
                            .suffix(" px"),
                    );
                    ui.label(ui::dim("×"));
                    ui.add(
                        egui::DragValue::new(&mut p.height)
                            .range(64..=8192)
                            .speed(8)
                            .suffix(" px"),
                    );
                    if ui
                        .add(ui::secondary("Swap"))
                        .on_hover_text("Landscape or portrait")
                        .clicked()
                    {
                        std::mem::swap(&mut p.width, &mut p.height);
                    }
                });
                let mp = (p.width * p.height) as f32 / 1e6;
                ui.label(ui::dim(format!("{mp:.1} megapixels")));
            });
        });
    }

    /// The bar at the bottom left of the 3D view `rect`: Parallel (the
    /// parallel projection), Wire and Grid. Returns its rectangle. The name
    /// Iso is only for the direction of the camera (View > Iso).
    fn display_bar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) -> egui::Rect {
        let m = 16.0;
        let id = egui::Id::unique("display_bar");
        let at = rect.left_bottom() + Vec2::new(m, -m);
        let render = self.tab_view() == TabView::Photo;
        egui::Area::new(id)
            .order(egui::Order::Middle)
            .pivot(egui::Align2::LEFT_BOTTOM)
            .fixed_pos(at)
            .constrain_to(rect)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui::glass_group(ui, |ui| {
                        // The Render tab always uses perspective, as the photo.
                        let parallel = ui
                            .add_enabled(!render, ui::ghost("Parallel", self.ortho && !render))
                            .on_hover_text(
                                "On: parallel projection. Lines that are parallel stay parallel, \
                                 and a part has the same size at each distance.\nOff: perspective.",
                            )
                            .on_disabled_hover_text("The Render tab uses perspective");
                        if parallel.clicked() {
                            self.ortho = !self.ortho;
                        }
                        if ui
                            .add(ui::ghost("Wire", self.wireframe))
                            .on_hover_text("W")
                            .clicked()
                        {
                            self.wireframe = !self.wireframe;
                        }
                        if ui
                            .add(ui::ghost("Grid", self.grid))
                            .on_hover_text("The cells are 10 mm. Each fifth line is brighter: 50 mm")
                            .clicked()
                        {
                            self.grid = !self.grid;
                        }
                        // The size of a cell, so that the grid is a scale.
                        if self.grid && !render {
                            ui.label(ui::dim("10 mm").size(12.0))
                                .on_hover_text("The size of one cell of the grid");
                        }
                    });
                    // The measure tool works on the parts of the Model tab.
                    if self.can_measure() {
                        ui::glass_group(ui, |ui| {
                            if ui
                                .add(ui::ghost("Measure", self.measure.on))
                                .on_hover_text(
                                    "Measure the distance between two points: click two points \
                                     of the model. A click near a corner takes the corner (M)",
                                )
                                .clicked()
                            {
                                self.measure.toggle();
                            }
                        });
                    }
                });
            })
            .response
            .rect
    }

    fn viewport(&mut self, ui: &mut egui::Ui) {
        let rect = ui.available_rect_before_wrap();
        self.view_rect = rect;
        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
        self.cam.ortho = self.ortho && self.tab_view() != TabView::Photo;
        // A new size of the window or of a side panel keeps the model at
        // the same size relative to the view.
        self.cam.set_aspect(rect.width() / rect.height().max(1.0));
        // When Explode goes on and moves parts out of the view, the view
        // fits the parts again.
        let explode = self.view3d.explode;
        if explode
            && !self.explode_seen
            && let Some(b) = self.view_bounds()
            && !self.cam.sees(&b, self.cam.aspect)
        {
            self.fit_view();
        }
        self.explode_seen = explode;
        // In the Render tab, the center of the view and the fit use the
        // frame of the photo.
        let photo = self.tab_view() == TabView::Photo;
        let size = (self.photo.width, self.photo.height);
        if photo {
            self.cam.clear = frame_clear(rect, size);
            if !self.photo_seen {
                self.enter_photo();
            } else if size != self.photo_size_seen {
                // A frame with another shape shows the full model again.
                let (w, h) = self.photo_size_seen;
                if size.0 * h != size.1 * w {
                    self.fit_view();
                } else {
                    self.fit_if_cut();
                }
            }
        }
        self.photo_seen = photo;
        self.photo_size_seen = size;

        // Camera input.
        if resp.dragged() || (resp.hovered() && ui.input(|i| i.smooth_scroll_delta.y != 0.0)) {
            self.no_fit_all();
        }
        // After a turn or a move of the camera, another point is below the
        // pointer.
        if resp.dragged() {
            self.zoom_at = None;
        }
        if resp.dragged_by(egui::PointerButton::Primary) && !ui.input(|i| i.modifiers.shift) {
            let d = resp.drag_delta();
            self.cam.orbit(-d.x * 0.008, d.y * 0.008);
        } else if resp.dragged_by(egui::PointerButton::Secondary)
            || resp.dragged_by(egui::PointerButton::Middle)
            || (resp.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.shift))
        {
            self.cam.pan(resp.drag_delta(), rect.height());
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                // The wheel zooms to the point below the pointer.
                let k = (-scroll * 0.0015).exp();
                match resp.hover_pos() {
                    Some(pos) => {
                        // The search for the point runs one time for each
                        // place of the pointer: the point stays there
                        // while the wheel turns.
                        let p = match self.zoom_at {
                            Some((at, p)) if at.distance(pos) < 3.0 => p,
                            _ => self.point_under(rect, pos),
                        };
                        self.zoom_at = Some((pos, p));
                        self.cam.zoom_to(p, k);
                    }
                    None => self.cam.dist = (self.cam.dist * k).clamp(0.5, 20_000.0),
                }
            }
        }
        // The Optimize tab shows the plate on the bed.
        let optimize = self.tab_view() == TabView::Plate;
        if optimize {
            self.plate_click(&resp, rect);
            self.ensure_plate();
            // The Section bar cuts the parts on the plate.
            let plate = self.plate_mesh().0.and_then(|a| a.bounds(&[]));
            (self.view3d.section).set_bounds(section::Space::Plate, plate);
        }
        // With the measure tool on, a click sets a point and does not
        // select a part.
        if !self.measure_input(&resp, rect) {
            self.select_input(&resp, rect);
        }
        if resp.double_clicked() && !self.measure.on {
            self.fit();
        }
        self.update_selection();

        let sliced = (self.sliced.clone()).filter(|_| self.sliced_for == self.plate_key());
        let layer_max = sliced.as_ref().map(|s| s.layers.len()).unwrap_or(0);
        let slicing = optimize && self.opt.view == optimize_tab::PlateView::Layers && layer_max > 0;
        if self.renderer.is_some() {
            let [top, bottom] = ui::c().view;
            let rgb = |c: Color32| [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
            let view = View {
                mvp: self.cam.matrix(rect.width() / rect.height().max(1.0)),
                eye: self.cam.eye(),
                show_mesh: !slicing || self.ghost,
                mesh_alpha: if slicing { 0.12 } else { 1.0 },
                parts: if optimize {
                    self.plate_styles()
                } else {
                    self.part_styles()
                },
                wireframe: self.wireframe,
                grid: self.grid,
                layer: slicing.then_some(self.layer),
                section: self.section_view(),
                background: render::Background::Gradient(rgb(top), rgb(bottom)),
                shadow: self.shadow,
                line_scale: ui.ctx().pixels_per_point(),
                scene: self.tab_view() == TabView::Model,
            };
            let (assembly, assembly_rev) = if optimize {
                self.plate_mesh()
            } else {
                (self.assembly.clone(), self.assembly_rev)
            };
            let slice_rev = self.slice_rev;
            let bounds = if self.tab_view() == TabView::Model {
                self.grid_bounds()
            } else {
                self.view_bounds()
            };
            let (scene, scene_rev) = (self.scene.draw.clone(), self.scene.rev);
            let bed = optimize.then_some(self.opt.state.area);
            let dark = ui::is_dark();
            let Some(s) = &mut self.renderer else { return };
            let r = &mut s.view;
            r.set_mesh(assembly.as_deref(), assembly_rev);
            r.set_scene(&scene, scene_rev);
            r.set_overlay(slice_rev, || sliced.as_deref().map(slicer::overlay));
            if let Some(a) = bed {
                r.set_bed(a.w, a.d, dark);
            } else {
                let b = bounds.unwrap_or(Bounds {
                    min: Vec3::splat(-50.0),
                    max: Vec3::splat(50.0),
                });
                r.set_grid(b.min, b.max, dark);
            }
            s.show(ui.painter(), rect, &view);
        } else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "GPU renderer not available",
                egui::FontId::proportional(16.0),
                ui::c().danger,
            );
        }

        if self.tab_view() == TabView::Model {
            self.paint_overlays(ui, rect);
        }
        if self.tab_view() == TabView::Photo {
            self.photo_view(ui, rect);
        } else {
            // The Render tab starts no render by itself: the user clicks Render.
            self.photo_on = false;
            self.photo_want = None;
            self.photo_job = None;
            self.photo_key = None;
        }

        let m = 16.0;
        // The view cube, the views and the Section menu at the top right,
        // the display at the bottom left.
        let corner = self.view_corner(ui, rect);
        let section = self.section_menu(ui, rect, corner);
        let left = self.display_bar(ui, rect);
        // The next frame keeps a fitted model clear of these controls. In
        // the Render tab, the clear area is the frame of the photo.
        self.cam.clear = if photo {
            frame_clear(rect, size)
        } else {
            clear_area(rect, self.view_block, left)
        };
        if optimize && self.mesh.is_some() {
            self.plate_status(ui, rect);
        }

        // Layer slider, right edge, below the controls at the top right and
        // the open Section menu, with the number above the slider.
        if slicing {
            let top = section.map_or(corner.bottom(), |s| s.bottom()) + 46.0;
            let bottom = (rect.bottom() - m - 14.0).max(top + 60.0);
            let strip = egui::Rect::from_min_max(
                egui::pos2(rect.right() - m - 36.0, top),
                egui::pos2(rect.right() - m, bottom),
            );
            ui.painter()
                .rect_filled(strip.expand2(Vec2::new(0.0, 14.0)), 18.0, ui::glass());
            self.layer = ui::vertical_slider(ui, strip, self.layer, layer_max);
            ui::pill(
                ui.painter(),
                egui::pos2(strip.center().x, strip.top() - 22.0),
                egui::Align2::CENTER_BOTTOM,
                &format!("{}", self.layer + 1),
                egui::FontId::proportional(14.0),
                Color32::BLACK,
                ui::ACCENT,
            );
        }

        let painter = ui.painter_at(rect);
        let font = egui::FontId::proportional(13.5);

        // Empty view: say why. A model that needs a plugin says so and has
        // Include here: the text of OpenSCAD does not name the plugin.
        if self.mesh.is_none() && self.job.is_none() {
            let needs = self.needed_plugin().filter(|_| self.error.is_some());
            let msg = match (&self.file, &self.error) {
                _ if needs.is_some() => None,
                (None, _) => None,
                (Some(_), Some(e)) => Some(e.clone()),
                _ => None,
            };
            if needs.is_some() {
                self.view_plugin_notice(ui.ctx(), rect);
            }
            if let Some(msg) = msg {
                // With other objects in the view, the notice is at a
                // corner: it tells about one object only.
                let others = self.show_all && !self.scene.draw.is_empty();
                self.view_error(ui.ctx(), rect, &msg, others);
            }
        }

        // The points and the distance of the measure tool.
        self.measure_paint(ui, rect);

        // The message, centred above the bars at the bottom.
        let at = egui::pos2(rect.center().x, left.top() - 8.0);
        if self.export_rx.is_some() {
            ui::pill(
                &painter,
                at,
                egui::Align2::CENTER_BOTTOM,
                "Exporting…",
                font,
                ui::c().text,
                ui::glass(),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else if let Some(m) = self.shown_message() {
            if m.failure || m.stays || m.undo || m.folder.is_some() {
                // A message with a button, or in the danger color.
                self.message_box(ui.ctx(), at, &m);
            } else {
                ui::pill(
                    &painter,
                    at,
                    egui::Align2::CENTER_BOTTOM,
                    &m.text,
                    font,
                    ui::c().text,
                    ui::glass(),
                );
            }
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        self.part_menu(ui.ctx(), rect);
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        // A file that the user drops on the window (`drop_file.rs`).
        self.take_drop(ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F11)) {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
        // The tour uses the arrow keys, and the app waits behind it.
        if self.tour.is_some() || self.consent.is_some() || self.no_manifold.is_some() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            self.pick_file();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::W)) {
            self.close_to_start();
        }
        let save_as = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        if ctx.input_mut(|i| i.consume_key(save_as, egui::Key::S)) {
            self.save_project_as();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save_project();
        }
        // Ctrl+Shift+N first: the match of a key ignores a Shift that is
        // not in the modifiers.
        if ctx.input_mut(|i| i.consume_key(save_as, egui::Key::N)) {
            self.new_project();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.new_model();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.open_settings();
        }
        for (key, menu) in [
            (egui::Key::F, Menu::File),
            (egui::Key::E, Menu::Edit),
            (egui::Key::M, Menu::Model),
            (egui::Key::V, Menu::View),
            (egui::Key::P, Menu::Plugins),
            (egui::Key::H, Menu::Help),
        ] {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key)) {
                self.menu = if self.menu == Some(menu) {
                    None
                } else {
                    Some(menu)
                };
            }
        }
        if std::mem::take(&mut self.undo_wanted) {
            self.undo_from_message();
        }
        // The keys of the 3D view and of the tabs do nothing while the
        // Settings view fills the window.
        if self.cfg_edit.is_some() {
            return;
        }
        // A text field has its own undo.
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        // Ctrl+Shift+Z first: the match of a key ignores a Shift that is
        // not in the modifiers.
        let redo = ctx.input_mut(|i| {
            i.consume_key(save_as, egui::Key::Z)
                || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
        });
        if redo {
            self.redo();
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            self.undo();
        }
        self.select_escape(ctx);
        let (f5, f, w, up, down, pgup, pgdn) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::F5),
                i.key_pressed(egui::Key::F),
                i.key_pressed(egui::Key::W),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::PageUp),
                i.key_pressed(egui::Key::PageDown),
            )
        });
        if ctx.input(|i| i.key_pressed(egui::Key::E)) {
            self.toggle_explode();
        }
        let plain = |key| {
            ctx.input(|i| {
                let m = i.modifiers;
                i.key_pressed(key) && !m.command && !m.ctrl && !m.alt
            })
        };
        if plain(egui::Key::M) && self.can_measure() {
            self.measure.toggle();
        }
        // The keys 1 to 4 open the tabs of the left panel.
        for (n, key) in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4]
            .into_iter()
            .enumerate()
        {
            if plain(key) {
                self.open_left_tab(ctx, n);
            }
        }
        // O and R open their tab, and the same key goes back to the Model
        // tab. Ctrl+O (open a file) is used above.
        for e in self.tabs() {
            let Some(key) = e.key else { continue };
            let pressed = ctx.input(|i| {
                let m = i.modifiers;
                i.key_pressed(key) && !m.command && !m.ctrl && !m.alt
            });
            if pressed {
                let back = self.shown_tab() == Some(e.id.as_str());
                self.open_tab(if back { tabs::MODEL } else { &e.id });
            }
        }
        if f5 {
            self.start_render();
        }
        if f {
            self.fit();
        }
        if w {
            self.wireframe = !self.wireframe;
        }
        if self.tab_view() == TabView::Plate {
            let max = self
                .sliced
                .as_ref()
                .map(|s| s.layers.len())
                .unwrap_or(1)
                .saturating_sub(1);
            if up {
                self.layer = (self.layer + 1).min(max);
            }
            if down {
                self.layer = self.layer.saturating_sub(1);
            }
            if pgup {
                self.layer = (self.layer + 10).min(max);
            }
            if pgdn {
                self.layer = self.layer.saturating_sub(10);
            }
        }
    }
}

impl App {
    /// The pages of the Settings view: the page, its name, and the color of
    /// a state dot.
    fn settings_pages(
        &self,
        probe: &Option<openscad::Probe>,
    ) -> Vec<(SettingsPage, &'static str, Option<Color32>)> {
        let missing = probe.as_ref().is_some_and(|p| !p.manifold);
        let running = self.server.is_some();
        let mut pages = vec![
            (SettingsPage::Appearance, "Appearance", None),
            (SettingsPage::Sets, "Parameter sets", None),
            (
                SettingsPage::OpenScad,
                "OpenSCAD",
                missing.then_some(ui::c().danger),
            ),
            (SettingsPage::Printer, "Printer", None),
            (SettingsPage::Mcp, "MCP server", running.then_some(ui::GOOD)),
            (SettingsPage::Updates, "Updates", None),
            (SettingsPage::Plugins, "Plugins", None),
        ];
        if crate::telemetry::available() {
            pages.push((SettingsPage::Privacy, "Privacy", None));
        }
        pages
    }

    /// The Settings view. It fills the window below the menu bar: the tab
    /// strip at the left edge with the gear at its bottom, the sections in
    /// the panel at the left, and the page of the open section in the rest
    /// of the window. The gear of the strip, File > Settings and Ctrl+,
    /// open it. The gear again, another tab of the strip, Close and Esc
    /// leave it. The changes of the app settings wait for Save.
    fn settings_view(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let Some(mut edit) = self.cfg_edit.take() else {
            return;
        };
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut save = false;
        let dirty = edit != self.cfg || self.privacy.dirty() || !self.plugin_edit.is_empty();
        let running = self.server.is_some();
        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        let probe = settings_probe(ctx, &edit);
        let pages = self.settings_pages(&probe);
        let mut page = self.settings_page;
        const PAD: i8 = ui::PANEL_PAD;

        // The tab strip, as in the window of a project. Its gear is on.
        let size = ctx.content_rect().size();
        let tabs = self.tabs().len().max(4) + 1;
        self.strip_names = self.cfg.tab_names
            && ui::strip_names_fit(size, SETTINGS_NAV, VIEW_MIN, 34.0 + 28.0, tabs);
        self.settings_shown = true;
        let strip = egui::Panel::left("left_strip")
            .resizable(false)
            .exact_size(ui::strip_width(self.strip_names))
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
            )
            .show_separator_line(false)
            .show(root, |ui| self.left_strip(ui))
            .response
            .rect;
        self.settings_shown = false;
        ctx.layer_painter(egui::LayerId::background())
            .vline(strip.right() - 0.5, strip.y_range(), line);
        // A tab of the strip, or the gear again, leaves the view.
        close |= std::mem::take(&mut self.settings_leave);

        // The sections, in the place of the panel at the left.
        let nav = egui::Panel::left("settings_nav")
            .resizable(false)
            .exact_size(SETTINGS_NAV)
            .frame(egui::Frame::NONE.fill(ui::c().panel).inner_margin(egui::Margin {
                left: PAD,
                right: PAD,
                top: PAD,
                bottom: PAD,
            }))
            .show_separator_line(false)
            .show(root, |ui| {
                ui::panel_header(ui, "Settings", None);
                ui.spacing_mut().item_spacing.y = 2.0;
                for &(value, label, dot) in &pages {
                    if ui::nav_item(ui, label, page == value, dot).clicked() {
                        page = value;
                    }
                }
            })
            .response
            .rect;
        ctx.layer_painter(egui::LayerId::background())
            .vline(nav.right() - 0.5, nav.y_range(), line);

        // The page, in the rest of the window. The bar at its bottom has
        // Save and Close.
        let title = pages.iter().find(|p| p.0 == page).map_or("", |p| p.1);
        let rtl = egui::Layout::right_to_left(egui::Align::Center);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ui::c().panel))
            .show(root, |ui| {
                let bar = egui::Panel::bottom("settings_bar")
                    .frame(
                        egui::Frame::NONE
                            .fill(ui::c().card)
                            .inner_margin(egui::Margin::symmetric(PAD, 12)),
                    )
                    .show_separator_line(false)
                    .show(ui, |ui| {
                        // The buttons end at the right edge of the pages.
                        let row = Vec2::new(ui.available_width().min(SETTINGS_PAGE), 34.0);
                        ui.allocate_ui_with_layout(row, rtl, |ui| {
                            ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                            save = ui
                                .add_enabled(dirty, ui::primary("Save"))
                                .on_disabled_hover_text("No changes")
                                .clicked();
                            let leave = if dirty { "Cancel" } else { "Close" };
                            close |= ui
                                .add(ui::secondary(leave))
                                .on_hover_text("Leave the settings (Esc)")
                                .clicked();
                            if dirty {
                                ui.with_layout(ltr, |ui| {
                                    ui.label(ui::dim("Unsaved changes").size(12.5))
                                });
                            }
                        });
                    })
                    .response
                    .rect;
                ui.painter().hline(bar.x_range(), bar.top(), line);
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: PAD,
                        bottom: 0,
                    }))
                    .show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin::symmetric(PAD, 0))
                            .show(ui, |ui| {
                                ui::panel_header(ui, title, None);
                            });
                        ui.spacing_mut().scroll.bar_outer_margin = ui::BAR_INSET;
                        ui::scroll(ui, PAD, |ui| {
                            // The cards have a width that is easy to read
                            // in a wide window.
                            let width = ui.available_width().min(SETTINGS_PAGE);
                            let down = egui::Layout::top_down(egui::Align::Min);
                            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), down, |ui| {
                            ui.set_width(width);
                            match page {
                                SettingsPage::Appearance => {
                                    ui::card(ui, |ui| {
                                        theme_row(ui, &mut edit);
                                        text_size_row(ui, &mut edit);
                                    });
                                }
                                SettingsPage::Sets => {
                                    ui::card(ui, |ui| sets_settings(ui, &mut edit));
                                    ui.add_space(8.0);
                                    ui::card(ui, |ui| project_settings(ui, &mut edit));
                                }
                                SettingsPage::OpenScad => {
                                    ui::card(ui, |ui| openscad_settings(ui, &mut edit, &probe));
                                    ui.add_space(8.0);
                                    ui::card(ui, |ui| editor_settings(ui, &mut edit));
                                }
                                SettingsPage::Printer => {
                                    ui::card(ui, |ui| printer_settings(ui, &mut edit));
                                }
                                SettingsPage::Mcp => {
                                    ui::card(ui, |ui| mcp_settings(ui, &mut edit, running));
                                }
                                SettingsPage::Updates => {
                                    ui::card(ui, |ui| update_settings(ui, &mut edit));
                                }
                                SettingsPage::Plugins => self.plugin_settings_pages(ui),
                                SettingsPage::Privacy => {
                                    ui::card(ui, |ui| privacy_settings(ui, &mut self.privacy));
                                }
                            }
                            });
                        });
                    });
            });
        self.settings_page = page;
        if save {
            if let Err(e) = edit.save() {
                self.toast = Some((format!("Cannot save settings: {e}"), Instant::now()));
            }
            let rerender = (&edit.binary, &edit.args) != (&self.cfg.binary, &self.cfg.args);
            self.cfg = edit;
            if self.privacy.dirty() {
                let p = &self.privacy;
                if let Err(e) = telemetry::set_consent(p.analytics, p.errors, Source::Settings) {
                    self.toast = Some((format!("Cannot save your choice: {e}"), Instant::now()));
                }
            }
            self.save_plugin_settings();
            self.sync_server(ctx);
            if rerender {
                self.check_openscad();
                self.start_render();
            }
            // The view stays open with the saved values.
            self.cfg_edit = Some(self.cfg.clone());
            self.privacy = PrivacyEdit::current();
        } else if !close {
            self.cfg_edit = Some(edit);
        }
    }
}

/// Id of the OpenSCAD binary field.
fn binary_id() -> egui::Id {
    egui::Id::unique("settings-binary")
}

/// Checks the OpenSCAD binary, except while its name is being typed.
fn settings_probe(ctx: &egui::Context, edit: &AppSettings) -> Option<openscad::Probe> {
    // A half typed name must not run as a program.
    let typing = ctx.memory(|m| m.has_focus(binary_id()));
    (!typing).then(|| openscad::probe(&edit.binary()))
}

/// The Appearance page of the Settings window.
fn theme_row(ui: &mut egui::Ui, edit: &mut AppSettings) {
    let row = Vec2::new(ui.available_width(), 36.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        let mut theme: &str = match edit.theme.as_str() {
            "dark" => "dark",
            "light" => "light",
            _ => "system",
        };
        // Right to left: the last item comes first on screen.
        let options = [("light", "Light"), ("dark", "Dark"), ("system", "System")];
        ui::segmented(ui, &mut theme, &options);
        edit.theme = theme.to_string();
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| ui.label("Theme"));
    });
}

/// The Text size row of the Appearance page: three sizes of the text and
/// of the controls. The window shows the size at once, before the save.
fn text_size_row(ui: &mut egui::Ui, edit: &mut AppSettings) {
    use cgeocad_store::config::TextSize;
    let row = Vec2::new(ui.available_width(), 36.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        let mut size = edit.text_size;
        // Right to left: the last item comes first on screen.
        let options = [TextSize::Large, TextSize::Normal, TextSize::Small].map(|s| (s, s.label()));
        ui::segmented(ui, &mut size, &options);
        edit.text_size = size;
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| ui.label("Text size"));
    });
    ui.label(ui::dim(
        "The size of the text and of the controls. Large is 20 % larger than Normal, \
         Small is 10 % smaller.",
    ));
}

/// The Parameter sets page of the Settings window.
/// The settings of the projects: the question at the close.
fn project_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Projects");
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Ask at close",
        "Asks at the close of a project with changes that are not in its file: save, keep \
         for later or discard. Off: CgeoCAD keeps the changes and offers them at the next open.",
        &mut edit.close_ask,
    );
}

fn sets_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Parameter sets");
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Auto save",
        "Saves the values to the selected set when you change them. With Model defaults \
         selected, nothing is saved.",
        &mut edit.autosave_sets,
    );
    ui.add_space(8.0);
    ui.label(ui::dim(
        "When you open a model, CgeoCAD loads the set that you used last, else the first set. \
         The sets are in the data of the model in its project file.",
    ));
}

/// The Printer page of the Settings window: the default print area.
fn printer_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Print area");
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(ui::dim(
            "The default print area of the printer, for a model that you open for the first \
             time. Select a printer, or type the width, depth and height.",
        ))
        .wrap(),
    );
    ui.add_space(6.0);
    crate::printer::area_editor(ui, &mut edit.bed, &mut edit.bed_preset);
}

/// The MCP server page of the Settings window.
fn mcp_settings(ui: &mut egui::Ui, edit: &mut AppSettings, running: bool) {
    let (ok, text) = match (edit.mcp, running) {
        (true, true) => (true, "Running"),
        (false, false) => (false, "Off"),
        (true, false) => (false, "Starts when you save"),
        (false, true) => (true, "Stops when you save"),
    };
    let color = if ok { ui::GOOD } else { ui::c().dim };
    card_header(ui, "MCP server", color, text);
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Allow MCP clients",
        "Clients on this computer, such as Claude Desktop, can control this window.",
        &mut edit.mcp,
    );
}

/// The Updates page of the Settings window.
fn update_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Updates");
    ui.add_space(4.0);
    toggle_row(
        ui,
        "Check for new versions",
        "Asks GitHub for the list of releases when the window opens and each hour after that. \
         GitHub sees your IP address and the app version. CgeoCAD does not install anything.",
        &mut edit.update_check,
    );
}

/// The Privacy page of the Settings window.
fn privacy_settings(ui: &mut egui::Ui, p: &mut PrivacyEdit) {
    toggle_row(ui, "Usage analytics", ANALYTICS_NOTE, &mut p.analytics);
    ui.add_space(8.0);
    toggle_row(ui, "Error reports", ERRORS_NOTE, &mut p.errors);
    ui.add_space(8.0);
    ui.label(ui::dim(VENDOR_NOTE).size(12.5));
    ui.add_space(6.0);
    install_id_row(ui, p);
    ui.add_space(6.0);
    ui.hyperlink_to("Privacy Notice", telemetry::PRIVACY_URL);
}

/// The text editor of Model > Edit source, on the OpenSCAD page of the
/// Settings window.
fn editor_settings(ui: &mut egui::Ui, edit: &mut AppSettings) {
    ui::section(ui, "Text editor");
    ui.add_space(4.0);
    ui.label(ui::dim("Command"));
    ui.add(
        egui::TextEdit::singleline(&mut edit.editor)
            .hint_text(ui::dim("Automatic: the text editor of the system"))
            .desired_width(f32::INFINITY)
            .margin(Vec2::new(10.0, 6.0)),
    );
    ui.label(ui::dim(
        "Model > Edit source opens the .scad file with this command. The file is its last word.",
    ));
}

/// The OpenSCAD page of the Settings window.
/// One step of a way to get OpenSCAD: its number and text, and the line to
/// copy when it has one.
fn install_step(ui: &mut egui::Ui, number: usize, step: &str, line: Option<&str>) {
    ui.add(egui::Label::new(format!("{number}. {step}")).wrap());
    let Some(line) = line else { return };
    ui.horizontal(|ui| {
        ui.add_space(16.0);
        let text = RichText::new(line).monospace().size(12.0).color(ui::c().dim);
        ui.add(egui::Label::new(text).wrap());
        if ui
            .add(ui::secondary("Copy"))
            .on_hover_text("Copy this line")
            .clicked()
        {
            ui.ctx().copy_text(line.to_string());
        }
    });
}

fn openscad_settings(ui: &mut egui::Ui, edit: &mut AppSettings, probe: &Option<openscad::Probe>) {
    match probe {
        None => card_header(
            ui,
            "OpenSCAD",
            ui::c().dim,
            "Checks when you leave the field",
        ),
        Some(p) if p.version == "not found" => {
            card_header(ui, "OpenSCAD", ui::c().danger, "Not found. Set the binary.");
        }
        Some(p) => {
            let version = p.version.trim_start_matches("OpenSCAD version ");
            let short: String = version.chars().take(32).collect();
            let color = if p.manifold { ui::GOOD } else { ui::c().danger };
            card_header(ui, "OpenSCAD", color, &short);
        }
    }
    ui.add_space(4.0);
    ui.label(ui::dim("Binary"));
    let row = Vec2::new(ui.available_width(), 30.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        if ui.add(ui::secondary("Browse")).clicked()
            && let Some(p) = rfd::FileDialog::new().pick_file()
        {
            edit.binary = p.display().to_string();
        }
        ui.add(
            egui::TextEdit::singleline(&mut edit.binary)
                .id(binary_id())
                .hint_text(ui::dim("Automatic"))
                .desired_width(f32::INFINITY)
                .margin(Vec2::new(10.0, 6.0)),
        );
    });
    ui.label(ui::dim("Extra arguments"));
    ui.add(
        egui::TextEdit::singleline(&mut edit.args)
            .hint_text(ui::dim("For example --enable=lazy-union"))
            .desired_width(f32::INFINITY)
            .margin(Vec2::new(10.0, 6.0)),
    );
    ui.add_space(4.0);
    if probe.as_ref().is_some_and(|p| !p.manifold) {
        ui.label(
            RichText::new(
                "This binary has no Manifold backend. CgeoCAD needs an OpenSCAD development \
                 snapshot.",
            )
            .size(12.5)
            .color(ui::c().danger),
        );
        ui.hyperlink_to(
            RichText::new("Development snapshots").size(12.5),
            openscad::SNAPSHOTS_URL,
        );
    } else {
        ui.label(ui::dim(
            "CgeoCAD builds with the Manifold backend. It adds --backend=manifold.",
        ));
    }
    if openscad::cgal_arg(&edit.args) {
        ui.label(
            RichText::new(
                "--backend=cgal turns off Manifold. Builds are much slower, and CgeoCAD needs \
                 Manifold.",
            )
            .size(12.5)
            .color(ui::c().warning),
        );
    }
    if std::env::var_os("OPENSCAD").is_some() || std::env::var_os("OPENSCAD_ARGS").is_some() {
        ui.label(ui::dim(
            "$OPENSCAD or $OPENSCAD_ARGS override these values.",
        ));
    }
}

const ANALYTICS_NOTE: &str = "Send feature events, such as app started, with a random install \
    ID. This shows us which features people use.";
const ERRORS_NOTE: &str = "Send a crash report when the app fails. A report holds the error \
    type, the code location, the app version and your operating system. It holds no install ID \
    and no error message.";
const VENDOR_NOTE: &str = "PostHog receives this data for us. It sees your IP address and does \
    not store it.";
const UPDATE_NOTE: &str = "The Privacy Notice changed, so CgeoCAD asks you again. CgeoCAD now asks \
    GitHub for new versions. GitHub sees your IP address and the app version. You can turn this \
    off in File > Settings > Updates. Version 0.3.2 also changed the error report. CgeoCAD sends no \
    analytics and no error reports until you save your choice.";

/// The ID that a deletion request needs, with Copy and Reset.
fn install_id_row(ui: &mut egui::Ui, p: &mut PrivacyEdit) {
    ui.label("Install ID");
    let Some(id) = p.id.clone() else {
        ui.label(ui::dim(
            "None yet. CgeoCAD makes one when it sends the first event.",
        ));
        return;
    };
    ui.label(RichText::new(&id).monospace().size(12.0));
    ui.label(ui::dim(
        "A request to delete your analytics data needs this ID.",
    ));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if p.confirm_reset {
            if ui.add(ui::secondary("Keep ID")).clicked() {
                p.confirm_reset = false;
            }
            if ui.add(ui::secondary("Reset ID")).clicked() {
                telemetry::reset_install_id();
                p.id = None;
                p.confirm_reset = false;
            }
        } else {
            if ui.add(ui::secondary("Copy")).clicked() {
                ui.ctx().copy_text(id.clone());
            }
            if ui.add(ui::secondary("Reset")).clicked() {
                p.confirm_reset = true;
            }
        }
    });
    if p.confirm_reset {
        ui.label(ui::dim(
            "Copy the ID first. Without the old ID, we cannot find and delete your old data.",
        ));
    }
}

/// Title and note on the left, switch on the right.
fn toggle_row(ui: &mut egui::Ui, title: &str, note: &str, on: &mut bool) {
    let row = Vec2::new(ui.available_width(), 38.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        ui::toggle(ui, on);
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(title);
            ui.add(egui::Label::new(ui::dim(note).size(12.5)).wrap());
        });
    });
}

/// Section title on the left, a colored dot and a short state on the right.
fn card_header(ui: &mut egui::Ui, title: &str, color: Color32, state: &str) {
    let row = Vec2::new(ui.available_width(), 18.0);
    let rtl = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, rtl, |ui| {
        ui.label(ui::dim(state).size(12.5));
        let (r, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), egui::Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, color);
        let ltr = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(ltr, |ui| ui::section(ui, title));
    });
}

impl eframe::App for App {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        // The Settings window previews its theme before it is saved.
        let theme = self
            .cfg_edit
            .as_ref()
            .map_or(self.cfg.theme.as_str(), |e| e.theme.as_str());
        let dark = match theme {
            "dark" => true,
            "light" => false,
            _ => ctx.system_theme().is_none_or(|t| t == egui::Theme::Dark),
        };
        if dark != ui::is_dark() || !self.themed {
            ui::apply(ctx, dark);
            self.themed = true;
        }
        // The size of the text and of the controls. The Settings window
        // shows its size before it is saved, as its theme.
        let size = (self.cfg_edit.as_ref()).map_or(self.cfg.text_size, |e| e.text_size);
        if self.text_size != Some(size) {
            ctx.set_zoom_factor(size.scale());
            self.text_size = Some(size);
        }
        self.poll(ctx);
        // A close of the window with changes in the project asks first.
        if ctx.input(|i| i.viewport().close_requested()) && !self.window_can_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.send_thumbs(ctx);
        self.refresh_kinds();
        self.update.poll(ctx, self.cfg.update_check);
        self.shortcuts(ctx);
        let title = match self.project_name() {
            Some(n) if self.can_discard() => format!("CgeoCAD · {n} *"),
            Some(n) => format!("CgeoCAD · {n}"),
            None => "CgeoCAD".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        // The outer size: 32 points and the stroke above and below.
        egui::Panel::top("top")
            .exact_size(34.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui::dark().bg)
                    .inner_margin(egui::Margin::symmetric(10, 0))
                    .stroke(egui::Stroke::new(1.0_f32, ui::dark().line)),
            )
            .show(root, |ui| ui::dark_scope(ui, |ui| self.menu_bar(ui)));
        self.work_notice(ctx);
        self.discard_window(ctx);
        self.close_window(ctx);
        self.new_model_window(ctx);
        self.drop_window(ctx);
        self.new_set_dialog(ctx);
        self.delete_set_dialog(ctx);
        self.about_window(ctx);
        if self.consent.is_some() {
            self.consent_window(ctx);
        } else if self.no_manifold.is_some() {
            self.openscad_notice(ctx);
        } else if self.copy_notice.is_some() {
            self.copy_notice_window(ctx);
        } else {
            self.tour_window(ctx);
        }
        self.fix_info_window(ctx);
        self.changes_window(ctx);
        self.part_colors_window(ctx);
        self.part_color_window(ctx);
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(14, 0))
                    .stroke(line),
            )
            .show(root, |ui| self.status_bar(ui));
        // The side panels have a border only on the side of the 3D view.
        let side = egui::Frame::NONE
            .fill(ui::c().panel)
            .inner_margin(egui::Margin::same(18));
        let edge = |ctx: &egui::Context, x: f32, rect: egui::Rect| {
            ctx.layer_painter(egui::LayerId::background())
                .vline(x, rect.y_range(), line);
        };
        // The Settings view fills the window, with or without a project.
        if self.cfg_edit.is_some() {
            self.settings_view(root);
            self.menu_popup(ctx);
            self.update_notice(ctx);
            return;
        }
        // Without a project, the start page fills the window at the right
        // of the tab strip. The strip then has only the Settings tab.
        if self.project.is_none() {
            self.strip_names = self.cfg.tab_names
                && ui::strip_names_fit(ctx.content_rect().size(), 0.0, VIEW_MIN, 62.0, 5);
            let strip = egui::Panel::left("left_strip")
                .resizable(false)
                .exact_size(ui::strip_width(self.strip_names))
                .frame(
                    egui::Frame::NONE
                        .fill(ui::c().bg)
                        .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
                )
                .show_separator_line(false)
                .show(root, |ui| self.left_strip(ui))
                .response
                .rect;
            ctx.layer_painter(egui::LayerId::background())
                .vline(strip.right() - 0.5, strip.y_range(), line);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(root, |ui| self.start_page(ui));
            self.menu_popup(ctx);
            self.update_notice(ctx);
            return;
        }
        // In a narrow window, for example a window tiled to half of the
        // screen, a side panel gets at most 40 % of the width, so that the
        // 3D view keeps some room. The content of each tab of the app fits
        // in 320 points, so that a change of tab does not change the width
        // of a panel.
        let size = ctx.content_rect().size();
        let width = size.x;
        let range = |max: f32| 320.0..=max.min(width * 0.4).max(320.0);
        // The tab strips show the names of their tabs when the window has
        // the room for the names, the open panels and the 3D view. A
        // narrower window shows only the icons, before the panel at the
        // right hides.
        let (params_range, side_range) = (range(560.0), range(480.0));
        let side_tab = if self.show_log { "console" } else { self.tab.as_str() }.to_string();
        self.params_dock.tab(left_tabs::open_tab_name(ctx, self.single_model()));
        self.side_dock.tab(&side_tab);
        let (left_w, left_open) = self.params_dock.state(ctx, &params_range);
        let (right_w, right_open) = self.side_dock.state(ctx, &side_range);
        let panels = if left_open { left_w } else { 0.0 } + if right_open { right_w } else { 0.0 };
        // The menu bar and the status bar.
        let bars = 34.0 + 28.0;
        let tabs = self.tabs().len().max(4) + 1;
        self.strip_names = self.cfg.tab_names
            && ui::strip_names_fit(size, panels, VIEW_MIN, bars, tabs);
        let strip_width = ui::strip_width(self.strip_names);
        // The tab strip of the panel at the left, at the left edge of the
        // window. It has the style of the tab strip at the right edge.
        let left_strip = egui::Panel::left("left_strip")
            .resizable(false)
            .exact_size(strip_width)
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
            )
            .show_separator_line(false)
            .show(root, |ui| self.left_strip(ui))
            .response
            .rect;
        edge(ctx, left_strip.right() - 0.5, left_strip);
        // The handles at the middle of the panel edges set the width and
        // hide the panels (`dock`), not the edges.
        let area = root.available_rect_before_wrap();
        let (w, mut open) = self.params_dock.state(ctx, &params_range);
        let left_width = if open { w } else { 0.0 };
        let params = egui::Panel::left("params")
            .resizable(false)
            .exact_size(w)
            .frame(side.inner_margin(egui::Margin {
                top: ui::PANEL_PAD,
                ..egui::Margin::ZERO
            }))
            .show_collapsible(root, &mut open, |ui| {
                let room = ui.available_width();
                self.left_panel(ui);
                ui.min_rect().width() - room
            })
            .map(|r| {
                self.params_dock.fit(w, r.inner);
                r.response.rect
            });
        if let Some(r) = params {
            edge(ctx, r.right() - 0.5, r);
        }
        // The tab strip at the right edge of the window, at the right of
        // the side panel. It has the darker color of the status bar.
        let strip = egui::Panel::right("tab_strip")
            .resizable(false)
            .exact_size(strip_width)
            .frame(
                egui::Frame::NONE
                    .fill(ui::c().bg)
                    .inner_margin(egui::Margin::symmetric(ui::STRIP_PAD, 10)),
            )
            .show_separator_line(false)
            .show(root, |ui| self.side_tabs(ui))
            .response
            .rect;
        edge(ctx, strip.left() + 0.5, strip);
        // In a window that leaves the 3D view less than `VIEW_MIN` with
        // both panels, the panel at the right hides by itself. A click on
        // a tab of the strip shows it again.
        let (w, _) = self.side_dock.state(ctx, &side_range);
        let view = width - 2.0 * strip_width - left_width - w;
        self.side_dock.auto_hide(view < VIEW_MIN);
        let (w, mut open) = self.side_dock.state(ctx, &side_range);
        let side_panel = egui::Panel::right("side")
            .resizable(false)
            .exact_size(w)
            .frame(side.inner_margin(egui::Margin::ZERO))
            .show_collapsible(root, &mut open, |ui| {
                let room = ui.available_width();
                const PAD: i8 = ui::PANEL_PAD;
                // The bar at the bottom before the tab, so that the tab gets
                // the height that is left above it: Export in the Optimize
                // tab, Render and Save in the Render tab. The bar goes to the
                // edges of the panel.
                let bar = |id: &'static str| {
                    egui::Panel::bottom(id)
                        .frame(
                            egui::Frame::NONE
                                .fill(ui::c().card)
                                .inner_margin(egui::Margin::symmetric(PAD, 14)),
                        )
                        .show_separator_line(false)
                };
                // The console shows over the open tab.
                let open = (!self.show_log).then(|| self.open_entry());
                let core = open.as_ref().filter(|e| e.owner == Owner::Core);
                let shown = match core.map(|e| e.id.as_str()) {
                    Some(tabs::OPTIMIZE) => {
                        Some(bar("export").show(ui, |ui| self.export_bar(ui)).response)
                    }
                    Some(tabs::RENDER) => {
                        Some(bar("render").show(ui, |ui| self.render_bar(ui)).response)
                    }
                    _ => None,
                };
                if let Some(r) = &shown {
                    ui.painter().hline(r.rect.x_range(), r.rect.top(), line);
                }
                egui::CentralPanel::default()
                    // No side margin: the tabs put it inside their scroll
                    // area, so the scroll bar is at the edge of the panel.
                    .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                        left: 0,
                        right: 0,
                        top: PAD,
                        bottom: 0,
                    }))
                    .show(ui, |ui| {
                        // The header with the name of the tab, then the tab.
                        let (key, title) = match &open {
                            None => ("right/console".to_string(), "OpenSCAD console".to_string()),
                            Some(e) => (format!("right/{}", e.id), e.label.clone()),
                        };
                        self.fold_panel(ui, &key, &title, |me, ui| match &open {
                            None => me.console_panel(ui),
                            Some(e) => match &e.owner {
                                Owner::Plugin(p) => me.plugin_tab_panel(ui, p, &e.tab),
                                Owner::Core => match e.id.as_str() {
                                    tabs::OPTIMIZE => me.optimize_panel(ui),
                                    tabs::RENDER => me.render_panel(ui),
                                    _ => me.model_panel(ui),
                                },
                            },
                        });
                    });
                ui.min_rect().width() - room
            })
            .map(|r| {
                self.side_dock.fit(w, r.inner);
                r.response.rect
            });
        if let Some(r) = side_panel {
            edge(ctx, r.left() + 0.5, r);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(root, |ui| self.viewport(ui));
        let (ys, left, right) = (area.y_range(), left_strip.right(), strip.left());
        let x = params.map_or(left, |r| r.right());
        self.params_dock.handle(root, left, x, ys, &params_range);
        let x = side_panel.map_or(right, |r| r.left());
        self.side_dock.handle(root, right, x, ys, &side_range);
        self.menu_popup(ctx);
        self.update_notice(ctx);
        self.plugins_frame(ctx);
    }

    fn on_exit(&mut self) {
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(j) = &self.parts_job {
            j.cancel.store(true, Ordering::Relaxed);
        }
        self.scene_reset();
        self.close_project();
        self.draw_thumbs();
    }
}

/// The color swatches and a color button. `current` has a ring. Returns
/// the color that the user selected in this frame.
fn swatch_row(ui: &mut egui::Ui, current: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for (name, c) in SWATCHES {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
            let col = Color32::from_rgb(c[0], c[1], c[2]);
            ui.painter().circle_filled(r.center(), 12.0, col);
            // Outline, so black and white swatches show on both themes.
            ui.painter()
                .circle_stroke(r.center(), 12.0, egui::Stroke::new(1.0_f32, ui::c().line));
            if current == Some(c) {
                ui.painter().circle_stroke(
                    r.center(),
                    12.5,
                    egui::Stroke::new(2.0_f32, ui::c().text),
                );
            }
            if resp.on_hover_text(name).clicked() {
                out = Some(c);
            }
        }
        let mut color = current.unwrap_or(SWATCHES[0].1);
        if ui
            .color_edit_button_srgb(&mut color)
            .on_hover_text("Any color")
            .changed()
        {
            out = Some(color);
        }
    });
    out
}

/// Label and value on one row, full-width slider below. Returns true on change.
fn setting<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut N,
    range: std::ops::RangeInclusive<N>,
    step: f64,
    suffix: &str,
) -> bool {
    // The label row and the slider sit close together, as the parameters.
    ui.scope(|ui| {
        let sp = ui.spacing_mut();
        sp.item_spacing.y = 2.0;
        sp.interact_size.y = 20.0;
        setting_lines(ui, label, v, range, step, suffix)
    })
    .inner
}

fn setting_lines<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    label: &str,
    v: &mut N,
    range: std::ops::RangeInclusive<N>,
    step: f64,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(14.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let d = decimals(step);
            changed |= ui
                .add(
                    egui::DragValue::new(v)
                        .range(range.clone())
                        .speed(step)
                        .max_decimals(d)
                        .min_decimals(d)
                        .suffix(suffix),
                )
                .changed();
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    changed |= ui
        .add(egui::Slider::new(v, range).step_by(step).show_value(false))
        .changed();
    changed
}

/// The figures of a tab at the top of its bottom bar: a main line and a
/// dim line.
fn stats(ui: &mut egui::Ui, main: &str, sub: &str) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(RichText::new(main).size(14.0));
        if !sub.is_empty() {
            ui.label(ui::dim(sub));
        }
    });
}

/// "1 copy", "3 copies".
/// The clear area of the 3D view `view`: `block` is the area of the view
/// cube and the view buttons at the top right, `bar` the area of the
/// display buttons at the bottom left.
fn clear_area(view: egui::Rect, block: egui::Rect, bar: egui::Rect) -> Clear {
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

fn plural_of(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Dim label on the left, value on the right.
fn info_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(ui::dim(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(value);
        });
    });
}

/// Row for a recent model: file name and folder. A missing file cannot be picked.
fn recent_row(ui: &mut egui::Ui, path: &std::path::Path, current: bool) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let dir = path
        .parent()
        .and_then(|d| d.file_name())
        .unwrap_or_default()
        .to_string_lossy();
    ui::menu_item(ui, &name, &dir, path.exists(), current)
        .on_hover_text(path.display().to_string())
        .clicked()
}

fn stat(ui: &mut egui::Ui, value: &str, label: &str) {
    ui.label(RichText::new(value).size(16.0));
    ui.label(ui::dim(label));
}

/// One parameter row. Returns true when the value changed. The label line
/// and the control sit close together, so that more parameters fit.
fn param_row(ui: &mut egui::Ui, p: &mut Param) -> bool {
    ui.scope(|ui| {
        let sp = ui.spacing_mut();
        sp.item_spacing.y = 2.0;
        sp.interact_size.y = 20.0;
        param_lines(ui, p)
    })
    .inner
}

fn param_lines(ui: &mut egui::Ui, p: &mut Param) -> bool {
    let before = p.value.clone();
    // The description is the label when the file has one. Line 1 holds the
    // label and the inline value, line 2 the slider, list or text field.
    // A unit at the end of the description shows after the value, not in
    // the label.
    let (text, unit) = match (&p.value, &p.widget) {
        (Value::Num(_), Widget::Slider { .. } | Widget::Plain) => {
            cgeocad_params::unit::label_and_unit(&p.description)
        }
        // A list or a text field does not show a unit: the label keeps it.
        _ => (p.description.as_str(), None),
    };
    let label = if text.is_empty() {
        humanize(&p.name)
    } else {
        text.to_string()
    };
    let suffix = match &unit {
        Some(Unit::Plain(u)) => cgeocad_params::unit::suffix(u),
        _ => String::new(),
    };
    let changed = p.changed();
    let step = p.step();
    let decimals = decimals(step);

    ui.horizontal(|ui| {
        if changed {
            let (r, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.0, ui::ACCENT);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Inline value widgets for sliders, numbers and switches.
            match (&mut p.value, &p.widget) {
                (Value::Num(n), Widget::Slider { min, max, .. }) => {
                    ui.add(
                        egui::DragValue::new(n)
                            .speed(step)
                            .range(*min..=*max)
                            .max_decimals(decimals)
                            .min_decimals(decimals.min(1))
                            .suffix(suffix.as_str()),
                    );
                }
                (Value::Num(n), Widget::Plain) => {
                    ui.add(
                        egui::DragValue::new(n)
                            .speed(step)
                            .max_decimals(decimals)
                            .suffix(suffix.as_str()),
                    );
                }
                (Value::Bool(b), _) => {
                    ui::toggle(ui, b);
                }
                _ => {}
            }
            // A value in steps shows its length at the left of the value:
            // 578.9 mm for 7 steps. The value fields of all rows stay in
            // one column.
            if let (Value::Num(n), Some(u)) = (&p.value, &unit)
                && let (Some(length), Some(formula)) = (u.length_of(*n), u.formula(*n))
            {
                ui.label(ui::dim(length).size(12.5)).on_hover_text(formula);
            }
            // The icon of the app: the font has no arrow sign for it.
            if changed
                && ui::icon_button(ui, ui::Icon::Reset, 22.0, false)
                    .on_hover_text(format!("Reset to {}", p.default.to_scad()))
                    .clicked()
            {
                p.value = p.default.clone();
            }
            // The label gets the space the values leave. A long description
            // is cut short and shows in full on hover.
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(&label).size(14.0)).truncate())
                    .on_hover_text(&p.name);
            });
        });
    });

    let full = ui.available_width();
    match (&mut p.value, &p.widget) {
        (Value::Num(n), Widget::Slider { min, max, .. }) => {
            ui.spacing_mut().slider_width = full;
            ui.add(
                egui::Slider::new(n, *min..=*max)
                    .step_by(step)
                    .show_value(false),
            );
        }
        (Value::Num(n), Widget::Dropdown(opts)) => {
            let cur = opts
                .iter()
                .find(|(v, _)| *v == Value::Num(*n))
                .map(|o| o.1.clone())
                .unwrap_or(Value::Num(*n).to_scad());
            egui::ComboBox::from_id_salt(&p.name)
                .selected_text(cur)
                .width(full)
                .truncate()
                .show_ui(ui, |ui| {
                    for (v, l) in opts {
                        if let Value::Num(x) = v {
                            ui.selectable_value(n, *x, l);
                        }
                    }
                });
        }
        (Value::Str(s), Widget::Dropdown(opts)) => {
            let cur = opts
                .iter()
                .find(|(v, _)| *v == Value::Str(s.clone()))
                .map(|o| o.1.clone())
                .unwrap_or(s.clone());
            egui::ComboBox::from_id_salt(&p.name)
                .selected_text(cur)
                .width(full)
                .truncate()
                .show_ui(ui, |ui| {
                    for (v, l) in opts {
                        if let Value::Str(x) = v {
                            ui.selectable_value(s, x.clone(), l);
                        }
                    }
                });
        }
        (Value::Str(s), w) => {
            let mut edit = egui::TextEdit::singleline(s)
                .desired_width(full)
                .margin(Vec2::new(10.0, 7.0));
            if let Widget::TextMax(n) = w {
                edit = edit.char_limit(*n);
            }
            ui.add(edit);
        }
        (Value::Vec(v), w) => {
            let range = match w {
                Widget::Slider { min, max, .. } => *min..=*max,
                _ => f64::MIN..=f64::MAX,
            };
            let n = v.len().max(1) as f32;
            let each = (full - (n - 1.0) * 8.0) / n;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (i, x) in v.iter_mut().enumerate() {
                    let axis = ["x", "y", "z", "w"][i.min(3)];
                    ui.add_sized(
                        Vec2::new(each, 30.0),
                        egui::DragValue::new(x)
                            .speed(step)
                            .range(range.clone())
                            .max_decimals(decimals)
                            .prefix(format!("{axis}  ")),
                    );
                }
            });
        }
        _ => {}
    }
    match &mut p.value {
        Value::Num(n) => *n = params::clean(*n),
        Value::Vec(v) => v.iter_mut().for_each(|n| *n = params::clean(*n)),
        _ => {}
    }
    !params::same(&p.value, &before)
}

fn decimals(step: f64) -> usize {
    let mut d = 0;
    let mut s = step.abs();
    while d < 6 && (s - s.round()).abs() > 1e-9 {
        s *= 10.0;
        d += 1;
    }
    d
}

fn humanize(name: &str) -> String {
    let s = name.replace('_', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

fn fmt_duration(secs: f64) -> String {
    let m = (secs / 60.0).round() as u64;
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

fn rgb(c: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (c[0] * 255.0) as u8,
        (c[1] * 255.0) as u8,
        (c[2] * 255.0) as u8,
    )
}

fn mtime(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// The largest rectangle with the image's aspect ratio inside the view, with a margin.
/// The frame of the photo as the clear area of the 3D view `view`: a fit
/// shows the model in the frame.
fn frame_clear(view: egui::Rect, size: (usize, usize)) -> Clear {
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
fn swap_offer(extent: Vec2, size: (usize, usize)) -> Option<&'static str> {
    const CLEAR: f32 = 1.5;
    if size.0 > size.1 && extent.y > extent.x * CLEAR {
        Some("Portrait")
    } else if size.1 > size.0 && extent.x > extent.y * CLEAR {
        Some("Landscape")
    } else {
        None
    }
}

fn photo_frame(view: egui::Rect, size: (usize, usize)) -> egui::Rect {
    let area = view.shrink(28.0);
    let aspect = size.0 as f32 / size.1.max(1) as f32;
    let (w, h) = if area.width() / area.height() > aspect {
        (area.height() * aspect, area.height())
    } else {
        (area.width(), area.width() / aspect)
    };
    egui::Rect::from_center_size(area.center(), Vec2::new(w, h))
}

#[cfg(all(test, feature = "suite"))]
#[path = "../suite/inline/src/app.rs"]
mod tests;
