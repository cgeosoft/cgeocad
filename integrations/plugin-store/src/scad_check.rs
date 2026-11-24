//! The store check of a SCAD library (PLAN.md section 14, "Safety").
//!
//! OpenSCAD can read files with `include`, `use`, `import` and `surface`. A library from the store must use only
//! its own folder and the core library. The check reads each `.scad` file of a package (comments are skipped) and
//! refuses:
//!
//! - an absolute path (`/x`, `C:x`, `\\x`) or a path with `..`, in all `.scad` files of the package;
//! - in the library (`scad/`): an `include` or `use` of a file that is not the core (`cocad/core.scad`,
//!   `cocad/core/...`), not the own library (`cocad/<id>.scad`, `cocad/<id>/...`) and not a file of the package
//!   relative to the file;
//! - in the library: an `import` or `surface` of a file that is not in the package, relative to the file, or with
//!   a path that is not a plain text (a variable).
//!
//! Templates and examples are models of the user. They can use other plugins, so for them only the first rule
//! applies.

use std::collections::BTreeMap;

/// One problem of the check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScadFinding {
    /// The path of the file in the package.
    pub file: String,
    /// The line, from 1.
    pub line: usize,
    /// What is wrong, in English.
    pub text: String,
}

/// One file reference in a `.scad` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScadRef {
    /// `include`, `use`, `import` or `surface`.
    pub kind: &'static str,
    /// The path, or `None` when it is not a plain text.
    pub path: Option<String>,
    /// The line, from 1.
    pub line: usize,
}

/// The code with comments replaced by spaces. Strings stay. Line breaks stay, so that lines keep their numbers.
fn strip_comments(src: &str) -> Vec<char> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::with_capacity(c.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '"' {
            out.push('"');
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' && i + 1 < c.len() {
                    out.push(c[i]);
                    i += 1;
                }
                out.push(c[i]);
                i += 1;
            }
            if i < c.len() {
                out.push('"');
                i += 1;
            }
        } else if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            out.extend([' ', ' ']);
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                out.push(if c[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            if i < c.len() {
                out.extend([' ', ' ']);
                i += 2;
            }
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn skip_space(c: &[char], mut i: usize) -> usize {
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    i
}

/// Reads a string literal at `i`. Gives the text and the position after it.
fn string_at(c: &[char], i: usize) -> Option<(String, usize)> {
    if c.get(i) != Some(&'"') {
        return None;
    }
    let mut s = String::new();
    let mut j = i + 1;
    while j < c.len() && c[j] != '"' {
        if c[j] == '\\' && j + 1 < c.len() {
            j += 1;
        }
        s.push(c[j]);
        j += 1;
    }
    (j < c.len()).then_some((s, j + 1))
}

/// The path argument of `import(...)` or `surface(...)` that starts after the `(` at `i`: the first argument
/// when it is a string, or the argument `file = "..."`.
fn path_arg(c: &[char], i: usize) -> Option<String> {
    let j = skip_space(c, i);
    if let Some((s, _)) = string_at(c, j) {
        return Some(s);
    }
    let mut depth = 0i32;
    let mut k = i;
    while k < c.len() {
        match c[k] {
            '(' | '[' => depth += 1,
            ')' | ']' if depth == 0 => return None,
            ')' | ']' => depth -= 1,
            '"' => {
                k = string_at(c, k).map_or(c.len(), |(_, e)| e);
                continue;
            }
            'f' if depth == 0 && (k == 0 || !is_word(c[k - 1])) => {
                let word: String = c[k..].iter().take(4).collect();
                let after = c.get(k + 4).copied().unwrap_or(' ');
                if word == "file" && !is_word(after) {
                    let e = skip_space(c, k + 4);
                    if c.get(e) == Some(&'=') {
                        return string_at(c, skip_space(c, e + 1)).map(|(s, _)| s);
                    }
                }
            }
            _ => {}
        }
        k += 1;
    }
    None
}

/// The file references of a `.scad` file.
pub fn scad_refs(src: &str) -> Vec<ScadRef> {
    let c = strip_comments(src);
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\n' {
            line += 1;
        }
        if c[i] == '"' {
            let end = string_at(&c, i).map_or(c.len(), |(_, e)| e);
            line += c[i..end].iter().filter(|&&x| x == '\n').count();
            i = end;
            continue;
        }
        if is_word(c[i]) && (i == 0 || !is_word(c[i - 1])) {
            let start = i;
            while i < c.len() && is_word(c[i]) {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            let kind = match word.as_str() {
                "include" => "include",
                "use" => "use",
                "import" => "import",
                "surface" => "surface",
                _ => continue,
            };
            let j = skip_space(&c, i);
            if kind == "include" || kind == "use" {
                if c.get(j) == Some(&'<') {
                    let end = (j..c.len()).find(|&k| c[k] == '>' || c[k] == '\n');
                    let path = end
                        .filter(|&e| c[e] == '>')
                        .map(|e| c[j + 1..e].iter().collect::<String>().trim().to_string());
                    out.push(ScadRef { kind, path, line });
                }
            } else if c.get(j) == Some(&'(') {
                out.push(ScadRef {
                    kind,
                    path: path_arg(&c, j + 1),
                    line,
                });
            }
            continue;
        }
        i += 1;
    }
    out
}

/// The reason why a path is not safe: absolute, with a drive, with `\` or with `..`.
fn unsafe_path(p: &str) -> Option<&'static str> {
    if p.starts_with('/') || p.starts_with('\\') || p.contains(':') {
        return Some("an absolute path");
    }
    if p.contains('\\') {
        return Some("a path with `\\`");
    }
    if p.split('/').any(|s| s == "..") {
        return Some("a path with `..`");
    }
    None
}

/// Joins a relative path to the folder of a file, without `.` parts.
fn join(dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    parts.extend(rel.split('/').filter(|s| !s.is_empty() && *s != "."));
    parts.join("/")
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// Checks all `.scad` files of a package (paths with `/`, as in the zip). `id` is the plugin id.
pub fn check_scad(files: &BTreeMap<String, Vec<u8>>, id: &str) -> Vec<ScadFinding> {
    let own_file = format!("cocad/{id}.scad");
    let own_dir = format!("cocad/{id}/");
    let mut out = Vec::new();
    for (file, bytes) in files {
        if !file.ends_with(".scad") {
            continue;
        }
        let library = file.starts_with("scad/");
        let src = String::from_utf8_lossy(bytes);
        for r in scad_refs(&src) {
            let mut finding = |text: String| {
                out.push(ScadFinding {
                    file: file.clone(),
                    line: r.line,
                    text,
                })
            };
            let Some(path) = &r.path else {
                if library {
                    finding(format!("`{}` has a path that is not a plain text.", r.kind));
                }
                continue;
            };
            if let Some(why) = unsafe_path(path) {
                finding(format!("`{}` has {why}: `{path}`.", r.kind));
                continue;
            }
            if !library {
                continue;
            }
            let relative = join(dir_of(file), path);
            let exists = files.contains_key(&relative);
            let ok = match r.kind {
                "include" | "use" => {
                    let core = path == "cocad/core.scad" || path.starts_with("cocad/core/");
                    let own = (path == &own_file || path.starts_with(&own_dir))
                        && files.contains_key(&format!("scad/{path}"));
                    core || own || exists
                }
                _ => exists,
            };
            if !ok {
                finding(format!(
                    "`{}` of `{path}` is outside the library of this plugin and the core.",
                    r.kind
                ));
            }
        }
    }
    out
}
