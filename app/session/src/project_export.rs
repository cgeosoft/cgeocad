//! Exports of a project: the GLB file of the visible scene (PLAN.md,
//! section 12 "Documents") and **Export > Package** (section 6).

use crate::project::{ProjectSession, write_atomic};
use crate::project_build::SceneItem;
use anyhow::{Context, Result, bail};
use cocad_openscad::Config;
use cocad_scene::Source;
use cocad_scene::glb::{GlbMaterial, Instance, Mesh as GlbMesh, write_glb};
use cocad_scene::package::{LibraryFile, PackageList, package_files};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// What the GLB export wrote.
#[derive(Clone, Debug, Default)]
pub struct GlbReport {
    pub bytes: Vec<u8>,
    /// The number of different shapes (glTF meshes before the material).
    pub shapes: usize,
    /// The number of nodes: one for each copy.
    pub nodes: usize,
    /// The objects that did not build, with the reason.
    pub errors: Vec<(String, String)>,
}

fn glb_mesh(m: &cocad_geom::mesh::Mesh) -> GlbMesh {
    GlbMesh {
        positions: m.vertices.iter().map(|v| v.to_array()).collect(),
        normals: None,
        indices: m.triangles.iter().flatten().copied().collect(),
    }
}

fn hex(c: [f32; 4]) -> String {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        b(c[0]),
        b(c[1]),
        b(c[2]),
        b(c[3])
    )
}

impl ProjectSession {
    /// The GLB file of the visible objects of the active scene, with their
    /// materials. Each different shape is one mesh, each copy one node.
    pub fn glb(&mut self, cfg: &Config, cancel: &Arc<AtomicBool>) -> Result<GlbReport> {
        let view = self.scene(cfg, cancel);
        let mut meshes: Vec<GlbMesh> = Vec::new();
        let mut keys: Vec<*const cocad_geom::mesh::Mesh> = Vec::new();
        let mut materials: Vec<GlbMaterial> = Vec::new();
        let mut instances = Vec::new();
        for SceneItem {
            object,
            mesh,
            matrix,
            fact,
            color,
            material,
        } in &view.items
        {
            let ptr = Arc::as_ptr(mesh);
            let mi = match keys.iter().position(|k| *k == ptr) {
                Some(i) => i,
                None => {
                    keys.push(ptr);
                    meshes.push(glb_mesh(mesh));
                    meshes.len() - 1
                }
            };
            let mat = match material
                .as_deref()
                .and_then(|n| self.project.material(n).map(|m| (n, m)))
            {
                Some((n, m)) => GlbMaterial::from_material(n, m),
                None => GlbMaterial {
                    name: format!("color {}", hex(*color)),
                    base_color: *color,
                    roughness: 0.5,
                    metal: 0.0,
                },
            };
            let ai = match materials.iter().position(|m| *m == mat) {
                Some(i) => i,
                None => {
                    materials.push(mat);
                    materials.len() - 1
                }
            };
            instances.push(Instance {
                mesh: mi,
                matrix: matrix.to_cols_array(),
                material: Some(ai),
                name: match fact {
                    Some(f) => format!("{object} {f}"),
                    None => object.clone(),
                },
            });
        }
        if instances.is_empty() {
            match view.errors.first() {
                Some((id, e)) => bail!("the object `{id}` does not build: {e}"),
                None => bail!("the scene shows no object"),
            }
        }
        let bytes =
            write_glb(&meshes, &instances, &materials).map_err(|e| anyhow::anyhow!("{}", e.0))?;
        Ok(GlbReport {
            bytes,
            shapes: meshes.len(),
            nodes: instances.len(),
            errors: view.errors,
        })
    }

    /// The SCAD library files that the models use: the core library and
    /// the libraries of the included plugins.
    fn package_libraries(&self) -> Vec<LibraryFile> {
        let mut dirs: Vec<PathBuf> = cocad_openscad::library::core_dir().into_iter().collect();
        dirs.extend(self.library_dirs());
        let mut out = Vec::new();
        for d in dirs {
            let mut files = Vec::new();
            list_files(&d, &d, &mut files);
            for (rel, full) in files {
                out.push(LibraryFile {
                    source: full.display().to_string(),
                    include: rel,
                });
            }
        }
        out
    }

    /// The file list of the package. The files that the `scad` objects
    /// include with a relative path (`use <lib/x.scad>`) are added at their
    /// place.
    pub fn package_list(&self) -> Result<PackageList> {
        let Some(file) = &self.file else {
            bail!("a single model has no project file: use Save as project first");
        };
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = self.base_dir.display().to_string();
        let mut list = package_files(&self.project, &dir, &name, &self.package_libraries());
        for o in &self.project.objects {
            let Source::Scad { file } = &o.source else {
                continue;
            };
            let mut seen = Vec::new();
            local_includes(&self.path_of(file), &mut seen);
            for p in seen {
                let rel = self.relative_path(&p);
                if rel.starts_with("..") || Path::new(&rel).is_absolute() {
                    list.warnings.push(format!(
                        "object `{}`: the file {} is outside the project folder. It is not in the package",
                        o.id,
                        p.display()
                    ));
                    continue;
                }
                if !list.entries.iter().any(|e| e.target == rel) {
                    list.entries.push(cocad_scene::package::PackEntry {
                        source: p.display().to_string(),
                        target: rel,
                        optional: false,
                    });
                }
            }
        }
        list.entries.sort_by(|a, b| a.target.cmp(&b.target));
        Ok(list)
    }

    /// Writes the package zip to `out`. Gives the list of the files in the
    /// zip. A missing file that is not optional is an error.
    pub fn write_package(&self, out: &Path) -> Result<PackageList> {
        let mut list = self.package_list()?;
        let mut written = Vec::new();
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for e in &list.entries {
                let data = match std::fs::read(&e.source) {
                    Ok(d) => d,
                    Err(_) if e.optional => continue,
                    Err(err) => bail!("cannot read {}: {err}", e.source),
                };
                zip.start_file(e.target.as_str(), opts)?;
                zip.write_all(&data)?;
                written.push(e.target.clone());
            }
            zip.finish()?;
        }
        write_atomic(out, &buf.into_inner())
            .with_context(|| format!("cannot write {}", out.display()))?;
        list.entries.retain(|e| written.contains(&e.target));
        Ok(list)
    }
}

/// The files below `dir`, as (path relative to `root` with `/`, full path),
/// in name order.
fn list_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = read.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            list_files(root, &p, out);
        } else if let Ok(rel) = p.strip_prefix(root) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // Temp files of a write that did not end.
            if name.starts_with('.') {
                continue;
            }
            out.push((rel.to_string_lossy().replace('\\', "/"), p));
        }
    }
}

/// The files that `file` includes with `use <...>` or `include <...>` and
/// that exist next to it, and the files that they include, each one time.
fn local_includes(file: &Path, seen: &mut Vec<PathBuf>) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };
    let dir = file.parent().unwrap_or(Path::new("."));
    for word in ["use", "include"] {
        let mut rest = text.as_str();
        while let Some(i) = rest.find(word) {
            let after = rest[i + word.len()..].trim_start();
            rest = &rest[i + word.len()..];
            let Some(a) = after.strip_prefix('<') else {
                continue;
            };
            let Some(end) = a.find('>') else { continue };
            let p = dir.join(a[..end].trim());
            if p.is_file() && !seen.contains(&p) {
                seen.push(p.clone());
                local_includes(&p, seen);
            }
        }
    }
}
