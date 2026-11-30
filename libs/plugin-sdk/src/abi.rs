//! The guest ABI, version [`ABI_VERSION`]: the names, numbers and byte shapes that the host and a WASM plugin
//! agree on. The crate docs describe the ABI in full.
//!
//! This module is the same on all targets. The host (`cgeocad-plugin-wasm`) uses it to make requests and to read
//! replies. The guest uses it through [`crate::dispatch`].

use cgeocad_plugin_api::{Fact, Failure, Mesh};
use serde::Serialize;
use serde_json::Value;

/// The version of the guest ABI. The export [`EXPORT_ABI`] gives it.
pub const ABI_VERSION: u32 = 1;

/// The module name of all host imports.
pub const IMPORT_MODULE: &str = "cgeocad";

/// Export: the linear memory of the module.
pub const EXPORT_MEMORY: &str = "memory";
/// Export: `cgeocad_abi() -> i32`. Gives [`ABI_VERSION`].
pub const EXPORT_ABI: &str = "cgeocad_abi";
/// Export: `cgeocad_alloc(len: i32) -> i32`. Gives a buffer of `len` bytes, or 0 when there is no memory.
pub const EXPORT_ALLOC: &str = "cgeocad_alloc";
/// Export: `cgeocad_free(ptr: i32, len: i32)`. Releases a buffer of `cgeocad_alloc` or of a reply.
pub const EXPORT_FREE: &str = "cgeocad_free";
/// Export: `cgeocad_call(op: i32, ptr: i32, len: i32) -> i64`. Runs one function of the contract.
///
/// The input buffer must come from `cgeocad_alloc`. The guest owns it after the call and releases it. The result is
/// a packed pointer and length (see [`pack`]) of the reply. The host releases the reply with `cgeocad_free`.
pub const EXPORT_CALL: &str = "cgeocad_call";

/// Import `log(ptr: i32, len: i32)`: UTF-8 text.
pub const IMPORT_LOG: &str = "log";
/// Import `progress(done: f32) -> i32`: 1 to go on, 0 when the user cancelled.
pub const IMPORT_PROGRESS: &str = "progress";
/// Import `store_get(ptr: i32, len: i32) -> i64`: the key as UTF-8. Gives 0 (no value) or a packed buffer with
/// the JSON text of the value.
pub const IMPORT_STORE_GET: &str = "store_get";
/// Import `store_set(key_ptr: i32, key_len: i32, value_ptr: i32, value_len: i32)`: the key and the JSON text.
pub const IMPORT_STORE_SET: &str = "store_set";
/// Import `shape_mesh(ptr: i32, len: i32) -> i64`: the shape hash. Gives a packed reply buffer with a [`Mesh`]
/// (see [`TAG_OK`]).
///
/// [`Mesh`]: cgeocad_plugin_api::Mesh
pub const IMPORT_SHAPE_MESH: &str = "shape_mesh";
/// Import `build_scad(ptr: i32, len: i32) -> i64`: the JSON text `{ "source": "...", "meshes": [...] }`. Gives a
/// packed reply buffer with a mesh.
pub const IMPORT_BUILD_SCAD: &str = "build_scad";
/// Import `fetch(ptr: i32, len: i32) -> i64`: the URL as UTF-8. Gives a packed reply buffer. After
/// [`TAG_OK`] come the raw bytes, not JSON.
pub const IMPORT_FETCH: &str = "fetch";

/// The first byte of a reply: the call worked. The JSON value (or the raw bytes of `fetch`) follows.
pub const TAG_OK: u8 = 0;
/// The first byte of a reply: the call failed. The JSON text of a [`Failure`] follows.
pub const TAG_ERR: u8 = 1;

/// The numbers of the functions of the `plugin` interface, for `cgeocad_call`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Op {
    /// `describe`. Input `{}`. Reply: the JSON of the describe shape.
    Describe = 1,
    /// `analyze`. Input `{ "facts": [...], "settings": ... }`. Reply: an `Analysis`.
    Analyze = 2,
    /// `panel`. Input `{ "id": "...", "state": ... }`. Reply: a widget tree.
    Panel = 3,
    /// `event`. Input `{ "id": "...", "event": ..., "state": ... }`. Reply: a widget tree.
    Event = 4,
    /// `act`. Input `{ "id": "...", "input": ... }`. Reply: a JSON value.
    Act = 5,
    /// `document`. Input `{ "id": "...", "input": ... }`. Reply: drawing pages.
    Document = 6,
    /// `reshape`. Input `{ "mesh": ..., "input": ... }`. Reply: a `Reshaped`. Only for a plugin with
    /// `reshape = true`. A module without it answers with a failure of the code `abi`.
    Reshape = 7,
}

impl Op {
    /// The op of a number, if it is one.
    pub fn from_u32(n: u32) -> Option<Op> {
        Some(match n {
            1 => Op::Describe,
            2 => Op::Analyze,
            3 => Op::Panel,
            4 => Op::Event,
            5 => Op::Act,
            6 => Op::Document,
            7 => Op::Reshape,
            _ => return None,
        })
    }

    /// The name of the function in the WIT file.
    pub fn name(self) -> &'static str {
        match self {
            Op::Describe => "describe",
            Op::Analyze => "analyze",
            Op::Panel => "panel",
            Op::Event => "event",
            Op::Act => "act",
            Op::Document => "document",
            Op::Reshape => "reshape",
        }
    }
}

/// Puts a pointer and a length into one `i64` value: the pointer in the high 32 bits.
pub fn pack(ptr: u32, len: u32) -> u64 {
    (u64::from(ptr) << 32) | u64::from(len)
}

/// Gives the pointer and the length of a value of [`pack`].
pub fn unpack(packed: u64) -> (u32, u32) {
    ((packed >> 32) as u32, packed as u32)
}

/// A call of the `plugin` interface, as the host sends it.
#[derive(Clone, Copy, Debug)]
pub enum Call<'a> {
    /// `describe()`.
    Describe,
    /// `analyze(facts, settings)`.
    Analyze {
        /// The facts.
        facts: &'a [Fact],
        /// The settings.
        settings: &'a Value,
    },
    /// `panel(id, state)`.
    Panel {
        /// The panel id.
        id: &'a str,
        /// The state.
        state: &'a Value,
    },
    /// `event(id, event, state)`.
    Event {
        /// The panel id.
        id: &'a str,
        /// The event.
        event: &'a Value,
        /// The state.
        state: &'a Value,
    },
    /// `act(id, input)`.
    Act {
        /// The action id.
        id: &'a str,
        /// The input.
        input: &'a Value,
    },
    /// `document(id, input)`.
    Document {
        /// The document id.
        id: &'a str,
        /// The input.
        input: &'a Value,
    },
    /// `reshape(mesh, input)`.
    Reshape {
        /// The mesh of the object.
        mesh: &'a Mesh,
        /// The input.
        input: &'a Value,
    },
}

#[derive(Serialize)]
struct AnalyzeIn<'a> {
    facts: &'a [Fact],
    settings: &'a Value,
}

#[derive(Serialize)]
struct PanelIn<'a> {
    id: &'a str,
    state: &'a Value,
}

#[derive(Serialize)]
struct EventIn<'a> {
    id: &'a str,
    event: &'a Value,
    state: &'a Value,
}

#[derive(Serialize)]
struct ActIn<'a> {
    id: &'a str,
    input: &'a Value,
}

#[derive(Serialize)]
struct ReshapeIn<'a> {
    mesh: &'a Mesh,
    input: &'a Value,
}

impl Call<'_> {
    /// The op of the call.
    pub fn op(&self) -> Op {
        match self {
            Call::Describe => Op::Describe,
            Call::Analyze { .. } => Op::Analyze,
            Call::Panel { .. } => Op::Panel,
            Call::Event { .. } => Op::Event,
            Call::Act { .. } => Op::Act,
            Call::Document { .. } => Op::Document,
            Call::Reshape { .. } => Op::Reshape,
        }
    }

    /// The JSON text of the input of the call.
    pub fn encode(&self) -> Vec<u8> {
        let out = match *self {
            Call::Describe => Ok(b"{}".to_vec()),
            Call::Analyze { facts, settings } => serde_json::to_vec(&AnalyzeIn { facts, settings }),
            Call::Panel { id, state } => serde_json::to_vec(&PanelIn { id, state }),
            Call::Event { id, event, state } => serde_json::to_vec(&EventIn { id, event, state }),
            Call::Act { id, input } | Call::Document { id, input } => {
                serde_json::to_vec(&ActIn { id, input })
            }
            Call::Reshape { mesh, input } => serde_json::to_vec(&ReshapeIn { mesh, input }),
        };
        // The inputs are JSON values and plain records: they always serialize.
        out.unwrap_or_else(|_| b"{}".to_vec())
    }
}

/// Makes a reply that worked, from a value.
pub fn reply_ok<T: Serialize + ?Sized>(value: &T) -> Vec<u8> {
    let mut out = vec![TAG_OK];
    match serde_json::to_writer(&mut out, value) {
        Ok(()) => out,
        Err(e) => reply_err(&Failure::new("abi", format!("The reply is not JSON: {e}"))),
    }
}

/// Makes a reply that worked, from raw bytes (for `fetch`).
pub fn reply_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    out.push(TAG_OK);
    out.extend_from_slice(bytes);
    out
}

/// Makes a reply that failed.
pub fn reply_err(failure: &Failure) -> Vec<u8> {
    let mut out = vec![TAG_ERR];
    // A failure is two strings: it always serializes.
    let _ = serde_json::to_writer(&mut out, failure);
    out
}

/// Reads a reply: the bytes after [`TAG_OK`], or the failure after [`TAG_ERR`].
pub fn read_reply(reply: &[u8]) -> Result<&[u8], Failure> {
    match reply.split_first() {
        Some((&TAG_OK, rest)) => Ok(rest),
        Some((&TAG_ERR, rest)) => Err(serde_json::from_slice(rest).unwrap_or_else(|_| {
            Failure::new("abi", "The plugin gave a failure that is not JSON.")
        })),
        _ => Err(Failure::new("abi", "The plugin gave a reply with no tag.")),
    }
}

/// Reads a reply with a JSON value of type `T`.
pub fn read_reply_json<T: serde::de::DeserializeOwned>(reply: &[u8]) -> Result<T, Failure> {
    let body = read_reply(reply)?;
    serde_json::from_slice(body)
        .map_err(|e| Failure::new("abi", format!("The reply is not the right JSON: {e}")))
}
