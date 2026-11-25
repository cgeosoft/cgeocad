//! The compiled form of a module: the file format, the cache key and the disk cache.
//!
//! A compiled file is: the 8 bytes `CGEOCADCW1`, the SHA-256 of the WASM module (32 bytes), the SHA-256 of the
//! machine code (32 bytes), then the machine code that `wasmtime` made. The loader checks the hash of the machine
//! code before it gives the bytes to `wasmtime`. A changed byte thus gives a refusal (and a new compile when the
//! `compile` feature is on), never a load of changed code.
//!
//! The hash finds faults of the disk and partial writes. It does not stop a program that can write to the cache
//! folder: such a program can also change the app itself.

use cgeocad_plugin_sdk::hash::{hex, sha256};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"CGEOCDW1";
const HEAD: usize = 8 + 32 + 32;

/// The `wasmtime` version that this crate uses. It is a part of the cache key. `wasmtime` also checks its own
/// version when it loads a compiled module.
pub const WASMTIME_VERSION: &str = "51.0.0";

/// Puts the header in front of machine code.
#[cfg_attr(not(feature = "compile"), allow(dead_code))]
pub(crate) fn frame(module_sha: &[u8; 32], code: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEAD + code.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(module_sha);
    out.extend_from_slice(&sha256(code));
    out.extend_from_slice(code);
    out
}

/// What is wrong with a compiled file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Bad {
    /// The file does not start with the header.
    Header,
    /// The machine code does not have the hash of the header.
    Hash,
}

/// Checks a compiled file. Gives the SHA-256 of the WASM module and the machine code.
pub(crate) fn unframe(bytes: &[u8]) -> Result<([u8; 32], &[u8]), Bad> {
    if bytes.len() < HEAD || &bytes[..8] != MAGIC {
        return Err(Bad::Header);
    }
    let mut module = [0u8; 32];
    module.copy_from_slice(&bytes[8..40]);
    let code = &bytes[HEAD..];
    if sha256(code)[..] != bytes[40..72] {
        return Err(Bad::Hash);
    }
    Ok((module, code))
}

/// The file name of the cache entry of a module: its SHA-256, the `wasmtime` version, the target and the engine
/// settings that change the machine code.
pub(crate) fn key(module_sha: &[u8; 32], fuel: bool) -> String {
    format!(
        "{}-wasmtime{}-{}-{}-{}.cwasm",
        hex(module_sha),
        WASMTIME_VERSION,
        std::env::consts::ARCH,
        std::env::consts::OS,
        if fuel { "fuel" } else { "epoch" }
    )
}

/// The disk cache of compiled modules, in a folder of the caller.
#[derive(Clone, Debug)]
pub(crate) struct DiskCache {
    pub(crate) dir: PathBuf,
}

impl DiskCache {
    pub(crate) fn path(&self, key: &str) -> PathBuf {
        self.dir.join(key)
    }

    /// The bytes of an entry, if it exists.
    pub(crate) fn get(&self, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(key)).ok()
    }

    /// Writes an entry. A fault of the disk is not an error: the next load compiles again.
    #[cfg_attr(not(feature = "compile"), allow(dead_code))]
    pub(crate) fn put(&self, key: &str, bytes: &[u8]) {
        let _ = write_atomic(&self.dir, &self.path(key), bytes);
    }

    /// Removes an entry. A missing entry is not an error.
    pub(crate) fn remove(&self, key: &str) {
        let _ = std::fs::remove_file(self.path(key));
    }
}

/// Writes a file through a file with a temporary name in the same folder, so that a reader never sees a part.
#[cfg_attr(not(feature = "compile"), allow(dead_code))]
fn write_atomic(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("entry");
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}
