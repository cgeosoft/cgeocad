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

/// Parses the text of a .csg file.
pub fn parse(text: String) -> Result<Tree> {
    let mut p = Parser {
        s: text.as_bytes(),
        pos: 0,
        literals: Vec::new(),
    };
    let nodes = p.list(false)?;
    let literals = p.literals;
    Ok(Tree {
        text,
        nodes,
        literals,
    })
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
    literals: Vec<Literal>,
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    /// Statements up to the end of the text, or up to and with the `}`
    /// that closes `nested`.
    fn list(&mut self, nested: bool) -> Result<Vec<Node>> {
        let mut out = Vec::new();
        loop {
            self.skip_space();
            match self.peek() {
                None if nested => bail!("a '}}' is missing at the end"),
                None => return Ok(out),
                Some(b'}') if nested => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'}') => bail!("unexpected '}}' at byte {}", self.pos),
                Some(b';') => self.pos += 1,
                Some(_) => out.push(self.node()?),
            }
        }
    }

    fn node(&mut self) -> Result<Node> {
        let start = self.pos;
        let mut modifiers = String::new();
        while let Some(c @ (b'%' | b'#' | b'!' | b'*')) = self.peek() {
            modifiers.push(c as char);
            self.pos += 1;
            // OpenSCAD writes the prefix before the indent.
            self.skip_space();
        }
        let name_start = self.pos;
        while self.peek().is_some_and(is_ident) {
            self.pos += 1;
        }
        if self.pos == name_start {
            bail!("a name is missing at byte {}", self.pos);
        }
        let name = String::from_utf8_lossy(&self.s[name_start..self.pos]).into_owned();
        self.skip_space();
        if self.peek() != Some(b'(') {
            bail!("'(' is missing after '{name}' at byte {}", self.pos);
        }
        self.args(&name)?;
        let header = name_start..self.pos;
        self.skip_space();
        let children = match self.peek() {
            Some(b';') => {
                self.pos += 1;
                Vec::new()
            }
            Some(b'{') => {
                self.pos += 1;
                self.list(true)?
            }
            _ => bail!(
                "';' or '{{' is missing after '{name}(...)' at byte {}",
                self.pos
            ),
        };
        Ok(Node {
            name,
            modifiers,
            span: start..self.pos,
            header,
            children,
        })
    }

    /// The arguments from `(` up to and with the matching `)`.
    fn args(&mut self, name: &str) -> Result<()> {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                None => bail!("')' is missing after '{name}('"),
                Some(b'"') => self.literal(name)?,
                Some(b'(' | b'[') => {
                    depth += 1;
                    self.pos += 1;
                }
                Some(b')' | b']') => {
                    depth = depth.saturating_sub(1);
                    self.pos += 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                Some(_) => self.pos += 1,
            }
        }
    }

    /// A string literal. OpenSCAD writes the value without escapes, so a
    /// quote ends the literal only when `,`, `)`, `]` or the end follows it.
    fn literal(&mut self, name: &str) -> Result<()> {
        let open = self.pos;
        let mut at = open + 1;
        loop {
            let Some(q) = self.s[at..].iter().position(|&c| c == b'"') else {
                bail!("a string in '{name}(...)' at byte {open} has no end");
            };
            let close = at + q;
            let next = self.s[close + 1..]
                .iter()
                .find(|c| !c.is_ascii_whitespace())
                .copied();
            if matches!(next, None | Some(b',' | b')' | b']')) {
                let file = matches!(name, "import" | "surface") && self.arg_name(open) == "file";
                self.literals.push(Literal {
                    span: open..close + 1,
                    file,
                });
                self.pos = close + 1;
                return Ok(());
            }
            at = close + 1;
        }
    }

    /// The `name` of a `name = "..."` argument, from the position of the quote.
    fn arg_name(&self, quote: usize) -> &str {
        let before = &self.s[..quote];
        let Some(eq) = before.iter().rposition(|c| !c.is_ascii_whitespace()) else {
            return "";
        };
        if before[eq] != b'=' {
            return "";
        }
        let end = before[..eq]
            .iter()
            .rposition(|c| !c.is_ascii_whitespace())
            .map_or(0, |i| i + 1);
        let start = before[..end]
            .iter()
            .rposition(|&c| !is_ident(c))
            .map_or(0, |i| i + 1);
        std::str::from_utf8(&before[start..end]).unwrap_or("")
    }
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

/// The parts that the CSG tree shows.
#[derive(Default)]
pub struct Split {
    /// The pieces of the module split: two or more, or none when the tree
    /// does not divide.
    pub parts: Vec<Part>,
    /// The `%` subtrees, each built on its own: "Reference 1",
    /// "Reference 2" and so on in tree order. They are not printed.
    pub references: Vec<Part>,
    /// How `parts` become the parts of the assembly.
    pub kind: Kind,
    /// The color of each part of `parts` from the model definition, for a
    /// part list (`Kind::Labeled`). Empty, or `None` for a part: no color.
    pub colors: Vec<Option<[u8; 3]>>,
    /// Exact builds that hold the same shapes as `parts`, for the test
    /// that finds the "Other" parts. Empty: `parts` are exact.
    pub cover: Vec<Part>,
    /// Errors that did not stop the job, for the OpenSCAD output.
    pub notes: Vec<String>,
}

impl Split {
    fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.references.is_empty()
    }
}

/// The CSG tree of a model and what the piece files need.
struct Exported {
    tree: Tree,
    dir: PathBuf,
    uses: Vec<String>,
    temp: TempFiles,
}

/// Writes and parses the CSG tree of `file`. `tree` is the text of the
/// tree when the caller has it already, with the same `defines`. `None`
/// when this parser cannot read it: the app can still show the shells, so
/// that is no error.
fn exported(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Exported>> {
    let file = openscad::absolute(file)?;
    let dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
    let csg_path = temp_path("tree.csg");
    let temp = TempFiles(vec![csg_path.clone()]);
    let text = match tree {
        Some(t) => t.to_string(),
        None => {
            export_csg(cfg, &file, defines, &csg_path, cancel)?;
            std::fs::read_to_string(&csg_path).context("cannot read the CSG export")?
        }
    };
    let Ok(tree) = parse(text) else {
        return Ok(None);
    };
    let source = std::fs::read_to_string(&file).unwrap_or_default();
    let uses = font_uses(&source, &dir);
    Ok(Some(Exported {
        tree,
        dir,
        uses,
        temp,
    }))
}

/// The texts of the reference parts: one for each `%` subtree, or one for
/// all of them when there are more than `MAX_REFERENCES`.
fn reference_texts(e: &Exported) -> Vec<String> {
    let refs = backgrounds(&e.tree);
    if refs.len() <= MAX_REFERENCES {
        return (refs.iter())
            .map(|r| reference_text(&e.tree, r, &e.dir, &e.uses))
            .collect();
    }
    let mut all = reference_text(&e.tree, &refs[0], &e.dir, &e.uses);
    for r in &refs[1..] {
        reference_body(&e.tree, r, &e.dir, &mut all);
    }
    vec![all]
}

/// The names and texts of the reference parts of a tree with marks: the
/// `%` subtrees that are not marks of the CgeoCAD library, as in
/// `reference_texts`. `file` is the model, for its folder and its fonts.
pub fn marked_references(text: &str, file: &Path) -> Vec<(String, String)> {
    let Ok(tree) = parse(text.to_string()) else {
        return Vec::new();
    };
    let Ok(file) = openscad::absolute(file) else {
        return Vec::new();
    };
    let dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
    let source = std::fs::read_to_string(&file).unwrap_or_default();
    let uses = font_uses(&source, &dir);
    let refs: Vec<Piece> = (backgrounds(&tree).into_iter())
        .filter(|r| !tree.text[r.node.span.clone()].contains("\"cgeocad:"))
        .collect();
    let texts: Vec<String> = if refs.len() <= MAX_REFERENCES {
        (refs.iter())
            .map(|r| reference_text(&tree, r, &dir, &uses))
            .collect()
    } else {
        let mut all = reference_text(&tree, &refs[0], &dir, &uses);
        for r in &refs[1..] {
            reference_body(&tree, r, &dir, &mut all);
        }
        vec![all]
    };
    let n = texts.len();
    (texts.into_iter().enumerate())
        .map(|(i, t)| (reference_name(i, n), t))
        .collect()
}

/// The name of reference part `i` of `n`.
fn reference_name(i: usize, n: usize) -> String {
    if n == 1 {
        "Reference".to_string()
    } else {
        format!("Reference {}", i + 1)
    }
}

/// Builds each part of an assembly on its own, and each `%` subtree as a
/// reference part. Returns `None` when the tree has neither: the app keeps
/// the shells of the main mesh then.
///
/// The module split gives parts when the CSG tree shows two or more module
/// instances at a level, with `MAX_PIECES` pieces or fewer at the first
/// level, and two or more of them have 3D geometry. The parts are "Part 1",
/// "Part 2", ... in tree order. `color` is the innermost `color()` of the
/// part when the tree has one, else white. It is only a hint: the part has
/// no color of its own.
///
/// A reference part that fails to build is left out. A part that fails to
/// build fails the job.
pub fn render(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Split>> {
    let Some(mut e) = exported(cfg, file, defines, tree, cancel)? else {
        return Ok(None);
    };
    let pieces = split(&e.tree, MAX_PIECES, LEVELS).unwrap_or_default();
    let mut texts = Vec::new();
    let mut colors = Vec::new();
    for p in &pieces {
        texts.push(piece_text(&e.tree, p, &e.dir, &e.uses));
        colors.push(piece_color(&e.tree, p).unwrap_or([0xff; 3]));
    }
    texts.extend(reference_texts(&e));
    let meshes = build_all(cfg, &texts, pieces.len(), &mut e.temp, cancel)?;
    let mut out = Split::default();
    let refs = texts.len() - pieces.len();
    for (i, mesh) in meshes.into_iter().enumerate() {
        let Some(mesh) = mesh else { continue };
        if i < pieces.len() {
            out.parts.push(Part {
                name: format!("Part {}", out.parts.len() + 1),
                color: colors[i],
                mesh,
            });
        } else {
            out.references.push(Part {
                name: reference_name(i - pieces.len(), refs),
                color: [0xff; 3],
                mesh,
            });
        }
    }
    if out.parts.len() < 2 {
        out.parts.clear();
    }
    Ok((!out.is_empty()).then_some(out))
}

/// Builds the `%` subtrees of `file` as reference parts, for a model whose
/// parts come from somewhere else (a multicolor part list). See `render`.
pub fn render_references(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Part>> {
    let Some(mut e) = exported(cfg, file, defines, tree, cancel)? else {
        return Ok(Vec::new());
    };
    let texts = reference_texts(&e);
    let n = texts.len();
    let meshes = build_all(cfg, &texts, 0, &mut e.temp, cancel)?;
    Ok((meshes.into_iter().enumerate())
        .filter_map(|(i, mesh)| {
            Some(Part {
                name: reference_name(i, n),
                color: [0xff; 3],
                mesh: mesh?,
            })
        })
        .collect())
}

/// Finds the parts of a built model, as the app and the command line do.
/// The methods, in this order:
///
/// 1. A multicolor part list with all parts shown: each part builds on its
///    own (`parts::render`). With one part shown, the shells stay.
/// 2. A part list with `all` shown: each value builds on its own
///    (`part_param::render`). When a build fails, the module split finds
///    the parts, and the error goes to `Split::notes`. With one value
///    shown, the pieces of its module split (see `Kind::Shown`), named
///    with its label.
/// 3. The module split (`render`).
///
/// The `%` subtrees build as reference parts with all methods. `defines`
/// are the values of the main build. `None` keeps the shells of the mesh.
pub fn find_parts(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    defines: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Split>> {
    find_parts_in(cfg, file, params, defines, None, cancel)
}

/// `find_parts` with the text of the tree of `file`, when the caller has it
/// already (with the same `defines`, see `crate::marks`).
pub fn find_parts_in(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Split>> {
    let only_references = |kind: Kind| -> Result<Option<Split>> {
        let references = render_references(cfg, file, defines, tree, cancel)?;
        Ok((!references.is_empty()).then_some(Split {
            references,
            kind,
            ..Split::default()
        }))
    };
    if parts::needs_render(params) {
        let parts = parts::render(cfg, file, params, cancel)?;
        let references = render_references(cfg, file, defines, tree, cancel)?;
        return Ok(Some(Split {
            parts,
            references,
            kind: Kind::Colors,
            ..Split::default()
        }));
    }
    if !parts::names(params).is_empty() {
        // One part of the list is shown: its shells are the parts.
        return only_references(Kind::Modules);
    }
    if part_param::needs_render(params) {
        match part_param::render(cfg, file, params, cancel) {
            Ok(built) => {
                let references = render_references(cfg, file, defines, tree, cancel)?;
                return Ok(Some(Split {
                    parts: built.parts,
                    references,
                    kind: Kind::Labeled,
                    colors: built.colors,
                    cover: built.cover,
                    notes: Vec::new(),
                }));
            }
            Err(_) if cancel.load(Ordering::Relaxed) => bail!("cancelled"),
            Err(e) => {
                let mut split = render(cfg, file, defines, tree, cancel)?.unwrap_or_default();
                let name = part_param::selector(params).map_or("part", |(p, _)| p.name.as_str());
                split.notes.push(format!(
                    "The builds of the {name} values failed. The module split finds the parts: {e:#}"
                ));
                return Ok(Some(split));
            }
        }
    }
    if let Some(label) = part_param::shown_label(params) {
        // Parts of the value that touch are one solid of the build. The
        // pieces of the module split can divide them: see `Kind::Shown`.
        let mut notes = Vec::new();
        let pieces = match split_texts(cfg, file, defines, tree, cancel)
            .and_then(|t| build_texts(cfg, &t.unwrap_or_default(), cancel))
        {
            Ok(meshes) => meshes.into_iter().flatten().collect(),
            Err(_) if cancel.load(Ordering::Relaxed) => bail!("cancelled"),
            Err(e) => {
                notes.push(format!("The module split of the part failed: {e:#}"));
                Vec::new()
            }
        };
        let parts = (pieces.into_iter())
            .map(|mesh| Part {
                name: label.clone(),
                color: [0xff; 3],
                mesh,
            })
            .collect();
        let references = render_references(cfg, file, defines, tree, cancel)?;
        return Ok(Some(Split {
            parts,
            references,
            kind: Kind::Shown(label),
            notes,
            ..Split::default()
        }));
    }
    render(cfg, file, defines, tree, cancel)
}

/// The .csg texts of the module split of `file`, one for each piece.
/// `None` when the tree gives fewer than two pieces, or this parser cannot
/// read it.
pub(crate) fn split_texts(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Vec<String>>> {
    let Some(e) = exported(cfg, file, defines, tree, cancel)? else {
        return Ok(None);
    };
    let pieces = split(&e.tree, MAX_PIECES, LEVELS).unwrap_or_default();
    if pieces.len() < 2 {
        return Ok(None);
    }
    Ok(Some(
        (pieces.iter())
            .map(|p| piece_text(&e.tree, p, &e.dir, &e.uses))
            .collect(),
    ))
}

#[cfg(all(test, feature = "suite"))]
#[path = "../suite/inline/src/csg_split.rs"]
mod tests;
