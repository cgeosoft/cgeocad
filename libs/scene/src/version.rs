//! Plugin versions `a.b.c` and version ranges.
//!
//! A range is one of these:
//!
//! - An exact version: `0.1.0`. Only this version agrees.
//! - A caret range: `^0.1`, `^1.2.3`, `^1`. The versions from the given
//!   version up to the next change of the first number that is not zero
//!   agree. `^0.1` is `>= 0.1.0, < 0.2.0`. `^1.2` is `>= 1.2.0, < 2.0.0`.
//!   `^0.0.3` is `>= 0.0.3, < 0.0.4`.

use std::fmt;
use std::str::FromStr;

/// A version `major.minor.patch`. The order is the order of the numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    /// The first number.
    pub major: u64,
    /// The second number.
    pub minor: u64,
    /// The third number.
    pub patch: u64,
}

impl Version {
    /// Makes a version from its three numbers.
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Parses 1 to 3 numbers separated by dots. Returns the numbers and their
/// count.
fn numbers(text: &str) -> Option<([u64; 3], usize)> {
    let mut out = [0u64; 3];
    let mut count = 0;
    for part in text.split('.') {
        if count == 3 || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if part.len() > 1 && part.starts_with('0') {
            return None;
        }
        out[count] = part.parse().ok()?;
        count += 1;
    }
    Some((out, count))
}

impl FromStr for Version {
    type Err = String;

    /// Parses `a.b.c`. All three numbers are necessary.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match numbers(s.trim()) {
            Some(([a, b, c], 3)) => Ok(Version::new(a, b, c)),
            _ => Err(format!(
                "`{s}` is not a version. Use three numbers, for example 0.1.0"
            )),
        }
    }
}

/// A range of plugin versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VersionReq {
    /// Only this version.
    Exact(Version),
    /// A caret range. `parts` is the count of numbers in the text (1 to 3),
    /// so that the text can be written again as it was.
    Caret {
        /// The lowest version of the range.
        base: Version,
        /// The count of numbers after `^`.
        parts: u8,
    },
}

impl VersionReq {
    /// Returns true when `v` is in the range.
    pub fn matches(&self, v: &Version) -> bool {
        match *self {
            VersionReq::Exact(e) => *v == e,
            VersionReq::Caret { base, parts } => *v >= base && *v < self.caret_end(base, parts),
        }
    }

    /// The first version above a caret range.
    fn caret_end(&self, b: Version, parts: u8) -> Version {
        if b.major > 0 || parts == 1 {
            Version::new(b.major + 1, 0, 0)
        } else if b.minor > 0 || parts == 2 {
            Version::new(0, b.minor + 1, 0)
        } else {
            Version::new(0, 0, b.patch + 1)
        }
    }

    /// The lowest version of the range.
    pub fn lowest(&self) -> Version {
        match *self {
            VersionReq::Exact(v) => v,
            VersionReq::Caret { base, .. } => base,
        }
    }
}

impl fmt::Display for VersionReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            VersionReq::Exact(v) => write!(f, "{v}"),
            VersionReq::Caret { base, parts } => match parts {
                1 => write!(f, "^{}", base.major),
                2 => write!(f, "^{}.{}", base.major, base.minor),
                _ => write!(f, "^{base}"),
            },
        }
    }
}

impl FromStr for VersionReq {
    type Err = String;

    /// Parses `^a`, `^a.b`, `^a.b.c` or the exact version `a.b.c`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        if let Some(rest) = t.strip_prefix('^') {
            if let Some((n, count)) = numbers(rest.trim()) {
                return Ok(VersionReq::Caret {
                    base: Version::new(n[0], n[1], n[2]),
                    parts: count as u8,
                });
            }
        } else if let Ok(v) = t.parse::<Version>() {
            return Ok(VersionReq::Exact(v));
        }
        Err(format!(
            "`{s}` is not a version range. Use `^0.1` or an exact version such as `0.1.0`"
        ))
    }
}
