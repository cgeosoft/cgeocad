//! The MCP prompts of the plugins (manifest `[[prompts]]`): the instruction texts for an agent. The texts of
//! the builtin plugins are compiled in.

/// One MCP prompt: plugin id, prompt name, title and text.
#[derive(Clone, Debug, PartialEq)]
pub struct PromptText {
    /// The plugin id.
    pub plugin: String,
    /// The name of the prompt in MCP.
    pub name: String,
    /// The title for the user.
    pub title: String,
    /// The instruction text.
    pub text: String,
}

/// The text of a prompt of a builtin plugin.
fn builtin_text(plugin: &str, name: &str) -> Option<&'static str> {
    match (plugin, name) {
        ("price-list", cgeocad_plugin_price_list::FILL_PRICES_NAME) => {
            Some(cgeocad_plugin_price_list::FILL_PRICES)
        }
        ("sculpt", cgeocad_plugin_sculpt::GUIDE_NAME) => Some(cgeocad_plugin_sculpt::GUIDE),
        _ => None,
    }
}

/// The prompts of all plugins of the registry that have a text.
pub fn prompts(registry: &crate::Registry) -> Vec<PromptText> {
    registry
        .packages()
        .iter()
        .flat_map(|p| {
            p.manifest.prompts.iter().filter_map(move |pr| {
                Some(PromptText {
                    plugin: p.id().to_string(),
                    name: pr.id.clone(),
                    title: pr.title.clone(),
                    text: builtin_text(p.id(), &pr.id)?.to_string(),
                })
            })
        })
        .collect()
}
