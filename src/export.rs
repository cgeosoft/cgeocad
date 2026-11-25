//! Writes the exports to files. The formats are in `cgeocad_export`.

pub use cgeocad_export::*;

use crate::mesh::Mesh;
use crate::parts::Part;
use anyhow::{Result, bail};
use std::path::Path;

pub fn write(path: &Path, mesh: &Mesh, meta: &Meta) -> Result<()> {
    if mesh.is_empty() {
        bail!("nothing to export");
    }
    let fmt = Format::from_path(path)
        .ok_or_else(|| anyhow::anyhow!("unknown export type: {}", path.display()))?;
    let bytes = match fmt {
        Format::Stl => stl_bytes(mesh),
        Format::ThreeMf => threemf_bytes(mesh, meta)?,
        Format::Step => step_string(mesh, meta).into_bytes(),
    };
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Writes a multicolor 3MF. The path must end in `.3mf`.
pub fn write_parts(path: &Path, parts: &[Part], meta: &Meta, slicer: Slicer) -> Result<()> {
    if !matches!(Format::from_path(path), Some(Format::ThreeMf)) {
        bail!("a multicolor export must end in .3mf");
    }
    std::fs::write(path, parts_bytes(parts, meta, slicer)?)?;
    Ok(())
}
