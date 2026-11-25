//! The `price-list` plugin as a WebAssembly module (guest ABI of `cocad-plugin-sdk`).
//!
//! Build: `scripts/build-plugins.sh`. On other targets than `wasm32` this crate is empty.
#![deny(unsafe_code)]

cocad_plugin_sdk::export_plugin!(cocad_plugin_price_list::PriceList);
