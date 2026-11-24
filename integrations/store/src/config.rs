//! The settings file `<config>/config` and the settings folder.

use anyhow::Result;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The settings of the app, saved in `<config>/config`: how to run
/// OpenSCAD, the theme and the choices of the window. The print area is
/// not here: the app keeps it with its own keys in the same file.
/// `$OPENSCAD` and `$OPENSCAD_ARGS` override the saved values (see
/// `cocad_openscad`).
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
    /// The cards of the right panel that the user closed, by title. One
    /// choice for all models.
    pub closed_cards: BTreeSet<String>,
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
            closed_cards: BTreeSet::new(),
        }
    }
}

/// Per-user settings folder: `%APPDATA%\cocad` on Windows,
/// `~/Library/Application Support/cocad` on macOS, else
/// `$XDG_CONFIG_HOME/cocad` or `~/.config/cocad`.
pub fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?
    };
    Some(base.join("cocad"))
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
             autosave_sets = {}\nclosed_cards = {}\n",
            self.binary,
            self.args,
            self.theme,
            self.mcp,
            self.update_check,
            self.autosave_sets,
            closed.join(","),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_text_round_trip() {
        let mut c = Config {
            binary: "/opt/openscad".into(),
            args: "--enable=lazy-union".into(),
            theme: "dark".into(),
            mcp: false,
            autosave_sets: true,
            ..Config::default()
        };
        c.closed_cards = ["Mesh", "Print settings"].map(String::from).into();
        let text = c.text();
        assert!(
            text.contains("closed_cards = Mesh,Print settings\n"),
            "{text}"
        );
        assert_eq!(Config::parse(&text), c);
        assert_eq!(Config::parse(&Config::default().text()), Config::default());
    }

    #[test]
    fn config_reads_old_and_unknown_keys() {
        let c = Config::parse(
            "theme = light\nclosed_cards = , Build ,\nmanifold = false\nother = 1\nno equals sign\n",
        );
        assert_eq!(c.theme, "light");
        assert_eq!(c.closed_cards, BTreeSet::from(["Build".to_string()]));
        assert!(!Config::default().text().contains("manifold"));
    }
}
