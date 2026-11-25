//! The doc blocks of a SCAD library (PLAN.md, section 4, rule 5).
//!
//! A doc block is the comment block right above a `module` or `function`:
//!
//! ```text
//! // cocad_part: names the children as one part of your own.
//! // Values:
//! //   name  text, the name in the parts list.
//! //   make  "buy", "cut", "print" or "own".
//! // Example:
//! //   cocad_part("Cable clip") cube([20, 10, 5]);
//! module cocad_part(name, make = "print") { ... }
//! ```

/// The doc of one module or function of a library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleDoc {
    pub name: String,
    /// `module` or `function`.
    pub kind: String,
    /// The name and the arguments, for example `cocad_part(name, make = "print")`.
    pub signature: String,
    /// What it does: the text of the block before `Values:`, without the
    /// name in front.
    pub doc: String,
    /// The values (arguments) with their text.
    pub values: Vec<(String, String)>,
    /// The example lines.
    pub example: String,
}

/// The text of a comment line without `//` and one space.
fn comment(line: &str) -> Option<&str> {
    let t = line.trim_start().strip_prefix("//")?;
    Some(t.strip_prefix(' ').unwrap_or(t))
}

/// The name and the signature of a `module` or `function` line.
fn header(line: &str) -> Option<(String, String, String)> {
    let t = line.trim_start();
    let (kind, rest) = if let Some(r) = t.strip_prefix("module ") {
        ("module", r)
    } else {
        ("function", t.strip_prefix("function ")?)
    };
    let rest = rest.trim_start();
    let open = rest.find('(')?;
    let name = rest[..open].trim().to_string();
    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let mut depth = 0i32;
    let mut end = None;
    for (i, c) in rest.char_indices().skip(open) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let sig = &rest[..=end?];
    Some((
        kind.to_string(),
        name,
        sig.split_whitespace().collect::<Vec<_>>().join(" "),
    ))
}

/// The doc blocks of the public modules and functions of `text`: names that
/// do not start with `_`. A module without a block gives a doc with empty
/// texts.
pub fn library_docs(text: &str) -> Vec<ModuleDoc> {
    let mut out = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    for line in text.lines() {
        if let Some(c) = comment(line) {
            block.push(c);
            continue;
        }
        if let Some((kind, name, signature)) = header(line)
            && !name.starts_with('_')
        {
            out.push(parse_block(&block, kind, name, signature));
        }
        block.clear();
    }
    out
}

fn parse_block(block: &[&str], kind: String, name: String, signature: String) -> ModuleDoc {
    // The block starts at the line "name: ...".
    let first = block
        .iter()
        .rposition(|l| l.starts_with(&format!("{name}:")))
        .unwrap_or(block.len());
    let mut doc = Vec::new();
    let mut values: Vec<(String, String)> = Vec::new();
    let mut example = Vec::new();
    let mut part = 0;
    for (i, l) in block.iter().enumerate().skip(first) {
        let t = l.trim();
        if i == first {
            doc.push(t[name.len() + 1..].trim().to_string());
            continue;
        }
        if let Some(r) = t.strip_prefix("Values:") {
            part = 1;
            if !r.trim().is_empty() && r.trim() != "none." {
                doc.push(r.trim().to_string());
            }
            continue;
        }
        if t.starts_with("Example:") {
            part = 2;
            continue;
        }
        match part {
            0 => doc.push(t.to_string()),
            1 => {
                // "  name  text" starts a value. A deeper line goes on.
                let deep = l.len() - l.trim_start().len() > 2;
                match (t.split_once("  "), values.last_mut()) {
                    (Some((key, rest)), _) if !deep => {
                        values.push((key.trim().to_string(), rest.trim().to_string()))
                    }
                    (_, Some(last)) => {
                        last.1.push(' ');
                        last.1.push_str(t);
                    }
                    (_, None) if !t.is_empty() => values.push((t.to_string(), String::new())),
                    _ => {}
                }
            }
            _ => example.push(t.to_string()),
        }
    }
    ModuleDoc {
        name,
        kind,
        signature,
        doc: doc.join(" ").trim().to_string(),
        values,
        example: example.join("\n"),
    }
}
