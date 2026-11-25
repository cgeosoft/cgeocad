#!/usr/bin/env bash
# Makes the plugin index index-1.json of the packages in a folder
# (default dist/plugins, as scripts/build-plugins.sh writes them). The index
# has the id, the versions, the contract version, the URL (the file name,
# relative to the index), the SHA-256, the size, the licence and the
# signature of each package.
#
# Signatures: when CGEOCAD_PLUGIN_KEY names a minisign secret key file, each
# package gets a signature <package>.minisig from `minisign -S` first. The
# key is not in the repository. Without the variable, packages without a
# .minisig file stay unsigned, and the store refuses to install them.
#
# Usage: [CGEOCAD_PLUGIN_KEY=path/to/key] scripts/make-plugin-index.sh [folder]
set -euo pipefail
cd "$(dirname "$0")/.."

dir=${1:-dist/plugins}
[ -d "$dir" ] || { echo "No folder $dir. Run scripts/build-plugins.sh first." >&2; exit 1; }

if [ -n "${CGEOCAD_PLUGIN_KEY:-}" ]; then
    command -v minisign >/dev/null || { echo "CGEOCAD_PLUGIN_KEY is set, but minisign is not installed." >&2; exit 1; }
    for p in "$dir"/*.cgeocad-plugin; do
        [ -e "$p" ] || continue
        name=$(basename "$p")
        # minisign asks for the password of the key on the terminal, or reads it from stdin in CI.
        minisign -S -s "$CGEOCAD_PLUGIN_KEY" -m "$p" -x "$p.minisig" -t "cgeocad-plugin $name"
    done
fi

cargo build --offline --quiet -p cgeocad-plugin-store --example plugin-tool
target/debug/examples/plugin-tool index "$dir"
