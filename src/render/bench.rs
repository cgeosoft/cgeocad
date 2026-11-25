//! Frames per second of the 3D view of the app, without a window: the
//! same `render::Renderer` as the window, into a target of 1920 x 1080.
//!
//! `COCAD_BENCH_STL=model.stl COCAD_GPU_ADAPTER=nvidia cargo test --release
//! bench_view -- --ignored --nocapture`. Each frame waits for the GPU.

use super::{Background, Gpu, PartStyle, Renderer, View};
use crate::assembly::Assembly;
use glam::{Mat4, Vec3};
use std::sync::Arc;
use std::time::Instant;

#[test]
#[ignore = "needs COCAD_BENCH_STL and a GPU"]
fn bench_view() {
    let Ok(path) = std::env::var("COCAD_BENCH_STL") else {
        eprintln!("skip: COCAD_BENCH_STL is not set");
        return;
    };
    let gpu = match Gpu::headless() {
        Ok(g) => Arc::new(g),
        Err(e) => {
            eprintln!("skip: {e}");
            return;
        }
    };
    let data = std::fs::read(&path).expect("the STL file");
    let mesh = Arc::new(crate::mesh::read_stl(&data).expect("an STL mesh"));
    let a = Assembly::shells(&mesh, None);
    let b = a.bounds(&[]).expect("bounds");
    let mut r = Renderer::new(gpu.clone());
    r.set_mesh(Some(&a), 1);
    r.set_grid(b.min, b.max, true);
    let (w, h) = (1920u32, 1080u32);
    let center = b.center();
    let dist = b.size().length() * 1.2;
    let eye = center + Vec3::new(0.6, -0.8, 0.5).normalize() * dist;
    let proj = Mat4::perspective_rh_gl(0.6, w as f32 / h as f32, dist * 0.01, dist * 50.0);
    for shadow in [false, true] {
        let view = View {
            mvp: proj * Mat4::look_at_rh(eye, center, Vec3::Z),
            eye,
            show_mesh: true,
            mesh_alpha: 1.0,
            parts: vec![PartStyle::default(); a.parts.len()],
            wireframe: false,
            grid: true,
            layer: None,
            section: Default::default(),
            background: Background::view(cocad_sys_gpu::Theme::Dark),
            shadow,
            line_scale: 1.0,
        };
        r.paint(&view, w, h);
        gpu.wait();
        let n = 200;
        let t = Instant::now();
        for _ in 0..n {
            r.paint(&view, w, h);
            gpu.wait();
        }
        let s = t.elapsed().as_secs_f64();
        eprintln!(
            "{} triangles, {} parts, {w} x {h}, shadow {shadow}, {}: {:.0} fps",
            mesh.triangles.len(),
            a.parts.len(),
            gpu.info.name,
            n as f64 / s
        );
    }
}
