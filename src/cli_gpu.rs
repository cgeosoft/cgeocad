//! `cgeocad gpu-test`: draws a built-in scene without a window with the renderer of the 3D view, checks that
//! the picture is not empty and names the graphics adapter. Without an adapter the exit code is
//! [`NOT_TESTED`].

use anyhow::{Context, Result, bail};
use cgeocad_sys_gpu::{
    Background, Frame, Gpu, GpuError, Instance, MeshData, ORANGE, OrbitCamera, Renderer, Target,
    Theme,
};
use glam::{Mat4, Vec3};
use std::path::{Path, PathBuf};

/// The exit code when the computer has no graphics adapter that the renderer can use.
pub const NOT_TESTED: i32 = 3;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// A pixel is a part of the scene when one of R, G and B differs from the background by more than this.
const MIN_DIFF: u8 = 24;

pub fn cmd_gpu_test(args: &[String]) -> Result<()> {
    let mut out: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" | "--output" => out = Some(it.next().context("-o needs a file name")?.into()),
            other => bail!("unknown argument {other}\n\nUsage: cgeocad gpu-test [-o OUT.png]"),
        }
    }
    let gpu = match Gpu::headless() {
        Ok(g) => g,
        Err(GpuError::NoAdapter(e)) => {
            println!("not tested: no graphics adapter ({e})");
            std::process::exit(NOT_TESTED);
        }
        Err(e) => bail!("{e}"),
    };
    let i = &gpu.info;
    let kind = if i.software { ", software" } else { "" };
    println!("adapter: {} ({}{kind})", i.name, i.backend);
    println!("driver: {}", i.driver.trim());

    let img = draw(&gpu);
    if let Some(path) = &out {
        save(path, &img)?;
        println!("picture: {}", path.display());
    }
    let part = scene_part(&img);
    if !(0.05..=0.95).contains(&part) {
        bail!(
            "the picture is not right: {:.1} % of the pixels show the scene (5 % to 95 % expected)",
            part * 100.0
        );
    }
    println!("pass: {:.1} % of the pixels show the scene", part * 100.0);
    Ok(())
}

/// An orange cube on the dark background of the 3D view, as RGBA bytes, top row first.
fn draw(gpu: &Gpu) -> Vec<u8> {
    let mut r = Renderer::new(gpu);
    let m = cgeocad_geom::mesh::cube(20.0);
    let mesh = r.add_mesh(
        gpu,
        &MeshData {
            vertices: &m.vertices,
            triangles: &m.triangles,
            edges: None,
        },
    );
    r.set_instances(&[Instance::new(mesh, Mat4::IDENTITY, ORANGE)]);
    let target = Target::new(gpu, WIDTH, HEIGHT, 4);
    let mut cam = OrbitCamera::default();
    cam.fit(Vec3::ZERO, Vec3::splat(20.0));
    let frame = Frame {
        background: Background::view(Theme::Dark),
        ..Frame::new(&cam, WIDTH as f32 / HEIGHT as f32)
    };
    r.render(gpu, &target, &frame);
    target.read_rgba(gpu)
}

/// The part of the pixels that differ from the background. The top left pixel shows the background.
fn scene_part(img: &[u8]) -> f64 {
    let n = (WIDTH * HEIGHT) as usize;
    if img.len() != n * 4 {
        return 0.0;
    }
    let bg = &img[..3];
    let scene = (img.as_chunks::<4>().0.iter())
        .filter(|p| (0..3).any(|k| p[k].abs_diff(bg[k]) > MIN_DIFF))
        .count();
    scene as f64 / n as f64
}

fn save(path: &Path, img: &[u8]) -> Result<()> {
    let file =
        std::fs::File::create(path).with_context(|| format!("cannot write {}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), WIDTH, HEIGHT);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(img)?;
    Ok(())
}
