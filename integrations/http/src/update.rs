//! The release list of GitHub: the fetch, the versions and the releases
//! to show. The app checks for a newer release with it.

use serde_json::Value;
use std::fmt;
use std::time::Duration;

/// The releases of CgeoCAD on GitHub.
pub const RELEASES_URL: &str =
    "https://api.github.com/repos/cgeosoft/cgeocad/releases?per_page=100";
const TIMEOUT: Duration = Duration::from_secs(10);

/// A release number. The order of the fields gives the order of the versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// Reads `1.2.3` or `v1.2.3`. A suffix such as `-rc1` gives `None`.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut number = || parts.next()?.parse().ok();
        let version = Version(number()?, number()?, number()?);
        parts.next().is_none().then_some(version)
    }

    /// Reads a package version: the three numbers before a suffix such as
    /// `-dev.1`. A development build `0.9.0-dev.1` gives `0.9.0`.
    pub fn of_build(text: &str) -> Option<Version> {
        Version::parse(text.split(['-', '+']).next()?)
    }

    fn same_minor(self, other: Version) -> bool {
        (self.0, self.1) == (other.0, other.1)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// One published version and the bullets of its release notes.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub changes: Vec<String>,
}

/// The bullets of a release note, without the authors and links that GitHub adds.
fn changes(notes: &str) -> Vec<String> {
    let mut list = Vec::new();
    let mut contributors = false;
    for line in notes.lines().map(str::trim) {
        if line.starts_with('#') {
            contributors = line.contains("New Contributors");
        }
        let bullet = line.strip_prefix("* ").or(line.strip_prefix("- "));
        if let Some(text) = bullet.filter(|_| !contributors) {
            let text = text.rsplit_once(" by @").map_or(text, |(text, _)| text);
            list.push(text.trim().to_string());
        }
    }
    list
}

/// The published versions in a GitHub answer, newest first.
pub fn parse_releases(json: &str) -> Vec<Release> {
    let value: Value = serde_json::from_str(json).unwrap_or_default();
    let mut list: Vec<Release> = value
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| {
            Some(Release {
                version: Version::parse(r["tag_name"].as_str()?)?,
                changes: changes(r["body"].as_str().unwrap_or_default()),
            })
        })
        .collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.version));
    list
}

/// The releases to show, newest first. Empty when `installed` is the latest.
/// For a latest version of 0.4.5 this is 0.4.0 to 0.4.5, plus all versions
/// between `installed` and 0.4.0.
pub fn to_show(mut list: Vec<Release>, installed: Version) -> Vec<Release> {
    let Some(latest) = list.first().map(|r| r.version) else {
        return list;
    };
    if latest <= installed {
        return Vec::new();
    }
    list.retain(|r| r.version > installed || r.version.same_minor(latest));
    list
}

/// The answer of GitHub at `url`. `user_agent` names the app and its
/// version.
pub fn fetch(url: &str, user_agent: &str) -> Result<String, ureq::Error> {
    let agent = crate::net::agent(TIMEOUT);
    agent
        .get(url)
        .header("User-Agent", user_agent)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_to_string()
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/integrations/http/src/update.rs"]
mod tests;
