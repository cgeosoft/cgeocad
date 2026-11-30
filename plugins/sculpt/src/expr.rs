//! The numbers of a step: a JSON number, or a text with an expression, for example `"floors * floor_h + 50"`.
//!
//! An expression has numbers, names, `+ - * / % ^`, parentheses and the functions `min`, `max`, `abs`, `sqrt`,
//! `sin`, `cos`, `tan` (degrees, as in OpenSCAD), `floor`, `ceil` and `round`. The names are the parameters of
//! the object, the bounds of the object and of the region (see [`crate::step`]) and `pi`. A `true` parameter is
//! 1 and a `false` parameter is 0.

use crate::math::{pow, radians, sin_cos};
use serde_json::Value;
use std::collections::BTreeMap;

/// The names that an expression can use, with their values.
pub type Vars = BTreeMap<String, f64>;

/// The value of a number of a step. `None` (no value) gives `default`.
pub fn num_or(v: Option<&Value>, default: f64, vars: &Vars) -> Result<f64, String> {
    match v {
        None | Some(Value::Null) => Ok(default),
        Some(v) => num(v, vars),
    }
}

/// The value of a JSON number, or of a text with an expression.
pub fn num(v: &Value, vars: &Vars) -> Result<f64, String> {
    match v {
        Value::Number(n) => n
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("{n} is not a usable number")),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::String(t) => eval(t, vars),
        other => Err(format!("{other} is not a number or an expression")),
    }
}

/// The value of an expression.
pub fn eval(text: &str, vars: &Vars) -> Result<f64, String> {
    let mut p = Parser {
        s: text.as_bytes(),
        at: 0,
        vars,
    };
    let v = p.sum().map_err(|e| format!("`{text}`: {e}"))?;
    p.space();
    if p.at < p.s.len() {
        return Err(format!("`{text}`: unexpected `{}`", &text[p.at..]));
    }
    if !v.is_finite() {
        return Err(format!("`{text}` does not give a usable number"));
    }
    Ok(v)
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
    vars: &'a Vars,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.at < self.s.len() && self.s[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.space();
        self.s.get(self.at).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Result<f64, String> {
        let mut v = self.product()?;
        loop {
            if self.eat(b'+') {
                v += self.product()?;
            } else if self.eat(b'-') {
                v -= self.product()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn product(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            if self.eat(b'*') {
                v *= self.unary()?;
            } else if self.eat(b'/') {
                v /= self.unary()?;
            } else if self.eat(b'%') {
                v %= self.unary()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn unary(&mut self) -> Result<f64, String> {
        if self.eat(b'-') {
            return Ok(-self.unary()?);
        }
        if self.eat(b'+') {
            return self.unary();
        }
        let base = self.atom()?;
        if self.eat(b'^') {
            let e = self.unary()?;
            return Ok(pow(base, e));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(b'(') => {
                self.at += 1;
                let v = self.sum()?;
                if !self.eat(b')') {
                    return Err("a `)` is missing".into());
                }
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == b'.' => self.number(),
            Some(c) if c.is_ascii_alphabetic() || c == b'_' || c == b'$' => self.name(),
            Some(c) => Err(format!("unexpected `{}`", c as char)),
            None => Err("the expression ends too early".into()),
        }
    }

    fn number(&mut self) -> Result<f64, String> {
        let start = self.at;
        while self.at < self.s.len() && (self.s[self.at].is_ascii_digit() || self.s[self.at] == b'.') {
            self.at += 1;
        }
        if self.at < self.s.len() && (self.s[self.at] == b'e' || self.s[self.at] == b'E') {
            let save = self.at;
            self.at += 1;
            if self.at < self.s.len() && (self.s[self.at] == b'+' || self.s[self.at] == b'-') {
                self.at += 1;
            }
            let digits = self.at;
            while self.at < self.s.len() && self.s[self.at].is_ascii_digit() {
                self.at += 1;
            }
            if self.at == digits {
                self.at = save;
            }
        }
        let text = std::str::from_utf8(&self.s[start..self.at]).unwrap_or("");
        text.parse::<f64>()
            .map_err(|_| format!("`{text}` is not a number"))
    }

    fn name(&mut self) -> Result<f64, String> {
        let start = self.at;
        while self.at < self.s.len()
            && (self.s[self.at].is_ascii_alphanumeric() || self.s[self.at] == b'_' || self.s[self.at] == b'$')
        {
            self.at += 1;
        }
        let name = std::str::from_utf8(&self.s[start..self.at]).unwrap_or("").to_string();
        if self.eat(b'(') {
            let mut args = Vec::new();
            if !self.eat(b')') {
                loop {
                    args.push(self.sum()?);
                    if self.eat(b')') {
                        break;
                    }
                    if !self.eat(b',') {
                        return Err(format!("a `,` or `)` is missing in `{name}(...)`"));
                    }
                }
            }
            return call(&name, &args);
        }
        if name == "pi" || name == "PI" {
            return Ok(std::f64::consts::PI);
        }
        self.vars
            .get(&name)
            .copied()
            .ok_or_else(|| format!("the name `{name}` is not known"))
    }
}

fn call(name: &str, a: &[f64]) -> Result<f64, String> {
    let one = || -> Result<f64, String> {
        match a {
            [x] => Ok(*x),
            _ => Err(format!("`{name}` needs one value")),
        }
    };
    Ok(match name {
        "min" | "max" if a.is_empty() => return Err(format!("`{name}` needs values")),
        "min" => a.iter().copied().fold(f64::INFINITY, f64::min),
        "max" => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "abs" => one()?.abs(),
        "sqrt" => one()?.sqrt(),
        "floor" => one()?.floor(),
        "ceil" => one()?.ceil(),
        "round" => one()?.round(),
        "sin" => sin_cos(radians(one()?)).0,
        "cos" => sin_cos(radians(one()?)).1,
        "tan" => {
            let (s, c) = sin_cos(radians(one()?));
            s / c
        }
        _ => return Err(format!("the function `{name}` is not known")),
    })
}
