//! The kinds of the parts of a model with a parts list. A kind is a row of
//! the Parts list: equal parts have one kind. With the part colors on, the
//! parts of a kind have one color, and the lists of colors have one row for
//! each kind. A part can have its own color as an exception.

use crate::app::App;
use crate::app::view3d::View3d;
use crate::assembly::PartInfo;
use cgeocad_plugin_api::quantity;

/// A kind of equal parts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Kind {
    /// The key of the row of the parts list. The color of the kind is
    /// stored with it.
    pub key: String,
    /// The name of the row.
    pub label: String,
}

/// The kinds of the parts of the model that shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Kinds {
    /// For each part, the number of its kind in `rows`.
    pub of_part: Vec<Option<usize>>,
    /// The kinds, in the order of the rows of the parts list.
    pub rows: Vec<Kind>,
}

impl Kinds {
    /// The kinds of parts with the facts `part_fact`, for the rows `(key,
    /// label, facts)` of the parts list. A part whose fact is in two rows
    /// gets the row with fewer facts: that row tells more about the part.
    /// A row without a part is not a kind.
    pub fn new(part_fact: &[Option<u32>], rows: &[(String, String, Vec<u32>)]) -> Kinds {
        let row_of = |fact: u32| {
            (rows.iter().enumerate())
                .filter(|(_, r)| r.2.contains(&fact))
                .min_by_key(|(_, r)| r.2.len())
                .map(|(i, _)| i)
        };
        let part_row: Vec<Option<usize>> = (part_fact.iter()).map(|f| f.and_then(row_of)).collect();
        // The rows with a part, in their order, are the kinds.
        let mut kind_of_row = vec![None; rows.len()];
        let mut kinds = Vec::new();
        for (i, r) in rows.iter().enumerate() {
            if part_row.contains(&Some(i)) {
                kind_of_row[i] = Some(kinds.len());
                kinds.push(Kind {
                    key: r.0.clone(),
                    label: r.1.clone(),
                });
            }
        }
        Kinds {
            of_part: part_row
                .iter()
                .map(|r| r.and_then(|i| kind_of_row[i]))
                .collect(),
            rows: kinds,
        }
    }

    /// The kind of part `i`.
    pub fn of(&self, i: usize) -> Option<usize> {
        self.of_part.get(i).copied().flatten()
    }
}

/// One row of a list of part colors: the parts of one kind, or one part
/// without a kind.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ColorRow {
    /// The kind, for a row of equal parts.
    pub kind: Option<usize>,
    /// The parts of the row, in the order of the model.
    pub parts: Vec<usize>,
    /// The text of the row: the number of parts and the name of the kind,
    /// or the name of the part.
    pub label: String,
}

/// The rows of a list of part colors for `parts`: first one row for each
/// kind, then one row for each part without a kind. Reference parts are
/// always gray and have no row.
pub(crate) fn color_rows(kinds: &Kinds, parts: &[PartInfo]) -> Vec<ColorRow> {
    let shown = |i: &usize| !parts[*i].reference;
    let mut rows: Vec<ColorRow> = (kinds.rows.iter().enumerate())
        .filter_map(|(k, kind)| {
            let of_kind: Vec<usize> = (0..parts.len())
                .filter(|i| kinds.of(*i) == Some(k))
                .filter(shown)
                .collect();
            (!of_kind.is_empty()).then(|| ColorRow {
                kind: Some(k),
                label: format!("{} × {}", of_kind.len(), kind.label),
                parts: of_kind,
            })
        })
        .collect();
    rows.extend(
        (0..parts.len())
            .filter(|i| kinds.of(*i).is_none())
            .filter(shown)
            .map(|i| ColorRow {
                kind: None,
                parts: vec![i],
                label: parts[i].name.clone(),
            }),
    );
    rows
}

impl View3d {
    /// The color that the row shows in a list of colors: the color of the
    /// kind, or the color of the part.
    pub fn row_color(&self, row: &ColorRow, parts: &[PartInfo]) -> [u8; 3] {
        let first = row.parts[0];
        match row.kind {
            Some(k) => self.kind_color(k, first, &parts[first]),
            None => self.color_on(first, &parts[first]),
        }
    }

    /// Sets the color of all parts of the row and turns the part colors
    /// on. The parts of a kind lose their own colors.
    pub fn set_row_color(&mut self, row: &ColorRow, parts: &[PartInfo], color: [u8; 3]) {
        match row.kind {
            Some(k) => {
                let key = self.kinds.rows[k].key.clone();
                self.kind_colors.insert(key, color);
                for &i in &row.parts {
                    self.custom.remove(&parts[i].name);
                }
                self.part_colors = true;
            }
            None => self.set_color(&parts[row.parts[0]], color),
        }
    }

    /// True when the row, or a part of it, has a color of the user.
    pub fn row_has_custom(&self, row: &ColorRow, parts: &[PartInfo]) -> bool {
        let kind =
            (row.kind).is_some_and(|k| self.kind_colors.contains_key(&self.kinds.rows[k].key));
        kind || row.parts.iter().any(|&i| self.has_custom(&parts[i]))
    }

    /// The number of parts of the row that have their own color.
    pub fn row_exceptions(&self, row: &ColorRow, parts: &[PartInfo]) -> usize {
        if row.kind.is_none() {
            return 0;
        }
        (row.parts.iter())
            .filter(|&&i| self.has_custom(&parts[i]))
            .count()
    }

    /// Gives the row its default color again: the color of the kind and
    /// the own colors of its parts go away.
    pub fn reset_row(&mut self, row: &ColorRow, parts: &[PartInfo]) {
        if let Some(k) = row.kind {
            let key = self.kinds.rows[k].key.clone();
            self.kind_colors.remove(&key);
        }
        for &i in &row.parts {
            self.custom.remove(&parts[i].name);
        }
    }
}

impl App {
    /// Finds the kinds of the parts again, while a view uses them. The
    /// parts list can change after a build, when a plugin gives its rows.
    pub(crate) fn refresh_kinds(&mut self) {
        if !(self.view3d.part_colors || self.view3d.colors_open) {
            return;
        }
        let kinds = match (&self.marks, self.shown_list()) {
            (Some(m), Some(list)) => {
                // Two rows with the same name get their size in the name.
                let same = |label: &str| list.rows.iter().filter(|r| r.label == label).count() > 1;
                let rows: Vec<(String, String, Vec<u32>)> = (list.rows.iter())
                    .map(|r| {
                        let label = if same(&r.label) && !r.size.is_empty() {
                            quantity::times(&format!("{} {}", r.label, r.size))
                        } else {
                            quantity::times(&r.label)
                        };
                        (r.key.clone(), label, r.facts.clone())
                    })
                    .collect();
                Kinds::new(&m.marks.part_fact, &rows)
            }
            _ => Kinds::default(),
        };
        if kinds != self.view3d.kinds {
            self.view3d.kinds = kinds;
        }
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/part_kinds.rs"]
mod tests;
