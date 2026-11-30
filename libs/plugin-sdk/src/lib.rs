#![deny(unsafe_code)]
//! The SDK for plugin authors: one plugin crate compiles two ways from the same source.
//!
//! - As a Rust crate. The app links it and the `builtin` loader calls its [`Plugin`] directly.
//! - As a WebAssembly module. The `wasm` loader (`cgeocad-plugin-wasm`) runs it in a sandbox.
//!
//! The plugin crate stays pure: it implements [`Plugin`] of `cgeocad-plugin-api` and has no WASM code. A small
//! wrapper crate of type `cdylib` (for example `plugins/slotted-angle/wasm/`) has one line:
//!
//! ```ignore
//! cgeocad_plugin_sdk::export_plugin!(cgeocad_plugin_slotted_angle::SlottedAngle);
//! ```
//!
//! The type must implement [`Plugin`] and [`Default`]. On other targets than `wasm32` the macro makes nothing.
//!
//! # The guest ABI, version 1
//!
//! The module is a plain core module for `wasm32-unknown-unknown`. It is not a component (see "Components" below).
//! All values that the WIT file `libs/plugin-api/wit/cgeocad-plugin.wit` sends as records cross the boundary as
//! JSON text, in the shapes of the serde types of `cgeocad-plugin-api`. Thus the WIT file stays the description of
//! the contract.
//!
//! Exports of the module ([`abi`] has the names):
//!
//! | Export | Type | What it does |
//! |---|---|---|
//! | `memory` | memory | The linear memory |
//! | `cgeocad_abi` | `() -> i32` | Gives the ABI version, 1 |
//! | `cgeocad_alloc` | `(len: i32) -> i32` | Gives a buffer of `len` bytes. 0: no memory |
//! | `cgeocad_free` | `(ptr: i32, len: i32)` | Releases a buffer |
//! | `cgeocad_call` | `(op: i32, ptr: i32, len: i32) -> i64` | Runs one function of the contract |
//!
//! A call: the host gets a buffer with `cgeocad_alloc`, writes the JSON input into it and calls `cgeocad_call`. The
//! guest owns the input buffer from then on. The result is a packed value: the pointer in the high 32 bits, the
//! length in the low 32 bits. The reply starts with a tag byte: 0 and the JSON value, or 1 and the JSON of a
//! [`Failure`]. The host reads the reply and releases it with `cgeocad_free`.
//!
//! | Op | Function | Input JSON | Reply JSON |
//! |---|---|---|---|
//! | 1 | `describe` | `{}` | the describe shape |
//! | 2 | `analyze` | `{ "facts": [...], "settings": ... }` | an `Analysis` |
//! | 3 | `panel` | `{ "id", "state" }` | a widget tree |
//! | 4 | `event` | `{ "id", "event", "state" }` | a widget tree |
//! | 5 | `act` | `{ "id", "input" }` | a value |
//! | 6 | `document` | `{ "id", "input" }` | drawing pages |
//! | 7 | `reshape` | `{ "mesh", "input" }` | a `Reshaped`. Only for a plugin with `reshape = true` |
//!
//! Imports of the module `cgeocad`. These are the functions of the `host` interface of the WIT file:
//!
//! | Import | Type | Input | Result |
//! |---|---|---|---|
//! | `log` | `(ptr, len)` | UTF-8 text | - |
//! | `progress` | `(done: f32) -> i32` | 0 to 1 | 1: go on. 0: the user cancelled |
//! | `store_get` | `(ptr, len) -> i64` | the key | 0: no value. Else a buffer with JSON |
//! | `store_set` | `(kptr, klen, vptr, vlen)` | the key, JSON | - |
//! | `shape_mesh` | `(ptr, len) -> i64` | the shape hash | a reply with a mesh |
//! | `build_scad` | `(ptr, len) -> i64` | `{ "source", "meshes" }` | a reply with a mesh |
//! | `fetch` | `(ptr, len) -> i64` | the URL | a reply: tag 0 and raw bytes, or tag 1 and a failure |
//!
//! The host makes each result buffer with the export `cgeocad_alloc` of the guest. The guest releases it.
//!
//! Rules:
//!
//! - A panic in the guest is a trap (`wasm32-unknown-unknown` aborts). The loader gives a failure with the code
//!   `trap`, `timeout` or `memory`, and the host can make a new instance.
//! - The plugin value lives in the instance. A new instance starts with `Default::default()`.
//! - The module has no WASI imports: no files, no clock, no random numbers, no threads.
//!
//! # Components
//!
//! The WIT file describes a WebAssembly component. This SDK uses a core module, because the
//! component path needs `wit-bindgen` in each plugin and `wit-component` or `cargo-component` to make the
//! component. These tools are not part of the build of the repository. The core module also keeps the
//! `component-model` feature out of `wasmtime`.
//!
//! A later move to components needs: `wit-bindgen` in this crate (the macro then calls `export!` of the
//! generated bindings), a build step that makes the component (`wasm32-wasip2` or `wit-component`), the
//! `component-model` feature of `wasmtime` and a `bindgen!` host in the loader. The plugin crates do not change,
//! because they implement only [`Plugin`]. The loader can accept both kinds and look at the first bytes.

pub mod abi;
pub mod dispatch;
pub mod hash;

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod guest;

#[cfg(target_arch = "wasm32")]
pub use guest::GuestHost;

pub use cgeocad_plugin_api::{Failure, Host, Plugin};

/// Makes the exports of the guest ABI from a type that implements [`Plugin`] and [`Default`].
///
/// Use it one time, in a `cdylib` crate. On other targets than `wasm32` it makes nothing, so that
/// `cargo test --workspace` can build the crate on the host.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ty) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            ::std::thread_local! {
                static CGEOCAD_PLUGIN: ::core::cell::RefCell<$plugin> =
                    ::core::cell::RefCell::new(<$plugin as ::core::default::Default>::default());
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn cgeocad_abi() -> u32 {
                $crate::abi::ABI_VERSION
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn cgeocad_alloc(len: u32) -> u32 {
                $crate::guest::alloc(len)
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn cgeocad_free(ptr: u32, len: u32) {
                $crate::guest::free(ptr, len)
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            extern "C" fn cgeocad_call(op: u32, ptr: u32, len: u32) -> u64 {
                CGEOCAD_PLUGIN.with(|p| $crate::guest::call(&mut *p.borrow_mut(), op, ptr, len))
            }
        };
    };
}
