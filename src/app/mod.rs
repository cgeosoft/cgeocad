//! The egui application: window state (`App`), initialization, and domain module wiring.

pub mod jobs;
pub mod model;
pub mod optimize;
pub mod plugins;
pub mod project;
pub mod remote;
mod rename_notice;
pub mod render_photo;
pub mod settings;
pub mod shell;
pub mod viewport;

pub(crate) use plugins::menu as plugin_menu;
pub(crate) use plugins::requests::write_document;
pub(crate) use plugins::tabs as plugin_tabs;

#[allow(unused_imports)]
pub(crate) use self::{
    jobs::{
        build::{DEBOUNCE, Exported, MeshInfo, PartsJob, RenderJob, Rendered},
        export::{EXPORTS, export_content, export_label, export_tip},
        marks_job,
    },
    model::{
        build_bar, marks as marks_ui, object_fields, params_tab, part_card, part_kinds, sets_bar,
        steps,
    },
    optimize::{self as optimize_tab, fix_info},
    plugins::{
        market as plugin_market, mcp as plugin_mcp, notices as plugin_notices,
        requests as plugin_requests, settings as plugin_settings, widgets as plugin_ui,
    },
    project::{
        actions as project_actions, close_ask, drop_file, file as project_file,
        menu as project_menu, objects_card, open_file, panel as project_panel, rename, save_state,
        scenes, start, state, thumb, undo, values as project_values, values::AUTOSAVE,
    },
    render_photo::{
        photo::{self, Gpu, PhotoKey, PhotoSettings, RESOLUTIONS},
        render_tab,
    },
    settings::{
        SettingsPage, mcp as settings_mcp, pages as settings_pages, pages::PrivacyEdit,
        plugins as settings_plugins, save as settings_save,
    },
    shell::{
        dock, docs, fold,
        frame::{MENUS, Menu, SETTINGS_NAV, SETTINGS_PAGE, SETTINGS_SUB, SHORTCUTS, VIEW_MIN},
        helpers::{
            SWATCHES, card_header, decimals, fmt_duration, humanize, info_row, mtime, plural_of,
            recent_row, rgb, setting, setting_lines, stat, stats, swatch_row,
        },
        left_tabs, menus, message,
        notices::{self, ANALYTICS_NOTE, ConsentPrompt, ERRORS_NOTE, UPDATE_NOTE, VENDOR_NOTE},
        short_text, shortcuts, status_bar, tabs, tour, tour_steps,
    },
    viewport::{
        camera::{Camera, Clear, VIEWS, clear_area, frame_clear, photo_frame, swap_offer},
        canvas as viewport_canvas, measure, scene_view, section, select, view_cube, view3d,
    },
};

pub(crate) use crate::assembly::Assembly;
pub(crate) use crate::definition;
pub(crate) use crate::examples;
pub(crate) use crate::export::{self, Format, Meta, Slicer};
pub(crate) use crate::mesh::{Bounds, Mesh};
pub(crate) use crate::openscad::{self, Engine};
pub(crate) use crate::params::{self, Param, Value, Widget};
pub(crate) use crate::pathtrace;
pub(crate) use crate::presets;
pub(crate) use crate::recent;
pub(crate) use crate::render::{self, View};
pub(crate) use crate::settings::AppSettings;
pub(crate) use crate::slicer::{self, Settings, Sliced};
pub(crate) use crate::telemetry::{self, Event, Source};
pub(crate) use crate::ui;
pub(crate) use crate::update;
pub(crate) use cgeocad_params::unit::Unit;
pub(crate) use cgeocad_plugin_api::quantity;
pub(crate) use eframe::egui::{self, Color32, RichText, Vec2};
pub(crate) use glam::{Mat4, Vec3};
pub(crate) use std::path::{Path, PathBuf};
pub(crate) use std::sync::Arc;
pub(crate) use std::sync::atomic::{AtomicBool, Ordering};
pub(crate) use std::sync::mpsc::{Receiver, channel};
pub(crate) use std::time::{Duration, Instant, SystemTime};
pub(crate) use tabs::{Owner, TabView};

pub(crate) const REPO: &str = "https://github.com/cgeosoft/cgeocad";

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

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app.rs"]
mod tests;
