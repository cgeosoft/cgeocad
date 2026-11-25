//! What the app adds to each host at the start: more loaders (the `wasm` loader) and package sources (the
//! installed plugins of the store, a plugin folder of `cgeocad plugin dev`).
//!
//! The app calls [`register_loader`] and [`register_package_source`] one time, before it makes a host.
//! [`crate::PluginHost::builtin`] then gives each new host these loaders and sources. A loader must not load
//! code before its first `load` call, so that the start of the app does not change.
//!
//! A package source gives the package of an exact plugin version. [`crate::PluginHost::set_included`] asks the
//! sources when the model or project names a version that the host does not have. The builtin version wins when
//! it is the named version.

use crate::loader::{Loader, PluginBox};
use crate::registry::Package;
use cgeocad_plugin_api::{Failure, Runtime};
use std::sync::{Arc, RwLock};

/// Gives the package of a plugin id and an exact version, or `None`.
pub type PackageSource = Arc<dyn Fn(&str, &str) -> Option<Package> + Send + Sync>;

#[derive(Default)]
struct Setup {
    loaders: Vec<Arc<dyn Loader>>,
    sources: Vec<PackageSource>,
}

static SETUP: RwLock<Setup> = RwLock::new(Setup {
    loaders: Vec::new(),
    sources: Vec::new(),
});

/// Adds a loader to all hosts that are made after this call. A loader of the same runtime replaces the old one.
pub fn register_loader(loader: Arc<dyn Loader>) {
    let mut s = SETUP.write().unwrap_or_else(|e| e.into_inner());
    let runtime = loader.runtime();
    s.loaders.retain(|l| l.runtime() != runtime);
    s.loaders.push(loader);
}

/// Adds a package source to all hosts. A source that was added later is asked first.
pub fn register_package_source(source: PackageSource) {
    let mut s = SETUP.write().unwrap_or_else(|e| e.into_inner());
    s.sources.insert(0, source);
}

/// Removes all registered loaders and sources. For tests.
pub fn clear_setup() {
    let mut s = SETUP.write().unwrap_or_else(|e| e.into_inner());
    s.loaders.clear();
    s.sources.clear();
}

/// The registered loaders and sources.
pub(crate) fn registered() -> (Vec<Arc<dyn Loader>>, Vec<PackageSource>) {
    let s = SETUP.read().unwrap_or_else(|e| e.into_inner());
    (s.loaders.clone(), s.sources.clone())
}

/// A shared loader as a loader of one host.
pub(crate) struct Shared(pub(crate) Arc<dyn Loader>);

impl Loader for Shared {
    fn runtime(&self) -> Runtime {
        self.0.runtime()
    }

    fn load(&self, package: &Package) -> Result<PluginBox, Failure> {
        self.0.load(package)
    }
}
