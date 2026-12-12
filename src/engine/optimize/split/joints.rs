use super::*;

// --- Joint places ----------------------------------------------------------

/// The pin centers for the cut at `at`: in each region of the section, a
/// grid of target points by the region area, each moved to the nearest
/// point with room. A point has room when it has at least the hole radius
/// plus `WALL` to the outline, in the cut and over the hole depth.
pub(super) fn pin_places(fr: &Frame, at: f32, v: &JointValues) -> Vec<Vec2> {
    let r = v.hole_d() / 2.0;
    let hd = v.hole_depth();
    let main = fr.section(at);
    let others: Vec<Vec<Vec<Vec2>>> = [-hd, -hd / 2.0, hd / 2.0, hd]
        .iter()
        .map(|d| fr.section(at + d))
        .collect();
    let clear = r + WALL;
    let spacing = (3.0 * v.pin_d).max(2.0 * clear + WALL);
    let mut out = Vec::new();
    for reg in regions(&main) {
        let size = reg.hi - reg.lo;
        let step = (size.min_element() / 24.0)
            .clamp(0.25, 2.0)
            .max((size.x * size.y / 20000.0).sqrt());
        let (nx, ny) = ((size.x / step) as usize, (size.y / step) as usize);
        let mut cands = Vec::new();
        for i in 0..nx {
            for j in 0..ny {
                let p = reg.lo + Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * step;
                let ok = inside(p, &reg.loops)
                    && dist(p, &main) >= clear
                    && others.iter().all(|o| inside(p, o) && dist(p, o) >= clear);
                if ok {
                    cands.push(p);
                }
            }
        }
        if cands.is_empty() {
            continue;
        }
        let k = ((reg.area / v.pin_area) as usize)
            .max(2)
            .min(v.pin_max.max(1));
        let cols = ((k as f32 * size.x / size.y.max(1e-3)).sqrt().round() as usize).clamp(1, k);
        let rows = k.div_ceil(cols);
        let mut chosen: Vec<Vec2> = Vec::new();
        for t in 0..k {
            let (c, rw) = (t % cols, t / cols);
            let target = reg.lo
                + size
                    * Vec2::new(
                        (c as f32 + 0.5) / cols as f32,
                        (rw as f32 + 0.5) / rows as f32,
                    );
            let best = cands
                .iter()
                .filter(|p| chosen.iter().all(|q| q.distance(**p) >= spacing))
                .min_by(|a, b| a.distance(target).total_cmp(&b.distance(target)));
            if let Some(p) = best {
                chosen.push(*p);
            }
        }
        out.extend(
            chosen
                .into_iter()
                .map(|p| Vec2::new(round(p.x), round(p.y))),
        );
    }
    out
}

/// `x` rounded to 0.01 mm, for short numbers in the OpenSCAD text.
pub(super) fn round(x: f32) -> f32 {
    (x * 100.0).round() / 100.0
}

/// The material on the line x = `x` in a section: (number of intervals,
/// total length).
pub(super) fn column(loops: &[Vec<Vec2>], x: f32) -> (usize, f32) {
    let mut zs = Vec::new();
    for lp in loops {
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            if (a.x <= x) != (b.x <= x) {
                zs.push(a.y + (x - a.x) * (b.y - a.y) / (b.x - a.x));
            }
        }
    }
    zs.sort_by(f32::total_cmp);
    let total = zs.as_chunks::<2>().0.iter().map(|[a, b]| b - a).sum();
    (zs.len() / 2, total)
}

/// The tab centers for the cut at `at`, as `tabs_2d()` of book-cover: in
/// each run of positions with full material, `floor(span / pitch)` tabs
/// (at least 1) at equal distances. "Full material" means: across the tab
/// width plus the clearance and `WALL`, and from the tab root to `WALL`
/// behind the socket, each line through the thin side crosses one solid
/// interval, and no line has less than 80 percent of the material of the
/// others. Thus a tab does not go through a hole or a cavity.
pub(super) fn tab_places(fr: &Frame, at: f32, v: &JointValues) -> Vec<f32> {
    let g = v.clearance / 2.0;
    let hw = v.tab_tip / 2.0 + g + WALL;
    let secs: Vec<Vec<Vec<Vec2>>> = [
        -(TAB_ROOT + g),
        0.0,
        v.tab_depth / 2.0,
        v.tab_depth + g + WALL,
    ]
    .iter()
    .map(|d| fr.section(at + d))
    .collect();
    let pts = secs[1].iter().flatten();
    let x0 = pts.clone().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let x1 = pts.map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
    if x1 - x0 < 2.0 * hw {
        return Vec::new();
    }
    let n = ((x1 - x0) / STEP) as usize;
    let xs: Vec<f32> = (0..n).map(|i| x0 + (i as f32 + 0.5) * STEP).collect();
    // For each sample: the columns of all sections.
    let cols: Vec<Vec<(usize, f32)>> = xs
        .iter()
        .map(|&x| secs.iter().map(|s| column(s, x)).collect())
        .collect();
    let h = (hw / STEP).ceil() as usize;
    let valid = |i: usize| -> bool {
        if i < h || i + h >= n {
            return false;
        }
        let window = cols[i - h..=i + h].iter().flatten();
        let max = window.clone().map(|c| c.1).fold(0.0f32, f32::max);
        window
            .clone()
            .all(|c| c.0 == 1 && c.1 >= 0.8 * max && c.1 > 0.0)
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        if !valid(i) {
            i += 1;
            continue;
        }
        let start = i;
        while i + 1 < n && valid(i + 1) {
            i += 1;
        }
        let (c0, c1) = (xs[start], xs[i]);
        let span = c1 - c0 + 2.0 * hw;
        let count = ((span / v.tab_pitch.max(1.0)) as usize)
            .min((span / (2.0 * hw)) as usize)
            .max(1);
        let pitch = span / count as f32;
        out.extend((0..count).map(|t| round(c0 - hw + (t as f32 + 0.5) * pitch)));
        i += 1;
    }
    out
}

// --- OpenSCAD text ---------------------------------------------------------

/// The OpenSCAD module `tab(gap)`: the 2D dovetail tab of book-cover, with
/// round wide corners, grown by `gap`.
pub(super) fn tab_module(v: &JointValues) -> String {
    let (a, t, d) = (v.tab_root / 2.0, v.tab_tip / 2.0, v.tab_depth);
    let pts = vec![
        Vec2::new(-a, -TAB_ROOT),
        Vec2::new(a, -TAB_ROOT),
        Vec2::new(a, 0.0),
        Vec2::new(t, d),
        Vec2::new(-t, d),
        Vec2::new(-a, 0.0),
    ];
    let r = scad::num(TAB_ROUND);
    format!(
        "module tab(gap) offset(delta = gap) offset(r = {r}) offset(delta = -{r}) {}\n",
        scad::polygon(&[pts])
    )
}

/// The OpenSCAD statement for the side of a cut that keeps a piece: the
/// lower side (local y < 0) with the tabs, or the upper side without the
/// sockets. `big` is larger than the part in all directions.
pub(super) fn side(split: &Split, frame: Mat4, places: &Places, big: f32, lower: bool) -> String {
    let g = if split.joint == Joint::Dovetail {
        split.values.clearance / 2.0
    } else {
        0.0
    };
    let b = scad::num(big);
    let b2 = scad::num(2.0 * big);
    let mut half = if lower {
        format!("translate([-{b}, -{b}]) square([{b2}, {b}]);")
    } else {
        format!("translate([-{b}, 0]) square([{b2}, {b}]);")
    };
    if g > 0.0 {
        let y = if lower { -g } else { g };
        half = format!("translate([0, {}]) {half}", scad::num(y));
    }
    let mut tabs = String::new();
    for x in &places.tabs {
        let gap = if lower { -g } else { g };
        let _ = write!(
            tabs,
            " translate([{}, 0]) tab({});",
            scad::num(*x),
            scad::num(gap)
        );
    }
    let shape = match (tabs.is_empty(), lower) {
        (true, _) => half,
        (false, true) => format!("union() {{ {half}{tabs} }}"),
        (false, false) => format!("difference() {{ {half}{tabs} }}"),
    };
    format!(
        "{} linear_extrude(height = {b2}, center = true) {shape}",
        scad::multmatrix(frame)
    )
}

/// The `.scad` text for piece `i` (0 is the lowest). `import` imports the
/// part. The cuts of `split` are in order.
pub(super) fn piece_scad(
    import: &str,
    i: usize,
    split: &Split,
    frames: &[Mat4],
    places: &[Places],
    big: f32,
) -> String {
    let mut s = String::from(HEADER);
    if split.joint == Joint::Dovetail {
        s.push_str(&tab_module(&split.values));
    }
    let mut keep = vec![import.to_string()];
    if i > 0 {
        keep.push(side(split, frames[i - 1], &places[i - 1], big, false));
    }
    if i < split.cuts.len() {
        keep.push(side(split, frames[i], &places[i], big, true));
    }
    let mut body = String::from("intersection() {\n");
    for k in keep {
        let _ = writeln!(body, "    {k}");
    }
    body.push('}');
    let v = &split.values;
    let mut holes = String::new();
    for k in [i.wrapping_sub(1), i] {
        let Some(p) = places.get(k) else {
            continue;
        };
        for c in &p.pins {
            let _ = writeln!(
                holes,
                "    {} translate([{}, 0, {}]) rotate([-90, 0, 0]) cylinder(d = {}, h = {}, center = true);",
                scad::multmatrix(frames[k]),
                scad::num(c.x),
                scad::num(c.y),
                scad::num(v.hole_d()),
                scad::num(2.0 * v.hole_depth()),
            );
        }
    }
    if holes.is_empty() {
        let _ = writeln!(s, "{body}");
    } else {
        let _ = writeln!(s, "difference() {{\n{body}\n{holes}}}");
    }
    s
}

/// The `.scad` text for one printed pin: a cylinder that stands on z = 0,
/// with a small chamfer at the two ends.
pub(super) fn pin_scad(v: &JointValues) -> String {
    let r = v.pin_d / 2.0;
    let l = v.pin_len();
    let c = PIN_CHAMFER.min(r * 0.5).min(l * 0.25);
    let pts = [
        Vec2::new(0.0, 0.0),
        Vec2::new(r - c, 0.0),
        Vec2::new(r, c),
        Vec2::new(r, l - c),
        Vec2::new(r - c, l),
        Vec2::new(0.0, l),
    ];
    format!(
        "{HEADER}rotate_extrude() {}\n",
        scad::polygon(&[pts.to_vec()])
    )
}
