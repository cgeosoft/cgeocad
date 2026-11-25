//! The `wasm` loader of the plugin host: it reads `plugin.wasm` of a package and makes a [`crate::WasmPlugin`].

use crate::loader::{Loader, Options};
use cgeocad_plugin_api::{Failure, Runtime};
use cgeocad_plugin_host::{Package, PluginBox};
use std::sync::OnceLock;

/// The [`cgeocad_plugin_host::Loader`] of the runtime `wasm`.
///
/// It makes the engine and the ticker thread on the first `load`, so a session that uses no WASM plugin pays
/// nothing. All hosts of the app can share one `HostLoader` (see `cgeocad_plugin_host::register_loader`): then they
/// share the engine and the compiled modules.
pub struct HostLoader {
    options: Options,
    loader: OnceLock<Result<Loader, Failure>>,
}

impl HostLoader {
    /// A loader with these options. Nothing starts yet.
    pub fn new(options: Options) -> HostLoader {
        HostLoader {
            options,
            loader: OnceLock::new(),
        }
    }

    /// `true` when the engine runs: a WASM plugin was loaded.
    pub fn started(&self) -> bool {
        self.loader.get().is_some()
    }

    fn loader(&self) -> Result<&Loader, Failure> {
        self.loader
            .get_or_init(|| Loader::new(self.options.clone()))
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl cgeocad_plugin_host::Loader for HostLoader {
    fn runtime(&self) -> Runtime {
        Runtime::Wasm
    }

    fn load(&self, package: &Package) -> Result<PluginBox, Failure> {
        let wasm = package.files.read("plugin.wasm").ok_or_else(|| {
            Failure::new(
                "no-module",
                format!("The package of `{}` has no plugin.wasm.", package.id()),
            )
        })?;
        Ok(Box::new(self.loader()?.load(&wasm, &package.manifest)?))
    }
}
