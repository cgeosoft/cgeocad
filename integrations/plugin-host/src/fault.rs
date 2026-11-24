//! Faults: a panic in plugin code stops the plugin, not the app (PLAN.md section 7, "Fault").
//!
//! Each call into plugin code runs in [`guard`]. A panic becomes a [`Fault`] with the text of the panic. The
//! host then drops the code of the plugin. Its tab shows the text and a Restart button
//! ([`crate::PluginHost::restart`]). A `wasm` loader gives traps, timeouts and memory faults in the same way.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    static IN_CALL: Cell<u32> = const { Cell::new(0) };
}

/// Tells if this thread runs plugin code now. A panic hook of the app can use it: a panic in plugin code is
/// a fault of the plugin, not a crash of the app, so the hook must not report it as a crash.
pub fn in_plugin_call() -> bool {
    IN_CALL.with(|c| c.get() > 0)
}

/// A plugin that stopped because of a fault in its code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The id of the plugin.
    pub plugin: String,
    /// The call that failed, for example `analyze` or `panel beams`.
    pub call: String,
    /// The text of the panic or the trap.
    pub text: String,
}

impl Fault {
    /// The text for the tab of the plugin.
    pub fn message(&self) -> String {
        format!(
            "The plugin {} stopped in {}: {}",
            self.plugin, self.call, self.text
        )
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for Fault {}

/// The text of a panic payload.
fn payload_text(p: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Runs plugin code. A panic gives `Err` with the text of the panic.
pub fn guard<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    IN_CALL.with(|c| c.set(c.get() + 1));
    let r = catch_unwind(AssertUnwindSafe(f));
    IN_CALL.with(|c| c.set(c.get().saturating_sub(1)));
    r.map_err(|p| payload_text(p.as_ref()))
}
