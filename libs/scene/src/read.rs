//! The reader of a `.cgeocad` project file.

use crate::layout;
use crate::model::*;
use crate::place::Place;
use crate::version::VersionReq;
use serde_json::{Map, Value as Json};
use std::fmt;

/// How important an issue is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Information. The project is correct.
    Note,
    /// A problem. CgeoCAD skips or changes the bad item.
    Warning,
}

/// A problem that did not stop the read.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    /// How important the issue is.
    pub level: Level,
    /// The line number from 1, when it is known.
    pub line: Option<usize>,
    /// The text for the user.
    pub message: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(l) => write!(f, "line {l}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

/// A problem that stops the read.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadError {
    /// The line number from 1, when it is known.
    pub line: Option<usize>,
    /// The text for the user.
    pub message: String,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(l) => write!(f, "line {l}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ReadError {}

/// The result of a read: the project and the problems that did not stop
/// the read.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The project.
    pub project: Project,
    /// Notes and warnings, in file order.
    pub issues: Vec<Issue>,
}

struct Ctx<'a> {
    text: &'a str,
    issues: Vec<Issue>,
}

impl Ctx<'_> {
    fn push(&mut self, level: Level, line: Option<usize>, message: String) {
        self.issues.push(Issue {
            level,
            line,
            message,
        });
    }

    fn warn(&mut self, line: Option<usize>, message: String) {
        self.push(Level::Warning, line, message);
    }

    fn note(&mut self, line: Option<usize>, message: String) {
        self.push(Level::Note, line, message);
    }

    fn key(&self, key: &str) -> Option<usize> {
        layout::key_line(self.text, key)
    }

    fn entry(&self, key: &str, i: usize) -> Option<usize> {
        layout::entry_line(self.text, key, i)
    }

    fn sub(&self, key: &str, i: usize, sub: &str) -> Option<usize> {
        layout::sub_line(self.text, key, i, sub)
    }
}

fn err(line: Option<usize>, message: impl Into<String>) -> ReadError {
    ReadError {
        line,
        message: message.into(),
    }
}

/// Text of a scalar. Numbers and booleans become text. Empty text is `None`.
fn as_text(v: &Json) -> Option<String> {
    let t = match v {
        Json::String(s) => s.trim().to_string(),
        Json::Number(n) => n.to_string(),
        Json::Bool(b) => b.to_string(),
        _ => return None,
    };
    (!t.is_empty()).then_some(t)
}

fn vec3(v: &Json) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let n: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
    (n.len() == 3 && n.iter().all(|x| x.is_finite())).then(|| [n[0], n[1], n[2]])
}

/// Parses the text of a `.cgeocad` file.
///
/// The read stops with an error for: text that is not YAML, a root that is
/// not a mapping, no `cgeocad_project` key or a newer version, an object or a
/// scene without a correct id, two objects or two scenes with the same id,
/// an object without a correct source. Other problems are issues.
pub fn parse(text: &str) -> Result<Loaded, ReadError> {
    let root: Json = if text.trim().is_empty() {
        Json::Null
    } else {
        serde_yaml_ng::from_str(text).map_err(|e| {
            let line = e.location().map(|l| l.line());
            err(line, format!("the file is not correct YAML: {e}"))
        })?
    };
    let root = match root {
        Json::Object(m) => m,
        _ => {
            return Err(err(
                None,
                "the file is not a CgeoCAD project: the root must be a mapping",
            ));
        }
    };
    let mut c = Ctx {
        text,
        issues: Vec::new(),
    };
    match root.get("cgeocad_project") {
        None => {
            return Err(err(
                None,
                "the file is not a CgeoCAD project: the key `cgeocad_project` is missing",
            ));
        }
        Some(v) => match v.as_u64() {
            Some(n) if n > VERSION => {
                return Err(err(
                    c.key("cgeocad_project"),
                    format!(
                        "the project has version {n}. This CgeoCAD reads version {VERSION}. \
                         Update CgeoCAD"
                    ),
                ));
            }
            Some(n) if n >= 1 => {}
            _ => {
                return Err(err(
                    c.key("cgeocad_project"),
                    format!("`cgeocad_project` must be a version number, for example {VERSION}"),
                ));
            }
        },
    }
    let mut p = Project::default();
    for (key, value) in &root {
        let line = c.key(key);
        match key.as_str() {
            "cgeocad_project" => {}
            "title" => match as_text(value) {
                Some(t) => p.title = Some(t),
                None if value.is_null() => {}
                None => c.warn(line, "`title` must be text".into()),
            },
            "length_unit" => match value.as_str().and_then(LengthUnit::parse) {
                Some(u) => p.length_unit = u,
                None => c.warn(
                    line,
                    "`length_unit` must be mm, cm, m or in. CgeoCAD uses mm".into(),
                ),
            },
            "plugins" => p.plugins = plugins(value, &mut c),
            "settings" => p.settings = nested(value, "settings", line, &mut c),
            "materials" => p.materials = materials(value, &mut c),
            "models" => p.models = models(value, &mut c),
            "objects" | "scenes" | "views" => {}
            k => {
                if !k.starts_with("x-") {
                    c.note(
                        line,
                        format!("unknown key `{k}`. CgeoCAD keeps it but does not use it"),
                    );
                }
                p.extra.insert(k.to_string(), value.clone());
            }
        }
    }
    if let Some(v) = root.get("objects") {
        p.objects = objects(v, &p, &mut c)?;
    }
    if let Some(v) = root.get("scenes") {
        p.scenes = scenes(v, &p, &mut c)?;
    }
    if let Some(v) = root.get("views") {
        p.views = views(v, &mut c);
    }
    Ok(Loaded {
        project: p,
        issues: c.issues,
    })
}

fn plugins(v: &Json, c: &mut Ctx) -> Vec<(String, VersionReq)> {
    let line = c.key("plugins");
    let mut out = Vec::new();
    match v {
        Json::Null => {}
        Json::Object(m) => {
            for (i, (id, range)) in m.iter().enumerate() {
                let line = c.entry("plugins", i);
                match range.as_str().map(str::parse::<VersionReq>) {
                    Some(Ok(r)) => out.push((id.clone(), r)),
                    Some(Err(e)) => c.warn(line, format!("plugin `{id}`: {e}")),
                    None => c.warn(
                        line,
                        format!("plugin `{id}`: the range must be text, for example \"^0.1\""),
                    ),
                }
            }
        }
        _ => c.warn(line, "`plugins` must be a mapping of plugin ids".into()),
    }
    out
}

/// A mapping of mappings, for example plugin id to settings.
fn nested(v: &Json, what: &str, line: Option<usize>, c: &mut Ctx) -> Nested {
    let mut out = Map::new();
    match v {
        Json::Null => {}
        Json::Object(m) => {
            for (k, inner) in m {
                match inner {
                    Json::Object(_) => {
                        out.insert(k.clone(), inner.clone());
                    }
                    Json::Null => {
                        out.insert(k.clone(), Json::Object(Map::new()));
                    }
                    _ => c.warn(line, format!("{what}: `{k}` must be a mapping of values")),
                }
            }
        }
        _ => c.warn(line, format!("`{what}` must be a mapping")),
    }
    out
}

fn values(v: &Json, what: &str, line: Option<usize>, c: &mut Ctx) -> Values {
    match v {
        Json::Null => Map::new(),
        Json::Object(m) => m.clone(),
        _ => {
            c.warn(line, format!("{what}: `values` must be a mapping"));
            Map::new()
        }
    }
}

fn unit_fraction(
    v: Option<&Json>,
    key: &str,
    line: Option<usize>,
    what: &str,
    c: &mut Ctx,
) -> Option<f64> {
    let v = v?;
    match v.as_f64() {
        Some(x) if (0.0..=1.0).contains(&x) => Some(x),
        _ => {
            c.warn(
                line,
                format!("{what}: `{key}` must be a number from 0 to 1"),
            );
            None
        }
    }
}

/// The `models` block: `.scad` path to a mapping. The keys of an entry are
/// read by `cgeocad_params::definition::parse_entry`.
fn models(v: &Json, c: &mut Ctx) -> Nested {
    let mut out = Map::new();
    let m = match v {
        Json::Null => return out,
        Json::Object(m) => m,
        _ => {
            c.warn(
                c.key("models"),
                "`models` must be a mapping of .scad files".into(),
            );
            return out;
        }
    };
    for (i, (file, entry)) in m.iter().enumerate() {
        match entry {
            Json::Object(_) => {
                out.insert(file.clone(), entry.clone());
            }
            Json::Null => {
                out.insert(file.clone(), Json::Object(Map::new()));
            }
            _ => c.warn(
                c.entry("models", i),
                format!("model `{file}` must be a mapping. CgeoCAD does not use it"),
            ),
        }
    }
    out
}

fn materials(v: &Json, c: &mut Ctx) -> Vec<(String, Material)> {
    let mut out = Vec::new();
    let m = match v {
        Json::Null => return out,
        Json::Object(m) => m,
        _ => {
            c.warn(
                c.key("materials"),
                "`materials` must be a mapping of names".into(),
            );
            return out;
        }
    };
    for (i, (name, item)) in m.iter().enumerate() {
        let line = c.entry("materials", i);
        let what = format!("material `{name}`");
        let Some(obj) = item.as_object() else {
            c.warn(line, format!("{what} must be a mapping"));
            continue;
        };
        let mut mat = Material::default();
        if let Some(col) = obj.get("color") {
            match col.as_str().filter(|s| parse_color(s).is_some()) {
                Some(s) => mat.color = s.trim().to_string(),
                None => c.warn(
                    line,
                    format!("{what}: `color` must be #RRGGBB or #RRGGBBAA"),
                ),
            }
        }
        if let Some(r) = unit_fraction(obj.get("roughness"), "roughness", line, &what, c) {
            mat.roughness = r;
        }
        if let Some(r) = unit_fraction(obj.get("metal"), "metal", line, &what, c) {
            mat.metal = r;
        }
        mat.extra = extra(obj, MATERIAL_KEYS, &what, line, c);
        out.push((name.clone(), mat));
    }
    out
}

/// The keys of `obj` that are not in `known`, with a note for each one.
fn extra(
    obj: &Map<String, Json>,
    known: &[&str],
    what: &str,
    line: Option<usize>,
    c: &mut Ctx,
) -> Map<String, Json> {
    let mut out = Map::new();
    for (k, v) in obj {
        if known.contains(&k.as_str()) {
            continue;
        }
        if !k.starts_with("x-") {
            c.note(
                line,
                format!("{what}: unknown key `{k}`. CgeoCAD keeps it but does not use it"),
            );
        }
        out.insert(k.clone(), v.clone());
    }
    out
}

fn list<'a>(v: &'a Json, key: &str, c: &mut Ctx) -> Result<&'a [Json], ReadError> {
    match v {
        Json::Null => Ok(&[]),
        Json::Array(a) => Ok(a),
        _ => Err(err(c.key(key), format!("`{key}` must be a list"))),
    }
}

fn id_of(item: &Map<String, Json>, what: &str, line: Option<usize>) -> Result<String, ReadError> {
    let Some(id) = item.get("id").and_then(as_text) else {
        return Err(err(line, format!("{what} must have an `id`")));
    };
    if !is_valid_id(&id) {
        return Err(err(
            line,
            format!("{what}: the id `{id}` must have only letters, digits, `_` and `-`"),
        ));
    }
    Ok(id)
}

fn objects(v: &Json, p: &Project, c: &mut Ctx) -> Result<Vec<Object>, ReadError> {
    let mut out: Vec<Object> = Vec::new();
    for (i, item) in list(v, "objects", c)?.iter().enumerate() {
        let line = c.entry("objects", i);
        let what = format!("objects[{i}]");
        let Some(obj) = item.as_object() else {
            return Err(err(line, format!("{what} must be a mapping")));
        };
        let id = id_of(obj, &what, line)?;
        if out.iter().any(|o| o.id == id) {
            return Err(err(line, format!("the object id `{id}` is used two times")));
        }
        let what = format!("object `{id}`");
        let sub = |c: &Ctx, k: &str| c.sub("objects", i, k);
        let file = |c: &mut Ctx| -> Result<String, ReadError> {
            let line = sub(c, "file");
            let Some(f) = obj.get("file").and_then(as_text) else {
                return Err(err(line, format!("{what}: a `file` is necessary")));
            };
            if is_absolute_path(&f) {
                c.warn(
                    line,
                    format!(
                        "{what}: the path `{f}` is absolute. Use a path relative to the \
                         project file, so that the project works on other computers"
                    ),
                );
            }
            Ok(f)
        };
        let source = match obj.get("type").and_then(Json::as_str) {
            Some("scad") => Source::Scad { file: file(c)? },
            Some("mesh") => Source::Mesh { file: file(c)? },
            Some("box") => match obj.get("size").and_then(vec3) {
                Some(s) if s.iter().all(|x| *x > 0.0) => Source::Box { size: s },
                _ => {
                    return Err(err(
                        sub(c, "size"),
                        format!("{what}: a box must have a `size` of three numbers above 0"),
                    ));
                }
            },
            _ => {
                return Err(err(
                    sub(c, "type"),
                    format!("{what}: `type` must be scad, mesh or box"),
                ));
            }
        };
        if obj.contains_key("size") && !matches!(source, Source::Box { .. }) {
            c.warn(sub(c, "size"), format!("{what}: `size` is only for a box"));
        }
        if obj.contains_key("file") && matches!(source, Source::Box { .. }) {
            c.warn(sub(c, "file"), format!("{what}: a box has no `file`"));
        }
        let mut o = Object::new(&id, source);
        o.name = obj.get("name").and_then(as_text);
        o.set = obj.get("set").and_then(as_text);
        o.material = obj.get("material").and_then(as_text);
        if let Some(m) = &o.material
            && p.material(m).is_none()
        {
            c.warn(sub(c, "material"), format!("{what}: no material `{m}`"));
        }
        if let Some(v) = obj.get("values") {
            o.values = values(v, &what, sub(c, "values"), c);
        }
        if let Some(v) = obj.get("place") {
            o.place = place(v, &what, sub(c, "place"), c);
        }
        if let Some(v) = obj.get("units") {
            o.units = nested(v, &format!("{what}: units"), sub(c, "units"), c);
        }
        if let Some(v) = obj.get("settings") {
            o.settings = nested(v, &format!("{what}: settings"), sub(c, "settings"), c);
        }
        if let Some(v) = obj.get("steps") {
            o.steps = steps(v, &what, sub(c, "steps"), c);
        }
        o.extra = extra(obj, OBJECT_KEYS, &what, line, c);
        out.push(o);
    }
    Ok(out)
}

/// The steps of an object. A value that is not a list, and an item without a
/// text `plugin`, give a warning and are not kept.
fn steps(v: &Json, what: &str, line: Option<usize>, c: &mut Ctx) -> Vec<Step> {
    let Some(items) = v.as_array() else {
        if !v.is_null() {
            c.warn(line, format!("{what}: `steps` must be a list"));
        }
        return Vec::new();
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match Step::from_json(item) {
            Some(s) => out.push(s),
            None => c.warn(
                line,
                format!("{what}: steps[{i}] must be a mapping with a `plugin`. CgeoCAD does not use it"),
            ),
        }
    }
    out
}

fn place(v: &Json, what: &str, line: Option<usize>, c: &mut Ctx) -> Place {
    let mut pl = Place::default();
    let Some(obj) = v.as_object() else {
        if !v.is_null() {
            c.warn(
                line,
                format!("{what}: `place` must be a mapping with `at` and `turn`"),
            );
        }
        return pl;
    };
    for (key, slot) in [("at", &mut pl.at), ("turn", &mut pl.turn)] {
        if let Some(x) = obj.get(key) {
            match vec3(x) {
                Some(xyz) => *slot = xyz,
                None => c.warn(line, format!("{what}: `place.{key}` must be three numbers")),
            }
        }
    }
    for k in obj.keys().filter(|k| !PLACE_KEYS.contains(&k.as_str())) {
        c.warn(line, format!("{what}: unknown key `place.{k}` is not used"));
    }
    pl
}

fn scenes(v: &Json, p: &Project, c: &mut Ctx) -> Result<Vec<Scene>, ReadError> {
    let mut out: Vec<Scene> = Vec::new();
    for (i, item) in list(v, "scenes", c)?.iter().enumerate() {
        let line = c.entry("scenes", i);
        let what = format!("scenes[{i}]");
        let Some(obj) = item.as_object() else {
            return Err(err(line, format!("{what} must be a mapping")));
        };
        let id = id_of(obj, &what, line)?;
        if out.iter().any(|s| s.id == id) {
            return Err(err(line, format!("the scene id `{id}` is used two times")));
        }
        let what = format!("scene `{id}`");
        let mut s = Scene {
            id: id.clone(),
            name: obj.get("name").and_then(as_text),
            ..Scene::default()
        };
        match obj.get("show") {
            None | Some(Json::Null) => {}
            Some(Json::Array(ids)) => {
                let sl = c.sub("scenes", i, "show");
                for x in ids {
                    match as_text(x) {
                        Some(o) if p.object(&o).is_none() => {
                            c.warn(sl, format!("{what}: no object `{o}`. It is not shown"));
                            s.show.push(o);
                        }
                        Some(o) if s.show.contains(&o) => {
                            c.warn(sl, format!("{what}: `{o}` is in `show` two times"));
                        }
                        Some(o) => s.show.push(o),
                        None => c.warn(sl, format!("{what}: `show` must be a list of object ids")),
                    }
                }
            }
            Some(_) => c.warn(
                c.sub("scenes", i, "show"),
                format!("{what}: `show` must be a list of object ids"),
            ),
        }
        if let Some(v) = obj.get("values") {
            let vl = c.sub("scenes", i, "values");
            s.values = nested(v, &format!("{what}: values"), vl, c);
            for k in s.values.keys() {
                if p.object(k).is_none() {
                    c.warn(
                        vl,
                        format!("{what}: values for `{k}`, but no object has this id"),
                    );
                }
            }
        }
        s.extra = extra(obj, SCENE_KEYS, &what, line, c);
        out.push(s);
    }
    Ok(out)
}

fn views(v: &Json, c: &mut Ctx) -> Vec<View> {
    let mut out: Vec<View> = Vec::new();
    let items = match v {
        Json::Null => return out,
        Json::Array(a) => a,
        _ => {
            c.warn(c.key("views"), "`views` must be a list".into());
            return out;
        }
    };
    for (i, item) in items.iter().enumerate() {
        let line = c.entry("views", i);
        let Some(obj) = item.as_object() else {
            c.warn(line, format!("views[{i}] must be a mapping"));
            continue;
        };
        let Some(name) = obj.get("name").and_then(as_text) else {
            c.warn(line, format!("views[{i}] must have a `name`"));
            continue;
        };
        if out.iter().any(|w| w.name == name) {
            c.warn(line, format!("the view name `{name}` is used two times"));
            continue;
        }
        let what = format!("view `{name}`");
        let num = |c: &mut Ctx, key: &str| -> Option<f64> {
            let v = obj.get(key)?;
            let n = v.as_f64().filter(|x| x.is_finite());
            if n.is_none() {
                c.warn(line, format!("{what}: `{key}` must be a number"));
            }
            n
        };
        let flag = |c: &mut Ctx, key: &str| -> Option<bool> {
            let v = obj.get(key)?;
            if v.as_bool().is_none() {
                c.warn(line, format!("{what}: `{key}` must be true or false"));
            }
            v.as_bool()
        };
        let mut w = View {
            name: name.clone(),
            yaw: num(c, "yaw").unwrap_or(0.0),
            pitch: num(c, "pitch").unwrap_or(0.0),
            fit: flag(c, "fit").unwrap_or(false),
            distance: num(c, "distance"),
            target: None,
            fov: num(c, "fov"),
            ortho: flag(c, "ortho"),
            extra: Map::new(),
        };
        if let Some(t) = obj.get("target") {
            w.target = vec3(t);
            if w.target.is_none() {
                c.warn(line, format!("{what}: `target` must be three numbers"));
            }
        }
        w.extra = extra(obj, VIEW_KEYS, &what, line, c);
        out.push(w);
    }
    out
}
