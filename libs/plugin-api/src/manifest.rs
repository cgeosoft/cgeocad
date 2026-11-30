//! The manifest `plugin.toml` of a plugin.

use crate::describe::Setting;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The manifest of a plugin: what it is and what it brings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// The id, for example `slotted-angle`.
    pub id: String,
    /// The name for the user.
    pub name: String,
    /// The version of the plugin.
    pub version: String,
    /// The contract version that the plugin uses, for example `0.1`.
    pub api: String,
    /// How the host loads the code.
    pub runtime: Runtime,
    /// The licence.
    #[serde(default)]
    pub license: String,
    /// One sentence about the plugin.
    #[serde(default)]
    pub description: String,
    /// The SCAD library, if the plugin has one.
    #[serde(default)]
    pub scad: Option<Scad>,
    /// What the plugin can do outside its sandbox.
    #[serde(default)]
    pub permissions: Permissions,
    /// Tabs at the right of the window.
    #[serde(default)]
    pub tabs: Vec<View>,
    /// Own windows.
    #[serde(default)]
    pub windows: Vec<View>,
    /// Cards in a panel of the host, for example the card of a unit.
    #[serde(default)]
    pub cards: Vec<View>,
    /// Template `.scad` files for the start page.
    #[serde(default)]
    pub templates: Vec<Template>,
    /// Example `.scad` files for the start page.
    #[serde(default)]
    pub examples: Vec<Template>,
    /// Data files of the package by name, for example `sheets = "data/sheets.yml"`.
    #[serde(default)]
    pub data: BTreeMap<String, String>,
    /// The values on the settings page. They have the shape of the settings of [`crate::Describe`].
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Documents that the plugin makes.
    #[serde(default)]
    pub documents: Vec<DocumentInfo>,
    /// Actions: each one gives a button, a CLI command and an MCP tool.
    #[serde(default)]
    pub actions: Vec<Action>,
    /// MCP prompts: instruction texts for an agent.
    #[serde(default)]
    pub prompts: Vec<Prompt>,
    /// `true` when the plugin changes the mesh of an object after the build with its steps (the `steps` of the
    /// object in the project file). The host then calls `reshape`.
    #[serde(default)]
    pub reshape: bool,
}

/// How the host loads the code of a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runtime {
    /// The code is in the app binary.
    Builtin,
    /// The code is a WASM component.
    Wasm,
    /// The code is a helper program.
    Process,
    /// There is no code: only SCAD, data and templates.
    None,
}

/// The SCAD library of a plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scad {
    /// The folder of the library in the package.
    pub dir: String,
    /// The mark kinds that the plugin owns. A `*` at the end matches all names.
    pub marks: Vec<String>,
    /// The start of the names of the modules.
    pub prefix: String,
}

/// What a plugin can do outside its sandbox.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Permissions {
    /// The plugin can run OpenSCAD through the host.
    pub engine: bool,
    /// The host names that the plugin can fetch from.
    pub net: Vec<String>,
    /// The plugin can use the clipboard.
    pub clipboard: bool,
    /// The plugin can be a helper program. Only for signed first-party plugins.
    pub process: bool,
}

/// A tab or a window.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    /// The id that `panel` gets.
    pub id: String,
    /// The title for the user.
    pub title: String,
    /// The icon of a tab: `angle`, `sheet`, `tag` or `sculpt`. A tab without a known
    /// icon shows the first letter of its title. Windows and cards do not
    /// use it.
    pub icon: String,
}

/// A template `.scad` file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    /// The path of the file in the package.
    pub file: String,
    /// The title for the user.
    pub title: String,
}

/// A document that the plugin makes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentInfo {
    /// The id that `document` gets.
    pub id: String,
    /// The title for the user.
    pub title: String,
    /// The file formats, for example `pdf`.
    pub formats: Vec<String>,
}

/// An action of the plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    /// The id that `act` gets.
    pub id: String,
    /// The title for the user.
    pub title: String,
    /// `true` when the action changes nothing.
    pub read_only: bool,
}

/// An MCP prompt of the plugin.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prompt {
    /// The name of the prompt in MCP.
    pub id: String,
    /// The title for the user.
    pub title: String,
}

/// An error of the manifest reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestError(pub String);

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "plugin.toml: {}", self.0)
    }
}

impl std::error::Error for ManifestError {}

impl Manifest {
    /// Reads a manifest from the text of `plugin.toml`. Unknown keys are ignored.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let value = crate::toml_lite::parse(text).map_err(ManifestError)?;
        let manifest: Manifest =
            serde_json::from_value(value).map_err(|e| ManifestError(e.to_string()))?;
        if manifest.id.is_empty() {
            return Err(ManifestError("the id is empty".into()));
        }
        Ok(manifest)
    }

    /// The ids of all tabs, windows and cards: the ids that `panel` accepts.
    pub fn panel_ids(&self) -> Vec<&str> {
        self.tabs
            .iter()
            .chain(&self.windows)
            .chain(&self.cards)
            .map(|v| v.id.as_str())
            .collect()
    }

    /// Tells if the plugin owns a mark kind, from the `marks` list of `[scad]`.
    pub fn owns_mark(&self, kind: &str) -> bool {
        let Some(scad) = &self.scad else { return false };
        scad.marks.iter().any(|m| match m.strip_suffix('*') {
            Some(start) => kind.starts_with(start),
            None => kind == m,
        })
    }
}
