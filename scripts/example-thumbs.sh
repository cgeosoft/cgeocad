#!/usr/bin/env bash
# Makes the built-in thumbnails of the examples in assets/examples/.
# The start page shows them until the user opens the example. Then the
# thumbnail that CgeoCAD makes in the settings folder replaces it.
# Runs the app on a private display with private settings and opens each
# example through MCP. The window of the user is not touched.
# Needs Xephyr, ImageMagick, OpenSCAD and mesa-vulkan-drivers.
#
# Usage: scripts/example-thumbs.sh [MODEL...]
# MODEL is a path below examples/, for example storage-room/rack.scad.
# Without a MODEL, the script makes the thumbnails of all menu models.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --quiet
bin=$PWD/target/debug/cgeocad
out=$PWD/assets/examples
# CGEOCAD_TEST_DISPLAY selects another private display.
disp=${CGEOCAD_TEST_DISPLAY:-:9}
size=256

work=$(mktemp -d)
models=$work/models
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
thumbs=$XDG_CONFIG_HOME/cgeocad/thumbs
mkdir -p "$models" "$XDG_CONFIG_HOME/cgeocad" "$thumbs" "$out"
cp -r examples/. "$models/"
touch "$XDG_CONFIG_HOME/cgeocad/tour_seen"
# A model that uses the library of a builtin plugin, or a project with mesh
# steps of a builtin plugin, gets the plugin in the entry of the model in
# the project file of its copy, as after a click on Include. The files of
# examples/ do not change.
plugins=$("$bin" plugin list | sed -n 's/^\([a-z0-9-]*\) (.*): \([0-9.]*\) (builtin)$/\1 \2/p')
for scad in "$models"/*/*.scad; do
    pairs=
    dir=$(dirname "$scad")
    project=$dir/$(basename "$dir").cgeocad
    while read -r id version; do
        if grep -q "use <cgeocad/$id.scad>" "$scad" || grep -q "^      - plugin: $id\$" "$project"; then
            pairs+="${pairs:+, }$id: $version"
        fi
    done <<< "$plugins"
    if [ -n "$pairs" ]; then
        sed -i "s|^  $(basename "$scad"):\$|&\n    plugins: { $pairs }|" "$project"
    fi
done

xephyr=
app=
stop() {
    [ -n "$app" ] && kill "$app" 2>/dev/null || true
    [ -n "$xephyr" ] && kill "$xephyr" 2>/dev/null || true
    rm -rf "$work"
}
trap stop EXIT

Xephyr "$disp" -screen 1120x700 -ac -br -noreset 2>/dev/null &
xephyr=$!
sleep 1
# Software Vulkan (lavapipe, package mesa-vulkan-drivers) on the private display.
export DISPLAY=$disp CGEOCAD_GPU_ADAPTER=${CGEOCAD_GPU_ADAPTER:-llvmpipe}

"$bin" &
app=$!
sleep 2

# mcp TOOL JSON_ARGS
mcp() {
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"$1\",\"arguments\":$2}}" \
        | "$bin" mcp >/dev/null
}

# The example models of the File menu, from src/services/examples.rs.
files=("$@")
if [ ${#files[@]} -eq 0 ]; then
    mapfile -t files < <(sed -n '/^pub const PROJECTS/,/^];/p' src/services/examples.rs \
        | grep -o '"[a-z0-9-]*/[a-z0-9-]*\.scad"' | tr -d '"')
fi
for f in "${files[@]}"; do
    before=$(ls "$thumbs")
    # A model whose object has mesh steps opens in its project, because a
    # .scad file alone has no objects and no steps.
    dir=$(dirname "$f")
    project=$models/$dir/$(basename "$dir").cgeocad
    id=$(sed -n "/^  - id: /h; /^    file: $(basename "$f")\$/{x;s/^  - id: //p}" "$project" | head -1)
    if [ -n "$id" ] && grep -q '^    steps:$' "$project"; then
        mcp open_model "{\"path\":\"$project\",\"object\":\"$id\",\"wait\":true}"
    else
        mcp open_model "{\"path\":\"$models/$f\",\"wait\":true}"
    fi
    # The thumbnail comes after the part search. Wait for a new file.
    new=
    for _ in $(seq 60); do
        sleep 0.5
        new=$(comm -13 <(echo "$before") <(ls "$thumbs") | grep '\.png$' || true)
        [ -n "$new" ] && break
    done
    if [ -z "$new" ]; then
        echo "no thumbnail for $f" >&2
        exit 1
    fi
    sleep 0.5
    name=$(basename "$f" .scad).png
    convert "$thumbs/$new" -resize "${size}x${size}" -strip "PNG32:$out/$name"
    echo "$name"
done
