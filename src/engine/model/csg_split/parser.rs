use super::*;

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

pub(super) struct Parser<'a> {
    pub(super) s: &'a [u8],
    pub(super) pos: usize,
    pub(super) literals: Vec<Literal>,
}

pub(super) fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

impl Parser<'_> {
    pub(super) fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    pub(super) fn skip_space(&mut self) {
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
