//! The WASM side of the ABI: the host imports, the buffers and the [`Host`] that calls the imports.
//!
//! This is the only module of the crate with `unsafe` code (PLAN.md section 4, rule 3: the loader boundary). The
//! `unsafe` code does only these things:
//!
//! - It declares and calls the imports of the module `cocad`.
//! - It makes and releases byte buffers that cross the boundary as a pointer and a length.
//!
//! Each buffer has the layout `Layout::from_size_align(max(len, 1), 1)`. `cocad_alloc` makes it, `cocad_free`
//! releases it. A reply of `cocad_call` is a `Box<[u8]>` with at least one byte (the tag), so it has the same
//! layout. The host writes and reads the buffers only between the calls of the guest.
//!
//! The module exists only on `wasm32`. The macro [`crate::export_plugin`] uses it.
#![allow(unsafe_code)]

use crate::abi::{self, pack, unpack};
use cocad_plugin_api::{Failure, Host, Mesh, Plugin};
use serde_json::Value;
use std::alloc::{Layout, alloc as raw_alloc, dealloc};

#[link(wasm_import_module = "cocad")]
unsafe extern "C" {
    fn log(ptr: *const u8, len: usize);
    fn progress(done: f32) -> i32;
    fn store_get(ptr: *const u8, len: usize) -> u64;
    fn store_set(key_ptr: *const u8, key_len: usize, value_ptr: *const u8, value_len: usize);
    fn shape_mesh(ptr: *const u8, len: usize) -> u64;
    fn build_scad(ptr: *const u8, len: usize) -> u64;
    fn fetch(ptr: *const u8, len: usize) -> u64;
}

fn layout(len: u32) -> Option<Layout> {
    Layout::from_size_align((len as usize).max(1), 1).ok()
}

/// Makes a buffer of `len` bytes. Gives 0 when there is no memory.
pub fn alloc(len: u32) -> u32 {
    let Some(l) = layout(len) else { return 0 };
    // SAFETY: the layout has a size of at least 1 byte.
    unsafe { raw_alloc(l) as u32 }
}

/// Releases a buffer of [`alloc`] or of a reply. A null pointer does nothing.
pub fn free(ptr: u32, len: u32) {
    let Some(l) = layout(len) else { return };
    if ptr != 0 {
        // SAFETY: the pointer comes from `alloc` or from a reply with this length, thus with this layout.
        unsafe { dealloc(ptr as *mut u8, l) }
    }
}

/// Copies a buffer of [`alloc`] into a vector and releases the buffer.
fn take(ptr: u32, len: u32) -> Vec<u8> {
    if ptr == 0 {
        return Vec::new();
    }
    // SAFETY: the host made the buffer with `cocad_alloc(len)` and wrote `len` bytes into it.
    let out = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }.to_vec();
    free(ptr, len);
    out
}

/// Gives the bytes to the host as a packed pointer and length. The host releases them with `cocad_free`.
fn give(bytes: Vec<u8>) -> u64 {
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len() as u32;
    let ptr = Box::into_raw(boxed) as *mut u8 as u32;
    pack(ptr, len)
}

/// The body of the export `cocad_call`.
pub fn call<P: Plugin>(plugin: &mut P, op: u32, ptr: u32, len: u32) -> u64 {
    let input = take(ptr, len);
    give(crate::dispatch::handle(plugin, &mut GuestHost, op, &input))
}

/// Reads a packed buffer that an import gave. 0 gives `None`.
fn reply(packed: u64) -> Option<Vec<u8>> {
    if packed == 0 {
        return None;
    }
    let (ptr, len) = unpack(packed);
    Some(take(ptr, len))
}

fn no_reply(name: &str) -> Failure {
    Failure::new("abi", format!("The host gave no reply to `{name}`."))
}

fn mesh_of(packed: u64, name: &str) -> Result<Mesh, Failure> {
    let bytes = reply(packed).ok_or_else(|| no_reply(name))?;
    abi::read_reply_json(&bytes)
}

/// The [`Host`] of a plugin in WASM. Each function calls the import of the same name.
#[derive(Clone, Copy, Debug, Default)]
pub struct GuestHost;

impl Host for GuestHost {
    fn log(&mut self, text: &str) {
        // SAFETY: the pointer and the length are of a live `str`.
        unsafe { log(text.as_ptr(), text.len()) }
    }

    fn progress(&mut self, done: f32) -> bool {
        // SAFETY: the import takes a plain number.
        unsafe { progress(done) != 0 }
    }

    fn store_get(&mut self, key: &str) -> Option<Value> {
        // SAFETY: the pointer and the length are of a live `str`.
        let packed = unsafe { store_get(key.as_ptr(), key.len()) };
        serde_json::from_slice(&reply(packed)?).ok()
    }

    fn store_set(&mut self, key: &str, value: Value) {
        let text = value.to_string();
        // SAFETY: the pointers and the lengths are of two live `str` values.
        unsafe { store_set(key.as_ptr(), key.len(), text.as_ptr(), text.len()) }
    }

    fn shape_mesh(&mut self, shape: &str) -> Result<Mesh, Failure> {
        // SAFETY: the pointer and the length are of a live `str`.
        let packed = unsafe { shape_mesh(shape.as_ptr(), shape.len()) };
        mesh_of(packed, abi::IMPORT_SHAPE_MESH)
    }

    fn build_scad(&mut self, source: &str, meshes: &[Mesh]) -> Result<Mesh, Failure> {
        let input = serde_json::json!({ "source": source, "meshes": meshes }).to_string();
        // SAFETY: the pointer and the length are of a live `String`.
        let packed = unsafe { build_scad(input.as_ptr(), input.len()) };
        mesh_of(packed, abi::IMPORT_BUILD_SCAD)
    }

    fn fetch(&mut self, url: &str) -> Result<Vec<u8>, Failure> {
        // SAFETY: the pointer and the length are of a live `str`.
        let packed = unsafe { fetch(url.as_ptr(), url.len()) };
        let bytes = reply(packed).ok_or_else(|| no_reply(abi::IMPORT_FETCH))?;
        abi::read_reply(&bytes).map(<[u8]>::to_vec)
    }
}
