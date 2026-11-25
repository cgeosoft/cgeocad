//! The `price-list` plugin as a WebAssembly module (guest ABI of `cgeocad-plugin-sdk`).
//!
//! Build: `scripts/build-plugins.sh`. On other targets than `wasm32` this crate is empty.
#![deny(unsafe_code)]

cgeocad_plugin_sdk::export_plugin!(cgeocad_plugin_price_list::PriceList);
