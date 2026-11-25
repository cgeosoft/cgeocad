//! The plugin loaders and package sources of the app (PLAN.md section 7, "Loaders"). `main` calls `register`
//! one time, before the window, the command line or the MCP bridge makes a plugin host.
//!
//! - The installed plugins of the store (`cocad_session::plugin_store`).
//! - The `wasm` loader (cargo feature `wasm`, on by default). It starts the engine on the first load of a WASM
//!   plugin, not here. Its compiled-module cache is `<cache>/wasm`.

/// Registers the loaders and the package sources.
pub fn register() {
    cocad_session::plugin_store::register();
    #[cfg(feature = "wasm")]
    {
        let options = cocad_plugin_wasm::Options {
            cache_dir: cocad_store::cache_dir().map(|c| c.join("wasm")),
            ..cocad_plugin_wasm::Options::default()
        };
        cocad_plugin_host::register_loader(std::sync::Arc::new(
            cocad_plugin_wasm::HostLoader::new(options),
        ));
    }
}
