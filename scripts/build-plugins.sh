#!/usr/bin/env bash
# Builds the plugins as WebAssembly modules and writes their store packages
# dist/plugins/<id>-<version>.cgeocad-plugin (a zip with plugin.toml,
# plugin.wasm, scad/, data/, templates/, examples/).
#
# The modules come from the wrapper crates plugins/<id>/wasm with the target
# wasm32-unknown-unknown and the profile "plugin" (release, opt-level 3,
# full LTO, strip) with simd128. The build has its own target folder
# target/plugins. opt-level "s" made the modules about 30 percent smaller but
# the slotted angle plan 2.1 times slower.
# The tests build the modules with the same profile. Keep them the same.
#
# Usage: scripts/build-plugins.sh [id ...]      (default: all plugins)
set -euo pipefail
cd "$(dirname "$0")/.."

target=wasm32-unknown-unknown
ids=("$@")
if [ ${#ids[@]} -eq 0 ]; then
    ids=()
    for d in plugins/*/wasm; do
        ids+=("$(basename "$(dirname "$d")")")
    done
fi

if ! rustup target list --installed 2>/dev/null | grep -qx "$target"; then
    echo "The Rust target $target is missing. Install it: rustup target add $target" >&2
    exit 1
fi

packages=()
for id in "${ids[@]}"; do
    [ -f "plugins/$id/wasm/Cargo.toml" ] || { echo "No wrapper crate plugins/$id/wasm" >&2; exit 1; }
    packages+=(-p "cgeocad-plugin-$id-wasm")
done

cargo build --offline --target "$target" --target-dir target/plugins \
    --config 'profile.plugin.inherits="release"' \
    --config 'profile.plugin.opt-level=3' \
    --config 'target.wasm32-unknown-unknown.rustflags=["-C", "target-feature=+simd128"]' \
    --config 'profile.plugin.lto=true' \
    --config 'profile.plugin.codegen-units=1' \
    --config 'profile.plugin.strip=true' \
    --config 'profile.plugin.panic="abort"' \
    --profile=plugin "${packages[@]}"

cargo build --offline --quiet -p cgeocad-plugin-store --example plugin-tool
tool=target/debug/examples/plugin-tool
mkdir -p dist/plugins
for id in "${ids[@]}"; do
    wasm=target/plugins/$target/plugin/cgeocad_plugin_${id//-/_}_wasm.wasm
    printf '%s: module %s bytes\n' "$id" "$(stat -c %s "$wasm")"
    "$tool" pack "plugins/$id" "$wasm" dist/plugins
done
