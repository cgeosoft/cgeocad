//! The state of each opened model, in `<config>/models.json`. The key is
//! the model path. The file keeps the `MAX` models that were used last.
//! The app writes and reads the keys of each state.

use serde_json::{Map, Value as Json};
use std::path::{Path, PathBuf};

const MAX: usize = 100;

fn file() -> Option<PathBuf> {
    Some(crate::config_dir()?.join("models.json"))
}

fn key(scad: &Path) -> String {
    scad.canonicalize()
        .unwrap_or_else(|_| scad.to_path_buf())
        .display()
        .to_string()
}

fn read_all() -> Map<String, Json> {
    file()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<Json>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// The stored state of `scad`.
pub fn load(scad: &Path) -> Option<Map<String, Json>> {
    read_all().get(&key(scad))?.as_object().cloned()
}

/// `all` with `state` for `key` as the newest entry (the last), cut to `MAX`.
fn merged(mut all: Map<String, Json>, key: String, state: Map<String, Json>) -> Map<String, Json> {
    all.shift_remove(&key);
    all.insert(key, Json::Object(state));
    let extra = all.len().saturating_sub(MAX);
    all.into_iter().skip(extra).collect()
}

/// Writes `state` as the newest state of `scad`.
pub fn store(scad: &Path, state: Map<String, Json>) {
    let Some(file) = file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let all = merged(read_all(), key(scad), state);
    if let Ok(text) = serde_json::to_string_pretty(&Json::Object(all)) {
        let _ = std::fs::write(file, text + "\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_last_capped() {
        let mut all = Map::new();
        for n in 0..MAX + 5 {
            all = merged(all, format!("/m/{n}.scad"), Map::new());
        }
        assert_eq!(all.len(), MAX);
        assert!(!all.contains_key("/m/0.scad"));
        all = merged(all, "/m/10.scad".into(), Map::new());
        assert_eq!(all.len(), MAX);
        assert_eq!(all.keys().next_back().unwrap(), "/m/10.scad");
    }
}
