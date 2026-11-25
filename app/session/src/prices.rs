//! The store of the plugins for one model, with the two price books
//! (PLAN.md, section 12, "Price book").
//!
//! - The keys `prices/user` and `prices/project` of the plugin
//!   `price-list` are the texts of two files: `prices.yml` in the config
//!   folder (the user book) and `prices.yml` next to the model (the project
//!   book). A read gives the text of the file now. A write writes the file.
//! - Each write of a book keeps the old text for one undo step.
//! - All other keys are in a JSON file of the config folder, one for each
//!   model: `<config>/stores/<hash of the model path>.json`.

use cocad_plugin_host::{FileStore, MemoryStore, Store};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The plugin that owns the price books.
pub const PRICE_PLUGIN: &str = "price-list";
/// The store key of the user book.
pub const USER_KEY: &str = "prices/user";
/// The store key of the project book.
pub const PROJECT_KEY: &str = "prices/project";

/// The old text of a book before the last change.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    /// The file of the book.
    pub path: PathBuf,
    /// The text before the change. `None`: the file did not exist.
    pub old: Option<String>,
}

enum Values {
    File(FileStore),
    Memory(MemoryStore),
}

struct Inner {
    values: Values,
    user: Option<PathBuf>,
    project: Option<PathBuf>,
    undo: Option<Undo>,
    error: Option<String>,
    revision: u64,
}

/// The store of one model. Clones share the same data, so that the app
/// keeps one clone for the undo and gives one to the host.
#[derive(Clone)]
pub struct ModelStore {
    inner: Arc<Mutex<Inner>>,
}

/// The user book: `prices.yml` in the config folder.
pub fn user_book() -> Option<PathBuf> {
    Some(cocad_store::config_dir()?.join("prices.yml"))
}

/// The project book of a model: `prices.yml` next to it.
pub fn project_book(model: &Path) -> Option<PathBuf> {
    let abs = cocad_openscad::absolute(model).ok()?;
    Some(abs.parent()?.join("prices.yml"))
}

fn store_file(model: &Path) -> Option<PathBuf> {
    let abs = cocad_openscad::absolute(model).ok()?;
    let hash = cocad_model_tree::shape_hash(&abs.to_string_lossy());
    Some(
        cocad_store::config_dir()?
            .join("stores")
            .join(format!("{}.json", &hash[..16])),
    )
}

impl ModelStore {
    /// The store of the model `file`.
    pub fn open(file: &Path) -> ModelStore {
        let values = match store_file(file) {
            Some(p) => Values::File(FileStore::open(p)),
            None => Values::Memory(MemoryStore::default()),
        };
        ModelStore::with(values, user_book(), project_book(file))
    }

    /// A store in memory with the given book files, for tests and for a
    /// run without a config folder.
    pub fn with_books(user: Option<PathBuf>, project: Option<PathBuf>) -> ModelStore {
        ModelStore::with(Values::Memory(MemoryStore::default()), user, project)
    }

    fn with(values: Values, user: Option<PathBuf>, project: Option<PathBuf>) -> ModelStore {
        ModelStore {
            inner: Arc::new(Mutex::new(Inner {
                values,
                user,
                project,
                undo: None,
                error: None,
                revision: 0,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The old text of the last change of a book, if there is one.
    pub fn undo(&self) -> Option<Undo> {
        self.lock().undo.clone()
    }

    /// Writes the old text of the last change back. Gives the file.
    pub fn apply_undo(&self) -> Result<PathBuf, String> {
        let mut inner = self.lock();
        let u = inner.undo.take().ok_or("Nothing to undo.")?;
        let r = match &u.old {
            Some(t) => std::fs::write(&u.path, t),
            None => std::fs::remove_file(&u.path),
        };
        r.map_err(|e| format!("{}: {e}", u.path.display()))?;
        inner.revision += 1;
        Ok(u.path)
    }

    /// A number that grows with each change of a book file by the store.
    pub fn revision(&self) -> u64 {
        self.lock().revision
    }

    /// The last error of a write, if there is one.
    pub fn error(&self) -> Option<String> {
        self.lock().error.clone()
    }

    /// The files of the user book and the project book.
    pub fn books(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        let i = self.lock();
        (i.user.clone(), i.project.clone())
    }
}

fn book_path(inner: &Inner, plugin: &str, key: &str) -> Option<PathBuf> {
    if plugin != PRICE_PLUGIN {
        return None;
    }
    match key {
        USER_KEY => inner.user.clone(),
        PROJECT_KEY => inner.project.clone(),
        _ => None,
    }
}

impl Store for ModelStore {
    fn get(&self, plugin: &str, key: &str) -> Option<Value> {
        let inner = self.lock();
        if let Some(p) = book_path(&inner, plugin, key) {
            return std::fs::read_to_string(p).ok().map(Value::String);
        }
        if plugin == PRICE_PLUGIN && (key == USER_KEY || key == PROJECT_KEY) {
            return None;
        }
        match &inner.values {
            Values::File(f) => f.get(plugin, key),
            Values::Memory(m) => m.get(plugin, key),
        }
    }

    fn set(&mut self, plugin: &str, key: &str, value: Value) {
        let mut inner = self.lock();
        if let Some(path) = book_path(&inner, plugin, key) {
            // A book is never removed by a plugin: no text, no change.
            let Some(text) = value.as_str() else { return };
            let old = std::fs::read_to_string(&path).ok();
            if old.as_deref() == Some(text) {
                return;
            }
            let r = (|| {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&path, text)
            })();
            match r {
                Ok(()) => {
                    inner.undo = Some(Undo { path, old });
                    inner.error = None;
                    inner.revision += 1;
                }
                Err(e) => inner.error = Some(format!("{}: {e}", path.display())),
            }
            return;
        }
        match &mut inner.values {
            Values::File(f) => f.set(plugin, key, value),
            Values::Memory(m) => m.set(plugin, key, value),
        }
    }
}
