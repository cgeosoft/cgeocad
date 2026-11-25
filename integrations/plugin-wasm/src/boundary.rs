//! The `unsafe` code of the loader (PLAN.md section 4, rule 3: the plugin loader, when the runtime needs it).
//!
//! Two things need it:
//!
//! 1. [`deserialize`]: `wasmtime` can load a compiled module only through `Module::deserialize`, which is
//!    `unsafe`, because the bytes are machine code. The caller checks the SHA-256 of the bytes first (see
//!    `cache.rs`). The bytes come only from `Module::serialize` of this crate.
//! 2. [`HostSlot`]: the `Plugin` trait gives the host as `&mut dyn Host` for each call, but the store of
//!    `wasmtime` needs `'static` data. The slot holds a raw pointer to the host for the time of one call only.
//!    [`HostSlot::enter`] sets it and gives a guard. The guard clears it when the call ends, also on a panic.
#![allow(unsafe_code)]

use cocad_plugin_api::Host;
use std::ptr::NonNull;
use wasmtime::{Engine, Module};

/// Loads a compiled module.
///
/// The caller must give bytes that `Module::serialize` or `Engine::precompile_module` of the same `wasmtime`
/// version made, and must check their hash before. `wasmtime` checks the version and the settings of the engine.
pub(crate) fn deserialize(engine: &Engine, bytes: &[u8]) -> wasmtime::Result<Module> {
    // SAFETY: the bytes come from `serialize` of this crate (cache.rs writes them with their SHA-256 and checks
    // the hash before this call). Thus they are machine code that `wasmtime` made, not data of a plugin.
    unsafe { Module::deserialize(engine, bytes) }
}

/// The host of the call that runs now, or nothing.
#[derive(Default)]
pub(crate) struct HostSlot {
    ptr: Option<NonNull<dyn Host + 'static>>,
}

// SAFETY: the pointer is set only while a call runs on the thread that holds `&mut` of the store. Between calls it
// is `None`. Thus a store can move to another thread between calls.
unsafe impl Send for HostSlot {}
// SAFETY: as above. The slot is used only through `&mut` of the store.
unsafe impl Sync for HostSlot {}

impl HostSlot {
    /// The host of the call that runs now.
    pub(crate) fn get(&mut self) -> Option<&mut dyn Host> {
        // SAFETY: the pointer is set only for the time of `Guard`, which holds the `&mut dyn Host` borrow. The
        // store, and with it this slot, is used only inside that call.
        self.ptr.map(|mut p| unsafe { p.as_mut() } as &mut dyn Host)
    }

    /// Sets the host for one call. The host must stay valid until [`HostSlot::leave`].
    pub(crate) fn set(&mut self, host: &mut dyn Host) {
        let short: NonNull<dyn Host + '_> = NonNull::from(host);
        // SAFETY: only the lifetime changes. `leave` clears the pointer before the borrow of `host` ends: the
        // guard in `instance.rs` calls it on each path out of the call.
        let long: NonNull<dyn Host + 'static> = unsafe { std::mem::transmute(short) };
        self.ptr = Some(long);
    }

    /// Clears the host.
    pub(crate) fn leave(&mut self) {
        self.ptr = None;
    }
}
