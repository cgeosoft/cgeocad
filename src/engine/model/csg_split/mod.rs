//! Finds the parts of an assembly in the CSG tree of a model.
//!
//! OpenSCAD unions all top-level geometry, so parts that touch fuse into one
//! shell. But `openscad -o model.csg` writes the evaluated tree without the
//! geometry, and module instances are `group() { ... }` nodes in it. This
//! module finds the level of the tree where the assembly divides into module
//! instances, writes one .csg file for each piece and renders the pieces in
//! parallel.
//!
//! Reference parts: OpenSCAD keeps the `%` (background) subtrees in the CSG
//! tree, with `%` before the node, and leaves them out of the STL. CgeoCAD
//! builds each outermost `%` subtree on its own, as a reference part: the
//! 3D view shows it, but it is never printed or exported.
//!
//! Limits:
//! - A model that is one part made of modules divides into these modules.
//! - Fonts from `use <x.ttf>` in the main file are added to each piece.
//!   Fonts that only an included or used library adds are not.
//! - OpenSCAD writes strings into the .csg file without escapes. The parser
//!   ends a string at a quote that `,`, `)` or `]` follows, and the piece
//!   files get the escapes. A string that holds such a quote, for example
//!   `text("a\", b")`, is not read correctly.

use crate::assembly::Kind;
use crate::openscad::{self, Config};
use crate::params::Param;
use crate::part_param;
use crate::parts::{self, Part};
use anyhow::{Context, Result, bail};
use cgeocad_openscad::csg::{TempFiles, build_all, export_csg, temp_path};
pub use cgeocad_openscad::csg::{build_texts, is_empty_error};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

mod parser;
mod render;

pub use parser::parse;
pub use render::*;

/// More pieces than this give no split. The app keeps the shells then.
pub const MAX_PIECES: usize = 64;
/// The first level and one level of sub-assemblies, for example
/// `assembly() { board(); armies(); }`. Deeper levels often divide one
/// part into the modules that make it.
pub const LEVELS: usize = 2;

/// Nodes that union their children. The split goes down through them.
const DESCEND: &[&str] = &["group", "union", "multmatrix", "color", "render"];
/// Nodes whose children can become pieces. `union()` is not one: an
/// explicit union joins its children into one part.
const SPLIT_KINDS: &[&str] = &["group", "multmatrix", "color", "render"];
/// Nodes that only move, color or cache their children.
const WRAPPERS: &[&str] = &["multmatrix", "color", "render"];
/// Nodes that need children to make geometry.
const OPERATORS: &[&str] = &[
    "group",
    "union",
    "difference",
    "intersection",
    "hull",
    "minkowski",
    "multmatrix",
    "color",
    "render",
    "linear_extrude",
    "rotate_extrude",
    "offset",
    "projection",
    "resize",
    "mirror",
    "roof",
    "fill",
];

/// One `name(args);` or `name(args) { children }` statement of a .csg file.
#[derive(Debug)]
pub struct Node {
    pub name: String,
    /// The `%`, `#`, `!` and `*` prefixes.
    pub modifiers: String,
    /// The full text of the node, with the prefixes and the children.
    pub span: Range<usize>,
    /// `name(args)` without the prefixes.
    pub header: Range<usize>,
    pub children: Vec<Node>,
}

/// A string literal in the .csg text.
#[derive(Debug)]
struct Literal {
    /// The literal with its quotes.
    span: Range<usize>,
    /// The `file` argument of `import()` or `surface()`.
    file: bool,
}

/// A parsed .csg file.
#[derive(Debug)]
pub struct Tree {
    pub text: String,
    /// The top-level statements.
    pub nodes: Vec<Node>,
    /// All string literals, in text order.
    literals: Vec<Literal>,
}

/// One piece of the assembly: a node and the nodes that contain it.
#[derive(Clone, Debug)]
pub struct Piece<'a> {
    /// From the top level down to the parent of `node`.
    pub ancestors: Vec<&'a Node>,
    pub node: &'a Node,
}

impl Node {
    /// True for `%` (background) and `*` (disabled) nodes. OpenSCAD does not
    /// export them.
    fn is_background(&self) -> bool {
        self.modifiers.contains(['%', '*'])
    }

    /// True when the node makes geometry. An empty `group()` makes none.
    pub fn has_geometry(&self) -> bool {
        !self.is_background() && self.makes_geometry()
    }

    /// True when the node makes geometry without its own modifiers.
    fn makes_geometry(&self) -> bool {
        if self.children.is_empty() {
            return !OPERATORS.contains(&self.name.as_str());
        }
        let mut solid = self.children.iter().filter(|c| !c.is_background());
        match self.name.as_str() {
            "difference" => solid.next().is_some_and(Node::has_geometry),
            "intersection" => solid.all(Node::has_geometry),
            _ => solid.any(Node::has_geometry),
        }
    }

    fn geometry_children(&self) -> Vec<&Node> {
        geometry(&self.children)
    }

    /// True for a module instance or a union: a `group` or `union` node,
    /// also inside wrappers with one child.
    pub fn is_module_like(&self) -> bool {
        let mut n = self;
        while WRAPPERS.contains(&n.name.as_str()) {
            match n.geometry_children().as_slice() {
                [only] => n = only,
                _ => return false,
            }
        }
        matches!(n.name.as_str(), "group" | "union") && n.has_geometry()
    }
}

fn geometry(nodes: &[Node]) -> Vec<&Node> {
    nodes.iter().filter(|n| n.has_geometry()).collect()
}

/// The pieces under `start`, or under the top level when `start` is `None`.
/// The ancestors of each piece are relative: they start below `start`.
fn split_below<'a>(start: Option<&'a Node>, nodes: &'a [Node]) -> Option<Vec<Piece<'a>>> {
    if start.is_some_and(|s| !DESCEND.contains(&s.name.as_str())) {
        return None;
    }
    let mut kind = start.map(|s| s.name.as_str());
    let mut chain: Vec<&Node> = Vec::new();
    let mut kids = geometry(nodes);
    // Go down while there is only one child.
    while let [only] = kids.as_slice() {
        if !DESCEND.contains(&only.name.as_str()) {
            return None;
        }
        chain.push(only);
        kind = Some(only.name.as_str());
        kids = only.geometry_children();
    }
    if kids.is_empty() || kind.is_some_and(|k| !SPLIT_KINDS.contains(&k)) {
        return None;
    }
    let mut pieces = Vec::new();
    flatten(&chain, &kids, &mut pieces);
    if pieces.iter().filter(|p| p.node.is_module_like()).count() < 2 {
        // For example a part made of primitives.
        return None;
    }
    Some(pieces)
}

/// Adds each node as a piece. A wrapper with two or more children, for
/// example `translate() { a(); b(); }`, gives one piece for each child.
fn flatten<'a>(ancestors: &[&'a Node], nodes: &[&'a Node], out: &mut Vec<Piece<'a>>) {
    for &n in nodes {
        let kids = n.geometry_children();
        if WRAPPERS.contains(&n.name.as_str()) && kids.len() >= 2 {
            let mut inner = ancestors.to_vec();
            inner.push(n);
            flatten(&inner, &kids, out);
        } else {
            out.push(Piece {
                ancestors: ancestors.to_vec(),
                node: n,
            });
        }
    }
}

/// Finds the pieces of the assembly. `None` when the tree has no level with
/// two or more module instances, or when that level has more than `max`
/// pieces.
///
/// The first level is the highest node with two or more children. Then each
/// level of sub-assemblies divides further, up to `levels` levels in total,
/// while the total stays at `max` or less. A level divides fully or not at
/// all.
pub fn split(tree: &Tree, max: usize, levels: usize) -> Option<Vec<Piece<'_>>> {
    let mut pieces = split_below(None, &tree.nodes)?;
    if pieces.len() > max {
        return None;
    }
    for _ in 1..levels {
        let mut next = Vec::new();
        let mut divided = false;
        for p in &pieces {
            match split_below(Some(p.node), &p.node.children) {
                Some(sub) => {
                    divided = true;
                    for s in sub {
                        let mut ancestors = p.ancestors.clone();
                        ancestors.push(p.node);
                        ancestors.extend(s.ancestors);
                        next.push(Piece {
                            ancestors,
                            node: s.node,
                        });
                    }
                }
                None => next.push(p.clone()),
            }
        }
        if !divided || next.len() > max {
            break;
        }
        pieces = next;
    }
    Some(pieces)
}

/// More `%` subtrees than this build as one reference part.
pub const MAX_REFERENCES: usize = MAX_PIECES;

/// The outermost `%` (background) nodes that make geometry, with their
/// ancestors, in tree order. `*` (disabled) nodes and their children are
/// left out, as OpenSCAD does.
pub fn backgrounds(tree: &Tree) -> Vec<Piece<'_>> {
    fn walk<'a>(nodes: &'a [Node], ancestors: &mut Vec<&'a Node>, out: &mut Vec<Piece<'a>>) {
        for n in nodes {
            if n.modifiers.contains('*') {
                continue;
            }
            if n.modifiers.contains('%') {
                if n.makes_geometry() {
                    out.push(Piece {
                        ancestors: ancestors.clone(),
                        node: n,
                    });
                }
                continue;
            }
            ancestors.push(n);
            walk(&n.children, ancestors, out);
            ancestors.pop();
        }
    }
    let mut out = Vec::new();
    walk(&tree.nodes, &mut Vec::new(), &mut out);
    out
}

/// The .csg text of a `%` subtree: the node without its `%` mark, inside
/// the groups, transforms and colors above it. Other operators above it
/// (for example the `difference()` that it is a child of) are left out.
/// Inside the subtree, the marks go away and `*` nodes too, so OpenSCAD
/// builds all that its preview shows. `uses` are as in `piece_text`.
pub fn reference_text(tree: &Tree, piece: &Piece, dir: &Path, uses: &[String]) -> String {
    let mut out = String::new();
    for u in uses {
        out.push_str(u);
        out.push('\n');
    }
    reference_body(tree, piece, dir, &mut out);
    out
}

fn reference_body(tree: &Tree, piece: &Piece, dir: &Path, out: &mut String) {
    let kept: Vec<&Node> = (piece.ancestors.iter())
        .filter(|a| DESCEND.contains(&a.name.as_str()))
        .copied()
        .collect();
    for a in &kept {
        write_span(tree, a.header.clone(), dir, out);
        out.push_str(" {\n");
    }
    write_plain(tree, piece.node, dir, out);
    for _ in &kept {
        out.push_str("}\n");
    }
}

/// Writes `node` and its children without their modifiers. `*` children
/// are left out.
fn write_plain(tree: &Tree, node: &Node, dir: &Path, out: &mut String) {
    write_span(tree, node.header.clone(), dir, out);
    if node.children.is_empty() {
        out.push_str(";\n");
        return;
    }
    out.push_str(" {\n");
    for c in node.children.iter().filter(|c| !c.modifiers.contains('*')) {
        write_plain(tree, c, dir, out);
    }
    out.push_str("}\n");
}

/// The innermost `color()` that applies to the whole piece, as RGB.
pub fn piece_color(tree: &Tree, piece: &Piece) -> Option<[u8; 3]> {
    let mut path: Vec<&Node> = piece.ancestors.clone();
    let mut n = piece.node;
    loop {
        path.push(n);
        match n.geometry_children().as_slice() {
            [only] if DESCEND.contains(&n.name.as_str()) => n = only,
            _ => break,
        }
    }
    let node = path.iter().rev().find(|n| n.name == "color")?;
    let args = &tree.text[node.header.clone()];
    let inner = args.split_once('[')?.1.split_once(']')?.0;
    let mut rgb = [0u8; 3];
    let mut values = inner.split(',').map(|v| v.trim().parse::<f32>());
    for c in &mut rgb {
        *c = (values.next()?.ok()?.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    Some(rgb)
}

/// The .csg text of one piece: the headers of its ancestors around the
/// piece. `file` paths of `import()` and `surface()` become absolute, based
/// on `dir`, the folder of the model. `uses` are `use <...>` lines to put
/// first, for example for fonts.
pub fn piece_text(tree: &Tree, piece: &Piece, dir: &Path, uses: &[String]) -> String {
    let mut out = String::new();
    for u in uses {
        out.push_str(u);
        out.push('\n');
    }
    for a in &piece.ancestors {
        write_span(tree, a.header.clone(), dir, &mut out);
        out.push_str(" {\n");
    }
    write_span(tree, piece.node.span.clone(), dir, &mut out);
    out.push('\n');
    for _ in &piece.ancestors {
        out.push_str("}\n");
    }
    out
}

/// Copies a span of the tree text. String literals get escapes, so
/// OpenSCAD reads back the same value.
fn write_span(tree: &Tree, span: Range<usize>, dir: &Path, out: &mut String) {
    let first = tree.literals.partition_point(|l| l.span.start < span.start);
    let mut at = span.start;
    for lit in tree.literals[first..]
        .iter()
        .take_while(|l| l.span.end <= span.end)
    {
        out.push_str(&tree.text[at..lit.span.start]);
        let value = &tree.text[lit.span.start + 1..lit.span.end - 1];
        if lit.file {
            out.push_str(&quote(&scad_path(&dir.join(value))));
        } else {
            out.push_str(&quote(value));
        }
        at = lit.span.end;
    }
    out.push_str(&tree.text[at..span.end]);
}

/// A path with forward slashes, which OpenSCAD reads on all systems.
fn scad_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// An OpenSCAD string literal for `value`.
fn quote(value: &str) -> String {
    let mut s = String::with_capacity(value.len() + 2);
    s.push('"');
    for c in value.chars() {
        match c {
            '\\' => s.push_str("\\\\"),
            '"' => s.push_str("\\\""),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            _ => s.push(c),
        }
    }
    s.push('"');
    s
}

/// `use <font>` lines with absolute paths for the font files that the
/// model file loads with `use <x.ttf>`.
pub fn font_uses(source: &str, dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(i) = rest.find("use") {
        let after = rest[i + 3..].trim_start();
        rest = &rest[i + 3..];
        let Some(inner) = after.strip_prefix('<') else {
            continue;
        };
        let Some((name, _)) = inner.split_once('>') else {
            break;
        };
        let lower = name.to_ascii_lowercase();
        if [".ttf", ".otf", ".ttc"].iter().any(|e| lower.ends_with(e)) {
            let path = dir.join(name.trim());
            if path.is_file() {
                out.push(format!("use <{}>", scad_path(&path)));
            }
        }
    }
    out
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/csg_split.rs"]
mod tests;
