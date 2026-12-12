use super::*;

/// The parts that the CSG tree shows.
#[derive(Default)]
pub struct Split {
    /// The pieces of the module split: two or more, or none when the tree
    /// does not divide.
    pub parts: Vec<Part>,
    /// The `%` subtrees, each built on its own: "Reference 1",
    /// "Reference 2" and so on in tree order. They are not printed.
    pub references: Vec<Part>,
    /// How `parts` become the parts of the assembly.
    pub kind: Kind,
    /// The color of each part of `parts` from the model definition, for a
    /// part list (`Kind::Labeled`). Empty, or `None` for a part: no color.
    pub colors: Vec<Option<[u8; 3]>>,
    /// Exact builds that hold the same shapes as `parts`, for the test
    /// that finds the "Other" parts. Empty: `parts` are exact.
    pub cover: Vec<Part>,
    /// Errors that did not stop the job, for the OpenSCAD output.
    pub notes: Vec<String>,
}

impl Split {
    pub(super) fn is_empty(&self) -> bool {
        self.parts.is_empty() && self.references.is_empty()
    }
}

/// The CSG tree of a model and what the piece files need.
pub(super) struct Exported {
    pub(super) tree: Tree,
    pub(super) dir: PathBuf,
    pub(super) uses: Vec<String>,
    pub(super) temp: TempFiles,
}

/// Writes and parses the CSG tree of `file`. `tree` is the text of the
/// tree when the caller has it already, with the same `defines`. `None`
/// when this parser cannot read it: the app can still show the shells, so
/// that is no error.
pub(super) fn exported(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Exported>> {
    let file = openscad::absolute(file)?;
    let dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
    let csg_path = temp_path("tree.csg");
    let temp = TempFiles(vec![csg_path.clone()]);
    let text = match tree {
        Some(t) => t.to_string(),
        None => {
            export_csg(cfg, &file, defines, &csg_path, cancel)?;
            std::fs::read_to_string(&csg_path).context("cannot read the CSG export")?
        }
    };
    let Ok(tree) = parse(text) else {
        return Ok(None);
    };
    let source = std::fs::read_to_string(&file).unwrap_or_default();
    let uses = font_uses(&source, &dir);
    Ok(Some(Exported {
        tree,
        dir,
        uses,
        temp,
    }))
}

/// The texts of the reference parts: one for each `%` subtree, or one for
/// all of them when there are more than `MAX_REFERENCES`.
pub(super) fn reference_texts(e: &Exported) -> Vec<String> {
    let refs = backgrounds(&e.tree);
    if refs.len() <= MAX_REFERENCES {
        return (refs.iter())
            .map(|r| reference_text(&e.tree, r, &e.dir, &e.uses))
            .collect();
    }
    let mut all = reference_text(&e.tree, &refs[0], &e.dir, &e.uses);
    for r in &refs[1..] {
        reference_body(&e.tree, r, &e.dir, &mut all);
    }
    vec![all]
}

/// The names and texts of the reference parts of a tree with marks: the
/// `%` subtrees that are not marks of the CgeoCAD library, as in
/// `reference_texts`. `file` is the model, for its folder and its fonts.
pub fn marked_references(text: &str, file: &Path) -> Vec<(String, String)> {
    let Ok(tree) = parse(text.to_string()) else {
        return Vec::new();
    };
    let Ok(file) = openscad::absolute(file) else {
        return Vec::new();
    };
    let dir = file.parent().unwrap_or(Path::new("")).to_path_buf();
    let source = std::fs::read_to_string(&file).unwrap_or_default();
    let uses = font_uses(&source, &dir);
    let refs: Vec<Piece> = (backgrounds(&tree).into_iter())
        .filter(|r| !tree.text[r.node.span.clone()].contains("\"cgeocad:"))
        .collect();
    let texts: Vec<String> = if refs.len() <= MAX_REFERENCES {
        (refs.iter())
            .map(|r| reference_text(&tree, r, &dir, &uses))
            .collect()
    } else {
        let mut all = reference_text(&tree, &refs[0], &dir, &uses);
        for r in &refs[1..] {
            reference_body(&tree, r, &dir, &mut all);
        }
        vec![all]
    };
    let n = texts.len();
    (texts.into_iter().enumerate())
        .map(|(i, t)| (reference_name(i, n), t))
        .collect()
}

/// The name of reference part `i` of `n`.
pub(super) fn reference_name(i: usize, n: usize) -> String {
    if n == 1 {
        "Reference".to_string()
    } else {
        format!("Reference {}", i + 1)
    }
}

/// Builds each part of an assembly on its own, and each `%` subtree as a
/// reference part. Returns `None` when the tree has neither: the app keeps
/// the shells of the main mesh then.
///
/// The module split gives parts when the CSG tree shows two or more module
/// instances at a level, with `MAX_PIECES` pieces or fewer at the first
/// level, and two or more of them have 3D geometry. The parts are "Part 1",
/// "Part 2", ... in tree order. `color` is the innermost `color()` of the
/// part when the tree has one, else white. It is only a hint: the part has
/// no color of its own.
///
/// A reference part that fails to build is left out. A part that fails to
/// build fails the job.
pub fn render(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Split>> {
    let Some(mut e) = exported(cfg, file, defines, tree, cancel)? else {
        return Ok(None);
    };
    let pieces = split(&e.tree, MAX_PIECES, LEVELS).unwrap_or_default();
    let mut texts = Vec::new();
    let mut colors = Vec::new();
    for p in &pieces {
        texts.push(piece_text(&e.tree, p, &e.dir, &e.uses));
        colors.push(piece_color(&e.tree, p).unwrap_or([0xff; 3]));
    }
    texts.extend(reference_texts(&e));
    let meshes = build_all(cfg, &texts, pieces.len(), &mut e.temp, cancel)?;
    let mut out = Split::default();
    let refs = texts.len() - pieces.len();
    for (i, mesh) in meshes.into_iter().enumerate() {
        let Some(mesh) = mesh else { continue };
        if i < pieces.len() {
            out.parts.push(Part {
                name: format!("Part {}", out.parts.len() + 1),
                color: colors[i],
                mesh,
            });
        } else {
            out.references.push(Part {
                name: reference_name(i - pieces.len(), refs),
                color: [0xff; 3],
                mesh,
            });
        }
    }
    if out.parts.len() < 2 {
        out.parts.clear();
    }
    Ok((!out.is_empty()).then_some(out))
}

/// Builds the `%` subtrees of `file` as reference parts, for a model whose
/// parts come from somewhere else (a multicolor part list). See `render`.
pub fn render_references(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Part>> {
    let Some(mut e) = exported(cfg, file, defines, tree, cancel)? else {
        return Ok(Vec::new());
    };
    let texts = reference_texts(&e);
    let n = texts.len();
    let meshes = build_all(cfg, &texts, 0, &mut e.temp, cancel)?;
    Ok((meshes.into_iter().enumerate())
        .filter_map(|(i, mesh)| {
            Some(Part {
                name: reference_name(i, n),
                color: [0xff; 3],
                mesh: mesh?,
            })
        })
        .collect())
}

/// Finds the parts of a built model, as the app and the command line do.
/// The methods, in this order:
///
/// 1. A multicolor part list with all parts shown: each part builds on its
///    own (`parts::render`). With one part shown, the shells stay.
/// 2. A part list with `all` shown: each value builds on its own
///    (`part_param::render`). When a build fails, the module split finds
///    the parts, and the error goes to `Split::notes`. With one value
///    shown, the pieces of its module split (see `Kind::Shown`), named
///    with its label.
/// 3. The module split (`render`).
///
/// The `%` subtrees build as reference parts with all methods. `defines`
/// are the values of the main build. `None` keeps the shells of the mesh.
pub fn find_parts(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    defines: &[String],
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Split>> {
    find_parts_in(cfg, file, params, defines, None, cancel)
}

/// `find_parts` with the text of the tree of `file`, when the caller has it
/// already (with the same `defines`, see `crate::marks`).
pub fn find_parts_in(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Split>> {
    let only_references = |kind: Kind| -> Result<Option<Split>> {
        let references = render_references(cfg, file, defines, tree, cancel)?;
        Ok((!references.is_empty()).then_some(Split {
            references,
            kind,
            ..Split::default()
        }))
    };
    if parts::needs_render(params) {
        let parts = parts::render(cfg, file, params, cancel)?;
        let references = render_references(cfg, file, defines, tree, cancel)?;
        return Ok(Some(Split {
            parts,
            references,
            kind: Kind::Colors,
            ..Split::default()
        }));
    }
    if !parts::names(params).is_empty() {
        // One part of the list is shown: its shells are the parts.
        return only_references(Kind::Modules);
    }
    if part_param::needs_render(params) {
        match part_param::render(cfg, file, params, cancel) {
            Ok(built) => {
                let references = render_references(cfg, file, defines, tree, cancel)?;
                return Ok(Some(Split {
                    parts: built.parts,
                    references,
                    kind: Kind::Labeled,
                    colors: built.colors,
                    cover: built.cover,
                    notes: Vec::new(),
                }));
            }
            Err(_) if cancel.load(Ordering::Relaxed) => bail!("cancelled"),
            Err(e) => {
                let mut split = render(cfg, file, defines, tree, cancel)?.unwrap_or_default();
                let name = part_param::selector(params).map_or("part", |(p, _)| p.name.as_str());
                split.notes.push(format!(
                    "The builds of the {name} values failed. The module split finds the parts: {e:#}"
                ));
                return Ok(Some(split));
            }
        }
    }
    if let Some(label) = part_param::shown_label(params) {
        // Parts of the value that touch are one solid of the build. The
        // pieces of the module split can divide them: see `Kind::Shown`.
        let mut notes = Vec::new();
        let pieces = match split_texts(cfg, file, defines, tree, cancel)
            .and_then(|t| build_texts(cfg, &t.unwrap_or_default(), cancel))
        {
            Ok(meshes) => meshes.into_iter().flatten().collect(),
            Err(_) if cancel.load(Ordering::Relaxed) => bail!("cancelled"),
            Err(e) => {
                notes.push(format!("The module split of the part failed: {e:#}"));
                Vec::new()
            }
        };
        let parts = (pieces.into_iter())
            .map(|mesh| Part {
                name: label.clone(),
                color: [0xff; 3],
                mesh,
            })
            .collect();
        let references = render_references(cfg, file, defines, tree, cancel)?;
        return Ok(Some(Split {
            parts,
            references,
            kind: Kind::Shown(label),
            notes,
            ..Split::default()
        }));
    }
    render(cfg, file, defines, tree, cancel)
}

/// The .csg texts of the module split of `file`, one for each piece.
/// `None` when the tree gives fewer than two pieces, or this parser cannot
/// read it.
pub(crate) fn split_texts(
    cfg: &Config,
    file: &Path,
    defines: &[String],
    tree: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<Vec<String>>> {
    let Some(e) = exported(cfg, file, defines, tree, cancel)? else {
        return Ok(None);
    };
    let pieces = split(&e.tree, MAX_PIECES, LEVELS).unwrap_or_default();
    if pieces.len() < 2 {
        return Ok(None);
    }
    Ok(Some(
        (pieces.iter())
            .map(|p| piece_text(&e.tree, p, &e.dir, &e.uses))
            .collect(),
    ))
}
