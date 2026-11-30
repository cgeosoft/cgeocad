//! One instance of a plugin module: the [`Plugin`] that the host calls.

use crate::loader::{Compiled, fail};
use crate::state::{State, Stop, on_tick};
use cgeocad_plugin_api::{Analysis, Fact, Failure, Host, Mesh, NullHost, Plugin, Reshaped};
use cgeocad_plugin_sdk::abi::{self, Call, unpack};
use serde_json::Value;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use wasmtime::{Memory, Store, Trap, TypedFunc};

/// The store for the time of one call, with the host in its slot. The host leaves the slot when the guard drops,
/// also on a panic.
struct Entered<'a> {
    store: &'a mut Store<State>,
}

impl<'a> Entered<'a> {
    fn new(store: &'a mut Store<State>, host: &mut dyn Host) -> Entered<'a> {
        store.data_mut().host.set(host);
        Entered { store }
    }
}

impl Drop for Entered<'_> {
    fn drop(&mut self) {
        self.store.data_mut().host.leave();
    }
}

impl Deref for Entered<'_> {
    type Target = Store<State>;
    fn deref(&self) -> &Store<State> {
        self.store
    }
}

impl DerefMut for Entered<'_> {
    fn deref_mut(&mut self) -> &mut Store<State> {
        self.store
    }
}

struct Live {
    store: Store<State>,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    free: TypedFunc<(u32, u32), ()>,
    call: TypedFunc<(u32, u32, u32), u64>,
    fuel: Option<u64>,
}

/// A failure, and if the instance must stop because of it.
struct Fault {
    failure: Failure,
    fatal: bool,
}

/// The failure of an error of `wasmtime`, from the reason that the state recorded.
fn classify(state: &State, e: &wasmtime::Error) -> Failure {
    let fuel = matches!(e.downcast_ref::<Trap>(), Some(Trap::OutOfFuel));
    match state.stop {
        Some(Stop::Timeout) => Failure::new(
            "timeout",
            format!(
                "The plugin did not answer in {:.1} s. It is stopped.",
                state.time_limit.as_secs_f64()
            ),
        ),
        Some(Stop::Cancelled) => Failure::new("cancelled", "The task was cancelled."),
        None if fuel => Failure::new("timeout", "The plugin used all its fuel. It is stopped."),
        None if state.limiter.refused => Failure::new(
            "memory",
            format!(
                "The plugin needs more than {} MB of memory. It is stopped.",
                state.limiter.max >> 20
            ),
        ),
        None => fail("trap", "The plugin stopped with a fault", e),
    }
}

impl Live {
    fn new(c: &Compiled) -> Result<Live, Failure> {
        let o = &c.shared.options;
        let mut store = Store::new(
            &c.shared.engine,
            State::new(o.memory, o.time, c.permissions.clone()),
        );
        store.limiter(|s| &mut s.limiter);
        store.epoch_deadline_callback(on_tick);
        store.set_epoch_deadline(1);
        if let Some(f) = o.fuel {
            store.set_fuel(f).map_err(|e| fail("engine", "fuel", e))?;
        }
        let inst = c
            .pre
            .instantiate(&mut store)
            .map_err(|e| fail("abi", "The module does not start", e))?;
        let bad = |e: wasmtime::Error| fail("abi", "The module has a wrong export", e);
        let memory = inst
            .get_memory(&mut store, abi::EXPORT_MEMORY)
            .ok_or_else(|| Failure::new("abi", "The module exports no memory."))?;
        let version = inst
            .get_typed_func::<(), u32>(&mut store, abi::EXPORT_ABI)
            .map_err(bad)?
            .call(&mut store, ())
            .map_err(|e| fail("trap", "cgeocad_abi", e))?;
        if version != abi::ABI_VERSION {
            return Err(Failure::new(
                "abi",
                format!(
                    "The module has the ABI version {version}. This CgeoCAD has the version {}.",
                    abi::ABI_VERSION
                ),
            ));
        }
        Ok(Live {
            alloc: inst
                .get_typed_func(&mut store, abi::EXPORT_ALLOC)
                .map_err(bad)?,
            free: inst
                .get_typed_func(&mut store, abi::EXPORT_FREE)
                .map_err(bad)?,
            call: inst
                .get_typed_func(&mut store, abi::EXPORT_CALL)
                .map_err(bad)?,
            store,
            memory,
            fuel: o.fuel,
        })
    }

    fn run(&mut self, host: &mut dyn Host, op: u32, input: &[u8]) -> Result<Vec<u8>, Fault> {
        self.store.data_mut().begin();
        self.store.set_epoch_deadline(1);
        if let Some(f) = self.fuel {
            self.store.set_fuel(f).map_err(|e| Fault {
                failure: fail("engine", "fuel", e),
                fatal: false,
            })?;
        }
        let mut s = Entered::new(&mut self.store, host);
        let fatal = |s: &Entered, e: wasmtime::Error| Fault {
            failure: classify(s.data(), &e),
            fatal: true,
        };
        let len = u32::try_from(input.len()).map_err(|_| Fault {
            failure: Failure::new("memory", "The input of the call is too large."),
            fatal: false,
        })?;
        let ptr = self.alloc.call(&mut *s, len).map_err(|e| fatal(&s, e))?;
        if ptr == 0 {
            return Err(Fault {
                failure: Failure::new("memory", "The plugin has no memory for the input."),
                fatal: false,
            });
        }
        self.memory
            .write(&mut *s, ptr as usize, input)
            .map_err(|e| Fault {
                failure: fail("abi", "write", e),
                fatal: true,
            })?;
        let packed = self
            .call
            .call(&mut *s, (op, ptr, len))
            .map_err(|e| fatal(&s, e))?;
        let (rp, rl) = unpack(packed);
        let mut out = vec![0u8; rl as usize];
        self.memory
            .read(&*s, rp as usize, &mut out)
            .map_err(|e| Fault {
                failure: fail("abi", "The reply is outside the memory", e),
                fatal: true,
            })?;
        self.free
            .call(&mut *s, (rp, rl))
            .map_err(|e| fatal(&s, e))?;
        Ok(out)
    }
}

/// One instance of a WASM plugin. It implements [`Plugin`], so the host uses it as a builtin plugin.
///
/// A trap, a timeout, too much memory or a cancel stops the instance: each later call gives the same failure
/// until [`WasmPlugin::restart`]. The other instances and the host go on.
pub struct WasmPlugin {
    compiled: Compiled,
    live: Option<Live>,
    describe: Value,
    failure: Option<Failure>,
}

impl WasmPlugin {
    pub(crate) fn new(compiled: Compiled) -> Result<WasmPlugin, Failure> {
        let mut p = WasmPlugin {
            live: Some(Live::new(&compiled)?),
            compiled,
            describe: Value::Null,
            failure: None,
        };
        let d = p.call(&mut NullHost, Call::Describe)?;
        p.describe = abi::read_reply_json(&d)?;
        Ok(p)
    }

    /// The id of the plugin, from its manifest. Empty when the module was loaded without a manifest.
    pub fn id(&self) -> &str {
        &self.compiled.id
    }

    /// The compiled module of the instance. Use it to make more instances.
    pub fn compiled(&self) -> &Compiled {
        &self.compiled
    }

    /// The failure that stopped the instance, if one did.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Makes a new instance in place of this one: a new memory and a new plugin value.
    pub fn restart(&mut self) -> Result<(), Failure> {
        *self = WasmPlugin::new(self.compiled.clone())?;
        Ok(())
    }

    /// A handle that cancels the call that runs now, from another thread. The plugin has a short time to
    /// return, then the loader stops it with the code `cancelled`. Each new call clears the handle.
    pub fn cancel_handle(&self) -> Option<Arc<AtomicBool>> {
        self.live.as_ref().map(|l| l.store.data().cancel.clone())
    }

    /// The size of the linear memory of the instance, in bytes.
    pub fn memory_size(&self) -> usize {
        self.live
            .as_ref()
            .map_or(0, |l| l.memory.data_size(&l.store))
    }

    /// Runs one call and gives the reply bytes (see `cgeocad_plugin_sdk::abi`).
    pub fn call(&mut self, host: &mut dyn Host, call: Call<'_>) -> Result<Vec<u8>, Failure> {
        let Some(live) = self.live.as_mut() else {
            return Err(self
                .failure
                .clone()
                .unwrap_or_else(|| Failure::new("stopped", "The plugin is stopped.")));
        };
        match live.run(host, call.op() as u32, &call.encode()) {
            Ok(reply) => Ok(reply),
            Err(f) => {
                if f.fatal {
                    self.live = None;
                    self.failure = Some(f.failure.clone());
                }
                Err(f.failure)
            }
        }
    }

    fn value(&mut self, host: &mut dyn Host, call: Call<'_>) -> Result<Value, Failure> {
        abi::read_reply_json(&self.call(host, call)?)
    }
}

impl Plugin for WasmPlugin {
    /// The answer of `describe` at the start of the instance.
    fn describe(&mut self) -> Value {
        self.describe.clone()
    }

    fn analyze(
        &mut self,
        host: &mut dyn Host,
        facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, Failure> {
        abi::read_reply_json(&self.call(host, Call::Analyze { facts, settings })?)
    }

    fn panel(&mut self, host: &mut dyn Host, id: &str, state: &Value) -> Result<Value, Failure> {
        self.value(host, Call::Panel { id, state })
    }

    fn event(
        &mut self,
        host: &mut dyn Host,
        id: &str,
        event: &Value,
        state: &Value,
    ) -> Result<Value, Failure> {
        self.value(host, Call::Event { id, event, state })
    }

    fn act(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        self.value(host, Call::Act { id, input })
    }

    fn document(&mut self, host: &mut dyn Host, id: &str, input: &Value) -> Result<Value, Failure> {
        self.value(host, Call::Document { id, input })
    }

    fn reshape(
        &mut self,
        host: &mut dyn Host,
        mesh: &Mesh,
        input: &Value,
    ) -> Result<Reshaped, Failure> {
        abi::read_reply_json(&self.call(host, Call::Reshape { mesh, input })?)
    }
}
