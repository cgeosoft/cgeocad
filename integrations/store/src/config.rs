//! The settings file `<config>/config` and the settings folder.

use anyhow::Result;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The settings of the app, saved in `<config>/config`: how to run
/// OpenSCAD, the theme and the choices of the window. The print area is
/// not here: the app keeps it with its own keys in the same file.
/// `$OPENSCAD` and `$OPENSCAD_ARGS` override the saved values (see
/// `cgeocad_openscad`).
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Binary path or name. Empty means `openscad` on the PATH.
    pub binary: String,
    /// Extra arguments, split at whitespace.
    pub args: String,
    /// UI theme: "system", "dark" or "light".
    pub theme: String,
    /// Let MCP clients on this computer control the window.
    pub mcp: bool,
    /// Ask GitHub for new versions.
    pub update_check: bool,
    /// Save the values to the active parameter set when they change.
    pub autosave_sets: bool,
    /// How a model with marks builds: `marked` (default) builds each marked
    /// part one time from the model tree, `off` builds all models as
    /// version 0.8 does. Other values read as `marked`.
    pub copies: Copies,
    /// The cards of the right panel that the user closed, by title. One
    /// choice for all models.
    pub closed_cards: BTreeSet<String>,
    /// Show the name of each tab below its icon in the tab strips, when
    /// the window has the room.
    pub tab_names: bool,
    /// The command of the text editor for Model > Edit source. The file
    /// is its last word. Empty: the text editor of the system.
    pub editor: String,
    /// Ask at the close of a project with changes that are not in its
    /// file: save, keep for later or discard. Off: the changes stay in the
    /// working copy without a question.
    pub close_ask: bool,
}

/// The values of the config key `copies`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Copies {
    /// All models build as in version 0.8.
    Off,
    /// A model with marks builds from its tree: each marked part one time.
    #[default]
    Marked,
}

impl Copies {
    /// Reads a value of the key. Unknown values give the default.
    pub fn parse(v: &str) -> Copies {
        match v.trim() {
            "off" => Copies::Off,
            _ => Copies::Marked,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Copies::Off => "off",
            Copies::Marked => "marked",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            binary: String::new(),
            args: String::new(),
            theme: "system".into(),
            mcp: true,
            update_check: true,
            autosave_sets: false,
            copies: Copies::Marked,
            closed_cards: BTreeSet::new(),
            tab_names: true,
            close_ask: true,
            editor: String::new(),
        }
    }
}

/// Per-user settings folder: `%APPDATA%\cgeocad` on Windows,
/// `~/Library/Application Support/cgeocad` on macOS, else
/// `$XDG_CONFIG_HOME/cgeocad` or `~/.config/cgeocad`.
pub fn config_dir() -> Option<PathBuf> {
    Some(config_base()?.join("cgeocad"))
}

/// The settings folder of CoCAD 0.8 (old name), next to `config_dir`. The
/// first start copies its files (`rename.rs`). CgeoCAD never changes it.
pub fn old_config_dir() -> Option<PathBuf> {
    Some(config_base()?.join(crate::rename::OLD_NAME))
}

fn config_base() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?
    };
    Some(base)
}

/// Per-user cache folder: `%LOCALAPPDATA%` on Windows, `~/Library/Caches`
/// on macOS, else `$XDG_CACHE_HOME` or `~/.cache`. CgeoCAD puts its files in
/// the subfolder `cgeocad`. A file in it can go away at any time.
pub fn cache_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches")
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?
    };
    Some(base.join("cgeocad"))
}

fn config_path() -> Option<PathBuf> {
    Some(config_dir()?.join("config"))
}

/// The text of the settings file. Empty when there is no file.
pub fn config_text() -> String {
    config_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
}

/// Writes `text` to the settings file.
pub fn write_config(text: &str) -> Result<()> {
    let path = config_path().ok_or_else(|| anyhow::anyhow!("no config folder"))?;
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(&path, text)?;
    Ok(())
}

impl Config {
    pub fn load() -> Config {
        Config::parse(&config_text())
    }

    /// The settings in the text of a config file. Unknown keys and keys of
    /// older versions do nothing, for example `manifold` (before 0.7).
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim().to_string();
                match k.trim() {
                    "openscad" => c.binary = v,
                    "openscad_args" => c.args = v,
                    "theme" => c.theme = v,
                    "mcp" => c.mcp = v != "false",
                    "update_check" => c.update_check = v != "false",
                    "autosave_sets" => c.autosave_sets = v == "true",
                    "tab_names" => c.tab_names = v != "false",
                    "close_ask" => c.close_ask = v != "false",
                    "editor" => c.editor = v,
                    "copies" => c.copies = Copies::parse(&v),
                    "closed_cards" => {
                        c.closed_cards = (v.split(','))
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                    }
                    _ => {}
                }
            }
        }
        c
    }

    /// The lines of these settings in the settings file. The app adds the
    /// lines of the print area. Consent is not here: see
    /// `telemetry::set_consent`. A save drops the consent keys of older
    /// versions.
    pub fn text(&self) -> String {
        let closed: Vec<&str> = self.closed_cards.iter().map(String::as_str).collect();
        format!(
            "openscad = {}\nopenscad_args = {}\ntheme = {}\nmcp = {}\nupdate_check = {}\n\
             autosave_sets = {}\ncopies = {}\ntab_names = {}\neditor = {}\nclose_ask = {}\n\
             closed_cards = {}\n",
            self.binary,
            self.args,
            self.theme,
            self.mcp,
            self.update_check,
            self.autosave_sets,
            self.copies.as_str(),
            self.tab_names,
            self.editor.trim(),
            self.close_ask,
            closed.join(","),
        )
    }
}
