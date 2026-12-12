//! Headless single-model CLI commands: `sets`, `params`, `export`, `slice`, and `photo`.

use super::batch::{build, model_part, model_place, need_plate, parse_batch, prepare};
use super::plugins;
use crate::{definition, export, openscad, optimize, params, parts, pathtrace, render, slicer};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// `cgeocad sets FILE.scad [-p PROJECT]`: the sets of the data of the model.
pub fn cmd_sets(args: &[String]) -> Result<()> {
    let mut file = None;
    let mut project = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-p" => project = Some(PathBuf::from(it.next().context("-p needs a value")?)),
            s if s.starts_with('-') => bail!("unknown option {s}"),
            s => file = Some(PathBuf::from(s)),
        }
    }
    let file = file.context("missing FILE.scad")?;
    let Some(place) = model_place(&file, project.as_deref())? else {
        return Ok(());
    };
    let def = definition::load(&place)?;
    for w in &def.warnings {
        eprintln!("warning: {}: {w}", place.label());
    }
    for s in &def.sets {
        match &s.description {
            Some(d) => println!("{}  // {d}", s.name),
            None => println!("{}", s.name),
        }
    }
    Ok(())
}

pub fn cmd_params(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    let mut group = String::new();
    for p in &b.params {
        if p.group != group {
            group = p.group.clone();
            println!("[{group}]");
        }
        let widget = match &p.widget {
            params::Widget::Plain => String::new(),
            params::Widget::Slider { min, max, step } => match step {
                Some(s) => format!("  [{min}:{s}:{max}]"),
                None => format!("  [{min}:{max}]"),
            },
            params::Widget::Dropdown(o) => format!(
                "  [{}]",
                o.iter()
                    .map(|(v, l)| format!("{}:{l}", v.to_scad()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            params::Widget::TextMax(n) => format!("  [max {n}]"),
        };
        let desc = if p.description.is_empty() {
            String::new()
        } else {
            format!("  // {}", p.description)
        };
        println!("  {} = {}{widget}{desc}", p.name, p.value.to_scad());
    }
    Ok(())
}

pub fn cmd_export(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    plugins::check_unit_values(&b.file, &b.params, &b.def);
    let out = b.out.clone().context("missing -o OUT")?;
    let fmt = export::Format::from_path(&out).context("OUT must end in .stl, .3mf or .step")?;
    let title = b
        .file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let meta = export::Meta {
        title,
        params: b
            .params
            .iter()
            .map(|p| (p.name.clone(), p.value.to_scad()))
            .collect(),
    };
    let opts = &b.print;
    if let Some(target) = b.target {
        if opts.changes_print() || opts.part.is_some() || opts.as_built {
            eprintln!(
                "warning: --for writes all parts of the model as built. The print options do nothing."
            );
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let parts = parts::render(&openscad::Config::load(), &b.file, &b.params, &cancel)?;
        export::write_parts(&out, &parts, &meta, target)?;
        for (i, p) in parts.iter().enumerate() {
            eprintln!(
                "filament {}: {} ({} triangles)",
                i + 1,
                p.name,
                p.mesh.triangles.len()
            );
        }
        eprintln!("wrote {}", out.display());
        return Ok(());
    }
    if fmt == export::Format::Step || opts.as_built {
        if opts.changes_print() {
            let why = if opts.as_built {
                "--as-built writes the model as built"
            } else {
                "STEP gets the model as built"
            };
            eprintln!("warning: {why}. The print options do nothing.");
        }
        let mesh = match opts.only() {
            None => build(&b)?,
            Some(name) => model_part(&b, name)?,
        };
        export::write(&out, &mesh, &meta)?;
        eprintln!("wrote {}", out.display());
        return Ok(());
    }
    let (_, p) = prepare(&b)?;
    let o = &p.outcome;
    need_plate(o)?;
    match fmt {
        export::Format::ThreeMf => {
            let bytes = optimize::headless::plate_3mf(o, &meta)?;
            std::fs::write(&out, bytes)
                .with_context(|| format!("cannot write {}", out.display()))?;
        }
        _ => export::write(&out, &o.plate_mesh(), &meta)?,
    }
    eprintln!("wrote {}", out.display());
    if let Some(note) = o.too_large_note() {
        eprintln!("warning: {note}");
    }
    Ok(())
}

fn print_stats(st: &slicer::Stats) {
    println!("layers      {}", st.layers);
    println!("path        {:.1} m", st.path_mm / 1000.0);
    println!("filament    {:.2} m, {:.1} g", st.filament_m, st.grams);
    println!("print time  {:.0} min (rough)", st.seconds / 60.0);
}

pub fn cmd_slice(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    plugins::check_unit_values(&b.file, &b.params, &b.def);
    let mesh = if b.print.as_built {
        if b.print.changes_print() || b.print.part.is_some() {
            eprintln!(
                "warning: --as-built slices the model as built. The print options do nothing."
            );
        }
        build(&b)?
    } else {
        let (_, p) = prepare(&b)?;
        need_plate(&p.outcome)?;
        p.outcome.plate_mesh()
    };
    let t = std::time::Instant::now();
    print_stats(&slicer::slice(&mesh, &b.settings).stats);
    println!("sliced in   {} ms", t.elapsed().as_millis());
    Ok(())
}

pub fn cmd_photo(args: &[String]) -> Result<()> {
    let b = parse_batch(args)?;
    let out = b.out.clone().context("missing -o OUT.png")?;
    let mesh = Arc::new(build(&b)?);
    let p = &b.photo;
    let look = pathtrace::Look {
        color: pathtrace::srgb(p.color),
        roughness: pathtrace::finish_roughness(&p.finish),
        layer_lines: if p.layer_lines {
            b.settings.layer_height
        } else {
            0.0
        },
        studio: if p.studio == "light" {
            pathtrace::Studio::Light
        } else {
            pathtrace::Studio::Dark
        },
        exposure: 1.0,
    };
    let cam = pathtrace::iso_camera(&mesh, p.size.0 as f32 / p.size.1 as f32);
    let t = std::time::Instant::now();
    let queue = (std::env::var("CGEOCAD_RENDER").as_deref() == Ok("gpu"))
        .then(render::Gpu::headless)
        .and_then(|g| g.map_err(|e| eprintln!("gpu render: off, {e}")).ok())
        .and_then(|g| pathtrace::gpu::Queue::new(Arc::new(g)).ok());
    let job = pathtrace::Job::start_with(
        queue.as_ref(),
        mesh,
        cam,
        look,
        p.size.0,
        p.size.1,
        p.samples,
    );
    eprintln!("render on the {:?}", job.backend());
    loop {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let f = job.frame.lock().unwrap();
        if f.samples >= p.samples {
            pathtrace::save_png(&out, &f)?;
            break;
        }
    }
    eprintln!(
        "{} samples in {:.1} s, wrote {}",
        p.samples,
        t.elapsed().as_secs_f32(),
        out.display()
    );
    Ok(())
}
