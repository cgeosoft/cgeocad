//! The text of a mark: `cgeocad:<version>:<kind>?key=value;key=value`.

/// The mark version that this reader knows.
pub const MARK_VERSION: &str = "1";

/// The start of each mark text.
pub(crate) const PREFIX: &str = "cgeocad:";

/// What the text of a mark gives.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// A mark of this version.
    Known {
        kind: String,
        data: Vec<(String, String)>,
    },
    /// A mark of an other version.
    OtherVersion(String),
    /// A text that starts with `cgeocad:` but has no version.
    Bad,
}

/// Reads the text of a mark. The text must start with `cgeocad:`.
pub(crate) fn read(text: &str) -> Mark {
    let Some(rest) = text.strip_prefix(PREFIX) else {
        return Mark::Bad;
    };
    let Some((version, body)) = rest.split_once(':') else {
        return Mark::Bad;
    };
    if version.is_empty() || !version.bytes().all(|c| c.is_ascii_digit()) {
        return Mark::Bad;
    }
    if version != MARK_VERSION {
        return Mark::OtherVersion(version.to_string());
    }
    let (kind, query) = body.split_once('?').unwrap_or((body, ""));
    let data = query
        .split(';')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (unescape(k), unescape(v))
        })
        .collect();
    Mark::Known {
        kind: unescape(kind),
        data,
    }
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Decodes the `%XX` escapes of a mark value. A `%` without two hex digits
/// stays as it is. Bytes that are not UTF-8 become U+FFFD.
pub fn unescape(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encodes a mark value as the core SCAD library does: `% ; = | " \ ?` and
/// control characters become `%XX`. All other characters stay.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if (c as u32) < 32 || matches!(c, '%' | ';' | '=' | '|' | '"' | '\\' | '?') {
            out.push_str(&format!("%{:02X}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}
