//! The rules of section 5 of `PLAN.md`: which group a mark belongs to, the
//! place, parent, color and cut of a fact, and the copy rule.

use std::collections::HashMap;

use crate::emit::{LEFT_OUT, MARK, ONLY_MARKS, Writer};
use crate::mark::{self, Mark};
use crate::parse::{self, BACKGROUND, NONE, ParseError, Role, TOP, Tree};
use crate::size::{IDENTITY, Mat, column_order, mul};
use crate::{Built, Copy, Fact, Field, Finding, Level, Model, Options, Reading, Shape, Unit};

/// Kinds that own no geometry.
const NO_GEOMETRY: &[&str] = &["warn", "note", "field"];

/// True when a mark owns the geometry of its group. A `hardware` mark with
/// `geometry=none` is a row without geometry (`cocad_hardware`). Other
/// `hardware` marks (`cocad_bolt`, `cocad_nut`, ...) own their geometry.
fn owns_geometry(kind: &str, data: &[(String, String)]) -> bool {
    if NO_GEOMETRY.contains(&kind) {
        return false;
    }
    !(kind == "hardware" && data.iter().any(|(k, v)| k == "geometry" && v == "none"))
}

/// The mark node of `n`, when `n` is one: a `%` node that holds, through
/// nodes with one child, a `text()` whose text starts with `cocad:`.
/// Returns the text of the mark.
fn mark_text<'t>(tree: &Tree<'t>, n: u32) -> Option<&'t str> {
    let node = tree.node(n);
    if node.modifiers & BACKGROUND == 0 {
        return None;
    }
    let mut at = n;
    for _ in 0..4 {
        let a = tree.node(at);
        if tree.name(at) == "text" {
            let lit = tree.literals_in(a.header.clone()).first()?;
            let value = &tree.text[lit.span.start + 1..lit.span.end - 1];
            return value.starts_with(mark::PREFIX).then_some(value);
        }
        match a.children.as_slice() {
            [only] => at = *only,
            _ => return None,
        }
    }
    None
}

/// The flags `MARK` and `ONLY_MARKS` of each node, and the mark texts.
fn mark_flags<'t>(tree: &Tree<'t>) -> (Vec<u8>, Vec<(u32, &'t str)>) {
    let mut flags = vec![0u8; tree.nodes.len()];
    let mut marks = Vec::new();
    for (i, node) in tree.nodes.iter().enumerate() {
        if node.modifiers & BACKGROUND != 0
            && let Some(t) = mark_text(tree, i as u32)
        {
            flags[i] |= MARK;
            marks.push((i as u32, t));
        }
    }
    if marks.is_empty() {
        return (flags, marks);
    }
    // Children have higher indices, so this goes bottom-up.
    for i in (1..tree.nodes.len()).rev() {
        let node = &tree.nodes[i];
        if node.children.is_empty() || tree.name(i as u32) != "group" {
            continue;
        }
        let only = node.children.iter().all(|&c| {
            let f = flags[c as usize];
            f & MARK != 0 || (!tree.node(c).is_background() && f & ONLY_MARKS != 0)
        });
        if only {
            flags[i] |= ONLY_MARKS;
        }
    }
    (flags, marks)
}

/// Removes the marks from the text of a `.csg` file. All other text stays
/// as it is, so that the reference parts of CoCAD 0.8.0 read the same.
pub fn strip_marks(text: &str) -> Result<String, ParseError> {
    if !text.contains(mark::PREFIX) {
        return Ok(text.to_string());
    }
    let tree = parse::parse(text)?;
    let (_, marks) = mark_flags(&tree);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (n, _) in marks {
        let span = tree.node(n).span.clone();
        if span.start >= at {
            out.push_str(&text[at..span.start]);
            at = span.end;
        }
    }
    out.push_str(&text[at..]);
    Ok(out)
}

/// Data of each node from the walk down the tree.
struct Walk {
    /// The node is in the geometry: no `%` or `*` node above it.
    live: Vec<bool>,
    /// Index into `mats`: the product of the `multmatrix` nodes down to and
    /// with this node.
    mat: Vec<u32>,
    mats: Vec<Mat>,
    /// A boolean is above the node.
    cut: Vec<bool>,
    /// The outermost boolean or other operation above the node, or `NONE`.
    outer: Vec<u32>,
}

fn walk(tree: &Tree) -> Walk {
    let n = tree.nodes.len();
    let mut w = Walk {
        live: vec![false; n],
        mat: vec![0; n],
        mats: vec![IDENTITY],
        cut: vec![false; n],
        outer: vec![NONE; n],
    };
    w.live[0] = true;
    for i in 1..n {
        let node = &tree.nodes[i];
        let p = node.parent as usize;
        let parent = &tree.nodes[p];
        w.live[i] = w.live[p] && !parent.is_background();
        w.cut[i] = w.cut[p] || parent.role == Role::Boolean;
        w.outer[i] = if w.outer[p] != NONE {
            w.outer[p]
        } else if matches!(parent.role, Role::Boolean | Role::Operation) {
            p as u32
        } else {
            NONE
        };
        w.mat[i] = w.mat[p];
        if tree.name(i as u32) == "multmatrix" {
            let mut local = IDENTITY;
            let mut count = 0;
            for (slot, v) in local
                .iter_mut()
                .zip(parse::numbers(&tree.text[node.header.clone()]))
            {
                *slot = v;
                count += 1;
            }
            if count >= 12 {
                w.mats.push(mul(&w.mats[w.mat[p] as usize], &local));
                w.mat[i] = (w.mats.len() - 1) as u32;
            }
        }
    }
    w
}

/// The RGBA of a `color()` header.
fn color_of(tree: &Tree, n: u32) -> Option<[f32; 4]> {
    let v: Vec<f64> = parse::numbers(&tree.text[tree.node(n).header.clone()]).collect();
    match v.as_slice() {
        [r, g, b] => Some([*r as f32, *g as f32, *b as f32, 1.0]),
        [r, g, b, a, ..] => Some([*r as f32, *g as f32, *b as f32, *a as f32]),
        _ => None,
    }
}

/// The color of a group: the nearest `color()` at or above it, else the
/// one color of all its children with geometry.
fn group_color(tree: &Tree, flags: &[u8], g: u32) -> Option<[f32; 4]> {
    let mut at = g;
    while at != NONE {
        if tree.name(at) == "color" {
            return color_of(tree, at);
        }
        at = tree.node(at).parent;
    }
    let mut kids =
        tree.node(g).children.iter().copied().filter(|&c| {
            flags[c as usize] & (MARK | ONLY_MARKS) == 0 && !tree.node(c).is_background()
        });
    let first = kids.next()?;
    if tree.name(first) != "color" {
        return None;
    }
    let header = &tree.text[tree.node(first).header.clone()];
    kids.all(|c| &tree.text[tree.node(c).header.clone()] == header)
        .then(|| color_of(tree, first))
        .flatten()
}

fn finding(level: Level, code: &str, text: String, facts: Vec<u32>) -> Finding {
    Finding {
        level,
        code: code.to_string(),
        text,
        facts,
    }
}

/// Reads a `.csg` text. A tree without marks gives `Reading::NoMarks`, and
/// the reader then does no more work.
pub fn read(text: &str, options: &Options) -> Result<Reading, ParseError> {
    if !text.contains(mark::PREFIX) {
        return Ok(Reading::NoMarks {
            findings: Vec::new(),
        });
    }
    let tree = parse::parse(text)?;
    let (mut flags, marks) = mark_flags(&tree);
    let w = walk(&tree);

    // Facts: each mark belongs to the nearest group above it that holds
    // more than marks.
    let mut model = Model::default();
    let mut groups: Vec<u32> = Vec::new();
    let mut other_versions: Vec<String> = Vec::new();
    let mut bad = 0usize;
    for &(m, t) in &marks {
        if !w.live[m as usize] {
            continue;
        }
        let mut g = tree.node(m).parent;
        while g != TOP && flags[g as usize] & ONLY_MARKS != 0 {
            g = tree.node(g).parent;
        }
        match mark::read(t) {
            Mark::Known { kind, data } => {
                let geometry = owns_geometry(&kind, &data);
                model.facts.push(Fact {
                    id: model.facts.len() as u32,
                    parent: None,
                    kind,
                    data,
                    color: None,
                    matrix: column_order(&w.mats[w.mat[g as usize] as usize]),
                    shape: String::new(),
                    cut: geometry && w.cut[g as usize],
                    built: if geometry {
                        Built::Rest
                    } else {
                        Built::Nothing
                    },
                });
                groups.push(g);
            }
            Mark::OtherVersion(v) => {
                if !other_versions.contains(&v) {
                    other_versions.push(v);
                }
            }
            Mark::Bad => bad += 1,
        }
    }
    let mut findings = Vec::new();
    if !other_versions.is_empty() {
        findings.push(finding(
            Level::Note,
            "tree-mark-version",
            format!(
                "Marks of version {} are ignored. This reader knows version {}.",
                other_versions.join(", "),
                mark::MARK_VERSION
            ),
            Vec::new(),
        ));
    }
    if bad > 0 {
        findings.push(finding(
            Level::Note,
            "tree-mark-bad",
            format!("{bad} marks have no version and are ignored."),
            Vec::new(),
        ));
    }
    if model.facts.is_empty() {
        return Ok(Reading::NoMarks { findings });
    }

    // The group of each fact with geometry. The first fact of a group owns it.
    let mut owner = vec![NONE; tree.nodes.len()];
    for (f, &g) in model.facts.iter().zip(&groups) {
        if f.has_geometry() && owner[g as usize] == NONE {
            owner[g as usize] = f.id;
        }
    }
    // Parents.
    for (i, &g) in groups.iter().enumerate() {
        let mut at = if model.facts[i].has_geometry() {
            tree.node(g).parent
        } else {
            g
        };
        while at != NONE && owner[at as usize] == NONE {
            at = tree.node(at).parent;
        }
        if at != NONE {
            model.facts[i].parent = Some(owner[at as usize]);
        }
    }
    // Copy candidates: owned groups with no owned group inside.
    let mut inner = vec![false; tree.nodes.len()];
    for (i, o) in owner.iter().enumerate() {
        if *o == NONE {
            continue;
        }
        let mut at = tree.nodes[i].parent;
        while at != NONE && !inner[at as usize] {
            inner[at as usize] = true;
            at = tree.node(at).parent;
        }
    }
    // The copy rule (O29), by the outermost operation above each candidate.
    let mut by_outer: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut sources: Vec<(u32, u32)> = Vec::new(); // (node to build, fact)
    for (g, &o) in owner.iter().enumerate() {
        if o == NONE || inner[g] {
            continue;
        }
        match w.outer[g] {
            NONE => sources.push((g as u32, o)),
            x => by_outer.entry(x).or_default().push(o),
        }
    }
    let mut outers: Vec<_> = by_outer.into_iter().collect();
    outers.sort_unstable();
    for (x, facts) in outers {
        if let [only] = facts.as_slice() {
            sources.push((x, *only));
            continue;
        }
        for &f in &facts {
            findings.push(finding(
                Level::Note,
                "tree-part-in-boolean",
                format!(
                    "This part and {} other parts are in one {}(). They are built with the rest.",
                    facts.len() - 1,
                    tree.name(x)
                ),
                vec![f],
            ));
        }
    }
    sources.sort_unstable();

    // Shapes and copies.
    let base = Writer {
        tree: &tree,
        flags: &flags,
        base: &options.base_dir,
    };
    let mut by_hash: HashMap<String, usize> = HashMap::new();
    for &(s, f) in &sources {
        let (text, _) = base.text(s);
        let hash = crate::sha::shape_hash(&text);
        let shape = *by_hash.entry(hash.clone()).or_insert_with(|| {
            model.shapes.push(Shape {
                hash: hash.clone(),
                text,
            });
            model.shapes.len() - 1
        });
        let p = tree.node(s).parent;
        let matrix = if p == NONE {
            IDENTITY
        } else {
            w.mats[w.mat[p as usize] as usize]
        };
        let fact = &mut model.facts[f as usize];
        fact.built = Built::Copy(model.copies.len());
        fact.shape = hash;
        model.copies.push(Copy {
            shape,
            matrix: column_order(&matrix),
            fact: Some(f),
        });
    }
    // Shape and color of the other facts.
    for (i, &g) in groups.iter().enumerate() {
        let f = &mut model.facts[i];
        if !f.has_geometry() {
            continue;
        }
        f.color = group_color(&tree, &flags, g);
        if f.shape.is_empty() {
            f.shape = crate::sha::shape_hash(&base.text(g).0);
        }
    }

    // The rest.
    for &(s, _) in &sources {
        flags[s as usize] |= LEFT_OUT;
    }
    let rest = Writer {
        tree: &tree,
        flags: &flags,
        base: &options.base_dir,
    };
    let (text, geometry) = rest.text(TOP);
    // A copy of the whole tree leaves nothing.
    let whole = sources.iter().any(|&(s, _)| s == TOP);
    model.rest = (geometry && !whole).then_some(text);

    units_and_findings(&mut model, &mut findings);
    model.findings = findings;
    Ok(Reading::Marked(model))
}

/// Joins the fields to their units, and collects the `warn` and `note` marks.
fn units_and_findings(model: &mut Model, findings: &mut Vec<Finding>) {
    let mut marks = Vec::new();
    for f in &model.facts {
        match f.kind.as_str() {
            "unit" => {
                let id = f.get("id").unwrap_or("").to_string();
                if let Some(first) = model.units.iter().find(|u| u.id == id) {
                    findings.push(finding(
                        Level::Warning,
                        "tree-unit-twice",
                        format!("Two units have the id \"{id}\"."),
                        vec![first.fact, f.id],
                    ));
                    continue;
                }
                model.units.push(Unit {
                    id,
                    fact: f.id,
                    fields: Vec::new(),
                });
            }
            "warn" | "note" => marks.push(finding(
                if f.kind == "warn" {
                    Level::Warning
                } else {
                    Level::Note
                },
                f.get("code").unwrap_or(""),
                f.get("text").unwrap_or("").to_string(),
                f.parent.into_iter().collect(),
            )),
            _ => {}
        }
    }
    for f in &model.facts {
        if f.kind != "field" {
            continue;
        }
        let id = f.get("id").unwrap_or("");
        let field = Field {
            key: f.get("key").unwrap_or("").to_string(),
            kind: f.get("type").unwrap_or("").to_string(),
            default: f.get("default").unwrap_or("").to_string(),
            value: f.get("value").map(str::to_string),
            fact: f.id,
        };
        match model.units.iter_mut().find(|u| u.id == id) {
            Some(u) => u.fields.push(field),
            None => findings.push(finding(
                Level::Note,
                "tree-field-alone",
                format!("The field \"{}\" has no unit \"{id}\".", field.key),
                vec![f.id],
            )),
        }
    }
    findings.splice(0..0, marks);
}
