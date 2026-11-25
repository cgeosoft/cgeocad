//! The error of the store.

use std::fmt;

/// An error of the store: a short code that does not change, and a text for the user in English.
///
/// | Code | Meaning |
/// |---|---|
/// | `index` | The index file is not correct |
/// | `not-found` | The index or the store has no such plugin or version |
/// | `fetch` | The download failed |
/// | `size` | The package has another size than the index says |
/// | `hash` | The package has another SHA-256 than the index says: a changed byte |
/// | `signature` | The signature is missing or wrong |
/// | `key` | The package is signed with another key |
/// | `package` | The package file is not correct |
/// | `manifest` | The manifest is not correct or does not agree with the index |
/// | `contract` | The plugin needs another contract version |
/// | `scad` | The SCAD library uses files outside its folder |
/// | `exists` | The version is installed already with other content |
/// | `io` | A file operation failed |
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError {
    /// The code.
    pub code: &'static str,
    /// The text for the user.
    pub text: String,
}

impl StoreError {
    /// Makes an error.
    pub fn new(code: &'static str, text: impl Into<String>) -> StoreError {
        StoreError {
            code,
            text: text.into(),
        }
    }

    pub(crate) fn io(what: &str, e: impl fmt::Display) -> StoreError {
        StoreError::new("io", format!("{what}: {e}"))
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.text)
    }
}

impl std::error::Error for StoreError {}
