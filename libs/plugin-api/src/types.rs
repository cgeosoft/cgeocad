//! The records of the `types` interface of the contract.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One fact: what CgeoCAD reads from one mark of the model tree.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fact {
    /// The number of the fact. It is unique in one analysis.
    pub id: u32,
    /// The fact above this fact in the tree, if there is one.
    pub parent: Option<u32>,
    /// The mark kind, for example `slotted-angle/angle`.
    pub kind: String,
    /// An object with the keys of the mark. The `%XX` codes are decoded.
    pub data: Value,
    /// 4 values (red, green, blue, alpha) from the tree. Empty: no color.
    pub color: Vec<f32>,
    /// 16 values in column order. They move the frame of the mark into the frame of the model.
    pub matrix: Vec<f32>,
    /// A hash of the geometry. Equal parts have the same shape.
    pub shape: String,
    /// The bounds in the frame of the mark.
    pub size: Vec<f32>,
    /// `true` when a boolean of the user changes the part.
    pub cut: bool,
    /// The object of the project that holds the part.
    pub object: String,
}

/// How the user gets a part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Make {
    /// The user buys the part as it is.
    #[default]
    Buy,
    /// The user cuts the part from stock.
    Cut,
    /// The user prints the part.
    Print,
    /// The user has the part already.
    Own,
}

/// An amount of a material that a part row uses.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MaterialUse {
    /// The key of the material, for example `steel/angle-36`.
    pub key: String,
    /// The amount, in `unit`.
    pub amount: f64,
    /// The unit of the amount, for example `mm`.
    pub unit: String,
}

/// One row of the parts list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartRow {
    /// A key that is the same for equal parts.
    pub key: String,
    /// The name of the part for the user.
    pub label: String,
    /// The size of the part as text.
    pub size: String,
    /// The quantity.
    pub qty: f64,
    /// How the user gets the part.
    pub make: Make,
    /// The materials that the row uses.
    pub uses: Vec<MaterialUse>,
    /// The facts that the row counts. A click on the row selects them.
    pub facts: Vec<u32>,
}

/// The level of a finding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// A problem that the user must look at.
    Warning,
    /// Information for the user.
    #[default]
    Note,
}

/// One result of a check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finding {
    /// The level of the finding.
    pub level: Level,
    /// A short code that does not change, for example `bolt-across`.
    pub code: String,
    /// The text for the user, in English.
    pub text: String,
    /// The facts that the finding is about.
    pub facts: Vec<u32>,
}

/// The result of `analyze`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Analysis {
    /// Rows for the parts list.
    pub rows: Vec<PartRow>,
    /// Results of the checks.
    pub findings: Vec<Finding>,
    /// Overlays for the 3D view. Each one has the shape of [`crate::Overlay`].
    pub overlays: Vec<Value>,
}

/// A triangle mesh.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mesh {
    /// 3 values (x, y, z) for each vertex.
    pub positions: Vec<f32>,
    /// 3 vertex numbers for each triangle.
    pub triangles: Vec<u32>,
}

/// The result of `reshape`: the changed mesh, the findings of the steps and a report for the panel of the plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reshaped {
    /// The mesh after the steps.
    pub mesh: Mesh,
    /// Results for the Checks tab, for example a step whose region is empty.
    pub findings: Vec<Finding>,
    /// A JSON value that the host gives back to the panels of the plugin as the state key `report`.
    pub report: Value,
}

/// An error that a call gives.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Failure {
    /// A short code that does not change.
    pub code: String,
    /// The text for the user, in English.
    pub text: String,
}

impl Failure {
    /// Makes a failure from a code and a text.
    pub fn new(code: impl Into<String>, text: impl Into<String>) -> Self {
        Failure {
            code: code.into(),
            text: text.into(),
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.text)
    }
}

impl std::error::Error for Failure {}
