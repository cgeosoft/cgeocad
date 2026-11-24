//! Writes a subtree as plain `.csg` text: one node on each line, without
//! indent, without marks. Equal subtrees give equal text at any depth.

use crate::parse::{BACKGROUND, Role, TOP, Tree};

/// Flags of a node for the writer.
pub(crate) const MARK: u8 = 1;
/// A group that holds only marks.
pub(crate) const ONLY_MARKS: u8 = 2;
/// A subtree that is not in this text, for example a copy in the rest.
pub(crate) const LEFT_OUT: u8 = 4;

pub(crate) struct Writer<'a, 't> {
    pub tree: &'a Tree<'t>,
    /// One value for each node: the bits `MARK`, `ONLY_MARKS`, `LEFT_OUT`.
    pub flags: &'a [u8],
    /// The folder of the model, for relative `import()` paths. Empty: none.
    pub base: &'a str,
}

/// The state of one open node of the writer.
struct Open {
    node: u32,
    next: usize,
    /// Results of the children so far: any geometry, all geometry, first.
    any: bool,
    all: bool,
    first: Option<bool>,
}

impl Writer<'_, '_> {
    /// The text of one subtree, with its own header.
    pub fn text(&self, root: u32) -> (String, bool) {
        let mut out = String::new();
        let geometry = self.write_one(root, false, &mut out).unwrap_or(false);
        (out, geometry)
    }

    /// Decides how a node goes into the text. `None`: it is left out.
    /// `Some(false)`: an empty `group();` takes its place.
    fn place(&self, n: u32, plain_parent: bool) -> Option<bool> {
        let f = self.flags[n as usize];
        let node = self.tree.node(n);
        if f & MARK != 0 || node.modifiers & crate::parse::DISABLED != 0 {
            return None;
        }
        if f & (ONLY_MARKS | LEFT_OUT) != 0 {
            return if plain_parent { None } else { Some(false) };
        }
        Some(true)
    }

    /// Writes one subtree. `check` applies the rules of `place` to the
    /// root too. Returns None when nothing is written.
    fn write_one(&self, root: u32, check: bool, out: &mut String) -> Option<bool> {
        if check {
            match self.place(root, true)? {
                true => {}
                false => {
                    out.push_str("group();\n");
                    return Some(false);
                }
            }
        }
        let mut stack: Vec<Open> = Vec::new();
        if let Some(leaf) = self.open(root, out, &mut stack) {
            return Some(leaf);
        }
        let mut result = false;
        while let Some(top) = stack.last_mut() {
            let node = self.tree.node(top.node);
            if top.next < node.children.len() {
                let c = node.children[top.next];
                top.next += 1;
                let plain = node.role == Role::Plain;
                match self.place(c, plain) {
                    None => {}
                    Some(false) => {
                        out.push_str("group();\n");
                        Self::child(top, false);
                    }
                    Some(true) => {
                        if let Some(g) = self.open(c, out, &mut stack) {
                            let top = stack.last_mut().expect("parent is open");
                            Self::child(top, g);
                        }
                    }
                }
                continue;
            }
            let done = stack.pop().expect("not empty");
            let g = self.geometry(&done);
            if done.node != TOP {
                out.push_str("}\n");
            }
            match stack.last_mut() {
                Some(parent) => Self::child(parent, g),
                None => result = g,
            }
        }
        Some(result)
    }

    fn child(open: &mut Open, g: bool) {
        open.any |= g;
        open.all &= g;
        open.first.get_or_insert(g);
    }

    fn geometry(&self, o: &Open) -> bool {
        let node = self.tree.node(o.node);
        if node.modifiers & BACKGROUND != 0 {
            return false;
        }
        match node.role {
            Role::Primitive => true,
            Role::Boolean => match self.tree.name(o.node) {
                "difference" => o.first.unwrap_or(false),
                "intersection" => o.first.is_some() && o.all,
                _ => o.any,
            },
            _ => o.any,
        }
    }

    /// Writes the header of `n`. A node with children goes on the stack and
    /// gives None. A leaf gives its geometry.
    fn open(&self, n: u32, out: &mut String, stack: &mut Vec<Open>) -> Option<bool> {
        let node = self.tree.node(n);
        if n != TOP {
            if node.modifiers & BACKGROUND != 0 {
                out.push('%');
            }
            self.header(n, out);
        }
        if node.children.is_empty() {
            if n != TOP {
                out.push_str(";\n");
            }
            let leaf = Open {
                node: n,
                next: 0,
                any: false,
                all: true,
                first: None,
            };
            return Some(self.geometry(&leaf));
        }
        if n != TOP {
            out.push_str(" {\n");
        }
        stack.push(Open {
            node: n,
            next: 0,
            any: false,
            all: true,
            first: None,
        });
        None
    }

    /// Writes `name(args)`. String literals get escapes, so OpenSCAD reads
    /// back the same value.
    fn header(&self, n: u32, out: &mut String) {
        let span = self.tree.node(n).header.clone();
        let text = self.tree.text;
        let mut at = span.start;
        for lit in self.tree.literals_in(span.clone()) {
            out.push_str(&text[at..lit.span.start]);
            let value = &text[lit.span.start + 1..lit.span.end - 1];
            if lit.file && !self.base.is_empty() && !is_absolute(value) {
                let base = self.base.trim_end_matches(['/', '\\']);
                quote(&format!("{base}/{value}").replace('\\', "/"), out);
            } else {
                quote(value, out);
            }
            at = lit.span.end;
        }
        out.push_str(&text[at..span.end]);
    }
}

fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/') || p.starts_with('\\') || (b.len() > 1 && b[1] == b':')
}

/// Writes an OpenSCAD string literal for `value`.
pub(crate) fn quote(value: &str, out: &mut String) {
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
}
