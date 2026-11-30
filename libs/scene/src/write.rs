//! The writer of a `.cgeocad` project file.
//!
//! `to_yaml` writes a full file. `save` writes a project over the text of
//! the old file: it writes only the root blocks that changed. In the blocks
//! `plugins`, `settings`, `materials`, `models`, `objects`, `scenes` and
//! `views` it writes only the entries that changed. In a changed entry of
//! `models` it writes only the keys that changed. Comments and the order of
//! the other blocks, entries and keys stay.

use crate::layout::{self, Block, Entry};
use crate::model::*;
use crate::read;
use crate::yaml::{exact, flow_map, key, num, pair, scalar, vec3};
use serde_json::Value as Json;

const COLLECTIONS: [&str; 7] = [
    "plugins",
    "settings",
    "materials",
    "models",
    "objects",
    "scenes",
    "views",
];

fn extra_pairs(extra: &serde_json::Map<String, Json>) -> Vec<(String, String)> {
    extra.iter().map(|(k, v)| (k.clone(), exact(v))).collect()
}

fn object_entry(ind: &str, o: &Object) -> String {
    let mut s = format!("{ind}- id: {}\n", scalar(&o.id));
    let line = |s: &mut String, k: &str, v: String| *s += &format!("{ind}  {}: {v}\n", key(k));
    if let Some(n) = &o.name {
        line(&mut s, "name", scalar(n));
    }
    line(&mut s, "type", o.source.type_name().into());
    match &o.source {
        Source::Scad { file } | Source::Mesh { file } => line(&mut s, "file", scalar(file)),
        Source::Box { size } => line(&mut s, "size", vec3(size)),
    }
    if let Some(m) = &o.material {
        line(&mut s, "material", scalar(m));
    }
    if let Some(set) = &o.set {
        line(&mut s, "set", scalar(set));
    }
    if !o.values.is_empty() {
        line(&mut s, "values", exact(&Json::Object(o.values.clone())));
    }
    if !o.place.is_origin() {
        let mut pairs = Vec::new();
        if o.place.at != [0.0; 3] {
            pairs.push(("at".to_string(), vec3(&o.place.at)));
        }
        if o.place.turn != [0.0; 3] {
            pairs.push(("turn".to_string(), vec3(&o.place.turn)));
        }
        line(&mut s, "place", flow_map(&pairs));
    }
    if !o.units.is_empty() {
        line(&mut s, "units", exact(&Json::Object(o.units.clone())));
    }
    if !o.settings.is_empty() {
        line(&mut s, "settings", exact(&Json::Object(o.settings.clone())));
    }
    if !o.steps.is_empty() {
        let list = Json::Array(o.steps.iter().map(Step::to_json).collect());
        s += &pair(ind.len() + 2, "steps", &list);
    }
    for (k, v) in extra_pairs(&o.extra) {
        line(&mut s, &k, v);
    }
    s
}

fn scene_entry(ind: &str, sc: &Scene) -> String {
    let mut s = format!("{ind}- id: {}\n", scalar(&sc.id));
    if let Some(n) = &sc.name {
        s += &format!("{ind}  name: {}\n", scalar(n));
    }
    let show: Vec<String> = sc.show.iter().map(|x| scalar(x)).collect();
    s += &format!("{ind}  show: [{}]\n", show.join(", "));
    if !sc.values.is_empty() {
        s += &format!(
            "{ind}  values: {}\n",
            exact(&Json::Object(sc.values.clone()))
        );
    }
    for (k, v) in extra_pairs(&sc.extra) {
        s += &format!("{ind}  {}: {v}\n", key(&k));
    }
    s
}

fn view_entry(ind: &str, v: &View) -> String {
    let mut pairs = vec![
        ("name".to_string(), scalar(&v.name)),
        ("yaw".to_string(), num(v.yaw)),
        ("pitch".to_string(), num(v.pitch)),
        ("fit".to_string(), v.fit.to_string()),
    ];
    if let Some(d) = v.distance {
        pairs.push(("distance".into(), num(d)));
    }
    if let Some(t) = &v.target {
        pairs.push(("target".into(), vec3(t)));
    }
    if let Some(f) = v.fov {
        pairs.push(("fov".into(), num(f)));
    }
    if let Some(o) = v.ortho {
        pairs.push(("ortho".into(), o.to_string()));
    }
    pairs.extend(extra_pairs(&v.extra));
    format!("{ind}- {}\n", flow_map(&pairs))
}

/// An entry of `models` in the block style: the file on one line, the
/// keys of the entry below it.
fn model_entry(ind: &str, file: &str, entry: &Json) -> String {
    match entry.as_object() {
        Some(m) if !m.is_empty() => {
            let mut s = format!("{ind}{}:\n", key(file));
            for (k, v) in m {
                s += &pair(ind.len() + 2, k, v);
            }
            s
        }
        _ => format!("{ind}{}: {{}}\n", key(file)),
    }
}

/// A changed entry `e` of `models` with only its changed keys written
/// again. `None` when the keys of the old entry in the text are not the
/// keys of `old`.
fn splice_model(lines: &[&str], e: Entry, old: &Json, new: &Json) -> Option<String> {
    let (old, new) = (old.as_object()?, new.as_object()?);
    let subs = layout::sub_entries(lines, e)?;
    if subs.is_empty() || new.is_empty() || !subs.iter().map(|(k, _)| k).eq(old.keys()) {
        return None;
    }
    let ind = layout::sub_indent(lines, e)?;
    let mut s = lines[e.lead..=e.start].concat();
    for (k, v) in new {
        match subs.iter().find(|(o, _)| o == k).map(|(_, x)| *x) {
            Some(x) if old.get(k) == Some(v) => s += &lines[x.lead..x.end].concat(),
            Some(x) => {
                s += &lines[x.lead..x.start].concat();
                s += &pair(ind, k, v);
            }
            None => s += &pair(ind, k, v),
        }
        if !s.ends_with('\n') {
            s.push('\n');
        }
    }
    Some(s)
}

fn material_entry(ind: &str, name: &str, m: &Material) -> String {
    let mut pairs = vec![
        ("color".to_string(), scalar(&m.color)),
        ("roughness".to_string(), num(m.roughness)),
        ("metal".to_string(), num(m.metal)),
    ];
    pairs.extend(extra_pairs(&m.extra));
    format!("{ind}{}: {}\n", key(name), flow_map(&pairs))
}

/// The keys of the entries of a collection block.
fn coll_keys(p: &Project, block: &str) -> Vec<String> {
    match block {
        "plugins" => p.plugins.iter().map(|(k, _)| k.clone()).collect(),
        "settings" => p.settings.keys().cloned().collect(),
        "materials" => p.materials.iter().map(|(k, _)| k.clone()).collect(),
        "models" => p.models.keys().cloned().collect(),
        "objects" => p.objects.iter().map(|o| o.id.clone()).collect(),
        "scenes" => p.scenes.iter().map(|s| s.id.clone()).collect(),
        "views" => p.views.iter().map(|v| v.name.clone()).collect(),
        _ => Vec::new(),
    }
}

/// Entry `i` of `a` is the same as entry `j` of `b`.
fn coll_same(a: &Project, i: usize, b: &Project, j: usize, block: &str) -> bool {
    match block {
        "plugins" => a.plugins[i] == b.plugins[j],
        "settings" => a.settings.iter().nth(i) == b.settings.iter().nth(j),
        "materials" => a.materials[i] == b.materials[j],
        "models" => a.models.iter().nth(i) == b.models.iter().nth(j),
        "objects" => a.objects[i] == b.objects[j],
        "scenes" => a.scenes[i] == b.scenes[j],
        "views" => a.views[i] == b.views[j],
        _ => false,
    }
}

/// The text of entry `i` of a collection block.
fn coll_entry(p: &Project, i: usize, block: &str, ind: &str) -> String {
    match block {
        "plugins" => {
            let (id, r) = &p.plugins[i];
            format!("{ind}{}: \"{r}\"\n", key(id))
        }
        "settings" => {
            let (k, v) = p.settings.iter().nth(i).expect("index of a settings entry");
            format!("{ind}{}: {}\n", key(k), exact(v))
        }
        "materials" => material_entry(ind, &p.materials[i].0, &p.materials[i].1),
        "models" => {
            let (file, entry) = p.models.iter().nth(i).expect("index of a models entry");
            model_entry(ind, file, entry)
        }
        "objects" => object_entry(ind, &p.objects[i]),
        "scenes" => scene_entry(ind, &p.scenes[i]),
        "views" => view_entry(ind, &p.views[i]),
        _ => String::new(),
    }
}

/// The root block `block` of `a` and of `b` are the same.
fn block_same(a: &Project, b: &Project, block: &str) -> bool {
    match block {
        "cgeocad_project" => true,
        "title" => a.title == b.title,
        "length_unit" => a.length_unit == b.length_unit,
        "plugins" => a.plugins == b.plugins,
        "settings" => a.settings == b.settings,
        "materials" => a.materials == b.materials,
        "models" => a.models == b.models,
        "objects" => a.objects == b.objects,
        "scenes" => a.scenes == b.scenes,
        "views" => a.views == b.views,
        k => a.extra.get(k) == b.extra.get(k),
    }
}

/// The text of the root block `block`. `None` when the project has no
/// value for it.
fn block_text(p: &Project, block: &str) -> Option<String> {
    match block {
        "cgeocad_project" => Some(format!("cgeocad_project: {VERSION}\n")),
        "title" => p.title.as_ref().map(|t| format!("title: {}\n", scalar(t))),
        "length_unit" => Some(format!("length_unit: {}\n", p.length_unit.as_str())),
        b if COLLECTIONS.contains(&b) => {
            let n = coll_keys(p, b).len();
            (n > 0).then(|| {
                let mut s = format!("{b}:\n");
                for i in 0..n {
                    s += &coll_entry(p, i, b, "  ");
                }
                s
            })
        }
        k => p
            .extra
            .get(k)
            .map(|v| format!("{}: {}\n", key(k), exact(v))),
    }
}

/// The full file of a project.
pub fn to_yaml(p: &Project) -> String {
    let mut out = format!("# yaml-language-server: $schema={SCHEMA_URL}\n");
    for k in ROOT_KEYS {
        if let Some(t) = block_text(p, k) {
            if COLLECTIONS.contains(k) {
                out.push('\n');
            }
            out += &t;
        }
    }
    let extra: Vec<&String> = p.extra.keys().collect();
    if !extra.is_empty() {
        out.push('\n');
    }
    for k in extra {
        out += &block_text(p, k).unwrap_or_default();
    }
    out
}

/// A changed collection block with only the changed entries written again.
/// `None` when the entries of the old block are not clear.
fn splice_entries(lines: &[&str], b: &Block, old: &Project, new: &Project) -> Option<String> {
    let entries = layout::entries(lines, b)?;
    let old_keys = coll_keys(old, &b.key);
    if entries.is_empty() || entries.len() != old_keys.len() {
        return None;
    }
    let ind = " ".repeat(layout::entry_indent(lines, b)?);
    let mut s = lines[b.lead..=b.start].concat();
    let mut used = vec![false; old_keys.len()];
    for (i, k) in coll_keys(new, &b.key).iter().enumerate() {
        let j = old_keys.iter().position(|o| o == k).filter(|&j| !used[j]);
        match j {
            Some(j) if coll_same(new, i, old, j, &b.key) => {
                used[j] = true;
                let e = entries[j];
                s += &lines[e.lead..e.end].concat();
            }
            Some(j) => {
                // A changed entry keeps the comments above it.
                used[j] = true;
                let e = entries[j];
                let model = (b.key == "models")
                    .then(|| {
                        let (_, o) = old.models.iter().nth(j)?;
                        let (_, n) = new.models.iter().nth(i)?;
                        splice_model(lines, e, o, n)
                    })
                    .flatten();
                match model {
                    Some(m) => s += &m,
                    None => {
                        s += &lines[e.lead..e.start].concat();
                        s += &coll_entry(new, i, &b.key, &ind);
                    }
                }
            }
            None => s += &coll_entry(new, i, &b.key, &ind),
        }
        if !s.ends_with('\n') {
            s.push('\n');
        }
    }
    Some(s)
}

fn rank(block: &str) -> usize {
    ROOT_KEYS
        .iter()
        .position(|k| *k == block)
        .unwrap_or(ROOT_KEYS.len())
}

/// Writes `project` over `old`, the text of the file as it is now. Only the
/// blocks and entries that changed are written again. With no old text, or
/// old text that cannot be read, the result is `to_yaml(project)`. When the
/// result does not read back as `project`, the result is also the full
/// file.
pub fn save(old: Option<&str>, project: &Project) -> String {
    let full = || to_yaml(project);
    let Some(old) = old else { return full() };
    let Ok(loaded) = read::parse(old) else {
        return full();
    };
    let prev = &loaded.project;
    let lines = layout::lines(old);
    let blocks = layout::blocks(&lines);
    // Segments of the result: (rank, text). The text before the first block
    // has the rank 0.
    let first = blocks.first().map_or(lines.len(), |b| b.lead);
    let mut segs: Vec<(usize, String)> = vec![(0, lines[..first].concat())];
    let mut seen: Vec<&str> = Vec::new();
    for b in &blocks {
        if seen.contains(&b.key.as_str()) {
            return full();
        }
        seen.push(&b.key);
        let text = if block_same(prev, project, &b.key) {
            lines[b.lead..b.end].concat()
        } else {
            match block_text(project, &b.key) {
                None => String::new(),
                Some(t) => {
                    let spliced = COLLECTIONS
                        .contains(&b.key.as_str())
                        .then(|| splice_entries(&lines, b, prev, project))
                        .flatten();
                    spliced.unwrap_or_else(|| lines[b.lead..b.start].concat() + &t)
                }
            }
        };
        segs.push((rank(&b.key), text));
    }
    let missing = ROOT_KEYS
        .iter()
        .map(|k| k.to_string())
        .chain(project.extra.keys().cloned())
        .filter(|k| !seen.contains(&k.as_str()));
    for k in missing {
        if block_same(prev, project, &k) {
            continue;
        }
        let Some(mut t) = block_text(project, &k) else {
            continue;
        };
        let r = rank(&k);
        if COLLECTIONS.contains(&k.as_str()) || r == ROOT_KEYS.len() {
            t.insert(0, '\n');
        }
        let at = segs
            .iter()
            .skip(1)
            .position(|(sr, _)| *sr > r)
            .map_or(segs.len(), |i| i + 1);
        segs.insert(at, (r, t));
    }
    let mut out = String::new();
    for (_, t) in segs {
        if !out.is_empty() && !out.ends_with('\n') && !t.is_empty() {
            out.push('\n');
        }
        out += &t;
    }
    match read::parse(&out) {
        Ok(l) if l.project == *project => out,
        _ => full(),
    }
}
