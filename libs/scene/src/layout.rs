//! The line layout of a YAML file: its root blocks and the entries of a
//! block. The reader uses it for line numbers. The writer uses it to write
//! only the changed blocks and entries.
//!
//! A block starts at a root key line. Blank lines and comment lines just
//! above a key line belong to that key. An entry is an item of a block
//! list (`- ...`) or a key of a block mapping, with the comment lines just
//! above it.

/// One root block.
#[derive(Debug, Clone)]
pub(crate) struct Block {
    /// The root key.
    pub key: String,
    /// The first line, with the comments above the key line.
    pub lead: usize,
    /// The key line.
    pub start: usize,
    /// The line after the block.
    pub end: usize,
    /// True when a value follows the key on the key line.
    pub inline: bool,
}

/// One entry of a block.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Entry {
    /// The first line, with the comments above the entry.
    pub lead: usize,
    /// The first line of the entry itself.
    pub start: usize,
    /// The line after the entry.
    pub end: usize,
}

/// The lines of `text`, each with its line break.
pub(crate) fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn blank_or_comment(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#')
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// A root key line: not indented, not blank, not a comment, not a list
/// item and not a document marker.
fn root_line(line: &str) -> bool {
    line.starts_with(|c: char| !c.is_whitespace() && c != '#' && c != '-' && c != '.')
}

/// The key of a key line and the text after the colon. `None` when the line
/// has no key.
fn split_key(line: &str) -> Option<(String, &str)> {
    let t = line.trim_start();
    let t = t.strip_prefix("- ").unwrap_or(t);
    if let Some(q) = t.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let close = t[1..].find(q)? + 1;
        let rest = t[close + 1..].trim_start().strip_prefix(':')?;
        return Some((t[1..close].to_string(), rest));
    }
    let bytes = t.as_bytes();
    let colon = (0..bytes.len())
        .find(|&i| bytes[i] == b':' && bytes.get(i + 1).is_none_or(|b| b.is_ascii_whitespace()))?;
    Some((t[..colon].trim().to_string(), &t[colon + 1..]))
}

fn inline_value(rest: &str) -> bool {
    let r = rest.trim();
    !r.is_empty() && !r.starts_with('#')
}

/// Moves `line` up over blank and comment lines, but not above `floor`.
fn lead(lines: &[&str], mut line: usize, floor: usize) -> usize {
    while line > floor && blank_or_comment(lines[line - 1]) {
        line -= 1;
    }
    line
}

/// The root blocks of the file, in file order.
pub(crate) fn blocks(lines: &[&str]) -> Vec<Block> {
    let starts: Vec<usize> = (0..lines.len()).filter(|&i| root_line(lines[i])).collect();
    let mut out: Vec<Block> = Vec::new();
    for (k, &start) in starts.iter().enumerate() {
        let floor = if k == 0 { 0 } else { starts[k - 1] + 1 };
        let (key, rest) = split_key(lines[start]).unwrap_or_default();
        let lead = lead(lines, start, floor);
        if let Some(prev) = out.last_mut() {
            prev.end = lead;
        }
        out.push(Block {
            key,
            lead,
            start,
            end: lines.len(),
            inline: inline_value(rest),
        });
    }
    out
}

/// The entries of a block in the block style. `None` when the block has a
/// value on its key line, or when its lines do not have a clear layout.
pub(crate) fn entries(lines: &[&str], block: &Block) -> Option<Vec<Entry>> {
    if block.inline {
        return None;
    }
    let body = block.start + 1..block.end;
    let Some(first) = body.clone().find(|&i| !blank_or_comment(lines[i])) else {
        return Some(Vec::new());
    };
    let child = indent(lines[first]);
    let list = lines[first].trim_start().starts_with('-');
    let mut starts = Vec::new();
    for i in body.clone() {
        let l = lines[i];
        if blank_or_comment(l) {
            continue;
        }
        let ind = indent(l);
        if ind < child {
            return None;
        }
        if ind == child {
            let item = l.trim_start().starts_with('-');
            if item != list {
                // A list at the same indent as the key is only allowed for
                // lists. A mapping key at the indent of list items is wrong.
                return None;
            }
            starts.push(i);
        }
    }
    let mut out: Vec<Entry> = Vec::new();
    for (k, &start) in starts.iter().enumerate() {
        let floor = if k == 0 {
            block.start + 1
        } else {
            starts[k - 1] + 1
        };
        let lead = lead(lines, start, floor);
        if let Some(prev) = out.last_mut() {
            prev.end = lead;
        }
        out.push(Entry {
            lead,
            start,
            end: block.end,
        });
    }
    Some(out)
}

/// The indent of the entries of a block. `None` when the block has none.
pub(crate) fn entry_indent(lines: &[&str], block: &Block) -> Option<usize> {
    (block.start + 1..block.end)
        .find(|&i| !blank_or_comment(lines[i]))
        .map(|i| indent(lines[i]))
}

/// The keys of a mapping entry `e` in the block style (`key:` with its
/// keys on the lines below), each with its lines. `None` when the entry has
/// a value on its first line, or when its lines do not have a clear layout.
pub(crate) fn sub_entries(lines: &[&str], e: Entry) -> Option<Vec<(String, Entry)>> {
    let (key, rest) = split_key(lines[e.start])?;
    let inner = Block {
        key,
        lead: e.start,
        start: e.start,
        end: e.end,
        inline: inline_value(rest),
    };
    let subs = entries(lines, &inner)?;
    subs.into_iter()
        .map(|s| {
            let l = lines[s.start];
            if l.trim_start().starts_with('-') {
                return None;
            }
            split_key(l).map(|(k, _)| (k, s))
        })
        .collect()
}

/// The indent of the keys of a mapping entry `e`. `None` when it has none.
pub(crate) fn sub_indent(lines: &[&str], e: Entry) -> Option<usize> {
    (e.start + 1..e.end)
        .find(|&i| !blank_or_comment(lines[i]))
        .map(|i| indent(lines[i]))
}

/// The line number (from 1) of the root key `key`.
pub(crate) fn key_line(text: &str, key: &str) -> Option<usize> {
    let lines = lines(text);
    blocks(&lines)
        .into_iter()
        .find(|b| b.key == key)
        .map(|b| b.start + 1)
}

/// The line number (from 1) of entry `index` of the root key `key`. The
/// line of the key when the entries are not clear.
pub(crate) fn entry_line(text: &str, key: &str, index: usize) -> Option<usize> {
    let lines = lines(text);
    let block = blocks(&lines).into_iter().find(|b| b.key == key)?;
    match entries(&lines, &block) {
        Some(e) if index < e.len() => Some(e[index].start + 1),
        _ => Some(block.start + 1),
    }
}

/// The line number (from 1) of the first line in entry `index` of the root
/// key `key` that has the key `sub`. The line of the entry when no line has
/// it.
pub(crate) fn sub_line(text: &str, key: &str, index: usize, sub: &str) -> Option<usize> {
    let all = lines(text);
    let block = blocks(&all).into_iter().find(|b| b.key == key)?;
    let entry = entries(&all, &block)
        .and_then(|e| e.get(index).copied())
        .map(|e| e.start..e.end);
    let Some(range) = entry else {
        return Some(block.start + 1);
    };
    let first = range.start + 1;
    Some(
        range
            .clone()
            .find(|&i| split_key(all[i]).is_some_and(|(k, _)| k == sub))
            .map_or(first, |i| i + 1),
    )
}
