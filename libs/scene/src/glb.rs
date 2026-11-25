//! A writer of binary glTF 2.0 (GLB) files.
//!
//! The input is in mm with z up, as in CgeoCAD and OpenSCAD. The file is in
//! meters with y up, as glTF needs: a point (x, y, z) in mm becomes
//! (x, z, -y) / 1000 in meters. The node matrices change in the same way,
//! so that each copy is at the same place.
//!
//! Each different shape is one set of accessors. Each pair of a shape and a
//! material is one glTF mesh. Each instance is one node that points to its
//! mesh, so copies share their data.

use crate::model::Material;
use crate::place::{IDENTITY, Mat4, multiply};
use serde_json::{Value as Json, json};
use std::fmt;

/// A shape: triangles in mm, z up.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Mesh {
    /// The corner points.
    pub positions: Vec<[f32; 3]>,
    /// One normal for each point, or `None`.
    pub normals: Option<Vec<[f32; 3]>>,
    /// Three indices into `positions` for each triangle.
    pub indices: Vec<u32>,
}

/// One copy of a shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    /// The index of the shape in the list of meshes.
    pub mesh: usize,
    /// The place of the copy: a matrix in column order, mm, z up. Use a
    /// matrix of a move and a turn only (no scale or skew).
    pub matrix: [f32; 16],
    /// The index of the material in the list of materials, or `None`.
    pub material: Option<usize>,
    /// The name of the node.
    pub name: String,
}

/// A material for GLB.
#[derive(Debug, Clone, PartialEq)]
pub struct GlbMaterial {
    /// The name.
    pub name: String,
    /// Red, green, blue and alpha from 0 to 1. An alpha below 1 makes the
    /// material transparent.
    pub base_color: [f32; 4],
    /// 0 (smooth) to 1 (rough).
    pub roughness: f32,
    /// 0 (not metal) to 1 (metal).
    pub metal: f32,
}

impl GlbMaterial {
    /// The GLB material of a project material. A color that is not correct
    /// gives light gray.
    pub fn from_material(name: &str, m: &Material) -> Self {
        Self {
            name: name.to_string(),
            base_color: m.rgba().unwrap_or([0.8, 0.8, 0.8, 1.0]),
            roughness: m.roughness as f32,
            metal: m.metal as f32,
        }
    }
}

/// A problem in the input of the GLB writer.
#[derive(Debug, Clone, PartialEq)]
pub struct GlbError(pub String);

impl fmt::Display for GlbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GlbError {}

const MAGIC: u32 = 0x4654_6C67;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;

/// mm, z up to meters, y up: (x, y, z) to (x, z, -y), for a direction.
fn axes(v: [f64; 3]) -> [f64; 3] {
    [v[0], v[2], -v[1]]
}

/// The matrix C that changes mm and z up to meters and y up, and its
/// inverse.
fn convert() -> (Mat4, Mat4) {
    let s = 0.001;
    let c = [
        s, 0.0, 0.0, 0.0, // column x
        0.0, 0.0, -s, 0.0, // column y
        0.0, s, 0.0, 0.0, // column z
        0.0, 0.0, 0.0, 1.0,
    ];
    let inv = [
        1.0 / s,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0 / s,
        0.0,
        0.0,
        -1.0 / s,
        0.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ];
    (c, inv)
}

fn check(
    meshes: &[Mesh],
    instances: &[Instance],
    materials: &[GlbMaterial],
) -> Result<(), GlbError> {
    let e = |m: String| Err(GlbError(m));
    for (i, m) in meshes.iter().enumerate() {
        if !m.indices.len().is_multiple_of(3) {
            return e(format!(
                "mesh {i}: the count of indices is not a multiple of 3"
            ));
        }
        if let Some(x) = m.indices.iter().find(|&&x| x as usize >= m.positions.len()) {
            return e(format!("mesh {i}: the index {x} has no point"));
        }
        if m.normals
            .as_ref()
            .is_some_and(|n| n.len() != m.positions.len())
        {
            return e(format!(
                "mesh {i}: the count of normals is not the count of points"
            ));
        }
        let finite = |v: &[[f32; 3]]| v.iter().flatten().all(|x| x.is_finite());
        if !finite(&m.positions) || !m.normals.as_deref().is_none_or(finite) {
            return e(format!("mesh {i}: a number is not finite"));
        }
    }
    for (i, inst) in instances.iter().enumerate() {
        if inst.mesh >= meshes.len() {
            return e(format!("instance {i}: no mesh {}", inst.mesh));
        }
        if inst.material.is_some_and(|m| m >= materials.len()) {
            return e(format!("instance {i}: no material {:?}", inst.material));
        }
        if !inst.matrix.iter().all(|x| x.is_finite()) {
            return e(format!(
                "instance {i}: a number of the matrix is not finite"
            ));
        }
    }
    Ok(())
}

fn pad(buf: &mut Vec<u8>, byte: u8) {
    while !buf.len().is_multiple_of(4) {
        buf.push(byte);
    }
}

/// Writes a GLB file. Shapes that no instance uses are not in the file.
pub fn write_glb(
    meshes: &[Mesh],
    instances: &[Instance],
    materials: &[GlbMaterial],
) -> Result<Vec<u8>, GlbError> {
    check(meshes, instances, materials)?;
    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<Json> = Vec::new();
    let mut accessors: Vec<Json> = Vec::new();
    let mut view = |bin: &mut Vec<u8>, data: &[u8], target: u32| -> usize {
        pad(bin, 0);
        views.push(json!({
            "buffer": 0, "byteOffset": bin.len(), "byteLength": data.len(), "target": target
        }));
        bin.extend_from_slice(data);
        views.len() - 1
    };
    // Accessors of each used shape: (position, normal, indices).
    let mut shape_acc: Vec<Option<(usize, Option<usize>, usize)>> = vec![None; meshes.len()];
    for inst in instances {
        if shape_acc[inst.mesh].is_some() {
            continue;
        }
        let m = &meshes[inst.mesh];
        let pts: Vec<[f32; 3]> = m
            .positions
            .iter()
            .map(|p| axes(p.map(f64::from)).map(|x| (x * 0.001) as f32))
            .collect();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for p in &pts {
            for a in 0..3 {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
        }
        if pts.is_empty() {
            (min, max) = ([0.0; 3], [0.0; 3]);
        }
        let bytes: Vec<u8> = pts.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
        let v = view(&mut bin, &bytes, ARRAY_BUFFER);
        accessors.push(json!({
            "bufferView": v, "componentType": FLOAT, "count": pts.len(), "type": "VEC3",
            "min": min, "max": max
        }));
        let pos = accessors.len() - 1;
        let nor = m.normals.as_ref().map(|n| {
            let bytes: Vec<u8> = n
                .iter()
                .flat_map(|d| axes(d.map(f64::from)).map(|x| x as f32))
                .flat_map(|x| x.to_le_bytes())
                .collect();
            let v = view(&mut bin, &bytes, ARRAY_BUFFER);
            accessors.push(json!({
                "bufferView": v, "componentType": FLOAT, "count": n.len(), "type": "VEC3"
            }));
            accessors.len() - 1
        });
        let bytes: Vec<u8> = m.indices.iter().flat_map(|x| x.to_le_bytes()).collect();
        let v = view(&mut bin, &bytes, ELEMENT_ARRAY_BUFFER);
        accessors.push(json!({
            "bufferView": v, "componentType": UNSIGNED_INT, "count": m.indices.len(),
            "type": "SCALAR"
        }));
        shape_acc[inst.mesh] = Some((pos, nor, accessors.len() - 1));
    }
    pad(&mut bin, 0);

    let (c, c_inv) = convert();
    let mut gl_meshes: Vec<Json> = Vec::new();
    let mut mesh_of: Vec<((usize, Option<usize>), usize)> = Vec::new();
    let mut nodes: Vec<Json> = Vec::new();
    for inst in instances {
        let k = (inst.mesh, inst.material);
        let mesh = match mesh_of.iter().find(|(key, _)| *key == k) {
            Some((_, i)) => *i,
            None => {
                let (pos, nor, idx) = shape_acc[inst.mesh].expect("accessors of a used shape");
                let mut attributes = json!({ "POSITION": pos });
                if let Some(n) = nor {
                    attributes["NORMAL"] = json!(n);
                }
                let mut prim = json!({ "attributes": attributes, "indices": idx, "mode": 4 });
                if let Some(m) = inst.material {
                    prim["material"] = json!(m);
                }
                gl_meshes.push(json!({ "primitives": [prim] }));
                mesh_of.push((k, gl_meshes.len() - 1));
                gl_meshes.len() - 1
            }
        };
        let m: Mat4 = inst.matrix.map(f64::from);
        let n = multiply(&multiply(&c, &m), &c_inv);
        let mut node = json!({ "name": inst.name, "mesh": mesh });
        let close = n
            .iter()
            .zip(IDENTITY.iter())
            .all(|(a, b)| (a - b).abs() < 1e-12);
        if !close {
            node["matrix"] = json!(n.map(|x| x as f32));
        }
        nodes.push(node);
    }

    let mut doc = json!({
        "asset": { "version": "2.0", "generator": "CgeoCAD" },
        "scene": 0,
        "scenes": [ {} ],
    });
    if !nodes.is_empty() {
        doc["scenes"][0]["nodes"] = json!((0..nodes.len()).collect::<Vec<_>>());
        doc["nodes"] = json!(nodes);
        doc["meshes"] = json!(gl_meshes);
    }
    if !bin.is_empty() {
        doc["buffers"] = json!([{ "byteLength": bin.len() }]);
        doc["bufferViews"] = json!(views);
        doc["accessors"] = json!(accessors);
    }
    if !materials.is_empty() {
        let mats: Vec<Json> = materials
            .iter()
            .map(|m| {
                let mut j = json!({
                    "name": m.name,
                    "pbrMetallicRoughness": {
                        "baseColorFactor": m.base_color,
                        "metallicFactor": m.metal.clamp(0.0, 1.0),
                        "roughnessFactor": m.roughness.clamp(0.0, 1.0),
                    }
                });
                if m.base_color[3] < 1.0 {
                    j["alphaMode"] = json!("BLEND");
                }
                j
            })
            .collect();
        doc["materials"] = json!(mats);
    }

    let mut text = serde_json::to_vec(&doc).map_err(|e| GlbError(e.to_string()))?;
    pad(&mut text, b' ');
    let total = 12 + 8 + text.len() + if bin.is_empty() { 0 } else { 8 + bin.len() };
    let total =
        u32::try_from(total).map_err(|_| GlbError("the file is larger than 4 GB".into()))?;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&MAGIC.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&text);
    if !bin.is_empty() {
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(&CHUNK_BIN.to_le_bytes());
        out.extend_from_slice(&bin);
    }
    Ok(out)
}
