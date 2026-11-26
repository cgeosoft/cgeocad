//! Which values of a `.scad` file go into the calls of a family of
//! modules, for example all modules of a plugin with the name prefix
//! `cgeocad_cabinet`. The window uses it to label the Customizer groups
//! with the plugins that use their values.
//!
//! The reader does not run OpenSCAD and does not check the syntax. It reads
//! the tokens and follows these paths of a value to a call:
//!
//! - an argument of the call, also through assignments (`n = rows * 2;`),
//!   functions, and `for` and `let` variables,
//! - the condition of an `if`, `for` or `let` around the call,
//! - a module of the file that holds the call: the arguments and the
//!   conditions of each call of this module.
//!
//! It does not separate the scopes: two variables with the same name in two
//! modules are one name. Thus a result can have a name too many, but it
//! does not miss a path of the list above.

use std::collections::{BTreeSet, HashMap};

/// Keywords that are not names of values.
const KEYWORDS: [&str; 10] = [
    "for",
    "intersection_for",
    "let",
    "each",
    "if",
    "else",
    "true",
    "false",
    "undef",
    "function",
];

/// A deeper nesting stops the reader. Real models stay far below.
const MAX_DEPTH: usize = 200;

/// For each prefix: the names that flow into a call of a module with this
/// name or with a name that starts with the prefix and `_`.
pub fn feeds(src: &str, prefixes: &[&str]) -> Vec<BTreeSet<String>> {
    let tokens = tokens(src);
    let mut r = Reader {
        t: &tokens,
        i: 0,
        deps: HashMap::new(),
        calls: Vec::new(),
        modules: HashMap::new(),
    };
    while r.i < tokens.len() {
        if r.at(0) == Some(T::P(b'}')) {
            r.i += 1;
        }
        r.statement(&[], None, 0);
    }
    // A module of the file gets the names of its calls. Its parameters get
    // the module.
    let mut deps: HashMap<String, Vec<String>> = HashMap::new();
    for (name, d) in &r.deps {
        deps.insert(name.to_string(), d.iter().map(|s| s.to_string()).collect());
    }
    let node = |m: &str| format!("@{m}");
    let mut sinks = vec![Vec::new(); prefixes.len()];
    for c in &r.calls {
        let mut seeds: Vec<String> = c.reads.iter().map(|s| s.to_string()).collect();
        if let Some(m) = c.module {
            seeds.push(node(m));
        }
        if let Some(params) = r.modules.get(c.name) {
            deps.entry(node(c.name)).or_default().extend(seeds.clone());
            for p in params {
                deps.entry(p.to_string()).or_default().push(node(c.name));
            }
        }
        for (k, prefix) in prefixes.iter().enumerate() {
            let tail = c.name.strip_prefix(prefix);
            if tail.is_some_and(|t| t.is_empty() || t.starts_with('_')) {
                sinks[k].extend(seeds.clone());
            }
        }
    }
    sinks
        .into_iter()
        .map(|start| {
            let mut seen: BTreeSet<String> = BTreeSet::new();
            let mut todo = start;
            while let Some(n) = todo.pop() {
                if seen.insert(n.clone())
                    && let Some(d) = deps.get(&n)
                {
                    todo.extend(d.iter().cloned());
                }
            }
            seen.retain(|n| !n.starts_with('@'));
            seen
        })
        .collect()
}

/// A token: a name, one of `( ) [ ] { } ; , =`, or another token.
#[derive(Clone, Copy, Debug, PartialEq)]
enum T<'a> {
    Id(&'a str),
    P(u8),
    X,
}

/// The tokens of the text, without comments, strings and the paths of
/// `use <...>` and `include <...>`.
fn tokens(src: &str) -> Vec<T<'_>> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let name = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'$';
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && next == Some(b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c == b'/' && next == Some(b'*') {
            i += 2;
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                i += 1;
            }
            i += 2;
        } else if c == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i += 1;
            out.push(T::X);
        } else if c.is_ascii_digit() || (c == b'.' && next.is_some_and(|d| d.is_ascii_digit())) {
            while i < b.len() && (name(b[i]) || b[i] == b'.') {
                // The sign of an exponent: 1e-3.
                let exp = matches!(b[i], b'e' | b'E') && matches!(b.get(i + 1), Some(b'-' | b'+'));
                i += if exp { 2 } else { 1 };
            }
            out.push(T::X);
        } else if name(c) {
            let start = i;
            while i < b.len() && name(b[i]) {
                i += 1;
            }
            let word = &src[start..i];
            if word == "use" || word == "include" {
                let mut j = i;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if b.get(j) == Some(&b'<') {
                    while j < b.len() && b[j] != b'>' && b[j] != b'\n' {
                        j += 1;
                    }
                    i = j + 1;
                    continue;
                }
            }
            out.push(T::Id(word));
        } else if matches!(c, b'=' | b'!' | b'<' | b'>') && next == Some(b'=') {
            i += 2;
            out.push(T::X);
        } else if b"()[]{};,=".contains(&c) {
            i += 1;
            out.push(T::P(c));
        } else {
            i += 1;
            out.push(T::X);
        }
    }
    out
}

/// A call of a module: its name, the names that it reads (arguments and
/// conditions), and the module of the file that holds it.
struct Call<'a> {
    name: &'a str,
    reads: Vec<&'a str>,
    module: Option<&'a str>,
}

struct Reader<'t, 'a> {
    t: &'t [T<'a>],
    i: usize,
    /// For each name: the names that its value reads.
    deps: HashMap<&'a str, Vec<&'a str>>,
    calls: Vec<Call<'a>>,
    /// The modules of the file and their parameters.
    modules: HashMap<&'a str, Vec<&'a str>>,
}

impl<'a> Reader<'_, 'a> {
    fn at(&self, k: usize) -> Option<T<'a>> {
        self.t.get(self.i + k).copied()
    }

    /// Reads one statement. `gates` are the names of the conditions around it.
    fn statement(&mut self, gates: &[&'a str], module: Option<&'a str>, depth: usize) {
        // The block around the statement closes: the caller reads the `}`.
        let Some(first) = self.at(0).filter(|t| *t != T::P(b'}')) else {
            return;
        };
        if depth > MAX_DEPTH {
            self.i = self.t.len();
            return;
        }
        match (first, self.at(1), self.at(2)) {
            (T::P(b'{'), _, _) => {
                self.i += 1;
                while self.at(0).is_some_and(|t| t != T::P(b'}')) {
                    self.statement(gates, module, depth + 1);
                }
                self.i += 1;
            }
            (T::Id("module"), Some(T::Id(name)), Some(T::P(b'('))) => {
                self.i += 2;
                let params = self.bindings();
                self.modules.insert(name, params);
                self.statement(&[], Some(name), depth + 1);
            }
            (T::Id("function"), Some(T::Id(name)), Some(T::P(b'('))) => {
                self.i += 2;
                let params = self.bindings();
                if self.at(0) == Some(T::P(b'=')) {
                    self.i += 1;
                }
                let end = self.expr_end();
                let mut reads = self.reads(self.i, end);
                reads.retain(|r| !params.contains(r));
                self.deps.entry(name).or_default().extend(reads);
                self.past(end);
            }
            (T::Id(name), Some(T::P(b'=')), _) => {
                self.i += 2;
                let end = self.expr_end();
                let reads = self.reads(self.i, end);
                self.deps.entry(name).or_default().extend(reads);
                self.past(end);
            }
            (T::Id("if"), Some(T::P(b'(')), _) => {
                self.i += 1;
                let end = self.paren_end();
                let mut inner = gates.to_vec();
                inner.extend(self.reads(self.i + 1, end));
                self.i = end + 1;
                self.statement(&inner, module, depth + 1);
                if self.at(0) == Some(T::Id("else")) {
                    self.i += 1;
                    self.statement(&inner, module, depth + 1);
                }
            }
            (T::Id("for" | "intersection_for" | "let" | "each"), Some(T::P(b'(')), _) => {
                self.i += 1;
                let start = self.i;
                self.bindings();
                let mut inner = gates.to_vec();
                inner.extend(self.reads(start, self.i));
                self.statement(&inner, module, depth + 1);
            }
            (T::Id(name), Some(T::P(b'(')), _) => {
                self.i += 1;
                let end = self.paren_end();
                let mut reads = gates.to_vec();
                reads.extend(self.reads(self.i + 1, end));
                self.calls.push(Call {
                    name,
                    reads,
                    module,
                });
                self.i = end + 1;
                // The children of the call.
                self.statement(gates, module, depth + 1);
            }
            _ => self.i += 1,
        }
    }

    /// Reads `( a, b = expr, ... )` at the cursor. Each `b = expr` puts
    /// the names of `expr` into `b`. Gives the names before `=` or `,`.
    fn bindings(&mut self) -> Vec<&'a str> {
        let end = self.paren_end();
        let mut names = Vec::new();
        let mut k = self.i + 1;
        while k < end {
            let mut stop = k;
            let mut level = 0;
            while stop < end {
                match self.t[stop] {
                    T::P(b'(' | b'[' | b'{') => level += 1,
                    T::P(b')' | b']' | b'}') => level -= 1,
                    T::P(b',') if level == 0 => break,
                    _ => {}
                }
                stop += 1;
            }
            if let T::Id(n) = self.t[k] {
                names.push(n);
                if self.t.get(k + 1) == Some(&T::P(b'=')) {
                    let reads = self.reads(k + 2, stop);
                    self.deps.entry(n).or_default().extend(reads);
                }
            }
            k = stop + 1;
        }
        self.i = end + 1;
        names
    }

    /// The index of the `)` that closes the `(` at the cursor, or the end.
    fn paren_end(&self) -> usize {
        let mut level = 0;
        for (k, t) in self.t.iter().enumerate().skip(self.i) {
            match t {
                T::P(b'(' | b'[') => level += 1,
                T::P(b')' | b']') => {
                    level -= 1;
                    if level == 0 {
                        return k;
                    }
                }
                _ => {}
            }
        }
        self.t.len()
    }

    /// The index of the `;` that ends the expression at the cursor, or of
    /// a `}` that closes the block, or the end.
    fn expr_end(&self) -> usize {
        let mut level = 0;
        for (k, t) in self.t.iter().enumerate().skip(self.i) {
            match t {
                T::P(b'(' | b'[') => level += 1,
                T::P(b')' | b']') => level -= 1,
                T::P(b';' | b'}') if level <= 0 => return k,
                _ => {}
            }
        }
        self.t.len()
    }

    /// Moves the cursor past the end of an expression: past a `;`, but not
    /// past a `}`, which closes a block.
    fn past(&mut self, end: usize) {
        self.i = if self.t.get(end) == Some(&T::P(b';')) {
            end + 1
        } else {
            end
        };
    }

    /// The names in the tokens `from..to`, without keywords and without the
    /// names of named arguments (`width = ...` in a call).
    fn reads(&self, from: usize, to: usize) -> Vec<&'a str> {
        let to = to.min(self.t.len());
        (from..to)
            .filter_map(|k| match self.t[k] {
                T::Id(n) if !KEYWORDS.contains(&n) => {
                    let key = self.t.get(k + 1) == Some(&T::P(b'='))
                        && k > 0
                        && matches!(self.t[k - 1], T::P(b'(' | b','));
                    (!key).then_some(n)
                }
                _ => None,
            })
            .collect()
    }
}
