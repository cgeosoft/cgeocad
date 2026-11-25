//! The builds of a multicolor model: each part on its own.

use anyhow::{Context, Result, bail};
use cgeocad_export::parts::Part;
use cgeocad_params::multicolor::{color, list};
use cgeocad_params::params::{self, Param, Value};
use cgeocad_store::config::Config;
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
                    let out = crate::render(cfg, file, &defs, cancel)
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
