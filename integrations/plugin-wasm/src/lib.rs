#![deny(unsafe_code)]
//! The `wasm` loader of plugins (PLAN.md section 7, "Loaders"), on `wasmtime` 51.
//!
//! The loader runs a plugin module that `cocad-plugin-sdk` made (guest ABI version 1, a core module) in a
//! sandbox:
//!
//! - No WASI: the module gets only the host functions of the contract. No files, no clock, no network, no
//!   process. `fetch` works only for `https` URLs of the hosts in the `net` permission, and `build_scad` only with
//!   the `engine` permission. The [`cocad_plugin_api::Host`] of the app does the real work.
//! - A memory limit for each instance (default 256 MB).
//! - A time limit for each call (default 10 s), through epoch interruption with a ticker thread
//!   ([`TICK`] = 10 ms). When `progress` of the host gives `false`, or the host sets the
//!   [`WasmPlugin::cancel_handle`], the plugin has 200 ms to return. Then the loader stops it.
//! - Fuel, if the host wants it ([`Options::fuel`]).
//! - A trap, a timeout or a memory fault stops only that instance. It gives a [`Failure`] with the code `trap`,
//!   `timeout`, `memory` or `cancelled`. [`WasmPlugin::restart`] makes a new instance.
//!
//! The compiled machine code is cached in a folder of the caller. The key is the SHA-256 of the module, the
//! `wasmtime` version, the system and the engine settings. Each cache file has the SHA-256 of its machine code.
//!
//! The cargo feature `compile` (on by default) includes the compiler (cranelift). Without it, the loader loads
//! only modules from the cache or from [`Loader::precompile`] (PLAN.md Q6: 1.6 MB in place of 19.2 MB).
//!
//! # Use
//!
//! ```ignore
//! let loader = Loader::new(Options { cache_dir: Some(data.join("wasm-cache")), ..Options::default() })?;
//! let plugin: Box<dyn Plugin> = loader.load_boxed(&wasm_bytes, &manifest)?;
//! // Many instances of one module, for example for the layers of the slicer:
//! let workers = loader.compile(&wasm_bytes)?.with_manifest(&manifest)?.instances(8)?;
//! ```
//!
//! [`HostLoader`] is the `cocad_plugin_host::Loader` of the runtime `wasm`. It makes the engine on the first
//! load, not at the start.
//!
//! Tests are in `suite/checks/plugin-wasm`.

mod boundary;
mod cache;
mod host_loader;
mod imports;
mod instance;
mod loader;
mod state;

pub use cache::WASMTIME_VERSION;
pub use cocad_plugin_api::Failure;
pub use host_loader::HostLoader;
pub use instance::WasmPlugin;
pub use loader::{Compiled, Loader, Options, TICK};

/// The host name of an `https` URL, in lower case, as the `net` permission compares it. `None` for other URLs.
pub fn https_host(url: &str) -> Option<String> {
    imports::https_host(url)
}
