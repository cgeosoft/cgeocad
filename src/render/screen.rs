//! The GPU of the window: the `wgpu` setup of eframe, the 3D view in its
//! own texture that egui shows, and a second renderer for the thumbnails.

use super::{Renderer, View};
use cgeocad_sys_gpu::Gpu;
use eframe::egui;
use eframe::egui_wgpu;
use std::sync::{Arc, Mutex};

/// The environment variable that selects the adapter by a part of its
/// name, for example `llvmpipe` (lavapipe) or `nvidia`.
const ADAPTER_ENV: &str = "CGEOCAD_GPU_ADAPTER";

/// The backends of the window and of the 3D view. No OpenGL.
pub const BACKENDS: wgpu::Backends = wgpu::Backends::VULKAN
    .union(wgpu::Backends::METAL)
    .union(wgpu::Backends::DX12);

/// The text when the computer has no Vulkan, Metal or DirectX 12.
pub const NO_GPU: &str = "CgeoCAD needs a graphics driver with Vulkan (Linux and Windows), Metal \
    (macOS) or DirectX 12 (Windows). CgeoCAD found none on this computer. Install the latest \
    graphics driver. On Debian and Ubuntu, install the package mesa-vulkan-drivers.";

/// The `wgpu` setup of eframe: the backends, the adapter of
/// `CGEOCAD_GPU_ADAPTER` when it is set, and the limits of the adapter (the
/// path tracer needs large storage buffers).
pub fn wgpu_options() -> egui_wgpu::WgpuConfiguration {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = BACKENDS;
    if let Some(want) = std::env::var(ADAPTER_ENV).ok().filter(|s| !s.is_empty()) {
        let want = want.to_lowercase();
        setup.native_adapter_selector = Some(Arc::new(move |adapters, _surface| {
            adapters
                .iter()
                .find(|a| a.get_info().name.to_lowercase().contains(&want))
                .cloned()
                .ok_or_else(|| format!("no adapter has \"{want}\" in its name"))
        }));
    }
    setup.device_descriptor = Arc::new(|adapter| wgpu::DeviceDescriptor {
        label: Some("cgeocad"),
        required_limits: adapter.limits(),
        ..Default::default()
    });
    egui_wgpu::WgpuConfiguration {
        wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

/// True when `wgpu` finds an adapter with one of `BACKENDS`.
pub fn has_adapter() -> bool {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = BACKENDS;
    let inst = wgpu::Instance::new(desc);
    !cgeocad_sys_gpu::block_on(inst.enumerate_adapters(BACKENDS)).is_empty()
}

/// The 3D view of the window and the renderer of the thumbnails, on the
/// device of eframe.
pub struct Screen {
    pub gpu: Arc<Gpu>,
    pub view: Renderer,
    /// The thumbnails have their own renderer, so that the view keeps its
    /// meshes. A thread can use it.
    pub thumbs: Arc<Mutex<Option<Renderer>>>,
    state: egui_wgpu::RenderState,
    texture: Option<egui::TextureId>,
}

impl Screen {
    /// The screen of the window, when eframe runs on `wgpu`.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Option<Screen> {
        let state = cc.wgpu_render_state.clone()?;
        let gpu = Arc::new(Gpu::from_parts(
            state.device.clone(),
            state.queue.clone(),
            &state.adapter.get_info(),
        ));
        Some(Screen {
            view: Renderer::new(gpu.clone()),
            gpu,
            thumbs: Arc::new(Mutex::new(None)),
            state,
            texture: None,
        })
    }

    /// Draws `view` into the own texture with the size of `rect` in pixels,
    /// and shows the texture in `rect`.
    pub fn show(&mut self, painter: &egui::Painter, rect: egui::Rect, view: &View) {
        let ppp = painter.pixels_per_point();
        let w = (rect.width() * ppp).round().max(1.0) as u32;
        let h = (rect.height() * ppp).round().max(1.0) as u32;
        let (target, new) = self.view.paint(view, w, h);
        // egui-wgpu reads the texture values as sRGB values: the view
        // without the sRGB format.
        let filter = wgpu::FilterMode::Nearest;
        let mut r = self.state.renderer.write();
        let id = match self.texture {
            Some(id) if new => {
                r.update_egui_texture_from_wgpu_texture(
                    &self.state.device,
                    target.view(),
                    filter,
                    id,
                );
                id
            }
            Some(id) => id,
            None => r.register_native_texture(&self.state.device, target.view(), filter),
        };
        self.texture = Some(id);
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(id, rect, uv, egui::Color32::WHITE);
    }
}
