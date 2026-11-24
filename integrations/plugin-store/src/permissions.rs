//! The permissions of a plugin in plain words, for the install window (PLAN.md section 14: "The install window
//! shows the permissions in plain words").

use cocad_plugin_api::{Manifest, Runtime};

/// The lines that the install window shows for a manifest, in English. The first line tells what the plugin is.
pub fn permission_lines(m: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    out.push(match m.runtime {
        Runtime::None => "It has only OpenSCAD modules, data and templates. It has no program code.".to_string(),
        Runtime::Wasm => {
            "Its code runs in a sandbox. It cannot read or write your files, and it has no network access of its own."
                .to_string()
        }
        Runtime::Builtin => "It is a part of CoCAD.".to_string(),
        Runtime::Process => "It runs as a separate program on your computer.".to_string(),
    });
    if m.scad.is_some() {
        out.push("Its OpenSCAD modules can read only the files of the plugin and the CoCAD core library.".into());
    }
    if m.permissions.engine {
        out.push("It can ask CoCAD to run OpenSCAD.".into());
    }
    if !m.permissions.net.is_empty() {
        out.push(format!(
            "It can ask CoCAD to download data from: {}.",
            m.permissions.net.join(", ")
        ));
    }
    if m.permissions.clipboard {
        out.push("It can use the clipboard.".into());
    }
    if m.permissions.process {
        out.push("It can start a helper program.".into());
    }
    out
}
