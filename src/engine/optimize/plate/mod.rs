//! The plate (feature 6 of `docs/optimize-tab.md`): parts with the same
//! shape, parts that overlap, and the layout of the parts on the plate.

use super::Area;
use crate::assembly::ray_triangle;
use crate::mesh::Mesh;
use glam::{DVec3, Vec2};
use std::collections::HashMap;

/// The relative tolerance of `same`.
const REL: f64 = 0.005;
/// Two principal moments are equal when they differ by less than this
/// fraction of their sum. Then the principal axes are not unique.
const DEGEN: f64 = 1e-3;
/// The absolute tolerance of the handedness values (no unit).
const HAND_ABS: f64 = 1e-4;
/// Bounding boxes must overlap by more than this (mm) on each axis.
const TOUCH: f64 = 1e-3;
/// `overlap` makes one mesh smaller by about this distance (mm), so that
/// faces that touch do not cross.
const SHRINK: f64 = 2e-3;
/// The test points of `overlap` are this distance (mm) inside a mesh.
const DELTA: f64 = 0.01;

mod overlap;
mod signature;

#[allow(unused_imports)]
pub use overlap::{overlap, overlap_groups};
#[allow(unused_imports)]
pub use signature::{Signature, group_same, same, signature};

/// The place of one part on the plate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The center of the footprint. The bed goes from (0, 0) to
    /// (area.w, area.d). When the parts do not fit the bed, some centers
    /// are outside it.
    pub center: Vec2,
    /// The part is turned by 90 degrees about z.
    pub turned: bool,
}

/// Puts footprints of the sizes `sizes` (x, y in print frame) on the one
/// plate of `area.w` x `area.d`, with `gap` between the parts. Returns one
/// place for each size, in the order of `sizes`. All parts get a place:
/// the slicer arranges the parts again on its own plates.
///
/// The method is skyline packing: the parts go on the bed one by one, the
/// tallest (in y) first. Each part goes to the place where its top edge is
/// lowest, and then most to the left. A part turns so that its short side
/// is along y, when it fits the bed so. It also turns when the turned part
/// gets a lower place. A part that does not fit the bed does not turn. The
/// block of parts is centered on the bed. There is no gap at the edge of
/// the bed. When the block is deeper than the bed, the block gets wider,
/// until it has about the shape of the bed. The block is then larger than
/// the bed.
pub fn layout(sizes: &[Vec2], area: &Area, gap: f32) -> Vec<Placed> {
    const EPS: f32 = 1e-3;
    let gap = gap.max(0.0);
    let bed = Vec2::new(area.w.max(1.0), area.d.max(1.0));
    let on_bed = |s: Vec2| s.x <= bed.x + EPS && s.y <= bed.y + EPS;

    struct Item {
        index: usize,
        /// The sizes that the part can have, with the turn. The first one
        /// is the preferred one.
        options: Vec<(Vec2, bool)>,
    }
    let mut items = Vec::new();
    for (index, s) in sizes.iter().enumerate() {
        let s = s.max(Vec2::ZERO);
        let t = Vec2::new(s.y, s.x);
        let order = if s.y > s.x {
            [(t, true), (s, false)]
        } else {
            [(s, false), (t, true)]
        };
        let mut options: Vec<(Vec2, bool)> = order.into_iter().filter(|o| on_bed(o.0)).collect();
        if options.is_empty() {
            options.push((s, false));
        }
        items.push(Item { index, options });
    }
    items.sort_by(|a, b| {
        let (sa, sb) = (a.options[0].0, b.options[0].0);
        (sb.y.total_cmp(&sa.y))
            .then(sb.x.total_cmp(&sa.x))
            .then(a.index.cmp(&b.index))
    });

    // Lower left corner, size and turn of each part in a block of `width`,
    // and the size of the block. Each part takes its size plus `gap` to the
    // right and to the top, in a block of `width + gap`. So the gap is
    // between the parts and not at the edges.
    let pack = |width: f32| -> (Vec<(Vec2, Vec2, bool)>, Vec2) {
        let bin = width + gap;
        // The skyline: segments (x, width, top) from left to right.
        let mut sky: Vec<(f32, f32, f32)> = vec![(0.0, bin, 0.0)];
        let mut spots = vec![(Vec2::ZERO, Vec2::ZERO, false); sizes.len()];
        let mut extent = Vec2::ZERO;
        for it in &items {
            // Top, x, y, size, turn.
            let mut best: Option<(f32, f32, f32, Vec2, bool)> = None;
            for &(size, turned) in &it.options {
                let (w, h) = (size.x + gap, size.y + gap);
                for (i, seg) in sky.iter().enumerate() {
                    let x = seg.0;
                    if x + w > bin + EPS {
                        break;
                    }
                    let y = (sky[i..].iter())
                        .take_while(|s| s.0 < x + w - EPS)
                        .fold(0.0f32, |y, s| y.max(s.2));
                    let top = y + h;
                    let better = best.is_none_or(|(bt, bx, ..)| {
                        top < bt - EPS || (top <= bt + EPS && x < bx - EPS)
                    });
                    if better {
                        best = Some((top, x, y, size, turned));
                    }
                }
            }
            // `width` is at least the width of the first option, so the
            // left end always has room. The fallback is for safety only.
            let (top, x, y, size, turned) = best.unwrap_or_else(|| {
                let (size, turned) = it.options[0];
                let y = sky.iter().fold(0.0f32, |y, s| y.max(s.2));
                (y + size.y + gap, 0.0, y, size, turned)
            });
            let w = size.x + gap;
            let mut next: Vec<(f32, f32, f32)> = Vec::with_capacity(sky.len() + 2);
            for &(sx, sw, sy) in &sky {
                let end = sx + sw;
                if end <= x + EPS || sx >= x + w - EPS {
                    next.push((sx, sw, sy));
                    continue;
                }
                if sx < x - EPS {
                    next.push((sx, x - sx, sy));
                }
                if end > x + w + EPS {
                    next.push((x + w, end - x - w, sy));
                }
            }
            next.push((x, w, top));
            next.sort_by(|a, b| a.0.total_cmp(&b.0));
            sky.clear();
            for seg in next {
                match sky.last_mut() {
                    Some(last) if (last.2 - seg.2).abs() < EPS => last.1 += seg.1,
                    _ => sky.push(seg),
                }
            }
            let at = Vec2::new(x, y);
            spots[it.index] = (at, size, turned);
            extent = extent.max(at + size);
        }
        (spots, extent)
    };

    let widest = (items.iter())
        .map(|it| it.options[0].0.x)
        .fold(bed.x, f32::max);
    let (mut spots, mut extent) = pack(widest);
    if extent.y > bed.y + EPS {
        // A wider block, until it fits a bed that is `scale` times larger.
        let mut scale = widest / bed.x;
        for _ in 0..200 {
            scale *= 1.1;
            let (s, e) = pack(bed.x * scale);
            (spots, extent) = (s, e);
            if extent.y <= bed.y * scale + EPS {
                break;
            }
        }
    }

    // Center the block on the bed.
    let offset = (bed - extent) * 0.5;
    spots
        .into_iter()
        .map(|(at, size, turned)| Placed {
            center: at + size * 0.5 + offset,
            turned,
        })
        .collect()
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/plate.rs"]
mod tests;
