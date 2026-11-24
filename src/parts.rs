//! Multicolor models. The model definition lists the parts with
//! `multicolor: true`, and gives each part its color:
//!
//! ```yaml
//! multicolor: true
//! parts:
//!   - id: plate
//!     color: white
//!   - id: star
//!     color: red
//! ```
//!
//! Each part renders on its own with `-D part="plate"` (see `part_param.rs`
//! for the part parameter). The order of the list sets the filament number.
//! A part without a color in the definition can set it with
//! `echo(cocad_color = "red")`: CoCAD reads it from the OpenSCAD log. Models
//! before CoCAD 0.8 list the parts in a `cocad_part` dropdown.

pub use cocad_export::parts::{Part, face_colors};
pub use cocad_params::multicolor::*;

use crate::openscad::{self, Config};
use crate::params::{self, Param, Value};
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Renders all parts at the same time. The value of the part parameter has
/// no effect. Each part has its name from the definition, else its value.
pub fn render(
    cfg: &Config,
    file: &Path,
    params: &[Param],
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Part>> {
    let Some((param, l)) = list(params) else {
        bail!("the model has no multicolor part list");
    };
    let param = param.name.as_str();
    let prefix = format!("{param}=");
    let mut defines = params::defines(params);
    defines.retain(|d| !d.starts_with(&prefix));
    let defines = &defines;
    std::thread::scope(|scope| {
        let jobs: Vec<_> = (l.choices.iter())
            .enumerate()
            .map(|(i, c)| {
                scope.spawn(move || {
                    let mut defs = defines.clone();
                    defs.push(format!("{param}={}", Value::Str(c.value.clone()).to_scad()));
                    let out = openscad::render(cfg, file, &defs, cancel)
                        .with_context(|| format!("part '{}'", c.label))?;
                    Ok(Part {
                        name: c.label.clone(),
                        color: color(c.color, &out.log, i),
                        mesh: out.mesh,
                    })
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| job.join().expect("a render thread stopped"))
            .collect()
    })
}
