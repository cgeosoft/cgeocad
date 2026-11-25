//! The [`Host`] functions that a plugin gets: log, progress with cancel, a key-value store, meshes, OpenSCAD
//! builds and fetch.
//!
//! The host has no network and no OpenSCAD code. The app gives these as [`Callbacks`]. `build_scad` needs the
//! permission `engine`, and `fetch` needs the host name of the URL in the permission `net`.

use cgeocad_plugin_api::manifest::Permissions;
use cgeocad_plugin_api::{Failure, Host, Mesh};
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The values that plugins store, by plugin id and key.
pub trait Store: Send {
    /// The value of a key of a plugin.
    fn get(&self, plugin: &str, key: &str) -> Option<Value>;
    /// Sets the value of a key of a plugin. `Value::Null` removes it.
    fn set(&mut self, plugin: &str, key: &str, value: Value);
}

/// A store in memory.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    /// `{ plugin: { key: value } }`.
    pub values: Map<String, Value>,
}

impl Store for MemoryStore {
    fn get(&self, plugin: &str, key: &str) -> Option<Value> {
        self.values.get(plugin)?.get(key).cloned()
    }

    fn set(&mut self, plugin: &str, key: &str, value: Value) {
        let entry = self
            .values
            .entry(plugin.to_string())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let Some(map) = entry.as_object_mut() else {
            return;
        };
        if value.is_null() {
            map.remove(key);
        } else {
            map.insert(key.to_string(), value);
        }
    }
}

/// A store in one JSON file, for one project or model. The caller selects the path, for example
/// `<model>.cgeocad-store.json` or a file in the cache folder. Each change writes the file.
#[derive(Clone, Debug)]
pub struct FileStore {
    path: PathBuf,
    memory: MemoryStore,
    /// The last write error, if there is one.
    pub error: Option<String>,
}

impl FileStore {
    /// Opens the store of a file. A missing file or a file that does not read gives an empty store.
    pub fn open(path: impl Into<PathBuf>) -> FileStore {
        let path = path.into();
        let values = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        FileStore {
            path,
            memory: MemoryStore { values },
            error: None,
        }
    }

    /// The path of the file.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    fn save(&mut self) {
        let text = serde_json::to_string_pretty(&Value::Object(self.memory.values.clone()))
            .unwrap_or_default();
        let tmp = crate::library::temp_path(&self.path);
        let r = (|| {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(&tmp, text)?;
            std::fs::rename(&tmp, &self.path)
        })();
        self.error = r.err().map(|e| format!("{}: {e}", self.path.display()));
    }
}

impl Store for FileStore {
    fn get(&self, plugin: &str, key: &str) -> Option<Value> {
        self.memory.get(plugin, key)
    }

    fn set(&mut self, plugin: &str, key: &str, value: Value) {
        if self.memory.get(plugin, key).as_ref() == Some(&value) {
            return;
        }
        self.memory.set(plugin, key, value);
        self.save();
    }
}

/// A callback that gives the mesh of a shape hash.
pub type ShapeMeshFn = Box<dyn Fn(&str) -> Result<Mesh, Failure> + Send + Sync>;
/// A callback that builds OpenSCAD source with meshes as input.
pub type BuildScadFn = Box<dyn Fn(&str, &[Mesh]) -> Result<Mesh, Failure> + Send + Sync>;
/// A callback that gets the bytes of a URL.
pub type FetchFn = Box<dyn Fn(&str) -> Result<Vec<u8>, Failure> + Send + Sync>;
/// A callback that gets each log line of a plugin: plugin id and text.
pub type LogFn = Box<dyn Fn(&str, &str) + Send + Sync>;

/// The functions of the app that plugins can use through the host. A missing callback gives a failure.
#[derive(Default)]
pub struct Callbacks {
    /// Gives the mesh of a shape (`shape_mesh`).
    pub shape_mesh: Option<ShapeMeshFn>,
    /// Builds OpenSCAD source (`build_scad`).
    pub build_scad: Option<BuildScadFn>,
    /// Gets a URL (`fetch`). The host checks the permission first.
    pub fetch: Option<FetchFn>,
    /// Gets the log lines.
    pub log: Option<LogFn>,
}

/// The progress of the running call, and the cancel flag. The app can read and cancel from another thread.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU32,
    cancel: AtomicBool,
}

impl Progress {
    /// How much of the task is done, from 0 to 1.
    pub fn done(&self) -> f32 {
        f32::from_bits(self.done.load(Ordering::Relaxed))
    }

    /// Asks the running task to stop.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Tells if the user cancelled.
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Clears the progress and the cancel flag before a new call.
    pub fn reset(&self) {
        self.done.store(0f32.to_bits(), Ordering::Relaxed);
        self.cancel.store(false, Ordering::Relaxed);
    }

    fn set(&self, done: f32) {
        let d = if done.is_finite() {
            done.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.done.store(d.to_bits(), Ordering::Relaxed);
    }
}

/// The host name of an `http` or `https` URL, in lower case, without the port and the user.
pub fn url_host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let auth = rest.split(['/', '?', '#']).next()?;
    let host = auth.rsplit('@').next()?;
    let host = if let Some(h) = host.strip_prefix('[') {
        h.split(']').next()?
    } else {
        host.split(':').next()?
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Tells if the permissions let a plugin fetch a URL: its host name is in `net`.
pub fn may_fetch(permissions: &Permissions, url: &str) -> bool {
    let Some(host) = url_host(url) else {
        return false;
    };
    permissions
        .net
        .iter()
        .any(|n| n.trim().eq_ignore_ascii_case(&host))
}

/// The most lines that the log of one plugin keeps.
pub const LOG_LINES: usize = 500;

/// The host of one call of one plugin.
pub struct Services<'a> {
    /// The plugin id.
    pub plugin: &'a str,
    /// The permissions of its manifest.
    pub permissions: &'a Permissions,
    /// The store.
    pub store: &'a mut dyn Store,
    /// The callbacks of the app.
    pub callbacks: &'a Callbacks,
    /// The log of the plugin.
    pub log: &'a mut Vec<String>,
    /// The progress.
    pub progress: &'a Progress,
}

impl Host for Services<'_> {
    fn log(&mut self, text: &str) {
        if let Some(f) = &self.callbacks.log {
            f(self.plugin, text);
        }
        self.log.push(text.to_string());
        if self.log.len() > LOG_LINES {
            let n = self.log.len() - LOG_LINES;
            self.log.drain(..n);
        }
    }

    fn progress(&mut self, done: f32) -> bool {
        self.progress.set(done);
        !self.progress.cancelled()
    }

    fn store_get(&mut self, key: &str) -> Option<Value> {
        self.store.get(self.plugin, key)
    }

    fn store_set(&mut self, key: &str, value: Value) {
        self.store.set(self.plugin, key, value);
    }

    fn shape_mesh(&mut self, shape: &str) -> Result<Mesh, Failure> {
        match &self.callbacks.shape_mesh {
            Some(f) => f(shape),
            None => Err(Failure::new(
                "no-mesh",
                "The host has no mesh of this shape.",
            )),
        }
    }

    fn build_scad(&mut self, source: &str, meshes: &[Mesh]) -> Result<Mesh, Failure> {
        if !self.permissions.engine {
            return Err(Failure::new(
                "no-permission",
                "This plugin has no permission to run OpenSCAD (engine).",
            ));
        }
        match &self.callbacks.build_scad {
            Some(f) => f(source, meshes),
            None => Err(Failure::new(
                "no-engine",
                "The host cannot build OpenSCAD now.",
            )),
        }
    }

    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, Failure> {
        if !may_fetch(self.permissions, url) {
            return Err(Failure::new(
                "no-permission",
                format!("This plugin has no permission to fetch {url}."),
            ));
        }
        match &self.callbacks.fetch {
            Some(f) => f(url),
            None => Err(Failure::new("no-network", "The host has no network.")),
        }
    }
}
