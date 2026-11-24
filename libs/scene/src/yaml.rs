//! Small YAML text writers: scalars, keys and flow values on one line.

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
