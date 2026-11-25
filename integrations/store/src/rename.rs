//! The settings of CoCAD 0.8, the name of CgeoCAD before 0.9 (old name).
//!
//! At the first start, when the settings folder of CgeoCAD does not exist and the one of CoCAD does, CgeoCAD
//! copies the files of [`FILES`] and the window state `app.ron` of the data folder. It never changes or
//! deletes the old folders, so that 0.8 still works. The folder `mcp/` is not copied: it has only the
//! files of running windows. A copy that fails starts with the default settings.
//!
//! The copy writes the file [`NOTICE_FILE`] into the new settings folder. The window shows its notice one
//! time and then deletes the file.

use std::path::{Path, PathBuf};

/// The name of the settings and data folders of CoCAD 0.8 (old name).
pub const OLD_NAME: &str = "cocad";

/// The files and folders of the settings folder that the first start copies.
pub const FILES: [&str; 11] = [
    "config",
    "consent",
    "analytics_id",
    "recent",
    "models.json",
    "last-sets",
    "sets-files",
    "export_dir",
    "tour_seen",
    "thumbs",
    "examples",
];

/// The file of the window state in the data folder of eframe.
pub const WINDOW_STATE: &str = "app.ron";

/// The file in the new settings folder that tells the window to show the notice of the copy.
pub const NOTICE_FILE: &str = "copied_from_cocad";

/// What the first start did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Copy {
    /// No copy: the new folder exists, or there is no old folder.
    None,
    /// The settings of 0.8 are copied: the number of files and folders.
    Done(usize),
    /// The copy failed. CgeoCAD starts with the default settings.
    Failed(String),
}

/// The folders of one copy: settings, and the data folders with `app.ron`.
#[derive(Clone, Debug)]
pub struct Folders {
    pub old_config: PathBuf,
    pub new_config: PathBuf,
    /// The data folder of eframe of 0.8 and of CgeoCAD. `None` when the system has none.
    pub old_data: Option<PathBuf>,
    pub new_data: Option<PathBuf>,
}

/// The copy at the first start, with the folders of this system. `old_data` and `new_data` are the data
/// folders of eframe for the old and the new app id.
pub fn first_start(old_data: Option<PathBuf>, new_data: Option<PathBuf>) -> Copy {
    match (crate::config::old_config_dir(), crate::config_dir()) {
        (Some(old_config), Some(new_config)) => copy_settings(&Folders {
            old_config,
            new_config,
            old_data,
            new_data,
        }),
        _ => Copy::None,
    }
}

/// Copies the settings of 0.8 when the new settings folder does not exist and the old one does. On
/// macOS the data folder and the settings folder are the same folder. The old folders do not change.
pub fn copy_settings(f: &Folders) -> Copy {
    if f.new_config.exists() || !f.old_config.is_dir() {
        return Copy::None;
    }
    let result = copy_files(f);
    let copy = match result {
        Ok(n) => Copy::Done(n),
        Err(e) => {
            // Start with the default settings: no file of a half copy stays.
            let _ = std::fs::remove_dir_all(&f.new_config);
            Copy::Failed(e.to_string())
        }
    };
    let text = match &copy {
        Copy::Failed(e) => format!("failed: {e}\n"),
        _ => "done\n".to_string(),
    };
    if std::fs::create_dir_all(&f.new_config).is_ok() {
        let _ = std::fs::write(f.new_config.join(NOTICE_FILE), text);
    }
    copy
}

fn copy_files(f: &Folders) -> std::io::Result<usize> {
    // The files go to a folder next to the new one first, so that a failed copy leaves no half folder.
    let tmp = f.new_config.with_extension("copy");
    let _ = std::fs::remove_dir_all(&tmp);
    let mut n = 0;
    let copied = (|| {
        std::fs::create_dir_all(&tmp)?;
        for name in FILES {
            let from = f.old_config.join(name);
            if from.is_dir() {
                copy_dir(&from, &tmp.join(name))?;
                n += 1;
            } else if from.is_file() {
                std::fs::copy(&from, tmp.join(name))?;
                n += 1;
            }
        }
        std::fs::rename(&tmp, &f.new_config)
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if let (Some(old), Some(new)) = (&f.old_data, &f.new_data) {
        let (from, to) = (old.join(WINDOW_STATE), new.join(WINDOW_STATE));
        if from.is_file() && !to.exists() {
            std::fs::create_dir_all(new)?;
            std::fs::copy(&from, &to)?;
            n += 1;
        }
    }
    Ok(n)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()))?;
        } else if path.is_file() {
            std::fs::copy(&path, to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// The notice of a copy for the window, one time: `Some(Ok(()))` after a copy, `Some(Err(text))` after a
/// failed copy. Deletes the notice file. `None` when there is no notice.
pub fn take_notice() -> Option<Result<(), String>> {
    let file = crate::config_dir()?.join(NOTICE_FILE);
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    match text.trim().strip_prefix("failed: ") {
        Some(e) => Some(Err(e.to_string())),
        None => Some(Ok(())),
    }
}
