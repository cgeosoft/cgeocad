//! A small reader of 3MF files: the meshes of the objects at the places of
//! the build items. No I/O: it takes the bytes of the file.
//!
//! What it reads:
//!
//! - All model files of the zip (`*.model`). Each `<object>` with a
//!   `<mesh>` gives its vertices and triangles.
//! - Each `<item objectid=".." transform="..">` of `<build>` places one
//!   copy of its object. Without build items, each mesh object is placed one
//!   time without a move.
//!
//! What it does not read: `<components>` (objects made of other objects),
//! colors, materials and the units other than mm. An item of an object
//! without its own mesh is skipped and counted in `Read3mf::skipped`.

use anyhow::{Context, Result, bail};
use cgeocad_geom::mesh::Mesh;
use glam::{Mat4, Vec3, Vec4};
use std::collections::HashMap;
use std::io::{Cursor, Read};

/// The result of [`read_3mf`].
#[derive(Clone, Debug, Default)]
pub struct Read3mf {
    /// All copies in one mesh, in mm.
    pub mesh: Mesh,
    /// The number of build items that the reader skipped.
    pub skipped: usize,
}

/// The value of the attribute `name` in the tag text `tag`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        let i = rest.find(name)?;
        let before = rest[..i].chars().next_back();
        let after = rest[i + name.len()..].trim_start();
        rest = &rest[i + name.len()..];
        if !before.is_some_and(|c| c.is_whitespace()) {
            continue;
        }
        let Some(after) = after.strip_prefix('=') else {
            continue;
        };
        let after = after.trim_start();
        let q = after.chars().next()?;
        if q != '"' && q != '\'' {
            continue;
        }
        let body = &after[1..];
        let end = body.find(q)?;
        return Some(&body[..end]);
    }
}

fn num(tag: &str, name: &str) -> Result<f32> {
    let v = attr(tag, name).with_context(|| format!("a tag has no `{name}`"))?;
    v.trim()
        .parse()
        .with_context(|| format!("`{name}` is not a number: {v}"))
}

/// The tags `<name ...>` of `text`, each as the text between `<` and `>`.
fn tags<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = (usize, &'a str)> + 'a {
    let open = format!("<{name}");
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let i = text[at..].find(&open)? + at;
            let after = text[i + open.len()..].chars().next()?;
            let end = text[i..].find('>')? + i;
            at = end + 1;
            if after.is_whitespace() || after == '>' || after == '/' {
                return Some((i, &text[i + 1..end]));
            }
        }
    })
}

/// The 3MF transform `m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32`:
/// a point (x, y, z) goes to (x, y, z, 1) times the 4 x 3 matrix.
fn transform(text: &str) -> Result<Mat4> {
    let v: Vec<f32> = text
        .split_whitespace()
        .map(|t| t.parse::<f32>())
        .collect::<Result<_, _>>()
        .context("the transform of an item is not a list of numbers")?;
    if v.len() != 12 {
        bail!("the transform of an item has {} numbers, not 12", v.len());
    }
    Ok(Mat4::from_cols(
        Vec4::new(v[0], v[1], v[2], 0.0),
        Vec4::new(v[3], v[4], v[5], 0.0),
        Vec4::new(v[6], v[7], v[8], 0.0),
        Vec4::new(v[9], v[10], v[11], 1.0),
    ))
}

/// The mesh objects of one model text, by id.
fn objects(text: &str, out: &mut HashMap<String, Mesh>) -> Result<()> {
    for (start, tag) in tags(text, "object") {
        let Some(id) = attr(tag, "id") else { continue };
        let end = text[start..]
            .find("</object>")
            .map_or(text.len(), |e| e + start);
        let body = &text[start..end];
        if !body.contains("<mesh") {
            continue;
        }
        let mut mesh = Mesh::default();
        for (_, v) in tags(body, "vertex") {
            mesh.vertices
                .push(Vec3::new(num(v, "x")?, num(v, "y")?, num(v, "z")?));
        }
        let n = mesh.vertices.len() as u32;
        for (_, t) in tags(body, "triangle") {
            let idx = |k: &str| -> Result<u32> {
                let i: u32 = attr(t, k)
                    .with_context(|| format!("a triangle has no `{k}`"))?
                    .trim()
                    .parse()
                    .with_context(|| format!("`{k}` of a triangle is not an index"))?;
                if i >= n {
                    bail!("a triangle uses the vertex {i}, but the object has {n}");
                }
                Ok(i)
            };
            mesh.triangles.push([idx("v1")?, idx("v2")?, idx("v3")?]);
        }
        out.insert(id.to_string(), mesh);
    }
    Ok(())
}

fn append(into: &mut Mesh, m: &Mesh, place: Mat4) {
    let base = into.vertices.len() as u32;
    let flip = place.determinant() < 0.0;
    into.vertices
        .extend(m.vertices.iter().map(|v| place.transform_point3(*v)));
    into.triangles.extend(m.triangles.iter().map(|t| {
        if flip {
            [t[0] + base, t[2] + base, t[1] + base]
        } else {
            [t[0] + base, t[1] + base, t[2] + base]
        }
    }));
}

/// Reads the meshes of a 3MF file (see the module text).
pub fn read_3mf(bytes: &[u8]) -> Result<Read3mf> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).context("the file is not a 3MF zip")?;
    let mut texts = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let name = f.name().map(|n| n.to_string()).unwrap_or_default();
        if !name.to_ascii_lowercase().ends_with(".model") {
            continue;
        }
        let mut t = String::new();
        f.read_to_string(&mut t)
            .with_context(|| format!("cannot read {name}"))?;
        texts.push(t);
    }
    if texts.is_empty() {
        bail!("the 3MF file has no model file");
    }
    let mut meshes: HashMap<String, Mesh> = HashMap::new();
    for t in &texts {
        objects(t, &mut meshes)?;
    }
    let mut out = Read3mf::default();
    let mut items = 0;
    for t in &texts {
        let Some(b) = t.find("<build") else { continue };
        let end = t[b..].find("</build>").map_or(t.len(), |e| e + b);
        for (_, item) in tags(&t[b..end], "item") {
            items += 1;
            let Some(m) = attr(item, "objectid").and_then(|id| meshes.get(id)) else {
                out.skipped += 1;
                continue;
            };
            let place = match attr(item, "transform") {
                Some(tr) => transform(tr)?,
                None => Mat4::IDENTITY,
            };
            append(&mut out.mesh, m, place);
        }
    }
    if items == 0 {
        let mut ids: Vec<&String> = meshes.keys().collect();
        ids.sort();
        for id in ids {
            append(&mut out.mesh, &meshes[id], Mat4::IDENTITY);
        }
    }
    if out.mesh.triangles.is_empty() {
        bail!("the 3MF file has no triangles that the reader can use");
    }
    Ok(out)
}
