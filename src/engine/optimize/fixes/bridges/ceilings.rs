use super::*;

/// The distance (mm) of the side of a cut rectangle from a line or a face
/// that it must not touch (see `cut_corners`). It is much more than the
/// error of the numbers in the `.scad` file and of an f32 at 1 m.
pub(super) const CLEAR: f32 = 0.001;
/// A round loop is a circle when it has this many arc points or more and
/// all points are this near to the largest radius.
pub(super) const CIRCLE_ARCS: usize = 8;
pub(super) const CIRCLE_FIT: f32 = 0.93;

/// One bridged ceiling: connected coplanar faces that point down.
#[derive(Clone, Debug)]
pub struct Ceiling {
    /// The height of the ceiling.
    pub z: f32,
    /// The triangles of the ceiling.
    pub tris: Vec<u32>,
    /// The outline, counter clockwise (seen from above).
    pub outer: Vec<Vec2>,
    /// The holes in the ceiling face, clockwise.
    pub holes: Vec<Vec<Vec2>>,
    /// The area in mm².
    pub area: f32,
}

impl Ceiling {
    /// A point in the ceiling face: the center of its largest triangle.
    pub(super) fn inner_point(&self, mesh: &Mesh) -> Vec2 {
        let t = self
            .tris
            .iter()
            .copied()
            .max_by(|a, b| tri_area(mesh, *a as usize).total_cmp(&tri_area(mesh, *b as usize)))
            .unwrap_or(0);
        let [a, b, c] = mesh.tri(t as usize);
        ((a + b + c) / 3.0).truncate()
    }

    /// The place for a note: the height and the center.
    pub(super) fn place(&self) -> String {
        let (lo, hi) = check::bbox(&self.outer);
        let c = (lo + hi) * 0.5;
        format!("z {:.2}, x {:.1}, y {:.1}", self.z, c.x, c.y)
    }

    /// Two times the area over the length of the outline: the width of a
    /// thin strip.
    pub(super) fn strip_width(&self) -> f32 {
        let p: f32 = std::iter::once(&self.outer)
            .chain(&self.holes)
            .map(|l| {
                let n = l.len();
                (0..n)
                    .map(|i| l[(i + n - 1) % n].distance(l[i]))
                    .sum::<f32>()
            })
            .sum();
        if p > 0.0 { 2.0 * self.area / p } else { 0.0 }
    }
}

/// The ceilings of `mesh` above `z_min`: flat faces that point down,
/// joined when they share an edge and lie at the same height.
pub fn ceilings(mesh: &Mesh, z_min: f32) -> Vec<Ceiling> {
    let cand: Vec<u32> = (0..mesh.triangles.len())
        .filter(|&i| {
            let [a, b, c] = mesh.tri(i);
            // Small slivers stay in: they close the gaps in the outline.
            mesh.normal(i).z < CEILING_NZ && a.z.min(b.z).min(c.z) > z_min + 1e-3
        })
        .map(|i| i as u32)
        .collect();
    // The bottom of a sheet with no thickness is no ceiling.
    let sheet = check::sheet_bottoms(mesh, &cand);
    let cand: Vec<u32> = cand.into_iter().filter(|t| !sheet.contains(t)).collect();
    let mut out = Vec::new();
    for g in check::coplanar_groups(mesh, &cand) {
        let (loops, _) = check::outline_loops(mesh, &g);
        let mut loops: Vec<Vec<Vec2>> = loops
            .iter()
            .map(|l| {
                l.iter()
                    .map(|&v| mesh.vertices[v as usize].truncate())
                    .collect()
            })
            .collect();
        let Some(k) = (0..loops.len()).max_by(|&a, &b| {
            loop_area(&loops[a])
                .abs()
                .total_cmp(&loop_area(&loops[b]).abs())
        }) else {
            continue;
        };
        // The triangles point down, so the outline runs clockwise from
        // above. Turn the loops: outer counter clockwise, holes clockwise.
        if loop_area(&loops[k]) < 0.0 {
            for l in &mut loops {
                l.reverse();
            }
        }
        let outer = loops.swap_remove(k);
        let holes = loops.into_iter().filter(|l| loop_area(l) < 0.0).collect();
        // The height of the vertex nearest to the mean, not the mean: a
        // fix that starts at the ceiling is then in its plane (see
        // `scad::exact`).
        let zs: Vec<f32> = g
            .iter()
            .flat_map(|&t| mesh.tri(t as usize))
            .map(|v| v.z)
            .collect();
        let mean = zs.iter().map(|&z| z as f64).sum::<f64>() / zs.len() as f64;
        let z = zs
            .iter()
            .copied()
            .min_by(|a, b| {
                (*a as f64 - mean)
                    .abs()
                    .total_cmp(&(*b as f64 - mean).abs())
            })
            .unwrap_or(0.0);
        let area = g.iter().map(|&t| tri_area(mesh, t as usize)).sum();
        out.push(Ceiling {
            z,
            tris: g,
            outer,
            holes,
            area,
        });
    }
    out
}

/// The circle of the closed loop `l`: the center (least squares fit) and
/// the largest distance of a point from it. A square of 2 r then holds the
/// loop. `None` when the loop is not a circle.
pub fn circle(l: &[Vec2]) -> Option<(Vec2, f32)> {
    if check::arc_points(l) < CIRCLE_ARCS {
        return None;
    }
    let n = l.len() as f64;
    let (mx, my) = l.iter().fold((0.0f64, 0.0f64), |(x, y), p| {
        (x + p.x as f64 / n, y + p.y as f64 / n)
    });
    let (mut suu, mut svv, mut suv, mut suuu, mut svvv, mut suvv, mut svuu) =
        (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in l {
        let (u, v) = (p.x as f64 - mx, p.y as f64 - my);
        suu += u * u;
        svv += v * v;
        suv += u * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-12 {
        return None;
    }
    let (bu, bv) = (0.5 * (suuu + suvv), 0.5 * (svvv + svuu));
    let a = (bu * svv - bv * suv) / det;
    let b = (suu * bv - suv * bu) / det;
    let c = Vec2::new((mx + a) as f32, (my + b) as f32);
    let (lo, hi) = l.iter().fold((f32::MAX, 0.0f32), |(lo, hi), p| {
        let d = p.distance(c);
        (lo.min(d), hi.max(d))
    });
    (lo >= hi * CIRCLE_FIT).then_some((c, hi))
}

/// The rectangle of straight lines that holds the round loop `l`: a square
/// along x and y for a circle, else the bounding rectangle with the
/// smallest area (a slot gets its rectangle).
pub fn holding_rect(l: &[Vec2]) -> Option<Rect> {
    match circle(l) {
        Some((c, r)) => Some(Rect {
            c,
            u: Vec2::X,
            half: Vec2::splat(r),
        }),
        None => check::min_rect(l),
    }
}

/// Why a rectangle does not fit.
pub(super) enum Misfit {
    /// The point is not in a closed cavity of the section: the ceiling is
    /// the bottom of an overhang of the outer shape, not a bridge.
    Open,
    /// The rectangle comes this near (mm) to another face.
    Near(f32),
}

impl Misfit {
    pub(super) fn text(&self, wall: f32) -> String {
        match self {
            Misfit::Open => "the space under it is not closed".into(),
            Misfit::Near(d) => format!(
                "the rectangle comes to {d:.2} mm from another face (minimum {} mm)",
                scad::num(wall)
            ),
        }
    }
}

/// Checks that the rectangle `r` stays in the part in the section `sec`:
/// it keeps `wall` to all loops of the section, but the loop of the cavity
/// at `p` that it widens.
pub(super) fn fits(r: &Rect, sec: &[Vec<Vec2>], p: Vec2, wall: f32) -> Result<(), Misfit> {
    let cavity = sec
        .iter()
        .enumerate()
        .filter(|(_, l)| loop_area(l) < 0.0 && check::inside_loop(p, l))
        .min_by(|a, b| loop_area(a.1).abs().total_cmp(&loop_area(b.1).abs()))
        .map(|(i, _)| i);
    let Some(ci) = cavity else {
        return Err(Misfit::Open);
    };
    let d = sec
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != ci)
        .map(|(_, l)| r.dist_to_loop(l))
        .fold(f32::MAX, f32::min);
    if d < wall {
        return Err(Misfit::Near(d));
    }
    Ok(())
}
