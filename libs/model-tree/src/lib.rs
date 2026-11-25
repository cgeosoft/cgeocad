#![forbid(unsafe_code)]
//! Reads the marks of a model tree and gives facts, copies and the rest.
//!
//! OpenSCAD writes the model tree as a `.csg` text. A mark is a background
//! text `cocad:1:<kind>?key=value;key=value` in this tree (see section 5
//! of `PLAN.md`). This crate reads the text and gives:
//!
//! - the facts: one for each mark, with its kind, data, place and shape,
//! - the different shapes, each with the `.csg` text that builds it one time,
//! - the copies: a shape at a place,
//! - the rest of the tree without the copies,
//! - the units with their fields, and the findings.
//!
//! The crate does no I/O. The caller runs OpenSCAD and gives the text.
//! Tests of this unit are in `suite/checks/model-tree/tests/`.

mod args;
mod docs;
mod emit;
mod mark;
mod parse;
mod reader;
mod sha;
mod size;

pub use args::{Value, settings_define, values_define};
pub use docs::{ModuleDoc, library_docs};
pub use mark::{MARK_VERSION, escape, unescape};
pub use parse::ParseError;
pub use reader::{read, strip_marks};
pub use sha::shape_hash;
pub use size::{Bounds, fact_sizes};

/// Options of the reader.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The folder of the model. Relative `file` paths of `import()` and
    /// `surface()` become absolute with it, so that a shape text builds in
    /// any folder. Empty: the paths stay as they are.
    pub base_dir: String,
}

/// What the reader finds in a tree.
#[derive(Clone, Debug)]
pub enum Reading {
    /// The tree has no mark of this version. The caller uses the path of
    /// CoCAD 0.8.0. `findings` tells about marks of other versions.
    NoMarks { findings: Vec<Finding> },
    /// The tree has marks.
    Marked(Model),
}

impl Reading {
    /// True when the tree has marks of this version.
    pub fn has_marks(&self) -> bool {
        matches!(self, Reading::Marked(_))
    }

    /// The model, when the tree has marks.
    pub fn model(&self) -> Option<&Model> {
        match self {
            Reading::Marked(m) => Some(m),
            Reading::NoMarks { .. } => None,
        }
    }
}

/// The facts, shapes, copies and rest of a tree with marks.
#[derive(Clone, Debug, Default)]
pub struct Model {
    /// One fact for each mark of this version, in the order of the tree.
    /// The id of a fact is its index here.
    pub facts: Vec<Fact>,
    /// The different shapes. Each one builds one time.
    pub shapes: Vec<Shape>,
    /// Each copy of a shape at its place.
    pub copies: Vec<Copy>,
    /// The `.csg` text of the tree without the copies and without the marks.
    /// `None` when nothing is left that makes geometry. This is not an error.
    pub rest: Option<String>,
    /// The units, with their fields.
    pub units: Vec<Unit>,
    /// The `warn` and `note` marks, and what the reader finds.
    pub findings: Vec<Finding>,
}

/// How the geometry of a fact gets built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Built {
    /// As a copy. The value is the index in `Model::copies`.
    Copy(usize),
    /// In the rest, for example a part in a boolean with other parts, or
    /// a unit that holds parts.
    Rest,
    /// The mark owns no geometry: `warn`, `note`, `field`, and `hardware`
    /// with `geometry=none` (a row of `cocad_hardware`).
    Nothing,
}

/// What CoCAD reads from one mark.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    /// The index in `Model::facts`.
    pub id: u32,
    /// The fact of the nearest marked group above. A `warn`, `note` or
    /// `field` mark also takes a fact of its own group.
    pub parent: Option<u32>,
    /// The kind, for example `part` or `slotted-angle/angle`.
    pub kind: String,
    /// The keys and values of the mark, in their order, without `%XX`.
    pub data: Vec<(String, String)>,
    /// RGBA from the nearest `color()` above the group, or the one color of
    /// all its children.
    pub color: Option<[f32; 4]>,
    /// The product of the `multmatrix` nodes above the group, 16 values in
    /// column order.
    pub matrix: [f64; 16],
    /// The hash of the text that builds the fact, without marks. Equal parts
    /// have the same shape. Empty for a kind without geometry.
    pub shape: String,
    /// True when a `difference`, `intersection`, `hull` or `minkowski` is
    /// above the group.
    pub cut: bool,
    /// How the geometry gets built.
    pub built: Built,
}

impl Fact {
    /// The value of a key of the mark.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.data
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// True for a kind that owns geometry.
    pub fn has_geometry(&self) -> bool {
        self.built != Built::Nothing
    }
}

/// One different shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The hash of `text`.
    pub hash: String,
    /// The `.csg` text that builds the shape, in its own frame: without the
    /// matrices above it and without marks.
    pub text: String,
}

/// A shape at a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    /// The index in `Model::shapes`.
    pub shape: usize,
    /// The place of the shape, 16 values in column order. A negative
    /// determinant tells a mirrored copy.
    pub matrix: [f64; 16],
    /// The fact of the copy. `None` is kept for the copies of unmarked
    /// modules, which a later version adds for the view.
    pub fact: Option<u32>,
}

/// A thing that the user can click and change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// The id of the unit, from its mark.
    pub id: String,
    /// The fact of the unit.
    pub fact: u32,
    /// The fields of the unit, in their order.
    pub fields: Vec<Field>,
}

/// A value of a unit that the user can change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// The key of the value.
    pub key: String,
    /// The type text, for example `1:1:6`, `shelf,drawers`, `bool` or `text`.
    pub kind: String,
    /// The default, as text.
    pub default: String,
    /// The value that the model used, as text, when the mark has it.
    pub value: Option<String>,
    /// The fact of the field.
    pub fact: u32,
}

impl Field {
    /// The type of the field, from its type text.
    pub fn field_type(&self) -> FieldType {
        FieldType::parse(&self.kind)
    }
}

/// The type of a field.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldType {
    /// `min:step:max`.
    Range { min: f64, step: f64, max: f64 },
    /// `a,b,c`: one of these texts.
    Choice(Vec<String>),
    /// `bool`.
    Bool,
    /// `text`.
    Text,
    /// A type text that this reader does not know.
    Other(String),
}

impl FieldType {
    /// Reads a type text.
    pub fn parse(s: &str) -> FieldType {
        let t = s.trim();
        match t {
            "bool" => return FieldType::Bool,
            "text" => return FieldType::Text,
            _ => {}
        }
        let parts: Vec<&str> = t.split(':').collect();
        if parts.len() == 3 {
            let v: Vec<f64> = parts.iter().filter_map(|p| p.trim().parse().ok()).collect();
            if v.len() == 3 {
                return FieldType::Range {
                    min: v[0],
                    step: v[1],
                    max: v[2],
                };
            }
        }
        if t.contains(',') {
            return FieldType::Choice(t.split(',').map(|p| p.trim().to_string()).collect());
        }
        FieldType::Other(t.to_string())
    }
}

/// The level of a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Warning,
    Note,
}

/// A check result: from a `warn` or `note` mark, or from the reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    /// A short code, for example `drawer-low`. Codes of the reader start
    /// with `tree-`.
    pub code: String,
    pub text: String,
    /// The facts that the finding is about. A mark gives its parent fact.
    pub facts: Vec<u32>,
}
