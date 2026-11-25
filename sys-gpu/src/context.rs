//! The GPU device without a window.

use std::fmt;
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Wake, Waker};

/// The environment variable that selects an adapter by a part of its name,
/// for example `llvmpipe` or `nvidia`. The test helper and the app read it.
pub const ADAPTER_ENV: &str = "CGEOCAD_GPU_ADAPTER";

/// The backends that the renderer uses. No OpenGL.
pub const BACKENDS: wgpu::Backends = wgpu::Backends::VULKAN
    .union(wgpu::Backends::METAL)
    .union(wgpu::Backends::DX12);

/// What the renderer knows about the adapter.
#[derive(Clone, Debug)]
pub struct AdapterInfo {
    pub name: String,
    pub backend: String,
    pub driver: String,
    /// A software adapter, for example lavapipe (llvmpipe).
    pub software: bool,
}

impl AdapterInfo {
    fn from_wgpu(i: &wgpu::AdapterInfo) -> AdapterInfo {
        AdapterInfo {
            name: i.name.clone(),
            backend: format!("{:?}", i.backend),
            driver: format!("{} {}", i.driver, i.driver_info),
            software: i.device_type == wgpu::DeviceType::Cpu
                || i.name.to_lowercase().contains("llvmpipe"),
        }
    }
}

/// Why the renderer cannot start.
#[derive(Clone, Debug)]
pub enum GpuError {
    /// No Vulkan, Metal or DirectX 12 adapter (or none with the name).
    NoAdapter(String),
    /// The adapter did not give a device.
    Device(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuError::NoAdapter(s) => write!(f, "no GPU adapter: {s}"),
            GpuError::Device(s) => write!(f, "the GPU gave no device: {s}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// A device and its queue. The app gets them from eframe
/// (`Gpu::from_parts`). Tests and the command line make their own
/// (`Gpu::headless`).
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: AdapterInfo,
}

fn instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = BACKENDS;
    wgpu::Instance::new(desc)
}

/// The names of all adapters that the renderer can use.
pub fn adapter_names() -> Vec<String> {
    let adapters = block_on(instance().enumerate_adapters(BACKENDS));
    adapters.iter().map(|a| a.get_info().name).collect()
}

impl Gpu {
    /// A device and queue that came from somewhere else, for example
    /// `egui_wgpu::RenderState`.
    pub fn from_parts(device: wgpu::Device, queue: wgpu::Queue, info: &wgpu::AdapterInfo) -> Gpu {
        Gpu {
            device,
            queue,
            info: AdapterInfo::from_wgpu(info),
        }
    }

    /// A device without a window. The adapter is the one that
    /// `CGEOCAD_GPU_ADAPTER` names, else the one that `wgpu` selects.
    pub fn headless() -> Result<Gpu, GpuError> {
        let want = std::env::var(ADAPTER_ENV).ok().filter(|s| !s.is_empty());
        Gpu::with_adapter(want.as_deref())
    }

    /// A device on the first adapter whose name contains `name` (case is
    /// not important). `None` lets `wgpu` select the adapter.
    pub fn with_adapter(name: Option<&str>) -> Result<Gpu, GpuError> {
        let inst = instance();
        let adapter = match name {
            Some(n) => {
                let n = n.to_lowercase();
                let all = block_on(inst.enumerate_adapters(BACKENDS));
                let names: Vec<String> = all.iter().map(|a| a.get_info().name).collect();
                all.into_iter()
                    .find(|a| a.get_info().name.to_lowercase().contains(&n))
                    .ok_or_else(|| {
                        GpuError::NoAdapter(format!(
                            "no adapter has \"{n}\" in its name: {names:?}"
                        ))
                    })?
            }
            None => block_on(inst.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            }))
            .map_err(|e| GpuError::NoAdapter(e.to_string()))?,
        };
        let info = adapter.get_info();
        let desc = wgpu::DeviceDescriptor {
            label: Some("cgeocad-sys-gpu"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        };
        let (device, queue) =
            block_on(adapter.request_device(&desc)).map_err(|e| GpuError::Device(e.to_string()))?;
        Ok(Gpu::from_parts(device, queue, &info))
    }

    /// Waits until the GPU did all submitted work.
    pub fn wait(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

struct Signal {
    ready: Mutex<bool>,
    cv: Condvar,
}

impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        *self.ready.lock().unwrap() = true;
        self.cv.notify_one();
    }
}

/// Runs a future to its end on this thread. The `wgpu` futures of the
/// native backends are ready at once or after a device poll.
pub fn block_on<F: Future>(f: F) -> F::Output {
    let signal = Arc::new(Signal {
        ready: Mutex::new(false),
        cv: Condvar::new(),
    });
    let waker = Waker::from(signal.clone());
    let mut cx = Context::from_waker(&waker);
    let mut f = pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        let mut ready = signal.ready.lock().unwrap();
        while !*ready {
            ready = signal.cv.wait(ready).unwrap();
        }
        *ready = false;
    }
}
