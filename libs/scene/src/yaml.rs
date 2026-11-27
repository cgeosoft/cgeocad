//! Small YAML text writers: scalars, keys, flow values on one line, and
//! values in the block style.

use serde_json::Value as Json;

/// The YAML text `doc` reads back with `want` at the key `k`.
fn reads_as(doc: &str, want: &Json) -> bool {
    serde_yaml_ng::from_str::<Json>(doc)
        .ok()
        .and_then(|v| v.get("k").cloned())
        .is_some_and(|v| v == *want)
}

/// Text as a YAML scalar on one line, for the block style and the flow
/// style: plain when it reads back the same in both, else in double quotes.
pub(crate) fn scalar(s: &str) -> String {
    let want = Json::String(s.to_string());
    let plain = !s.is_empty()
        && !s.contains(['\n', '\r', '\t'])
        && reads_as(&format!("k: {s}\n"), &want)
        && reads_as(&format!("k: [{s}]\n"), &Json::Array(vec![want.clone()]));
    if plain {
        s.to_string()
    } else {
        Json::String(s.to_string()).to_string()
    }
}

/// A mapping key, for the block style and the flow style.
pub(crate) fn key(k: &str) -> String {
    let ok = |doc: String| {
        serde_yaml_ng::from_str::<Json>(&doc)
            .ok()
            .and_then(|v| v.get("k").cloned())
            .and_then(|v| v.as_object().map(|o| o.len() == 1 && o.contains_key(k)))
            .unwrap_or(false)
    };
    let plain = !k.is_empty()
        && !k.contains(['\n', '\r', '\t'])
        && ok(format!("k:\n  {k}: 0\n"))
        && ok(format!("k: {{{k}: 0}}\n"));
    if plain {
        k.to_string()
    } else {
        Json::String(k.to_string()).to_string()
    }
}

/// A number: whole numbers without a decimal point, others in the shortest
/// text that reads back the same.
pub(crate) fn num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// Three numbers in the flow style.
pub(crate) fn vec3(v: &[f64; 3]) -> String {
    format!("[{}, {}, {}]", num(v[0]), num(v[1]), num(v[2]))
}

/// A value in the flow style on one line.
pub(crate) fn flow(v: &Json) -> String {
    match v {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => num(f),
            _ => n.to_string(),
        },
        Json::String(s) => scalar(s),
        Json::Array(items) => format!(
            "[{}]",
            items.iter().map(flow).collect::<Vec<_>>().join(", ")
        ),
        Json::Object(m) if m.is_empty() => "{}".into(),
        Json::Object(m) => format!(
            "{{ {} }}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", key(k), flow(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// A flow mapping from (key, text) pairs. Empty pairs give `{}`.
pub(crate) fn flow_map(pairs: &[(String, String)]) -> String {
    if pairs.is_empty() {
        return "{}".into();
    }
    format!(
        "{{ {} }}",
        pairs
            .iter()
            .map(|(k, v)| format!("{}: {v}", key(k)))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// A value in the flow style on one line. Floats keep a decimal point, so
/// that they read back as floats.
pub(crate) fn exact(v: &Json) -> String {
    match v {
        Json::Number(n) if n.is_f64() => n
            .as_f64()
            .map_or_else(|| n.to_string(), |f| format!("{f:?}")),
        Json::Array(items) => format!(
            "[{}]",
            items.iter().map(exact).collect::<Vec<_>>().join(", ")
        ),
        Json::Object(m) => flow_map(
            &m.iter()
                .map(|(k, v)| (k.clone(), exact(v)))
                .collect::<Vec<_>>(),
        ),
        other => flow(other),
    }
}

/// The longest line that `block` writes in the flow style.
const WIDTH: usize = 78;

/// A value that `block` can write in a flow mapping: not a mapping and not
/// a list with mappings or lists, and no text with spaces.
fn atom(v: &Json) -> bool {
    match v {
        Json::String(s) => !s.contains(char::is_whitespace),
        Json::Array(items) => items
            .iter()
            .all(|i| !matches!(i, Json::Array(_) | Json::Object(_)) && atom(i)),
        Json::Object(m) => m.is_empty(),
        _ => true,
    }
}

/// Text as a folded block (`>-`) with lines of at most `WIDTH` characters
/// at the indent `ind`, when it does not fit after `col` characters on the
/// key line. Other text as a scalar.
fn text(s: &str, ind: usize, col: usize) -> String {
    let one = scalar(s);
    if col + 1 + one.len() <= WIDTH || s.contains("  ") || s != s.trim() || s.contains('\n') {
        return one;
    }
    let pad = " ".repeat(ind);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in s.split(' ') {
        if !line.is_empty() && ind + line.len() + 1 + word.len() > WIDTH {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.push(line);
    let folded = format!(
        ">-\n{}",
        lines
            .iter()
            .map(|l| format!("{pad}{l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    if reads_as(&format!("k: {folded}\n"), &Json::String(s.to_string())) {
        folded
    } else {
        one
    }
}

/// The value of a key in the block style. `ind` is the indent of the key
/// and `col` the length of the key line up to the colon. Mappings and lists
/// that hold only short values, and fit on the line, are in the flow style.
/// The text starts with a space for a value on the key line, else with a
/// line break, and ends with a line break.
pub(crate) fn block(v: &Json, ind: usize, col: usize) -> String {
    let pad = ind + 2;
    let short = |v: &Json| col + 1 + exact(v).len() <= WIDTH;
    match v {
        Json::String(s) => format!(" {}\n", text(s, pad, col)),
        Json::Object(m) if !(m.values().all(atom) && short(v)) => {
            let mut out = String::from("\n");
            for (k, x) in m {
                out += &pair(pad, k, x);
            }
            out
        }
        Json::Array(items) if !(items.iter().all(atom) && short(v)) => {
            let mut out = String::from("\n");
            for item in items {
                out += &item_text(pad, item);
            }
            out
        }
        other => format!(" {}\n", exact(other)),
    }
}

/// The line or lines `key: value` at the indent `ind`.
pub(crate) fn pair(ind: usize, k: &str, v: &Json) -> String {
    let k = key(k);
    format!("{}{k}:{}", " ".repeat(ind), block(v, ind, ind + k.len() + 1))
}

/// A list item at the indent `ind`. The first key of a mapping is on the
/// line of the dash, the other keys are below it.
fn item_text(ind: usize, item: &Json) -> String {
    match item {
        Json::Object(m) if !m.is_empty() => {
            let mut out = String::new();
            for (i, (k, x)) in m.iter().enumerate() {
                let line = pair(ind + 2, k, x);
                if i == 0 {
                    out += &format!("{}- {}", " ".repeat(ind), &line[ind + 2..]);
                } else {
                    out += &line;
                }
            }
            out
        }
        other => format!("{}-{}", " ".repeat(ind), block(other, ind, ind + 1)),
    }
}
