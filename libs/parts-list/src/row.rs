//! Rows, joined rows, groups and the replacement of plugin rows.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// How the user gets a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Make {
    /// The user buys the part as it is.
    Buy,
    /// The user cuts the part from stock (sheet, beam).
    Cut,
    /// The user prints the part.
    Print,
    /// The user has the part already. Totals do not count it.
    Own,
}

impl Make {
    /// All values, in the order of the groups.
    pub const ALL: [Make; 4] = [Make::Buy, Make::Cut, Make::Print, Make::Own];

    /// Reads `buy`, `cut`, `print` or `own`. Case and spaces at the ends do not matter.
    pub fn parse(text: &str) -> Option<Make> {
        match text.trim().to_ascii_lowercase().as_str() {
            "buy" => Some(Make::Buy),
            "cut" => Some(Make::Cut),
            "print" => Some(Make::Print),
            "own" => Some(Make::Own),
            _ => None,
        }
    }

    /// Gives the lower case name: `buy`, `cut`, `print` or `own`.
    pub fn as_str(self) -> &'static str {
        match self {
            Make::Buy => "buy",
            Make::Cut => "cut",
            Make::Print => "print",
            Make::Own => "own",
        }
    }

    /// Gives the title of the group: `Buy`, `Cut`, `Print` or `Own`.
    pub fn title(self) -> &'static str {
        match self {
            Make::Buy => "Buy",
            Make::Cut => "Cut",
            Make::Print => "Print",
            Make::Own => "Own",
        }
    }
}

/// An amount of a material or an item that a row needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialUse {
    /// The key of the material in the price book, for example `sheet/OSB/12`.
    pub key: String,
    /// The amount for the full row (all of its quantity).
    pub amount: f64,
    /// The unit of the amount, for example `m2`, `m` or `pcs`.
    pub unit: String,
}

/// One row of the parts list, as the core or a plugin makes it. It is the
/// `part-row` record of the plugin contract, with the mark kind and the object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartRow {
    /// Equal rows have the same key. The join adds them.
    pub key: String,
    /// The name that the user sees.
    pub label: String,
    /// The size as text, for example `600 x 400`.
    pub size: String,
    /// The quantity.
    pub qty: f64,
    /// How the user gets the part.
    pub make: Make,
    /// The materials that the row needs, for all of its quantity.
    #[serde(default)]
    pub uses: Vec<MaterialUse>,
    /// The ids of the facts (marked parts) of the row.
    #[serde(default)]
    pub facts: Vec<u32>,
    /// The id of the project object of the part. Empty for a single model.
    #[serde(default)]
    pub object: String,
    /// The mark kind that made the row, for example `sheet` or `slotted-angle/angle`.
    #[serde(default)]
    pub kind: String,
}

/// A row after the join: the sum of all rows with the same key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JoinedRow {
    /// The key of the rows.
    pub key: String,
    /// The label of the first row.
    pub label: String,
    /// The size of the first row.
    pub size: String,
    /// The sum of the quantities.
    pub qty: f64,
    /// The make of the first row.
    pub make: Make,
    /// The sum of the material uses, by key and unit.
    pub uses: Vec<MaterialUse>,
    /// All fact ids, each one time, in the order of the rows.
    pub facts: Vec<u32>,
    /// All objects, each one time, in the order of the rows.
    pub objects: Vec<String>,
    /// All mark kinds, each one time.
    pub kinds: Vec<String>,
}

/// The rows of one make.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The make of all rows of the group.
    pub make: Make,
    /// The rows, in the order of the join.
    pub rows: Vec<JoinedRow>,
}

/// Adds the material uses of `more` to `into`. Uses with the same key and
/// unit become one use.
pub fn merge_uses(into: &mut Vec<MaterialUse>, more: &[MaterialUse]) {
    for u in more {
        match into.iter_mut().find(|x| x.key == u.key && x.unit == u.unit) {
            Some(x) => x.amount += u.amount,
            None => into.push(u.clone()),
        }
    }
}

fn push_unique<T: PartialEq + Clone>(into: &mut Vec<T>, more: &[T]) {
    for m in more {
        if !into.contains(m) {
            into.push(m.clone());
        }
    }
}

/// Joins equal rows: rows with the same key become one row. The quantities,
/// the material uses and the facts add up. Label, size and make come from
/// the first row with the key.
///
/// The result is sorted by make (buy, cut, print, own), then by label and
/// then by key. Numbers in the text sort by their value: `7u` comes before `10u`.
pub fn join(rows: &[PartRow]) -> Vec<JoinedRow> {
    let mut out: Vec<JoinedRow> = Vec::new();
    for r in rows {
        let at = match out.iter().position(|j| j.key == r.key) {
            Some(i) => i,
            None => {
                out.push(JoinedRow {
                    key: r.key.clone(),
                    label: r.label.clone(),
                    size: r.size.clone(),
                    qty: 0.0,
                    make: r.make,
                    uses: Vec::new(),
                    facts: Vec::new(),
                    objects: Vec::new(),
                    kinds: Vec::new(),
                });
                out.len() - 1
            }
        };
        let j = &mut out[at];
        j.qty += r.qty;
        merge_uses(&mut j.uses, &r.uses);
        push_unique(&mut j.facts, &r.facts);
        push_unique(&mut j.objects, std::slice::from_ref(&r.object));
        push_unique(&mut j.kinds, std::slice::from_ref(&r.kind));
    }
    for j in &mut out {
        j.objects.retain(|o| !o.is_empty());
        j.kinds.retain(|k| !k.is_empty());
    }
    out.sort_by(|a, b| {
        a.make
            .cmp(&b.make)
            .then_with(|| natural_cmp(&a.label, &b.label))
            .then_with(|| natural_cmp(&a.key, &b.key))
    });
    out
}

/// Groups joined rows by make, in the order buy, cut, print, own. A make
/// without rows has no group.
pub fn groups(rows: &[JoinedRow]) -> Vec<Group> {
    Make::ALL
        .iter()
        .map(|m| Group {
            make: *m,
            rows: rows.iter().filter(|r| r.make == *m).cloned().collect(),
        })
        .filter(|g| !g.rows.is_empty())
        .collect()
}

/// Replaces the rows of some mark kinds with the rows of a plugin. Each row
/// with a kind in `kinds` goes out. Then the `replacement` rows come at the
/// end. Example: the rows of single angles go out, and rows of raw beams
/// to buy come in.
pub fn replace_rows(rows: Vec<PartRow>, kinds: &[&str], replacement: Vec<PartRow>) -> Vec<PartRow> {
    let mut out: Vec<PartRow> = rows
        .into_iter()
        .filter(|r| !kinds.contains(&r.kind.as_str()))
        .collect();
    out.extend(replacement);
    out
}

/// Compares two texts. Digit runs compare by their value, other letters by
/// their code: `a2` comes before `a10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(ch) = it.peek().copied().filter(char::is_ascii_digit) {
                        s.push(ch);
                        it.next();
                    }
                    s
                };
                let (s, t) = (take(&mut x), take(&mut y));
                let (s0, t0) = (s.trim_start_matches('0'), t.trim_start_matches('0'));
                let o = s0
                    .len()
                    .cmp(&t0.len())
                    .then_with(|| s0.cmp(t0))
                    .then_with(|| s.len().cmp(&t.len()));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}
