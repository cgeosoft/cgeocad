//! The modules of the SCAD libraries on the library path, from their doc
//! blocks (PLAN.md, section 13, MCP `list_library`).

use cocad_model_tree::{ModuleDoc, library_docs};
use cocad_openscad::library::{CORE_SCAD, CORE_USE, extra_dirs};
use serde_json::{Value as Json, json};
use std::path::Path;

/// One library file and its modules.
pub struct Library {
    /// The `use` line of the file, for example `use <cocad/core.scad>`.
    pub use_line: String,
    pub modules: Vec<ModuleDoc>,
}

/// The `.scad` files of a library folder, in name order, two levels deep.
fn scad_files(dir: &Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = list.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() && depth > 0 {
            scad_files(&p, depth - 1, out);
        } else if p.extension().is_some_and(|x| x == "scad") {
            out.push(p);
        }
    }
}

/// The core library and the libraries of the extra library folders (for
/// example the plugins).
pub fn list_library() -> Vec<Library> {
    let mut out = vec![Library {
        use_line: CORE_USE.to_string(),
        modules: library_docs(CORE_SCAD),
    }];
    for dir in extra_dirs() {
        let mut files = Vec::new();
        scad_files(&dir, 2, &mut files);
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            let rel = f.strip_prefix(&dir).unwrap_or(&f);
            let rel = rel.to_string_lossy().replace('\\', "/");
            let modules: Vec<ModuleDoc> = library_docs(&text)
                .into_iter()
                .filter(|m| m.name.starts_with("cocad_"))
                .collect();
            if !modules.is_empty() {
                out.push(Library {
                    use_line: format!("use <{rel}>"),
                    modules,
                });
            }
        }
    }
    out
}

/// The JSON of `list_library`: `{ "libraries": [ { "use", "modules": [ {
/// "name", "kind", "signature", "doc", "values": [ { "name", "text" } ],
/// "example" } ] } ] }`.
pub fn library_json(libs: &[Library]) -> Json {
    json!({
        "libraries": libs.iter().map(|l| json!({
            "use": l.use_line,
            "modules": l.modules.iter().map(|m| json!({
                "name": m.name,
                "kind": m.kind,
                "signature": m.signature,
                "doc": m.doc,
                "values": m.values.iter().map(|(n, t)| json!({ "name": n, "text": t })).collect::<Vec<_>>(),
                "example": m.example,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "note": "A model needs the use line of a library to call its modules: use is not passed on to other files.",
    })
}
