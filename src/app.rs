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

mod build_bar;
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
mod menus;
mod message;
mod notices;
mod object_fields;
mod objects_card;
mod open_file;
mod optimize_tab;
mod params_tab;
mod part_card;
mod part_kinds;
mod photo;
mod plugin_market;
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
mod render_tab;
mod rename;
mod save_state;
mod scene_view;
mod scenes;
mod section;
mod select;
mod sets_bar;
mod settings_mcp;
mod settings_pages;
mod settings_plugins;
mod settings_save;
mod settings_view;
mod short_text;
mod shortcuts;
mod start;
mod state;
mod steps;
mod status_bar;
mod tabs;
mod thumb;
mod tour;
mod tour_steps;
mod undo;
mod view_cube;
mod viewport;
mod view3d;

/// The width of the list of sections of the Settings view, the width of
/// the list of the plugins, and the most width of its pages.
const SETTINGS_NAV: f32 = 240.0;
const SETTINGS_SUB: f32 = 240.0;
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

/// Pages of the Settings window. The page Plugins has a second list: the
/// printer and the plugins (`settings_plugins.rs`).
#[derive(Clone, Copy, PartialEq)]
enum SettingsPage {
    General,
    OpenScad,
    Mcp,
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
    /// The results of the mesh steps of the plugins.
    step_results: marks_job::StepResults,
    /// True when mesh steps changed the mesh: the view shows the shells of
    /// the changed mesh, without the module split.
    stepped: bool,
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
    /// True when mesh steps changed the mesh of the last build.
    stepped: bool,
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
    /// the auto save.
    plugin_edit: Vec<cgeocad_plugin_host::SettingChange>,
    settings_page: SettingsPage,
    /// The row of the list of the plugins in the Settings view.
    settings_pick: settings_plugins::Pick,
    /// The state of the connection guide on the MCP server page.
    mcp_guide: settings_mcp::McpGuide,
    /// The auto save of the Settings view, its Undo and its message.
    settings_save: settings_save::Autosave,
    /// The window that installs plugins, while it is open.
    market: Option<plugin_market::Market>,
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

/// The privacy card of the Settings window. `saved` is the choice that is
/// in force. Consent has its own file, so this is not part of `Config`.
///
/// A change of a switch applies at once (`apply`), and Undo of the other
/// settings does not change it: the Privacy Notice tells the user so.
#[derive(Default)]
struct PrivacyEdit {
    analytics: bool,
    errors: bool,
    saved: (bool, bool),
    id: Option<String>,
    confirm_reset: bool,
    /// Why the last change of a switch is not in force.
    error: Option<String>,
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
            error: None,
        }
    }

    /// True when a switch is not as the choice that is in force.
    fn dirty(&self) -> bool {
        (self.analytics, self.errors) != self.saved
    }

    /// Records and applies a change of a switch at once.
    fn apply(&mut self) {
        self.apply_with(|analytics, errors| {
            telemetry::set_consent(analytics, errors, Source::Settings)
        });
    }

    /// `apply` with the function `save` that records the choice. When the
    /// choice cannot be recorded, the switches go back to the choice that
    /// is in force, and the card shows the error.
    fn apply_with(&mut self, save: impl FnOnce(bool, bool) -> Result<(), String>) {
        if !self.dirty() {
            return;
        }
        match save(self.analytics, self.errors) {
            Ok(()) => {
                self.saved = (self.analytics, self.errors);
                self.error = None;
            }
            Err(e) => {
                (self.analytics, self.errors) = self.saved;
                self.error = Some(format!("Cannot save your choice: {e}"));
            }
        }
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
            stepped: false,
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
            settings_page: SettingsPage::General,
            settings_pick: settings_plugins::Pick::Printer,
            mcp_guide: settings_mcp::McpGuide::new(),
            settings_save: settings_save::Autosave::default(),
            market: None,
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
            steps: self.object_steps(),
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
        if self.stepped {
            self.fail(steps::ONE_MESH);
            return;
        }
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

    pub(super) fn open_settings(&mut self) {
        self.cfg_edit = Some(self.cfg.clone());
        self.privacy = PrivacyEdit::current();
        self.mcp_guide.copied = None;
        // The auto save saved all changes at the last close.
        self.plugin_edit.clear();
        self.settings_save = settings_save::Autosave::default();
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

    /// The default print area from Settings > Plugins > Printer, for a model that
    /// has no print area of its own yet.
    pub(crate) fn default_area(&self) -> crate::optimize::Area {
        self.cfg.bed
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

    /// The frame of a small modal window.
    fn dialog_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(18))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line))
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
    off in File > Settings > General. Version 0.3.2 also changed the error report. CgeoCAD sends no \
    analytics and no error reports until you save your choice.";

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
