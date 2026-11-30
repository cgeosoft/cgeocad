//! The types of a project: objects, materials, scenes and views.

use crate::place::Place;
use crate::version::VersionReq;
use serde_json::{Map, Value as Json};

/// The format version that this crate writes and the newest that it reads.
pub const VERSION: u64 = 1;
/// The published JSON Schema of version 1.
pub const SCHEMA_URL: &str = "https://cad.cgeosoft.com/schema/project-1.json";
/// The extension of a project file, without the dot.
pub const EXTENSION: &str = "cgeocad";

/// The root keys that the reader knows, in the order that the writer uses.
pub const ROOT_KEYS: &[&str] = &[
    "cgeocad_project",
    "title",
    "length_unit",
    "plugins",
    "settings",
    "materials",
    "models",
    "objects",
    "scenes",
    "views",
];
/// The keys of an object that the reader knows.
pub const OBJECT_KEYS: &[&str] = &[
    "id", "name", "type", "file", "size", "material", "set", "values", "place", "units", "settings",
    "steps",
];
/// The keys of a step that the core reads. The plugin of the step reads the other keys.
pub const STEP_KEYS: &[&str] = &["plugin", "name", "off"];
/// The keys of a place.
pub const PLACE_KEYS: &[&str] = &["at", "turn"];
/// The keys of a material.
pub const MATERIAL_KEYS: &[&str] = &["color", "roughness", "metal"];
/// The keys of a scene.
pub const SCENE_KEYS: &[&str] = &["id", "name", "show", "values"];
/// The keys of a view.
pub const VIEW_KEYS: &[&str] = &[
    "name", "yaw", "pitch", "fit", "distance", "target", "fov", "ortho",
];

/// Values of an object: parameter name to value.
pub type Values = Map<String, Json>;
/// A map of maps: unit id (or plugin id) to its values.
pub type Nested = Map<String, Json>;

/// The unit that the window uses to show lengths. The file always holds
/// millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LengthUnit {
    /// Millimeters, the default.
    #[default]
    Mm,
    /// Centimeters.
    Cm,
    /// Meters.
    M,
    /// Inches.
    In,
}

impl LengthUnit {
    /// The text in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            LengthUnit::Mm => "mm",
            LengthUnit::Cm => "cm",
            LengthUnit::M => "m",
            LengthUnit::In => "in",
        }
    }

    /// The unit for the text in the file. `None` for an unknown text.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "mm" => LengthUnit::Mm,
            "cm" => LengthUnit::Cm,
            "m" => LengthUnit::M,
            "in" => LengthUnit::In,
            _ => return None,
        })
    }

    /// The count of millimeters in one unit.
    pub fn mm(self) -> f64 {
        match self {
            LengthUnit::Mm => 1.0,
            LengthUnit::Cm => 10.0,
            LengthUnit::M => 1000.0,
            LengthUnit::In => 25.4,
        }
    }
}

/// The surface of a material, for the view and for GLB.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    /// `#RRGGBB` or `#RRGGBBAA`.
    pub color: String,
    /// 0 (smooth) to 1 (rough).
    pub roughness: f64,
    /// 0 (not metal) to 1 (metal).
    pub metal: f64,
    /// Keys that the reader does not know. They stay in the file.
    pub extra: Map<String, Json>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: "#cccccc".into(),
            roughness: 0.5,
            metal: 0.0,
            extra: Map::new(),
        }
    }
}

impl Material {
    /// The color as red, green, blue and alpha from 0 to 1. `None` when
    /// the text is not `#RRGGBB` or `#RRGGBBAA`.
    pub fn rgba(&self) -> Option<[f32; 4]> {
        parse_color(&self.color)
    }
}

/// Parses `#RRGGBB` or `#RRGGBBAA` to red, green, blue and alpha from 0 to 1.
pub fn parse_color(text: &str) -> Option<[f32; 4]> {
    let hex = text.trim().strip_prefix('#')?;
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    let a = if hex.len() == 8 { byte(6)? } else { 255 };
    Some([
        byte(0)? as f32 / 255.0,
        byte(2)? as f32 / 255.0,
        byte(4)? as f32 / 255.0,
        a as f32 / 255.0,
    ])
}

/// Where the geometry of an object comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// An OpenSCAD model. The path is relative to the project file.
    Scad {
        /// The `.scad` file.
        file: String,
    },
    /// A mesh file (STL or 3MF). The path is relative to the project file.
    Mesh {
        /// The mesh file.
        file: String,
    },
    /// A box with one corner at the origin of the object.
    Box {
        /// Width, depth and height in mm.
        size: [f64; 3],
    },
}

impl Source {
    /// The text of the `type` key.
    pub fn type_name(&self) -> &'static str {
        match self {
            Source::Scad { .. } => "scad",
            Source::Mesh { .. } => "mesh",
            Source::Box { .. } => "box",
        }
    }

    /// The file of a `scad` or `mesh` source.
    pub fn file(&self) -> Option<&str> {
        match self {
            Source::Scad { file } | Source::Mesh { file } => Some(file),
            Source::Box { .. } => None,
        }
    }
}

/// One object of the project.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    /// The unique id. Scenes use it.
    pub id: String,
    /// The name that the window shows. `None`: the id.
    pub name: Option<String>,
    /// The geometry.
    pub source: Source,
    /// The name of a material of the project.
    pub material: Option<String>,
    /// The name of a parameter set in the model definition of a `scad`
    /// object.
    pub set: Option<String>,
    /// Parameter values. They win over the set.
    pub values: Values,
    /// The fixed place.
    pub place: Place,
    /// Unit values: unit id to a map of values. They win over the model
    /// definition.
    pub units: Nested,
    /// Plugin settings: plugin id to a map of values. They win over the
    /// project settings.
    pub settings: Nested,
    /// The mesh steps of plugins, in their order: they change the mesh
    /// after the build.
    pub steps: Vec<Step>,
    /// Keys that the reader does not know. They stay in the file.
    pub extra: Map<String, Json>,
}

/// One mesh step of an object: a plugin with `reshape` changes the mesh of
/// the object after the build. The core reads `plugin`, `name` and `off`.
/// The other keys belong to the plugin.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step {
    /// The id of the plugin that runs the step.
    pub plugin: String,
    /// The name that the window shows.
    pub name: String,
    /// `true`: the step does nothing.
    pub off: bool,
    /// The keys of the plugin, in the order of the file.
    pub data: Map<String, Json>,
}

impl Step {
    /// The step as one JSON object: `plugin`, `name` (when it has one),
    /// `off` (when it is true), then the keys of the plugin.
    pub fn to_json(&self) -> Json {
        let mut m = Map::new();
        m.insert("plugin".into(), Json::String(self.plugin.clone()));
        if !self.name.is_empty() {
            m.insert("name".into(), Json::String(self.name.clone()));
        }
        if self.off {
            m.insert("off".into(), Json::Bool(true));
        }
        for (k, v) in &self.data {
            m.insert(k.clone(), v.clone());
        }
        Json::Object(m)
    }

    /// A step from a JSON object with a text `plugin`. `None` for other
    /// values.
    pub fn from_json(v: &Json) -> Option<Step> {
        let m = v.as_object()?;
        let plugin = m.get("plugin")?.as_str()?.trim();
        if plugin.is_empty() {
            return None;
        }
        Some(Step {
            plugin: plugin.to_string(),
            name: m.get("name").and_then(Json::as_str).unwrap_or("").to_string(),
            off: m.get("off").and_then(Json::as_bool).unwrap_or(false),
            data: (m.iter())
                .filter(|(k, _)| !STEP_KEYS.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        })
    }
}

impl Object {
    /// Makes an object with this id and source, at the origin, with no
    /// values.
    pub fn new(id: &str, source: Source) -> Self {
        Self {
            id: id.to_string(),
            name: None,
            source,
            material: None,
            set: None,
            values: Map::new(),
            place: Place::default(),
            units: Map::new(),
            settings: Map::new(),
            steps: Vec::new(),
            extra: Map::new(),
        }
    }

    /// The name, else the id.
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }
}

/// One scene: a list of visible objects and their changed values.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    /// The unique id.
    pub id: String,
    /// The name that the window shows. `None`: the id.
    pub name: Option<String>,
    /// The ids of the visible objects, in order.
    pub show: Vec<String>,
    /// Values for each object: object id to a map of values. They win over
    /// the values of the object.
    pub values: Nested,
    /// Keys that the reader does not know. They stay in the file.
    pub extra: Map<String, Json>,
}

impl Scene {
    /// Makes a scene that shows these objects.
    pub fn new(id: &str, show: &[&str]) -> Self {
        Self {
            id: id.to_string(),
            show: show.iter().map(|s| s.to_string()).collect(),
            ..Self::default()
        }
    }
}

/// A saved camera.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct View {
    /// The name. It is unique in the project.
    pub name: String,
    /// The turn about the vertical axis, in radians.
    pub yaw: f64,
    /// The angle above the horizontal, in radians.
    pub pitch: f64,
    /// True: the camera fits the visible objects.
    pub fit: bool,
    /// The distance from the camera to the target, in mm.
    pub distance: Option<f64>,
    /// The point that the camera looks at, in mm.
    pub target: Option<[f64; 3]>,
    /// The vertical field of view, in degrees.
    pub fov: Option<f64>,
    /// True: orthographic projection.
    pub ortho: Option<bool>,
    /// Keys that the reader does not know. They stay in the file.
    pub extra: Map<String, Json>,
}

/// A project: the content of one `.cgeocad` file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Project {
    /// The title.
    pub title: Option<String>,
    /// The unit that the window shows.
    pub length_unit: LengthUnit,
    /// Plugin id and version range, in file order.
    pub plugins: Vec<(String, VersionReq)>,
    /// Plugin settings: plugin id to a map of values.
    pub settings: Nested,
    /// Material name and material, in file order.
    pub materials: Vec<(String, Material)>,
    /// The data of the OpenSCAD models: the path of a `.scad` file, as in
    /// `file` of a `scad` object, to its entry, in file order. An entry is
    /// a mapping with the keys of `cgeocad_params::definition::ENTRY_KEYS`.
    /// All objects of one file use its entry. This crate does not read the
    /// keys of an entry.
    pub models: Nested,
    /// The objects, in order.
    pub objects: Vec<Object>,
    /// The scenes, in order.
    pub scenes: Vec<Scene>,
    /// The saved cameras, in order.
    pub views: Vec<View>,
    /// Root keys that the reader does not know. They stay in the file.
    pub extra: Map<String, Json>,
}

impl Project {
    /// The object with this id.
    pub fn object(&self, id: &str) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }

    /// The index of the object with this id.
    pub fn object_index(&self, id: &str) -> Option<usize> {
        self.objects.iter().position(|o| o.id == id)
    }

    /// The scene with this id.
    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }

    /// The material with this name.
    pub fn material(&self, name: &str) -> Option<&Material> {
        self.materials
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, m)| m)
    }

    /// The entry of the `.scad` file `file` in `models`.
    pub fn model(&self, file: &str) -> Option<&Map<String, Json>> {
        self.models.get(file).and_then(Json::as_object)
    }

    /// The version range of this plugin.
    pub fn plugin(&self, id: &str) -> Option<&VersionReq> {
        self.plugins.iter().find(|(n, _)| n == id).map(|(_, r)| r)
    }

    /// A new object id from `name` that no object uses (see `id_from_name`
    /// and `unique_id`).
    pub fn new_object_id(&self, name: &str) -> String {
        unique_id(&id_from_name(name), |id| self.object(id).is_some())
    }

    /// A new scene id from `name` that no scene uses.
    pub fn new_scene_id(&self, name: &str) -> String {
        unique_id(&id_from_name(name), |id| self.scene(id).is_some())
    }
}

/// An id from a name: lower case letters, digits and `_`. Other characters
/// become `_`. An empty result gives `object`. A digit at the start gets
/// `_` before it.
pub fn id_from_name(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('_') && !id.is_empty() {
            id.push('_');
        }
    }
    while id.ends_with('_') {
        id.pop();
    }
    if id.is_empty() {
        return "object".into();
    }
    if id.starts_with(|c: char| c.is_ascii_digit()) {
        id.insert(0, '_');
    }
    id
}

/// `base` when `taken(base)` is false, else `base_2`, `base_3` and so on.
pub fn unique_id(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2u64..)
        .map(|n| format!("{base}_{n}"))
        .find(|id| !taken(id))
        .unwrap_or_default()
}

/// Returns true for a correct id: letters, digits, `_` and `-`, and not
/// `-` at the start.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Returns true for an absolute path on Linux, macOS or Windows: `/a`,
/// `\a`, `C:\a`, `C:/a` or `~/a`.
pub fn is_absolute_path(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with('/')
        || path.starts_with('\\')
        || path.starts_with('~')
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'/' | b'\\'))
}
