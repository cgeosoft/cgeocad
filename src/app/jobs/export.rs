//! Interactive file export actions, labels, tooltips, and file dialogs.

use crate::app::*;

/// The exports of the Model menu and of the export menu of the bars: the
/// format, and true for the model as built (no plate).
pub(crate) const EXPORTS: [(Format, bool); 4] = [
    (Format::ThreeMf, false),
    (Format::Stl, false),
    (Format::Stl, true),
    (Format::Step, true),
];

/// The label of an export: the format and what the file has.
pub(crate) fn export_label(fmt: Format, built: bool) -> &'static str {
    match (fmt, built) {
        (Format::ThreeMf, _) => "3MF: the plate",
        (Format::Stl, false) => "STL: the plate",
        (Format::Stl, true) => "STL: the model as built",
        (Format::Step, _) => "STEP: the model as built",
    }
}

/// What an exported file has, for the message after the export.
pub(crate) fn export_content(built: bool) -> &'static str {
    if built {
        "the model as built"
    } else {
        "the plate of the Optimize tab"
    }
}

/// The tooltip of an export entry.
pub(crate) fn export_tip(fmt: Format, built: bool) -> String {
    let what = if built {
        "The model as OpenSCAD made it: no plate and no print fixes."
    } else {
        "The plate of the Optimize tab: the print parts in print position, with the print \
         fixes that are on."
    };
    format!("{what}\nFormat: {}", fmt.label())
}

impl App {
    pub(crate) fn stem(&self) -> String {
        self.file
            .as_ref()
            .and_then(|f| f.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "model".into())
    }

    /// Start folder of the export and photo dialogs: the folder of the last
    /// export, else the folder of the model.
    pub(crate) fn export_dir(&self) -> Option<PathBuf> {
        recent::export_dir().or_else(|| self.file.as_ref()?.parent().map(PathBuf::from))
    }

    /// The parameter values for the 3MF and STEP headers.
    pub(crate) fn export_meta(&self) -> Meta {
        Meta {
            title: self.stem(),
            params: self
                .params
                .iter()
                .map(|p| (p.name.clone(), p.value.to_scad()))
                .collect(),
        }
    }

    /// Exports to a file of the format `fmt`. With `built`, the file has
    /// the model as OpenSCAD made it: no plate, no print fixes. Without
    /// it, the file has the plate of the Optimize tab. A 3MF file always
    /// has the plate. With one print part selected in the Plate card, STEP
    /// writes only that part. When the plate is not ready, the export
    /// thread prepares it first. The message after the export tells what
    /// the file has.
    pub(crate) fn export_as(&mut self, fmt: Format, built: bool) {
        let Some(mesh) = self.mesh.clone() else {
            return;
        };
        let built = built && fmt != Format::ThreeMf;
        let only = self.opt.state.only.clone();
        let source = if !built || (fmt == Format::Step && only.is_some()) {
            match self.plate_source() {
                Ok(s) => Some(s),
                Err(e) => {
                    self.toast = Some((format!("Cannot export: {e}"), Instant::now()));
                    return;
                }
            }
        } else {
            None
        };
        let name = export::suggested_name(&self.stem(), self.active_set.as_deref(), fmt);
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(name)
            .add_filter(fmt.label(), &[fmt.ext()]);
        if let Some(dir) = self.export_dir() {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        recent::set_export_dir(&path);
        self.export_what = Some(export_content(built));
        let meta = self.export_meta();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = match (fmt, source) {
                // The model as built: STEP, or STL without the plate.
                (Format::Step | Format::Stl, None) => export::write(&path, &mesh, &meta)
                    .map(|_| (vec![path], None))
                    .map_err(|e| e.to_string()),
                (Format::Step, Some(src)) => src.outcome().and_then(|o| {
                    let m = optimize_tab::only_mesh(&o, only.as_deref().unwrap_or_default())?;
                    export::write(&path, &m, &meta)
                        .map(|_| (vec![path], None))
                        .map_err(|e| e.to_string())
                }),
                (_, Some(src)) => src.outcome().and_then(|o| {
                    optimize_tab::write_plate(&path, &o, &meta, |_| Ok(()))?;
                    Ok((vec![path], o.too_large_note()))
                }),
                (_, None) => Err("no plate".to_string()),
            };
            let _ = tx.send(r);
        });
        self.export_rx = Some(rx);
    }

    /// Renders each part, then writes a multicolor 3MF for `slicer`.
    pub(crate) fn export_parts(&mut self, slicer: Slicer) {
        let Some(file) = self.file.clone() else {
            return;
        };
        if self.stepped {
            self.fail(steps::ONE_MESH);
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(export::suggested_name(
                &self.stem(),
                self.active_set.as_deref(),
                Format::ThreeMf,
            ))
            .add_filter(slicer.label(), &["3mf"]);
        if let Some(dir) = self.export_dir() {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        recent::set_export_dir(&path);
        let meta = self.export_meta();
        let (cfg, params) = (self.cfg.clone(), self.params.clone());
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let cancel = Arc::new(AtomicBool::new(false));
            let _ = tx.send(
                crate::parts::render(&cfg, &file, &params, &cancel)
                    .and_then(|parts| export::write_parts(&path, &parts, &meta, slicer))
                    .map(|_| (vec![path], None))
                    .map_err(|e| e.to_string()),
            );
        });
        self.export_rx = Some(rx);
    }

    pub(crate) fn pick_file(&mut self) {
        let mut d = rfd::FileDialog::new()
            .add_filter("OpenSCAD model or CgeoCAD project", &["scad", "cgeocad"])
            .add_filter("OpenSCAD", &["scad"])
            .add_filter("CgeoCAD project", &["cgeocad"]);
        if let Some(dir) = self.file.as_ref().and_then(|f| f.parent()) {
            d = d.set_directory(dir);
        }
        if let Some(p) = d.pick_file() {
            self.open(p);
        }
    }

    /// True when the model of a `scad` object is built and no job runs.
    /// A `mesh` or `box` object has no export in the window.
    pub(crate) fn can_export(&self) -> bool {
        self.file.is_some()
            && self.mesh.is_some()
            && self.job.is_none()
            && self.union_job.is_none()
            && self.export_rx.is_none()
    }
}
