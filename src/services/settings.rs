//! The settings of the app: the settings of `cgeocad_store::Config` and the
//! default print area. Both are in the one file `<config>/config`. The
//! print area has the keys `bed_w`, `bed_d`, `bed_h` and `bed_preset`, after
//! the other keys.

use crate::openscad::Config;
use crate::optimize::Area;
use anyhow::Result;
use std::ops::{Deref, DerefMut};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppSettings {
    /// How to run OpenSCAD, the theme and the choices of the window.
    pub config: Config,
    /// The default print area (Settings > Plugins > Printer), for a model that has
    /// no print area of its own yet.
    pub bed: Area,
    /// The printer preset that the user selected for `bed`, so that the
    /// dropdown shows it when two presets have the same area. Empty: none.
    pub bed_preset: String,
}

/// The fields of `config` are fields of the settings.
impl Deref for AppSettings {
    type Target = Config;
    fn deref(&self) -> &Config {
        &self.config
    }
}

impl DerefMut for AppSettings {
    fn deref_mut(&mut self) -> &mut Config {
        &mut self.config
    }
}

impl AppSettings {
    pub fn load() -> AppSettings {
        AppSettings::parse(&cgeocad_store::config::config_text())
    }

    /// The settings in the text of a config file. A print area value out of
    /// the limits keeps the default.
    pub fn parse(text: &str) -> AppSettings {
        let mut s = AppSettings {
            config: Config::parse(text),
            ..AppSettings::default()
        };
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim().to_string();
                match k.trim() {
                    "bed_preset" => s.bed_preset = v,
                    "bed_w" | "bed_d" | "bed_h" => {
                        let ok =
                            |x: &f32| (crate::printer::MIN_MM..=crate::printer::MAX_MM).contains(x);
                        if let Some(mm) = v.parse::<f32>().ok().filter(ok) {
                            match k.trim() {
                                "bed_w" => s.bed.w = mm,
                                "bed_d" => s.bed.d = mm,
                                _ => s.bed.h = mm,
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        s
    }

    pub fn save(&self) -> Result<()> {
        cgeocad_store::config::write_config(&self.text())
    }

    /// The text of the config file.
    pub fn text(&self) -> String {
        format!(
            "{}bed_w = {}\nbed_d = {}\nbed_h = {}\nbed_preset = {}\n",
            self.config.text(),
            self.bed.w,
            self.bed.d,
            self.bed.h,
            self.bed_preset.trim()
        )
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/settings.rs"]
mod tests;
