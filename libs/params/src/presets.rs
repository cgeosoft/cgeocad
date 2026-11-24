//! Parameter sets: the `sets` block of the model definition `<model>.yml`
//! (see `definition.rs`). This part applies a set to the parameters. The
//! app reads and writes the files.

use crate::definition::{self, SetDef};
use crate::params::{Param, Value};

/// The set to load when a model opens: the set that was active last
/// (`last`), else the first set of `sets`. `None` is Model defaults. `last`
/// is `None` when there is no record, `Some(None)` for Model defaults.
pub fn choose(last: Option<Option<String>>, sets: &[String]) -> Option<String> {
    match last {
        Some(None) => None,
        Some(Some(n)) if sets.contains(&n) => Some(n),
        _ => sets.first().cloned(),
    }
}

/// The value as the Customizer writes it: strings bare, the rest as source.
pub fn to_text(v: &Value) -> String {
    match v {
        Value::Str(s) => s.clone(),
        v => v.to_scad(),
    }
}

/// Applies `set`. Values of parameters that are not in the set go back to
/// the file defaults. Returns the names that could not be applied.
pub fn apply_set(set: &SetDef, params: &mut [Param]) -> Vec<String> {
    let mut skipped = Vec::new();
    for p in params.iter_mut() {
        p.value = p.default.clone();
    }
    for (key, raw) in &set.values {
        let Some(text) = definition::value_text(raw) else {
            skipped.push(key.clone());
            continue;
        };
        match params.iter_mut().find(|p| &p.name == key) {
            Some(p) => {
                if !crate::params::set_from_text(p, &text) {
                    skipped.push(key.clone());
                }
            }
            None => skipped.push(key.clone()),
        }
    }
    skipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoload_choice() {
        let sets = ["big".to_string(), "small".to_string()];
        let s = |n: &str| Some(n.to_string());
        // No record: the first set.
        assert_eq!(choose(None, &sets), s("big"));
        // The last active set, when it is still in the file.
        assert_eq!(choose(Some(s("small")), &sets), s("small"));
        assert_eq!(choose(Some(s("gone")), &sets), s("big"));
        // Model defaults was active last.
        assert_eq!(choose(Some(None), &sets), None);
        assert_eq!(choose(None, &[]), None);
    }
}
