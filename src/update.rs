//! Checks GitHub for a newer release and tells the user.
//!
//! The app does not download or install a release. The user gets a link to the
//! download section of the website. Only the window checks: the CLI and the
//! `cocad mcp` process do not. A debug build does not check, unless it has a
//! test address.

pub use cocad_http::update::{Release, Version};

use cocad_http::update::{RELEASES_URL, fetch, parse_releases, to_show};
use eframe::egui;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Only for tests against a local server.
const TEST_URL: Option<&str> = option_env!("COCAD_RELEASES_URL");
pub const DOWNLOAD_URL: &str = "https://cocad.cgeosoft.com/#downloads";
/// A window that stays open checks again after this time.
const INTERVAL: Duration = Duration::from_secs(60 * 60);

/// The version of this build. A development build such as `0.9.0-dev.1`
/// gives its three numbers, `0.9.0`.
pub fn current() -> Version {
    Version::of_build(env!("CARGO_PKG_VERSION")).expect("package version has three numbers")
}

fn dismissed_file() -> Option<PathBuf> {
    Some(crate::openscad::config_dir()?.join("update_dismissed"))
}

fn load_dismissed() -> Option<Version> {
    Version::parse(&std::fs::read_to_string(dismissed_file()?).ok()?)
}

fn save_dismissed(version: Version) {
    let Some(file) = dismissed_file() else { return };
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, format!("{version}\n"));
}

/// The state of the update check in one window.
pub struct Checker {
    url: Option<&'static str>,
    job: Option<Receiver<Option<Vec<Release>>>>,
    checked: Option<Instant>,
    /// The releases to show, newest first.
    releases: Vec<Release>,
    dismissed: Option<Version>,
}

impl Checker {
    pub fn new() -> Checker {
        Checker {
            url: TEST_URL.or((!cfg!(debug_assertions)).then_some(RELEASES_URL)),
            job: None,
            checked: None,
            releases: Vec::new(),
            dismissed: load_dismissed(),
        }
    }

    /// Starts a check when one is due and takes the result of a finished check.
    /// A failed check changes nothing. The next one comes after `INTERVAL`.
    pub fn poll(&mut self, ctx: &egui::Context, enabled: bool) {
        if let Some(job) = &self.job
            && let Ok(result) = job.try_recv()
        {
            self.job = None;
            if let Some(list) = result {
                self.releases = to_show(list, current());
                // Another window can have dismissed a version since the start.
                self.dismissed = self.dismissed.max(load_dismissed());
            }
        }
        if !enabled || self.url.is_none() {
            return;
        }
        // egui paints only on input, so an idle window must wake itself.
        if let Some(t) = self.checked {
            ctx.request_repaint_after(INTERVAL.saturating_sub(t.elapsed()));
        }
        let due = self.checked.is_none_or(|t| t.elapsed() >= INTERVAL);
        let Some(url) = self.url.filter(|_| due && self.job.is_none()) else {
            return;
        };
        self.checked = Some(Instant::now());
        let (tx, rx) = channel();
        self.job = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let list = fetch(url, concat!("cocad/", env!("CARGO_PKG_VERSION")))
                .ok()
                .map(|json| parse_releases(&json));
            let _ = tx.send(list);
            ctx.request_repaint();
        });
    }

    /// The releases that the changes window lists, newest first.
    pub fn releases(&self) -> &[Release] {
        &self.releases
    }

    /// The latest version, unless the user dismissed it or a newer one.
    pub fn offer(&self) -> Option<Version> {
        let latest = self.releases.first()?.version;
        self.dismissed.is_none_or(|d| latest > d).then_some(latest)
    }

    /// Hides the notice until a newer version comes.
    pub fn dismiss(&mut self) {
        if let Some(latest) = self.offer() {
            self.dismissed = Some(latest);
            save_dismissed(latest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str) -> Release {
        Release {
            version: Version::parse(version).unwrap(),
            changes: Vec::new(),
        }
    }

    #[test]
    fn current_version_parses() {
        let numbers = env!("CARGO_PKG_VERSION").split('-').next().unwrap();
        assert_eq!(current().to_string(), numbers);
    }

    fn checker(latest: &str, dismissed: Option<&str>) -> Checker {
        Checker {
            url: None,
            job: None,
            checked: None,
            releases: vec![release(latest)],
            dismissed: dismissed.and_then(Version::parse),
        }
    }

    #[test]
    fn a_dismissed_version_stays_hidden_until_a_newer_one() {
        assert_eq!(checker("0.4.0", None).offer(), Version::parse("0.4.0"));
        assert_eq!(checker("0.4.0", Some("0.4.0")).offer(), None);
        assert_eq!(
            checker("0.4.1", Some("0.4.0")).offer(),
            Version::parse("0.4.1")
        );
    }
}
