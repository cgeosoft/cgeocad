//! Plugin integration in the GUI window: host state, tabs, widgets, notices, menu, market, and MCP tools.

use cgeocad_plugin_host::PluginHost;
use std::collections::BTreeSet;

pub mod market;
pub mod mcp;
pub mod menu;
pub mod notices;
pub mod requests;
pub mod settings;
pub mod state;
pub mod tabs;
pub mod widgets;

pub(crate) use state::Plugins;

/// For each plugin of the registry with SCAD modules that the source calls:
/// the plugin name and the names of the values that go into its modules.
pub(crate) fn plugin_feeds(source: &str, host: &PluginHost) -> Vec<(String, BTreeSet<String>)> {
    let mut plugins: Vec<(&str, &str, &str)> = Vec::new();
    for p in host.registry().packages() {
        let m = &p.manifest;
        if let Some(scad) = m.scad.as_ref().filter(|s| !s.prefix.is_empty())
            && source.contains(scad.prefix.as_str())
            && !plugins.iter().any(|(id, _, _)| *id == m.id)
        {
            plugins.push((&m.id, &m.name, &scad.prefix));
        }
    }
    let prefixes: Vec<&str> = plugins.iter().map(|p| p.2).collect();
    let feeds = cgeocad_params::flow::feeds(source, &prefixes);
    plugins
        .into_iter()
        .zip(feeds)
        .filter(|(_, names)| !names.is_empty())
        .map(|((_, name, _), names)| (name.to_string(), names))
        .collect()
}
