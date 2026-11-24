//! The writer that keeps the file: only changed items are written again.

use crate::book::{PriceBook, book_to_yaml, item_yaml, parse_book, scalar, shops_yaml};
use serde_json::Value;

fn indent(l: &str) -> usize {
    l.len() - l.trim_start_matches(' ').len()
}

fn blank_or_comment(l: &str) -> bool {
    let t = l.trim();
    t.is_empty() || t.starts_with('#')
}

/// The key of a line `key:` or `key: value`, read as YAML.
fn line_key(l: &str) -> Option<String> {
    let v: Value = serde_yaml_ng::from_str(&format!("{}\n", l.trim())).ok()?;
    let o = v.as_object()?;
    if o.len() == 1 {
        o.keys().next().cloned()
    } else {
        None
    }
}

/// The range of the top-level block of `key`: its line and the indented
/// lines after it. Comments and blank lines at the end belong to the next
/// block.
fn top_block(lines: &[&str], key: &str) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| {
        indent(l) == 0 && !blank_or_comment(l) && line_key(l).as_deref() == Some(key)
    })?;
    let mut end = start + 1;
    while end < lines.len() && (blank_or_comment(lines[end]) || indent(lines[end]) > 0) {
        end += 1;
    }
    while end > start + 1 && blank_or_comment(lines[end - 1]) && indent(lines[end - 1]) == 0 {
        end -= 1;
    }
    while end > start + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    Some((start, end))
}

/// Replaces, removes or adds a top-level block. A new block goes before
/// the `items` block.
fn set_top(lines: &mut Vec<String>, key: &str, block: &str) {
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let new: Vec<String> = block.split_inclusive('\n').map(str::to_string).collect();
    match top_block(&refs, key) {
        Some((s, e)) => {
            lines.splice(s..e, new);
        }
        None if !new.is_empty() => {
            let at = top_block(&refs, "items")
                .map(|b| b.0)
                .unwrap_or(lines.len());
            lines.splice(at..at, new);
        }
        None => {}
    }
}

/// Writes `book` into the text of the old file. Items that did not change
/// keep their lines, comments and order. Changed items are written again
/// in place. Removed items go away. New items go to the end of `items`.
/// When the old text is not a valid book, or the result does not read
/// back as `book`, the full file is written.
pub fn write_book(old: Option<&str>, book: &PriceBook) -> String {
    let Some(old_text) = old else {
        return book_to_yaml(book);
    };
    let Ok((ob, _)) = parse_book(old_text) else {
        return book_to_yaml(book);
    };
    match splice(old_text, &ob, book) {
        Some(t) if parse_book(&t).is_ok_and(|(b, _)| same(&b, book)) => t,
        _ => book_to_yaml(book),
    }
}

/// Equal books, but the order of items does not count.
fn same(a: &PriceBook, b: &PriceBook) -> bool {
    a.currency == b.currency
        && a.tax == b.tax
        && a.shops == b.shops
        && a.items.len() == b.items.len()
        && a.items.iter().all(|i| b.item(&i.key) == Some(i))
}

fn splice(old_text: &str, ob: &PriceBook, book: &PriceBook) -> Option<String> {
    let mut lines: Vec<String> = old_text.split_inclusive('\n').map(str::to_string).collect();
    if lines.last().is_some_and(|l| !l.ends_with('\n')) {
        lines.last_mut()?.push('\n');
    }
    if ob.currency != book.currency {
        set_top(
            &mut lines,
            "currency",
            &format!("currency: {}\n", scalar(&book.currency)),
        );
    }
    if ob.tax != book.tax {
        let block = book
            .tax
            .as_ref()
            .map(|t| format!("tax: {}\n", scalar(t)))
            .unwrap_or_default();
        set_top(&mut lines, "tax", &block);
    }
    if ob.shops != book.shops {
        set_top(&mut lines, "shops", &shops_yaml(&book.shops));
    }
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let Some((s, e)) = top_block(&refs, "items") else {
        let mut out = lines.concat();
        if !book.items.is_empty() {
            out += "items:\n";
            for it in &book.items {
                out += &item_yaml(it);
            }
        }
        return Some(out);
    };
    // `items: {}` or `items:` with a value on the line.
    if refs[s].trim_end().len() > "items:".len() && !refs[s].trim_end().ends_with(':') {
        if !ob.items.is_empty() {
            return None;
        }
        let mut block = String::from("items:\n");
        for it in &book.items {
            block += &item_yaml(it);
        }
        if book.items.is_empty() {
            block = "items: {}\n".into();
        }
        lines.splice(s..e, block.split_inclusive('\n').map(str::to_string));
        return Some(lines.concat());
    }
    // The lines of the items, by their key line.
    let body = s + 1..e;
    let item_indent = body
        .clone()
        .map(|i| refs[i])
        .find(|l| !blank_or_comment(l))
        .map(indent)?;
    let starts: Vec<usize> = body
        .clone()
        .filter(|&i| !blank_or_comment(refs[i]) && indent(refs[i]) == item_indent)
        .collect();
    let mut regions: Vec<(String, usize, usize, usize)> = Vec::new(); // key, comments, start, end
    for (n, &st) in starts.iter().enumerate() {
        let k = line_key(refs[st])?;
        let mut end = starts.get(n + 1).copied().unwrap_or(e);
        while end > st + 1 && blank_or_comment(refs[end - 1]) {
            end -= 1;
        }
        let mut c = st;
        while c > s + 1 && refs[c - 1].trim_start().starts_with('#') {
            c -= 1;
        }
        regions.push((k, c, st, end));
    }
    if regions.len() != ob.items.len() {
        return None;
    }
    let pad = " ".repeat(item_indent);
    let yaml = |it: &crate::book::Item| -> String {
        // `item_yaml` writes at an indent of two spaces.
        item_yaml(it)
            .split_inclusive('\n')
            .map(|l| format!("{pad}{}", &l[2..]))
            .collect()
    };
    let mut out = lines[..s + 1].concat();
    let mut cursor = s + 1;
    for (k, c, st, end) in &regions {
        let old_item = ob.item(k)?;
        match book.item(k) {
            Some(new) if new == old_item => {
                out += &lines[cursor..*end].concat();
            }
            Some(new) => {
                out += &lines[cursor..*st].concat();
                out += &yaml(new);
            }
            None => {
                out += &lines[cursor..*c].concat();
            }
        }
        cursor = *end;
    }
    for it in &book.items {
        if ob.item(&it.key).is_none() {
            out += &yaml(it);
        }
    }
    out += &lines[cursor..].concat();
    Some(out)
}
