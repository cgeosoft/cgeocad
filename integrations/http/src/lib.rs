#![forbid(unsafe_code)]
//! Network code: the HTTP client, the release list of GitHub, and the
//! optional analytics and error reports.

pub mod net;
pub mod telemetry;
pub mod update;
