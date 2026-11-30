//! Loaders: a loader makes the code of a package, as a [`Plugin`].
//!
//! The `builtin` loader is here. The `wasm` and `process` loaders come from `integrations/plugin-wasm`: they
//! implement [`Loader`] and the app adds them with [`crate::PluginHost::add_loader`]. A package of the runtime
//! `none` needs no loader: the host answers its calls with [`NoCode`].

use crate::registry::Package;
use cgeocad_plugin_api::{Analysis, Fact, Failure, Host, Plugin, Runtime};
use serde_json::{Value, json};

/// The code of one loaded plugin. It can move to a worker thread.
pub type PluginBox = Box<dyn Plugin + Send>;

/// Makes the code of a package.
pub trait Loader: Send + Sync {
    /// The runtime of the manifests that this loader loads.
    fn runtime(&self) -> Runtime;

    /// Makes the plugin of a package. The host calls it on the first need of the code, not at the start.
    fn load(&self, package: &Package) -> Result<PluginBox, Failure>;
}

/// The constructor of a builtin plugin.
pub type MakePlugin = fn() -> PluginBox;

/// The loader of the plugins that are compiled into the app.
#[derive(Clone, Debug)]
pub struct BuiltinLoader {
    makers: Vec<(String, MakePlugin)>,
}

impl BuiltinLoader {
    /// The loader with the builtin plugins of the app.
    pub fn new() -> BuiltinLoader {
        BuiltinLoader {
            makers: vec![
                ("slotted-angle".into(), || {
                    Box::new(cgeocad_plugin_slotted_angle::SlottedAngle)
                }),
                ("cabinet".into(), || {
                    Box::new(cgeocad_plugin_cabinet::Cabinet)
                }),
                ("sheet-cut".into(), || {
                    Box::new(cgeocad_plugin_sheet_cut::SheetCut)
                }),
                ("price-list".into(), || {
                    Box::new(cgeocad_plugin_price_list::PriceList)
                }),
                ("sculpt".into(), || Box::new(cgeocad_plugin_sculpt::Sculpt)),
            ],
        }
    }

    /// A loader with no plugins. Add them with [`BuiltinLoader::with`].
    pub fn empty() -> BuiltinLoader {
        BuiltinLoader { makers: Vec::new() }
    }

    /// Adds or replaces the constructor of a plugin id. Tests use it for test plugins.
    pub fn with(mut self, id: &str, make: MakePlugin) -> BuiltinLoader {
        self.makers.retain(|(i, _)| i != id);
        self.makers.push((id.to_string(), make));
        self
    }

    /// The ids that this loader can make.
    pub fn ids(&self) -> Vec<&str> {
        self.makers.iter().map(|(i, _)| i.as_str()).collect()
    }
}

impl Default for BuiltinLoader {
    fn default() -> Self {
        BuiltinLoader::new()
    }
}

impl Loader for BuiltinLoader {
    fn runtime(&self) -> Runtime {
        Runtime::Builtin
    }

    fn load(&self, package: &Package) -> Result<PluginBox, Failure> {
        let id = package.id();
        self.makers
            .iter()
            .find(|(i, _)| i == id)
            .map(|(_, make)| make())
            .ok_or_else(|| {
                Failure::new(
                    "no-builtin",
                    format!("This app has no builtin code for the plugin `{id}`."),
                )
            })
    }
}

/// The plugin of a package without code (runtime `none`): only SCAD, data and templates.
///
/// `describe` gives the settings of the manifest. `analyze` gives nothing. The other calls give a failure.
#[derive(Clone, Debug)]
pub struct NoCode {
    settings: Vec<cgeocad_plugin_api::Setting>,
}

impl NoCode {
    /// The plugin of a package.
    pub fn new(package: &Package) -> NoCode {
        NoCode {
            settings: package.manifest.settings.clone(),
        }
    }
}

fn no_code(what: &str, id: &str) -> Failure {
    Failure::new(
        "no-code",
        format!("This plugin has no code, so it has no {what} `{id}`."),
    )
}

impl Plugin for NoCode {
    fn describe(&mut self) -> Value {
        json!({ "settings": self.settings, "kinds": {} })
    }

    fn analyze(&mut self, _: &mut dyn Host, _: &[Fact], _: &Value) -> Result<Analysis, Failure> {
        Ok(Analysis::default())
    }

    fn panel(&mut self, _: &mut dyn Host, id: &str, _: &Value) -> Result<Value, Failure> {
        Err(no_code("panel", id))
    }

    fn event(
        &mut self,
        _: &mut dyn Host,
        id: &str,
        _: &Value,
        _: &Value,
    ) -> Result<Value, Failure> {
        Err(no_code("panel", id))
    }

    fn act(&mut self, _: &mut dyn Host, id: &str, _: &Value) -> Result<Value, Failure> {
        Err(no_code("action", id))
    }

    fn document(&mut self, _: &mut dyn Host, id: &str, _: &Value) -> Result<Value, Failure> {
        Err(no_code("document", id))
    }
}
