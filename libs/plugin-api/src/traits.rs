//! The `host` and `plugin` interfaces of the contract.

use crate::types::{Analysis, Fact, Failure, Mesh, Reshaped};
use serde_json::Value;

/// What the host gives to a plugin. This is the `host` interface of the WIT file.
///
/// A builtin plugin gets the host as a parameter of each call. A WASM plugin gets the same functions as imports.
pub trait Host {
    /// Writes a line to the log of the plugin.
    fn log(&mut self, text: &str);
    /// Tells how much of a long task is done, from 0 to 1. Gives `false` when the user cancelled the task.
    fn progress(&mut self, done: f32) -> bool;
    /// Reads a value that the plugin stored before.
    fn store_get(&mut self, key: &str) -> Option<Value>;
    /// Stores a value for the plugin.
    fn store_set(&mut self, key: &str, value: Value);
    /// Gives the mesh of a shape hash of a fact.
    fn shape_mesh(&mut self, shape: &str) -> Result<Mesh, Failure>;
    /// Builds OpenSCAD source with the meshes as input. Only for plugins with the `engine` permission.
    fn build_scad(&mut self, source: &str, meshes: &[Mesh]) -> Result<Mesh, Failure>;
    /// Gets the bytes at a URL. Only for the host names in the `net` permission.
    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, Failure>;
}

/// The code of a plugin. This is the `plugin` interface of the WIT file.
///
/// The JSON values have the shapes of the types of this crate. `analyze` must be pure: the same facts and settings
/// give the same result.
pub trait Plugin {
    /// Gives the settings and the mark kinds of the plugin, in the shape of [`crate::Describe`].
    fn describe(&mut self) -> Value;
    /// Reads the facts and gives rows, findings and overlays.
    fn analyze(
        &mut self,
        host: &mut dyn Host,
        facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, Failure>;
    /// Gives the widget tree of a tab, card or window, in the shape of [`crate::Panel`].
    fn panel(&mut self, host: &mut dyn Host, id: &str, state: &Value) -> Result<Value, Failure>;
    /// Handles an event of a widget, in the shape of [`crate::Event`]. Gives the new widget tree.
    fn event(
        &mut self,
        host: &mut dyn Host,
        id: &str,
        event: &Value,
        state: &Value,
    ) -> Result<Value, Failure>;
    /// Runs an action of the manifest.
    fn act(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure>;
    /// Makes a document of the manifest as drawing pages.
    fn document(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure>;
    /// Changes the mesh of an object with the steps of this plugin. The host calls it only for a plugin with
    /// `reshape = true` in its manifest, after the OpenSCAD build. `input` has the keys `steps`, `facts`, `values`
    /// and `settings`. It must be pure: the same mesh and input give the same result.
    fn reshape(
        &mut self,
        _host: &mut dyn Host,
        _mesh: &Mesh,
        _input: &Value,
    ) -> Result<Reshaped, Failure> {
        Err(Failure::new("no-reshape", "This plugin does not change meshes."))
    }
}

/// A host that does nothing. Use it for plugins that need no host function, and in tests.
///
/// `progress` always gives `true`. The store is always empty. The other functions give a failure.
#[derive(Clone, Copy, Debug, Default)]
pub struct NullHost;

impl Host for NullHost {
    fn log(&mut self, _text: &str) {}

    fn progress(&mut self, _done: f32) -> bool {
        true
    }

    fn store_get(&mut self, _key: &str) -> Option<Value> {
        None
    }

    fn store_set(&mut self, _key: &str, _value: Value) {}

    fn shape_mesh(&mut self, _shape: &str) -> Result<Mesh, Failure> {
        Err(Failure::new("no-host", "This host has no meshes."))
    }

    fn build_scad(&mut self, _source: &str, _meshes: &[Mesh]) -> Result<Mesh, Failure> {
        Err(Failure::new("no-host", "This host cannot build OpenSCAD."))
    }

    fn fetch(&mut self, _url: &str) -> Result<Vec<u8>, Failure> {
        Err(Failure::new("no-host", "This host has no network."))
    }
}
