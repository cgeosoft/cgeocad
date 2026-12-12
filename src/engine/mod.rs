//! Non-UI geometry, rendering, slicing, path-tracing, and print-preparation engines.

pub mod model;
pub mod optimize;
pub mod pathtrace;
pub mod printer;
pub mod render;
pub mod slicer;

/// Formats `n` with singular `one` or plural `many`.
pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Formats a 3D bounding size in mm with one decimal place.
pub(crate) fn size_mm(s: glam::Vec3) -> String {
    format!("{:.1} x {:.1} x {:.1} mm", s.x, s.y, s.z)
}

/// Path-compressed union-find over `0..n`.
pub(crate) struct DisjointSet(Vec<usize>);

impl DisjointSet {
    pub fn new(n: usize) -> Self {
        Self((0..n).collect())
    }

    pub fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    pub fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[ra.max(rb)] = ra.min(rb);
        }
    }

    pub fn join(&mut self, a: usize, b: usize) {
        self.union(a, b);
    }

    pub fn groups(mut self, items: &[u32]) -> Vec<Vec<u32>> {
        let mut index = std::collections::HashMap::new();
        let mut out = Vec::new();
        for (i, &t) in items.iter().enumerate() {
            let r = self.find(i);
            let k = *index.entry(r).or_insert_with(|| {
                out.push(Vec::new());
                out.len() - 1
            });
            out[k].push(t);
        }
        out
    }
}
