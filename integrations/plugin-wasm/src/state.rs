//! The data of one store: the host slot, the memory limit, the time limit and the reason of a stop.

use crate::boundary::HostSlot;
use cgeocad_plugin_api::manifest::Permissions;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use wasmtime::{ResourceLimiter, StoreHookState, UpdateDeadline};

/// The time that a plugin has to return after a cancel, before the loader stops it.
pub(crate) const CANCEL_GRACE: Duration = Duration::from_millis(200);

/// Why the loader stopped a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Timeout,
    Cancelled,
}

/// The memory limit of a store. It records a refused growth, so that a trap after it gives the code `memory`.
pub(crate) struct Limiter {
    pub(crate) max: usize,
    pub(crate) refused: bool,
}

impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let ok = desired <= self.max;
        self.refused |= !ok;
        Ok(ok)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        _maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        // A table entry is a few bytes. 1 million entries is far more than a plugin needs.
        Ok(desired <= 1_000_000)
    }
}

/// The data of a store.
pub(crate) struct State {
    pub(crate) host: HostSlot,
    pub(crate) limiter: Limiter,
    pub(crate) permissions: Permissions,
    pub(crate) time_limit: Duration,
    pub(crate) started: Option<Instant>,
    /// Set by a cancel handle of the host, or when `progress` of the host gives `false`.
    pub(crate) cancel: Arc<AtomicBool>,
    pub(crate) cancelled_at: Option<Instant>,
    pub(crate) stop: Option<Stop>,
}

impl State {
    pub(crate) fn new(memory: usize, time_limit: Duration, permissions: Permissions) -> State {
        State {
            host: HostSlot::default(),
            limiter: Limiter {
                max: memory,
                refused: false,
            },
            permissions,
            time_limit,
            started: None,
            cancel: Arc::new(AtomicBool::new(false)),
            cancelled_at: None,
            stop: None,
        }
    }

    /// Makes the state ready for a new call.
    pub(crate) fn begin(&mut self) {
        self.started = Some(Instant::now());
        self.cancel.store(false, Ordering::Relaxed);
        self.cancelled_at = None;
        self.stop = None;
        self.limiter.refused = false;
    }

    /// Records a cancel. The loader stops the call after [`CANCEL_GRACE`] if it does not return.
    pub(crate) fn cancel_now(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancelled_at.get_or_insert_with(Instant::now);
    }
}

/// The epoch callback: it runs at each tick of the ticker thread while the plugin runs.
pub(crate) fn on_tick(mut ctx: StoreHookState<'_, State>) -> wasmtime::Result<UpdateDeadline> {
    let d = ctx.data_mut();
    if d.cancel.load(Ordering::Relaxed) {
        let at = *d.cancelled_at.get_or_insert_with(Instant::now);
        if at.elapsed() >= CANCEL_GRACE {
            d.stop = Some(Stop::Cancelled);
            return Ok(UpdateDeadline::Interrupt);
        }
    }
    if d.started.is_some_and(|t| t.elapsed() > d.time_limit) {
        d.stop = Some(Stop::Timeout);
        return Ok(UpdateDeadline::Interrupt);
    }
    Ok(UpdateDeadline::Continue(1))
}
