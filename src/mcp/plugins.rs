//! The MCP tools and prompts of the plugins. The window runs the tools.
//! The MCP cannot include or install a plugin: only the user can do this in the window.

use super::schema::{no_args, obj, prop, prop_enum, tool};
use serde_json::{Value as Json, json};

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
    let offer = obj(
        json!({
            "item": prop("string", "The key of the item from get_price_items"),
            "price": prop("number", "The price of one pack"),
            "currency": prop("string", "The currency of the price book, for example EUR"),
            "pack_amount": prop("number", "The amount in one pack, in the unit of the item"),
            "unit": prop("string", "The unit of the item, for example m2, mm or pcs"),
            "shop": prop("string", ""),
            "date": prop("string", "YYYY-MM-DD"),
            "product": prop("string", "The product name of the shop"),
            "link": prop("string", "The product page. Optional"),
            "pack_text": prop("string", "The pack as the shop says it, for example 250 x 125 cm. Optional"),
        }),
        &[
            "item",
            "price",
            "currency",
            "pack_amount",
            "unit",
            "shop",
            "date",
            "product",
        ],
    );
    vec![
        tool(
            "list_plugins",
            "List the plugins of CgeoCAD: id, name, version, what they do, and if the loaded model includes them. Only the user can include a plugin, in the window.",
            true,
            false,
            no_args(),
        ),
        tool(
            "list_actions",
            "List the actions of the plugins that the loaded model includes, for example cut_plan of the slotted angle plugin. read_only tells if an action changes nothing.",
            true,
            false,
            no_args(),
        ),
        tool(
            "run_action",
            "Run an action of a plugin that the loaded model includes, and get its JSON answer. CgeoCAD gives the facts, the settings and the parts list of the model. An action that changes unit values builds the model again.",
            false,
            false,
            obj(
                json!({
                    "plugin": prop("string", "The plugin id, for example slotted-angle"),
                    "action": prop("string", "The action id, for example cut_plan"),
                    "input": prop("object", "More input of the action. Optional"),
                }),
                &["plugin", "action"],
            ),
        ),
        tool(
            "get_price_items",
            "Get the items to price of the parts list of the loaded model: key, description, size, needed amount, unit, currency, state (set, proposed, old or missing) and the preferred shops of the user. The model must include the price list plugin.",
            true,
            false,
            obj(
                json!({ "filter": prop_enum(&["missing", "old", "all"], "Default: missing") }),
                &[],
            ),
        ),
        tool(
            "propose_prices",
            "Propose prices for the items of get_price_items, all in one call. Each offer needs a real product of a shop. The offers are proposals: the user accepts them in the window. A price that the user typed or locked does not change. An offer with a different unit or currency is refused with the reason.",
            false,
            false,
            obj(
                json!({ "offers": { "type": "array", "items": offer } }),
                &["offers"],
            ),
        ),
        tool(
            "set_preferred_shops",
            "Set the shops where the user buys, as the user says them: name and town.",
            false,
            false,
            obj(
                json!({
                    "shops": {
                        "type": "array",
                        "items": obj(json!({ "name": prop("string", ""), "town": prop("string", "") }), &["name"]),
                    },
                }),
                &["shops"],
            ),
        ),
    ]
}

/// `prompts/list`: the prompts of the plugins.
pub fn prompts_list() -> Json {
    let reg = cgeocad_plugin_host::Registry::builtin();
    let list: Vec<Json> = cgeocad_plugin_host::prompts(&reg)
        .iter()
        .map(|p| json!({ "name": p.name, "title": p.title, "description": p.title, "arguments": [] }))
        .collect();
    json!({ "prompts": list })
}

/// `prompts/get`: the text of one prompt as one user message.
pub fn prompts_get(params: &Json) -> Result<Json, String> {
    let name = params["name"].as_str().unwrap_or("");
    let reg = cgeocad_plugin_host::Registry::builtin();
    let p = cgeocad_plugin_host::prompts(&reg)
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| format!("Unknown prompt {name}."))?;
    Ok(json!({
        "description": p.title,
        "messages": [{ "role": "user", "content": { "type": "text", "text": p.text } }],
    }))
}

/// Sets the library path of the bridge process for `list_library`.
pub fn library_for(file: Option<&str>) {
    let def = file
        .and_then(|f| crate::definition::load_for(std::path::Path::new(f)).ok())
        .unwrap_or_default();
    cgeocad_session::plugin_report::apply_model_libraries(&def);
}
