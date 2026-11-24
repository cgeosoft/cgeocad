//! The settings of the app: the settings of `cocad_store::Config` and the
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
    /// The default print area (Settings > Printer), for a model that has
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
        AppSettings::parse(&cocad_store::config::config_text())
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
        cocad_store::config::write_config(&self.text())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_text_round_trip() {
        let s = AppSettings {
            config: Config {
                binary: "/opt/openscad".into(),
                theme: "dark".into(),
                closed_cards: ["Mesh", "Print settings"].map(String::from).into(),
                ..Config::default()
            },
            bed: Area {
                w: 250.0,
                d: 210.0,
                h: 220.5,
            },
            bed_preset: "Creality Ender-3 V3".into(),
        };
        let text = s.text();
        assert!(
            text.ends_with(
                "closed_cards = Mesh,Print settings\nbed_w = 250\nbed_d = 210\nbed_h = 220.5\n\
                 bed_preset = Creality Ender-3 V3\n"
            ),
            "{text}"
        );
        assert_eq!(AppSettings::parse(&text), s);
        assert_eq!(
            AppSettings::parse(&AppSettings::default().text()),
            AppSettings::default()
        );
    }

    #[test]
    fn print_area_out_of_the_limits_keeps_the_default() {
        let s = AppSettings::parse("bed_w = 300\nbed_d = -5\nbed_h = x\n");
        let default = Area::default();
        assert_eq!((s.bed.w, s.bed.d, s.bed.h), (300.0, default.d, default.h));
    }

    #[test]
    fn config_save_cannot_write_consent() {
        let text = AppSettings::default().text();
        for key in ["analytics", "error_reports", "privacy_asked"] {
            assert!(!text.contains(key), "{key}");
        }
    }
}
