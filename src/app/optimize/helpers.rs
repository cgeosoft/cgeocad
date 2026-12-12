use super::*;

/// frame, for a copy at `at` of a print part with the model to print matrix
/// `matrix`. Uses the inverse of `at * matrix`, rotation part only.
pub(crate) fn model_normal(n: Vec3, at: Mat4, matrix: Mat4) -> Vec3 {
    let inv = (at * matrix).inverse();
    (Mat3::from_mat4(inv) * n).normalize_or_zero()
}

/// The triangles `tris` of `mesh` as a mesh of their own.
pub(crate) fn tri_mesh(mesh: &Mesh, tris: &[u32]) -> Mesh {
    let mut map = HashMap::new();
    let mut out = Mesh::default();
    for &t in tris {
        let Some(t) = mesh.triangles.get(t as usize) else {
            continue;
        };
        let t = t.map(|v| {
            *map.entry(v).or_insert_with(|| {
                out.vertices.push(mesh.vertices[v as usize]);
                (out.vertices.len() - 1) as u32
            })
        });
        out.triangles.push(t);
    }
    out
}

/// The print parts on the plate, each one time, in part order.
pub(crate) fn parts_on(o: &pipeline::Outcome) -> Vec<usize> {
    let mut v: Vec<usize> = o.instances.iter().map(|i| i.part).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// The fix counts of the print parts on the plate.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FixCounts {
    pub teardrops: usize,
    pub bridges: usize,
    pub brims: usize,
    pub ears: usize,
    pub holes: usize,
    /// Parts with a bed chamfer.
    pub chamfers: usize,
    /// "part: place" for each place that a fix did not change.
    pub skipped: Vec<String>,
}

/// The sums of the fix reports of the print parts on the plate. Each print
/// part counts one time, also with more copies.
pub(crate) fn fix_counts(o: &pipeline::Outcome) -> FixCounts {
    let mut c = FixCounts::default();
    for k in parts_on(o) {
        let p = &o.parts[k];
        let r = &p.report;
        c.teardrops += r.teardrops;
        c.bridges += r.bridges;
        c.brims += r.brims;
        c.ears += r.ears;
        c.holes += r.holes;
        c.chamfers += usize::from(r.chamfer);
        c.skipped
            .extend(r.skipped.iter().map(|s| format!("{}: {s}", p.name)));
    }
    c
}

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    crate::engine::plural(n, one, many)
}

/// The text about the export of the plate of `o`, for example
/// "Plate: 5 parts, 7 copies. Bed chamfer, 4 teardrops." A plate with no
/// part gives "Model as built.": only STEP can export.
pub(crate) fn summary(o: &pipeline::Outcome) -> String {
    if o.instances.is_empty() {
        return "Model as built.".to_string();
    }
    let parts = parts_on(o).len();
    let mut s = format!(
        "Plate: {}, {}.",
        plural(parts, "part", "parts"),
        plural(o.instances.len(), "copy", "copies")
    );
    let c = fix_counts(o);
    let mut fixes = Vec::new();
    if c.chamfers > 0 {
        fixes.push("Bed chamfer".to_string());
    }
    if c.teardrops > 0 {
        fixes.push(plural(c.teardrops, "teardrop", "teardrops"));
    }
    if c.bridges > 0 {
        fixes.push(plural(c.bridges, "bridge fix", "bridge fixes"));
    }
    if c.brims > 0 {
        fixes.push(plural(c.brims, "brim", "brims"));
    }
    if c.ears > 0 {
        fixes.push(plural(c.ears, "mouse ear", "mouse ears"));
    }
    if c.holes > 0 {
        fixes.push(plural(c.holes, "hole size fix", "hole size fixes"));
    }
    if !fixes.is_empty() {
        s.push(' ');
        s.push_str(&fixes.join(", "));
        s.push('.');
    }
    s
}

/// The 3MF of the plate: one object for each print part on the plate,
/// named as the print part, and one build item for each copy.
pub(crate) fn plate_3mf(o: &pipeline::Outcome, meta: &Meta) -> anyhow::Result<Vec<u8>> {
    let on = o.on_plate();
    let parts = parts_on(o);
    let objects: Vec<(String, &Mesh)> = (parts.iter())
        .map(|&k| (o.parts[k].name.clone(), o.parts[k].mesh.as_ref()))
        .collect();
    let items: Vec<(usize, Mat4)> = (on.iter())
        .map(|(k, at)| (parts.binary_search(k).unwrap_or(0), *at))
        .collect();
    export::plate_3mf_bytes(&objects, &items, meta)
}

/// Writes the plate of `o` to `path` (STL or 3MF, from the extension).
/// `check` can refuse the file before it is written.
pub(crate) fn write_plate(
    path: &Path,
    o: &pipeline::Outcome,
    meta: &Meta,
    check: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if o.instances.is_empty() {
        return Err(
            "No part is on the plate. In the Optimize tab, check the parts in the Plate card."
                .into(),
        );
    }
    check(path)?;
    let bytes = match Format::from_path(path) {
        Some(Format::Stl) => export::stl_bytes(&o.plate_mesh()),
        Some(Format::ThreeMf) => plate_3mf(o, meta).map_err(|e| e.to_string())?,
        _ => return Err("A plate is STL or 3MF.".into()),
    };
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The model mesh of the print part `only` for a STEP export: the part in
/// its model position, without the print fixes. A split part gives its
/// pieces, without the printed pins.
pub(crate) fn only_mesh(o: &pipeline::Outcome, only: &str) -> Result<Mesh, String> {
    if let Some(p) = o.parts.iter().find(|p| p.name == only) {
        return Ok((*p.model).clone());
    }
    let mut out = Mesh::default();
    for p in &o.parts {
        if p.piece
            .as_ref()
            .is_some_and(|(parent, l)| parent == only && l != "pin")
        {
            pipeline::append(&mut out, &p.model, Mat4::IDENTITY);
        }
    }
    if out.is_empty() {
        Err(format!("The model has no print part {only}."))
    } else {
        Ok(out)
    }
}

/// The plate assembly: one part for each copy, in print position on the
/// bed. Then the faces of the check problems in the warning color: all
/// problems with `all_issues`, else only `marked`.
pub(crate) fn plate_assembly(
    o: &pipeline::Outcome,
    all_issues: bool,
    marked: Option<(usize, usize)>,
) -> (Assembly, Vec<Owner>) {
    let mut base = Vec::new();
    let mut overlays = Vec::new();
    for (k, inst) in o.instances.iter().enumerate() {
        let p = &o.parts[inst.part];
        base.push((
            p.name.clone(),
            opt::transformed(&p.mesh, inst.at),
            Owner {
                instance: k,
                issue: None,
            },
        ));
        for (j, issue) in p.issues.iter().enumerate() {
            if !(all_issues || marked == Some((inst.part, j))) || issue.tris.is_empty() {
                continue;
            }
            let faces = tri_mesh(&p.mesh, &issue.tris);
            overlays.push((
                format!("{} problem {}", p.name, j + 1),
                opt::transformed(&faces, inst.at),
                Owner {
                    instance: k,
                    issue: Some(j),
                },
            ));
        }
    }
    base.extend(overlays);
    base.retain(|(_, m, _)| !m.is_empty());
    let sources: Vec<Source> = (base.iter())
        .map(|(name, mesh, _)| Source {
            name: name.clone(),
            color: None,
            mesh,
            shells: crate::assembly::Shells::Whole,
            reference: false,
        })
        .collect();
    let a = Assembly::build(&sources);
    let owners = base.into_iter().map(|(_, _, w)| w).collect();
    (a, owners)
}

/// The name of a problem kind in the Check card and in the MCP result.
pub(crate) fn kind_label(k: check::Kind) -> (&'static str, &'static str) {
    match k {
        check::Kind::Overhang => ("Overhang", "overhang"),
        check::Kind::LongBridge => ("Long bridge", "long_bridge"),
        check::Kind::ThinWall => ("Thin wall", "thin_wall"),
        check::Kind::Arc => ("Arc in a bridge", "arc"),
        check::Kind::SmallIsland => ("Small island", "small_island"),
        check::Kind::TooLarge => ("Too large", "too_large"),
    }
}

/// The color of print part `k` on the plate.
pub(crate) fn part_color(k: usize) -> [f32; 3] {
    PALETTE[k % PALETTE.len()].map(|c| c as f32 / 255.0)
}

pub(crate) fn size_text(s: Vec3) -> String {
    quantity::size(&[s.x as f64, s.y as f64, s.z as f64])
}

/// True when a box of `size` fits `area` in one of the axis orders.
pub(crate) fn box_fits(size: Vec3, area: &opt::Area) -> bool {
    let mut s = size.to_array();
    let mut a = [area.w, area.d, area.h];
    s.sort_by(f32::total_cmp);
    a.sort_by(f32::total_cmp);
    s.iter().zip(&a).all(|(s, a)| *s <= *a + 1e-3)
}

/// The top level keys of the Optimize state (`State::to_json`).
pub(crate) const STATE_KEYS: [&str; 6] = ["area", "gap", "only", "fixes", "parts", "not_printed"];

/// Merges `patch` into `target` as a JSON merge patch (RFC 7386): objects
/// merge key by key, `null` removes a key, other values replace.
pub(crate) fn merge_patch(target: &mut Json, patch: &Json) {
    let Json::Object(p) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Json::Object(Map::new());
    }
    let t = target.as_object_mut().expect("an object");
    for (k, v) in p {
        if v.is_null() {
            t.remove(k);
        } else {
            merge_patch(t.entry(k.clone()).or_insert(Json::Null), v);
        }
    }
}

/// `state` with the partial state `patch` merged in (same keys as
/// `State::to_json`). Unknown keys are an error.
pub(crate) fn merged_state(
    state: &pipeline::State,
    patch: &Json,
    area: opt::Area,
) -> Result<pipeline::State, String> {
    let obj = patch.as_object().ok_or("The state must be an object.")?;
    let unknown: Vec<&str> = (obj.keys())
        .map(String::as_str)
        .filter(|k| !STATE_KEYS.contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "Unknown keys: {}. Use {}.",
            unknown.join(", "),
            STATE_KEYS.join(", ")
        ));
    }
    let mut v = state.to_json();
    merge_patch(&mut v, patch);
    Ok(pipeline::State::from_json(&v, area))
}

// ------------------------------------------------------------- the window ----
