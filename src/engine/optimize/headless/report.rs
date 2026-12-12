use super::*;

// ------------------------------------------------------------------ output

/// The copies of each print part on the plate.
pub(super) fn placed(o: &Outcome) -> Vec<usize> {
    let mut n = vec![0; o.parts.len()];
    for i in &o.instances {
        n[i.part] += 1;
    }
    n
}

/// `n` and the word for one or more.
pub(super) fn count(n: usize, one: &str, more: &str) -> String {
    crate::engine::plural(n, one, more)
}

pub(super) fn kind_label(k: Kind, n: usize) -> String {
    let (one, more) = match k {
        Kind::Overhang => ("overhang", "overhangs"),
        Kind::LongBridge => ("long bridge", "long bridges"),
        Kind::ThinWall => ("thin wall", "thin walls"),
        Kind::Arc => ("arc in a bridge", "arcs in bridges"),
        Kind::SmallIsland => ("small bed island", "small bed islands"),
        Kind::TooLarge => ("part too large", "parts too large"),
    };
    count(n, one, more)
}

pub(super) fn size_text(m: &Mesh) -> String {
    crate::engine::size_mm(crate::optimize::bounds_or_zero(m).size())
}

/// The most skipped places that the report lists one by one.
pub(super) const MAX_SKIPPED: usize = 20;

/// A short report of the print preparation: the print parts with their
/// copies, the plate, the fixes with the number of changed places, the
/// skipped places, the check problems of each kind and the errors. Each
/// line starts with a label of 12 characters, as the slice estimate.
pub fn report(built: &Built, p: &Prepared) -> String {
    let o = &p.outcome;
    let st = &p.state;
    let mut s = String::new();
    let refs = match (built.references.len(), built.found) {
        (0, _) => String::new(),
        (1, Found::Marks) => ", 1 part not printed (buy, cut, own or reference)".to_string(),
        (n, Found::Marks) => format!(", {n} parts not printed (buy, cut, own or reference)"),
        (1, _) => ", 1 reference part (not printed)".to_string(),
        (n, _) => format!(", {n} reference parts (not printed)"),
    };
    let _ = writeln!(
        s,
        "parts       {} from {}{refs}, found in {:.2} s",
        built.parts.len(),
        built.found.label(),
        built.parts_elapsed.as_secs_f32()
    );
    for w in &built.warnings {
        let _ = writeln!(s, "warning     {w}");
    }
    let _ = writeln!(
        s,
        "state       {}",
        if p.stored {
            "the Optimize values that the app stored for the model"
        } else {
            "the defaults (the app stored no Optimize values for the model)"
        }
    );
    let on = placed(o);
    let width = (o.parts.iter())
        .map(|q| q.name.chars().count())
        .max()
        .unwrap_or(0)
        .min(32);
    let _ = writeln!(s, "print parts {}", o.parts.len());
    for (k, q) in o.parts.iter().enumerate() {
        let what = if q.copies == 0 {
            "not printed".to_string()
        } else if !q.fits {
            let why = match &q.proposal {
                Some(sp) => format!(
                    " A split in {} pieces fits: split it in the Optimize tab.",
                    sp.pieces()
                ),
                None if split::fits(&q.model, &st.area) => {
                    " It fits in another orientation: select the bed face in the Optimize tab."
                        .to_string()
                }
                None if q.piece.is_none() => " No split across one axis makes it fit.".to_string(),
                None => String::new(),
            };
            format!(
                "x{}  {}: too large for the print area.{why}",
                on[k],
                size_text(&q.mesh)
            )
        } else {
            format!("x{}  {}", on[k], size_text(&q.mesh))
        };
        let _ = writeln!(s, "  {:<width$}  {what}", q.name);
    }
    let _ = writeln!(
        s,
        "plate       {} (print area {} x {} x {} mm)",
        count(o.instances.len(), "copy", "copies"),
        st.area.w,
        st.area.d,
        st.area.h
    );
    // A part that is too large has its own line above.
    if o.overflow && o.too_large().is_empty() {
        let _ = writeln!(
            s,
            "note        The parts do not fit on one bed. The slicer can arrange them on more plates."
        );
    }
    s.push_str(&fixes_line(st, o));
    // The same text of one part is one line with a count.
    let mut skipped: Vec<(String, usize)> = Vec::new();
    for q in &o.parts {
        for t in &q.report.skipped {
            let line = format!("{}: {t}", q.name);
            match skipped.iter_mut().find(|(l, _)| *l == line) {
                Some((_, n)) => *n += 1,
                None => skipped.push((line, 1)),
            }
        }
    }
    if !skipped.is_empty() {
        let total = skipped.iter().map(|(_, n)| n).sum();
        let _ = writeln!(s, "skipped     {}", count(total, "place", "places"));
        for (t, n) in skipped.iter().take(MAX_SKIPPED) {
            match n {
                1 => {
                    let _ = writeln!(s, "  {t}");
                }
                n => {
                    let _ = writeln!(s, "  {t} ({n} places)");
                }
            }
        }
        if skipped.len() > MAX_SKIPPED {
            let rest: usize = skipped[MAX_SKIPPED..].iter().map(|(_, n)| n).sum();
            let _ = writeln!(s, "  and {} more", count(rest, "place", "places"));
        }
    }
    let mut kinds: Vec<(Kind, usize)> = Vec::new();
    for i in o.parts.iter().flat_map(|q| &q.issues) {
        match kinds.iter_mut().find(|(k, _)| *k == i.kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((i.kind, 1)),
        }
    }
    if kinds.is_empty() {
        s.push_str("check       no problems\n");
    } else {
        let list: Vec<String> = kinds.iter().map(|&(k, n)| kind_label(k, n)).collect();
        let _ = writeln!(s, "check       {}", list.join(", "));
    }
    for e in &o.errors {
        let _ = writeln!(s, "error       {}", e.lines().next().unwrap_or(""));
    }
    let _ = writeln!(s, "optimized in {:.2} s", p.elapsed.as_secs_f32());
    s
}

/// The fixes that are on, with the number of places that they changed in
/// the print parts (not counting copies).
pub(super) fn fixes_line(st: &State, o: &Outcome) -> String {
    let f = &st.fixes;
    if !f.any() {
        return "fixes       off\n".to_string();
    }
    let sum = |g: fn(&fixes::Report) -> usize| o.parts.iter().map(|q| g(&q.report)).sum::<usize>();
    let mut list = Vec::new();
    if f.chamfer {
        let n = o.parts.iter().filter(|q| q.report.chamfer).count();
        list.push(format!(
            "bed chamfer {} mm on {n} of {} parts",
            f.chamfer_mm,
            o.parts.len()
        ));
    }
    if f.teardrops {
        list.push(count(
            sum(|r| r.teardrops),
            "teardrop hole",
            "teardrop holes",
        ));
    }
    if f.bridges {
        list.push(format!(
            "{} (hole above: {})",
            count(sum(|r| r.bridges), "bridge", "bridges"),
            f.hole_above.name()
        ));
    }
    if f.brim {
        list.push(count(sum(|r| r.brims), "brim", "brims"));
    }
    if f.ears {
        list.push(count(sum(|r| r.ears), "mouse ear", "mouse ears"));
    }
    if f.hole_size {
        list.push(format!(
            "hole size +{} mm on {}",
            f.hole_add,
            count(sum(|r| r.holes), "hole", "holes")
        ));
    }
    format!("fixes       {}\n", list.join(", "))
}

/// A 3MF file of the plate: one object for each print part on the plate,
/// one build item for each copy.
pub fn plate_3mf(o: &Outcome, meta: &export::Meta) -> Result<Vec<u8>> {
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut objects: Vec<(String, &Mesh)> = Vec::new();
    let mut items = Vec::new();
    for (part, at) in o.on_plate() {
        let k = *index.entry(part).or_insert_with(|| {
            objects.push((o.parts[part].name.clone(), o.parts[part].mesh.as_ref()));
            objects.len() - 1
        });
        items.push((k, at));
    }
    export::plate_3mf_bytes(&objects, &items, meta)
}
