//! The MCP tools and prompts of the plugins (PLAN.md, section 12 "MCP for
//! prices" and section 13 "MCP"). The window runs the tools
//! (`app/plugin_mcp.rs`). The MCP cannot include or install a plugin: only
//! the user can do this in the window.

use serde_json::{Value as Json, json};

fn tool(name: &str, description: &str, read_only: bool, input: Json) -> Json {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input,
        "annotations": { "readOnlyHint": read_only, "destructiveHint": false },
    })
}

/// The names of the tools of this file.
pub const NAMES: [&str; 6] = [
    "list_plugins",
    "list_actions",
    "run_action",
    "get_price_items",
    "propose_prices",
    "set_preferred_shops",
];

/// True for a tool of this file. These tools wait for the build.
pub fn is_plugin_tool(name: &str) -> bool {
    NAMES.contains(&name)
}

/// The tool definitions.
pub fn tools() -> Vec<Json> {
    let offer = json!({
        "type": "object",
        "properties": {
            "item": { "type": "string", "description": "The key of the item from get_price_items" },
            "price": { "type": "number", "description": "The price of one pack" },
            "currency": { "type": "string", "description": "The currency of the price book, for example EUR" },
            "pack_amount": { "type": "number", "description": "The amount in one pack, in the unit of the item" },
            "unit": { "type": "string", "description": "The unit of the item, for example m2, mm or pcs" },
            "shop": { "type": "string" },
            "date": { "type": "string", "description": "YYYY-MM-DD" },
            "product": { "type": "string", "description": "The product name of the shop" },
            "link": { "type": "string", "description": "The product page. Optional" },
            "pack_text": { "type": "string", "description": "The pack as the shop says it, for example 250 x 125 cm. Optional" },
        },
        "required": ["item", "price", "currency", "pack_amount", "unit", "shop", "date", "product"],
    });
    vec![
        tool(
            "list_plugins",
            "List the plugins of CoCAD: id, name, version, what they do, and if the loaded model includes them. Only the user can include a plugin, in the window.",
            true,
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "list_actions",
            "List the actions of the plugins that the loaded model includes, for example cut_plan of the slotted angle plugin. read_only tells if an action changes nothing.",
            true,
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "run_action",
            "Run an action of a plugin that the loaded model includes, and get its JSON answer. CoCAD gives the facts, the settings and the parts list of the model. An action that changes unit values builds the model again.",
            false,
            json!({
                "type": "object",
                "properties": {
                    "plugin": { "type": "string", "description": "The plugin id, for example slotted-angle" },
                    "action": { "type": "string", "description": "The action id, for example cut_plan" },
                    "input": { "type": "object", "description": "More input of the action. Optional" },
                },
                "required": ["plugin", "action"],
            }),
        ),
        tool(
            "get_price_items",
            "Get the items to price of the parts list of the loaded model: key, description, size, needed amount, unit, currency, state (set, proposed, old or missing) and the preferred shops of the user. The model must include the price list plugin.",
            true,
            json!({
                "type": "object",
                "properties": {
                    "filter": { "type": "string", "enum": ["missing", "old", "all"], "description": "Default: missing" },
                },
            }),
        ),
        tool(
            "propose_prices",
            "Propose prices for the items of get_price_items, all in one call. Each offer needs a real product of a shop. The offers are proposals: the user accepts them in the window. A price that the user typed or locked does not change. An offer with a different unit or currency is refused with the reason.",
            false,
            json!({
                "type": "object",
                "properties": { "offers": { "type": "array", "items": offer } },
                "required": ["offers"],
            }),
        ),
        tool(
            "set_preferred_shops",
            "Set the shops where the user buys, as the user says them: name and town.",
            false,
            json!({
                "type": "object",
                "properties": {
                    "shops": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": { "name": { "type": "string" }, "town": { "type": "string" } },
                            "required": ["name"],
                        },
                    },
                },
                "required": ["shops"],
            }),
        ),
    ]
}

/// `prompts/list`: the prompts of the plugins.
pub fn prompts_list() -> Json {
    let reg = cocad_plugin_host::Registry::builtin();
    let list: Vec<Json> = cocad_plugin_host::prompts(&reg)
        .iter()
        .map(|p| json!({ "name": p.name, "title": p.title, "description": p.title, "arguments": [] }))
        .collect();
    json!({ "prompts": list })
}

/// `prompts/get`: the text of one prompt as one user message.
pub fn prompts_get(params: &Json) -> Result<Json, String> {
    let name = params["name"].as_str().unwrap_or("");
    let reg = cocad_plugin_host::Registry::builtin();
    let p = cocad_plugin_host::prompts(&reg)
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| format!("Unknown prompt {name}."))?;
    Ok(json!({
        "description": p.title,
        "messages": [{ "role": "user", "content": { "type": "text", "text": p.text } }],
    }))
}

/// Sets the library path of the bridge process for `list_library`: the SCAD
/// folders of the plugins that the model of the window includes.
pub fn library_for(file: Option<&str>) {
    let def = file
        .map(|f| crate::definition::path_for(std::path::Path::new(f)))
        .and_then(|p| crate::definition::load(&p).ok())
        .unwrap_or_default();
    cocad_session::plugin_report::apply_model_libraries(&def);
}
