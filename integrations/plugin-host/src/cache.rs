//! The analysis cache. `analyze` is pure: the same plugin version, facts and settings give the same result.

use cgeocad_plugin_api::{Analysis, Fact};
use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

/// The results that the cache keeps for each plugin.
pub const PER_PLUGIN: usize = 8;

/// The key text of one analysis.
pub fn key_text(version: &str, facts: &[Fact], settings: &Value) -> String {
    let facts = serde_json::to_string(facts).unwrap_or_default();
    format!("{version}\n{settings}\n{facts}")
}

fn hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// The last results of each plugin, by the hash of the key text.
#[derive(Clone, Debug, Default)]
pub struct AnalysisCache {
    entries: HashMap<String, VecDeque<(u64, String, Analysis)>>,
    hits: u64,
    misses: u64,
}

impl AnalysisCache {
    /// The result for a key text, if the cache has it.
    pub fn get(&mut self, plugin: &str, key: &str) -> Option<Analysis> {
        let h = hash(key);
        let found = self
            .entries
            .get(plugin)
            .and_then(|l| l.iter().find(|(x, k, _)| *x == h && k == key))
            .map(|e| e.2.clone());
        match found {
            Some(_) => self.hits += 1,
            None => self.misses += 1,
        }
        found
    }

    /// Keeps a result. The oldest result of the plugin goes out when it has [`PER_PLUGIN`].
    pub fn put(&mut self, plugin: &str, key: String, analysis: Analysis) {
        let l = self.entries.entry(plugin.to_string()).or_default();
        let h = hash(&key);
        l.retain(|(x, k, _)| !(*x == h && *k == key));
        l.push_back((h, key, analysis));
        while l.len() > PER_PLUGIN {
            l.pop_front();
        }
    }

    /// Removes the results of a plugin, for example after a restart.
    pub fn clear(&mut self, plugin: &str) {
        self.entries.remove(plugin);
    }

    /// The number of answers from the cache, and the number of calls of `analyze`.
    pub fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }
}
