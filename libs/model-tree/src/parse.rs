//! Parser of the `.csg` text that OpenSCAD writes. It has no recursion, so
//! a tree of any depth is safe.

use std::fmt;
use std::ops::Range;

/// The `%` modifier: a background node. OpenSCAD keeps it in the tree but
/// not in the geometry.
pub(crate) const BACKGROUND: u8 = 1;
/// The `*` modifier: a disabled node.
pub(crate) const DISABLED: u8 = 2;
/// The `#` modifier: a highlighted node.
pub(crate) const HIGHLIGHT: u8 = 4;
/// The `!` modifier: a root node.
pub(crate) const ROOT: u8 = 8;

/// The index of the pseudo node that holds the top-level statements.
pub(crate) const TOP: u32 = 0;
/// No node.
pub(crate) const NONE: u32 = u32::MAX;

/// An error in the `.csg` text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// The byte offset in the text where the error is.
    pub offset: usize,
    /// What is wrong, in English.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.message, self.offset)
    }
}

impl std::error::Error for ParseError {}

/// What a node does with its children.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// `group`, `union`, `multmatrix`, `color`, `render`: the geometry of the
    /// children stays the same, at most it moves.
    Plain,
    /// `difference`, `intersection`, `hull`, `minkowski`.
    Boolean,
    /// An other operation that changes its children, for example
    /// `linear_extrude`.
    Operation,
    /// A node that makes geometry itself, for example `cube`.
    Primitive,
}

/// Names of operations that need children to make geometry.
const OPERATIONS: &[&str] = &[
    "linear_extrude",
    "rotate_extrude",
    "offset",
    "projection",
    "resize",
    "mirror",
    "roof",
    "fill",
];

fn role_of(name: &str, has_children: bool) -> Role {
    match name {
        "group" | "union" | "multmatrix" | "color" | "render" | "" => Role::Plain,
        "difference" | "intersection" | "hull" | "minkowski" => Role::Boolean,
        n if OPERATIONS.contains(&n) => Role::Operation,
        _ if has_children => Role::Operation,
        _ => Role::Primitive,
    }
}

/// One statement `name(args);` or `name(args) { children }`.
#[derive(Clone, Debug)]
pub(crate) struct Node {
    /// The name, for example `multmatrix`.
    pub name: Range<usize>,
    /// The bits `BACKGROUND`, `DISABLED`, `HIGHLIGHT` and `ROOT`.
    pub modifiers: u8,
    /// The full text with the modifiers and the children.
    pub span: Range<usize>,
    /// `name(args)` without the modifiers.
    pub header: Range<usize>,
    pub parent: u32,
    pub children: Vec<u32>,
    pub role: Role,
}

impl Node {
    /// True for `%` and `*` nodes, which make no geometry.
    pub fn is_background(&self) -> bool {
        self.modifiers & (BACKGROUND | DISABLED) != 0
    }
}

/// A string literal in the text.
#[derive(Clone, Debug)]
pub(crate) struct Literal {
    /// The literal with its quotes.
    pub span: Range<usize>,
    /// True for the `file` argument of `import()` and `surface()`.
    pub file: bool,
}

/// A parsed tree. Node 0 is the pseudo node `TOP`. The nodes are in text
/// order, so a parent has a lower index than its children.
#[derive(Debug)]
pub(crate) struct Tree<'t> {
    pub text: &'t str,
    pub nodes: Vec<Node>,
    /// All string literals, in text order.
    pub literals: Vec<Literal>,
}

impl<'t> Tree<'t> {
    pub fn name(&self, n: u32) -> &'t str {
        &self.text[self.nodes[n as usize].name.clone()]
    }

    pub fn node(&self, n: u32) -> &Node {
        &self.nodes[n as usize]
    }

    /// The literals inside `span`, in text order.
    pub fn literals_in(&self, span: Range<usize>) -> &[Literal] {
        let first = self.literals.partition_point(|l| l.span.start < span.start);
        let last = self.literals.partition_point(|l| l.span.end <= span.end);
        &self.literals[first..last.max(first)]
    }
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

struct Parser<'t> {
    s: &'t [u8],
    pos: usize,
    nodes: Vec<Node>,
    literals: Vec<Literal>,
}

/// Parses the text of a `.csg` file.
pub(crate) fn parse(text: &str) -> Result<Tree<'_>, ParseError> {
    let mut p = Parser {
        s: text.as_bytes(),
        pos: 0,
        nodes: Vec::with_capacity(text.len() / 64),
        literals: Vec::new(),
    };
    p.nodes.push(Node {
        name: 0..0,
        modifiers: 0,
        span: 0..text.len(),
        header: 0..0,
        parent: NONE,
        children: Vec::new(),
        role: Role::Plain,
    });
    p.run()?;
    Ok(Tree {
        text,
        nodes: p.nodes,
        literals: p.literals,
    })
}

impl Parser<'_> {
    fn error<T>(&self, message: impl Into<String>) -> Result<T, ParseError> {
        Err(ParseError {
            offset: self.pos,
            message: message.into(),
        })
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn run(&mut self) -> Result<(), ParseError> {
        // The open nodes, from the top down.
        let mut open: Vec<u32> = vec![TOP];
        loop {
            self.skip_space();
            match self.peek() {
                None if open.len() > 1 => return self.error("a '}' is missing at the end"),
                None => return Ok(()),
                Some(b'}') if open.len() > 1 => {
                    self.pos += 1;
                    let n = open.pop().unwrap_or(TOP);
                    self.nodes[n as usize].span.end = self.pos;
                }
                Some(b'}') => return self.error("unexpected '}'"),
                Some(b';') => self.pos += 1,
                Some(_) => {
                    let parent = *open.last().unwrap_or(&TOP);
                    let (n, has_children) = self.node(parent)?;
                    self.nodes[parent as usize].children.push(n);
                    if has_children {
                        open.push(n);
                    }
                }
            }
        }
    }

    /// Reads one node header and its `;` or `{`. Returns the new index and
    /// true when children follow.
    fn node(&mut self, parent: u32) -> Result<(u32, bool), ParseError> {
        let start = self.pos;
        let mut modifiers = 0u8;
        while let Some(c @ (b'%' | b'#' | b'!' | b'*')) = self.peek() {
            modifiers |= match c {
                b'%' => BACKGROUND,
                b'*' => DISABLED,
                b'#' => HIGHLIGHT,
                _ => ROOT,
            };
            self.pos += 1;
            // OpenSCAD writes the prefix before the indent.
            self.skip_space();
        }
        let name_start = self.pos;
        while self.peek().is_some_and(is_ident) {
            self.pos += 1;
        }
        if self.pos == name_start {
            return self.error("a name is missing");
        }
        let name = name_start..self.pos;
        self.skip_space();
        if self.peek() != Some(b'(') {
            return self.error("'(' is missing after a name");
        }
        self.args(&name)?;
        let header = name_start..self.pos;
        self.skip_space();
        let has_children = match self.peek() {
            Some(b';') => false,
            Some(b'{') => true,
            _ => return self.error("';' or '{' is missing after a node"),
        };
        self.pos += 1;
        let text = std::str::from_utf8(&self.s[name.clone()]).unwrap_or("");
        let role = role_of(text, has_children);
        let index = self.nodes.len() as u32;
        self.nodes.push(Node {
            name,
            modifiers,
            span: start..self.pos,
            header,
            parent,
            children: Vec::new(),
            role,
        });
        Ok((index, has_children))
    }

    /// The arguments from `(` up to and with the matching `)`.
    fn args(&mut self, name: &Range<usize>) -> Result<(), ParseError> {
        let mut depth = 0usize;
        loop {
            match self.peek() {
                None => return self.error("')' is missing"),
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
    fn literal(&mut self, name: &Range<usize>) -> Result<(), ParseError> {
        let open = self.pos;
        let mut at = open + 1;
        loop {
            let Some(q) = self.s[at..].iter().position(|&c| c == b'"') else {
                return self.error("a string has no end");
            };
            let close = at + q;
            let next = self.s[close + 1..]
                .iter()
                .find(|c| !c.is_ascii_whitespace())
                .copied();
            if matches!(next, None | Some(b',' | b')' | b']')) {
                let file = matches!(&self.s[name.clone()], b"import" | b"surface")
                    && self.arg_name(open) == b"file";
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
    fn arg_name(&self, quote: usize) -> &[u8] {
        let before = &self.s[..quote];
        let Some(eq) = before.iter().rposition(|c| !c.is_ascii_whitespace()) else {
            return b"";
        };
        if before[eq] != b'=' {
            return b"";
        }
        let end = before[..eq]
            .iter()
            .rposition(|c| !c.is_ascii_whitespace())
            .map_or(0, |i| i + 1);
        let start = before[..end]
            .iter()
            .rposition(|&c| !is_ident(c))
            .map_or(0, |i| i + 1);
        &before[start..end]
    }
}

/// The numbers in a header, for example the 16 values of a `multmatrix`.
pub(crate) fn numbers(header: &str) -> impl Iterator<Item = f64> + '_ {
    let args = header.split_once('(').map_or("", |(_, a)| a);
    args.split(|c: char| matches!(c, '[' | ']' | ',' | '(' | ')') || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
}
