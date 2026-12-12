//! The MCP tools of the plugins in the window (`crate::mcp_plugins` has
//! their definitions). They work on the plugins that the open model
//! includes. They cannot include or install a plugin.

use crate::app::App;
use crate::app::plugin_tabs::Request;
use cgeocad_plugin_host::unit_changes;
use serde_json::{Value as Json, json};

const PRICES: &str = "price-list";

impl App {
    /// Runs one plugin tool.
    pub(crate) fn plugin_tool(&mut self, tool: &str, args: &Json) -> Result<Json, String> {
        if self.file.is_none() {
            return Err("No model is open. Call open_model first.".into());
        }
        match tool {
            "list_plugins" => Ok(self.plugins_json()),
            "list_actions" => {
                let list: Vec<Json> = (self.plugins.host.list_actions().iter())
                    .map(|a| {
                        json!({ "plugin": a.plugin, "id": a.id, "title": a.title, "read_only": a.read_only })
                    })
                    .collect();
                Ok(json!({ "actions": list }))
            }
            "run_action" => {
                let plugin = args["plugin"]
                    .as_str()
                    .ok_or("plugin must be a plugin id")?;
                let action = args["action"]
                    .as_str()
                    .ok_or("action must be an action id")?;
                let input = args.get("input").cloned().unwrap_or(json!({}));
                self.mcp_action(plugin, action, &input)
            }
            "get_price_items" => {
                let filter = args["filter"].as_str().unwrap_or("missing");
                self.mcp_action(PRICES, "get_price_items", &json!({ "filter": filter }))
            }
            "propose_prices" => {
                let offers = args.get("offers").cloned().unwrap_or(json!([]));
                let v = self.mcp_action(PRICES, "propose_prices", &json!({ "offers": offers }))?;
                self.toast = Some(("MCP: price proposals".into(), std::time::Instant::now()));
                Ok(v)
            }
            "set_preferred_shops" => {
                let shops = args.get("shops").cloned().unwrap_or(json!([]));
                self.mcp_action(PRICES, "set_preferred_shops", &json!({ "shops": shops }))
            }
            _ => Err(format!("Unknown tool {tool}.")),
        }
    }

    pub(crate) fn plugins_json(&self) -> Json {
        let list: Vec<Json> = (self.plugins.host.list_plugins().iter())
            .map(|p| {
                let m = &p.manifest;
                json!({
                    "id": m.id,
                    "name": m.name,
                    "version": m.version,
                    "description": m.description,
                    "library": m.scad.as_ref().map(|_| format!("<cgeocad/{}.scad>", m.id)),
                    "included": p.included,
                    "loaded": p.loaded,
                    "fault": p.fault.as_ref().map(|f| f.message()),
                    "tabs": m.tabs.iter().map(|t| t.title.clone()).collect::<Vec<_>>(),
                    "documents": m.documents.iter().map(|d| d.title.clone()).collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "plugins": list,
            "note": "Only the user can include a plugin, in the window. A model that uses the library of a plugin shows a notice there.",
        })
    }

    /// Runs an action. Unit changes of the answer go to the data of the model and the
    /// model builds again.
    pub(crate) fn mcp_action(
        &mut self,
        plugin: &str,
        action: &str,
        input: &Json,
    ) -> Result<Json, String> {
        let v = self
            .plugins
            .host
            .run_action(plugin, action, input)
            .map_err(|e| match e {
                cgeocad_plugin_host::CallError::NotIncluded(_) => format!(
                    "The model does not include the plugin {plugin}. The user can include it in the window."
                ),
                other => other.to_string(),
            })?;
        let units = unit_changes(&v);
        if !units.is_empty() {
            self.plugin_request(Request::Units(units));
        }
        self.plugins.panels.refresh();
        Ok(v)
    }
}
