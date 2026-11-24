//! A small reader for the part of TOML that a plugin manifest uses.
//!
//! It reads comments, `key = value` lines, `[table]` and `[[array of tables]]` headers with one bare name, basic and
//! literal strings, integers, floats, booleans, arrays (also on more than one line) and inline tables. It does not
//! read dotted keys, dates or multi-line strings. The result is a JSON object.

use serde_json::{Map, Number, Value};

/// Reads the text. The error is a text with the line number.
pub fn parse(text: &str) -> Result<Value, String> {
    let mut root = Map::new();
    // The path of the table that gets the next keys: None is the root.
    let mut current: Option<(String, bool)> = None;
    let mut p = Reader {
        s: text.as_bytes(),
        i: 0,
        line: 1,
    };
    loop {
        p.skip_space_and_newlines();
        if p.eof() {
            break;
        }
        if p.peek() == Some(b'[') {
            let array = p.s.get(p.i + 1) == Some(&b'[');
            p.i += if array { 2 } else { 1 };
            p.skip_space();
            let name = p.key()?;
            p.skip_space();
            let close: &[u8] = if array { b"]]" } else { b"]" };
            if !p.s[p.i..].starts_with(close) {
                return Err(p.err("expected the end of the table header"));
            }
            p.i += close.len();
            p.end_of_line()?;
            if array {
                let entry = root
                    .entry(name.clone())
                    .or_insert_with(|| Value::Array(Vec::new()));
                match entry {
                    Value::Array(list) => list.push(Value::Object(Map::new())),
                    _ => return Err(p.err(&format!("`{name}` is not an array of tables"))),
                }
            } else {
                if root.contains_key(&name) {
                    return Err(p.err(&format!("table `{name}` is defined two times")));
                }
                root.insert(name.clone(), Value::Object(Map::new()));
            }
            current = Some((name, array));
            continue;
        }
        let key = p.key()?;
        p.skip_space();
        if p.peek() != Some(b'=') {
            return Err(p.err("expected `=` after the key"));
        }
        p.i += 1;
        p.skip_space();
        let value = p.value()?;
        p.end_of_line()?;
        let table = match &current {
            None => &mut root,
            Some((name, array)) => match root.get_mut(name) {
                Some(Value::Object(map)) if !array => map,
                Some(Value::Array(list)) if *array => match list.last_mut() {
                    Some(Value::Object(map)) => map,
                    _ => return Err(p.err("internal table error")),
                },
                _ => return Err(p.err("internal table error")),
            },
        };
        if table.contains_key(&key) {
            return Err(p.err(&format!("key `{key}` is defined two times")));
        }
        table.insert(key, value);
    }
    Ok(Value::Object(root))
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
    line: usize,
}

impl Reader<'_> {
    fn eof(&self) -> bool {
        self.i >= self.s.len()
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn err(&self, text: &str) -> String {
        format!("line {}: {text}", self.line)
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.i += 1;
        }
    }

    fn skip_comment(&mut self) {
        if self.peek() == Some(b'#') {
            while !matches!(self.peek(), None | Some(b'\n')) {
                self.i += 1;
            }
        }
    }

    /// Skips spaces, comments and new lines.
    fn skip_space_and_newlines(&mut self) {
        loop {
            self.skip_space();
            self.skip_comment();
            match self.peek() {
                Some(b'\n') => {
                    self.line += 1;
                    self.i += 1;
                }
                Some(b'\r') => self.i += 1,
                _ => break,
            }
        }
    }

    fn end_of_line(&mut self) -> Result<(), String> {
        self.skip_space();
        self.skip_comment();
        match self.peek() {
            None | Some(b'\n') | Some(b'\r') => Ok(()),
            _ => Err(self.err("unexpected text after the value")),
        }
    }

    fn key(&mut self) -> Result<String, String> {
        match self.peek() {
            Some(b'"') => self.basic_string(),
            Some(b'\'') => self.literal_string(),
            _ => {
                let start = self.i;
                while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
                {
                    self.i += 1;
                }
                if self.i == start {
                    return Err(self.err("expected a key"));
                }
                if self.peek() == Some(b'.') {
                    return Err(self.err("dotted keys are not supported"));
                }
                Ok(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
            }
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some(b'"') => self.basic_string().map(Value::String),
            Some(b'\'') => self.literal_string().map(Value::String),
            Some(b'[') => self.array(),
            Some(b'{') => self.inline_table(),
            Some(b't') if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(Value::Bool(true))
            }
            Some(b'f') if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(Value::Bool(false))
            }
            Some(c) if c.is_ascii_digit() || c == b'-' || c == b'+' => self.number(),
            _ => Err(self.err("expected a value")),
        }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.' | b'_'))
        {
            self.i += 1;
        }
        let text: String = String::from_utf8_lossy(&self.s[start..self.i]).replace('_', "");
        if let Ok(n) = text.parse::<i64>() {
            return Ok(Value::Number(n.into()));
        }
        text.parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| self.err(&format!("`{text}` is not a number")))
    }

    fn array(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut list = Vec::new();
        loop {
            self.skip_space_and_newlines();
            if self.peek() == Some(b']') {
                self.i += 1;
                return Ok(Value::Array(list));
            }
            list.push(self.value()?);
            self.skip_space_and_newlines();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {}
                _ => return Err(self.err("expected `,` or `]` in the array")),
            }
        }
    }

    fn inline_table(&mut self) -> Result<Value, String> {
        self.i += 1;
        let mut map = Map::new();
        loop {
            self.skip_space();
            if self.peek() == Some(b'}') {
                self.i += 1;
                return Ok(Value::Object(map));
            }
            let key = self.key()?;
            self.skip_space();
            if self.peek() != Some(b'=') {
                return Err(self.err("expected `=` in the inline table"));
            }
            self.i += 1;
            self.skip_space();
            let value = self.value()?;
            if map.insert(key, value).is_some() {
                return Err(self.err("a key is defined two times in the inline table"));
            }
            self.skip_space();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {}
                _ => return Err(self.err("expected `,` or `}` in the inline table")),
            }
        }
    }

    fn literal_string(&mut self) -> Result<String, String> {
        self.i += 1;
        let start = self.i;
        while !matches!(self.peek(), None | Some(b'\'') | Some(b'\n')) {
            self.i += 1;
        }
        if self.peek() != Some(b'\'') {
            return Err(self.err("the string has no end"));
        }
        let text = String::from_utf8_lossy(&self.s[start..self.i]).into_owned();
        self.i += 1;
        Ok(text)
    }

    fn basic_string(&mut self) -> Result<String, String> {
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            match self.peek() {
                None | Some(b'\n') => return Err(self.err("the string has no end")),
                Some(b'"') => {
                    self.i += 1;
                    return String::from_utf8(out).map_err(|_| self.err("the string is not UTF-8"));
                }
                Some(b'\\') => {
                    self.i += 1;
                    let c = self
                        .peek()
                        .ok_or_else(|| self.err("the string has no end"))?;
                    self.i += 1;
                    match c {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' | b'U' => {
                            let len = if c == b'u' { 4 } else { 8 };
                            let hex = self
                                .s
                                .get(self.i..self.i + len)
                                .ok_or_else(|| self.err("bad escape"))?;
                            let code = u32::from_str_radix(&String::from_utf8_lossy(hex), 16)
                                .ok()
                                .and_then(char::from_u32)
                                .ok_or_else(|| self.err("bad escape"))?;
                            self.i += len;
                            let mut buf = [0u8; 4];
                            out.extend_from_slice(code.encode_utf8(&mut buf).as_bytes());
                        }
                        _ => return Err(self.err("bad escape")),
                    }
                }
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
}
