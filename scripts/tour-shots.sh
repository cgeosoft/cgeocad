#!/usr/bin/env bash
# Makes the screenshots of the welcome tour and of the wiki pages in
# assets/tour/. The tour shows an area of some of them (src/app/shell/tour_steps.rs).
# Runs the app on a private display with private settings, and drives it through
# MCP and xdotool. The window of the user is not touched.
# Needs Xephyr, xdotool, ImageMagick, OpenSCAD and mesa-vulkan-drivers.
#
# Usage: scripts/tour-shots.sh
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --quiet
bin=$PWD/target/debug/cgeocad
out=$PWD/assets/tour
# CGEOCAD_TEST_DISPLAY selects another private display.
disp=${CGEOCAD_TEST_DISPLAY:-:9}
# The window is wide enough for the names of the tabs in the strips and for
# both side panels.
width=1200
height=750

work=$(mktemp -d)
models=$work/models
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
mkdir -p "$models" "$XDG_CONFIG_HOME/cgeocad" "$out"
# The models and the project files of all example projects in one folder.
cp examples/*/*.scad examples/*/*.stl examples/*/*.cgeocad "$models/"
cp -r examples/desk/lib "$models/"
# The storage room includes the plugins of its models, as after a click on
# Include all, so that the rack and the cabinet build in its pictures.
sed -i -e 's/^  rack\.scad:$/&\n    plugins: { slotted-angle: 0.1.0 }/' \
    -e 's/^  cabinet\.scad:$/&\n    plugins: { cabinet: 0.1.0 }/' \
    "$models/storage-room.cgeocad"
# The tour must not cover the app in its own screenshots.
touch "$XDG_CONFIG_HOME/cgeocad/tour_seen"
echo 'theme = dark' > "$XDG_CONFIG_HOME/cgeocad/config"
# The recent list: two projects and two models that were open alone.
recent() {
    printf '%s\n' "$models/desk.cgeocad" "$models/workbench.cgeocad" \
        "$models/knob.scad" "$models/honeycomb-tray.scad" \
        > "$XDG_CONFIG_HOME/cgeocad/recent"
}
recent

xephyr=
app=
stop() {
    [ -n "$app" ] && kill "$app" 2>/dev/null || true
    [ -n "$xephyr" ] && kill "$xephyr" 2>/dev/null || true
    rm -rf "$work"
}
trap stop EXIT

# Another program on the same display would get the app and the clicks.
if [ -e "/tmp/.X11-unix/X${disp#:}" ]; then
    echo "Display $disp is in use. Stop the program that uses it, then run again." >&2
    exit 1
fi
Xephyr "$disp" -screen "${width}x${height}" -ac -br -noreset 2>/dev/null &
xephyr=$!
sleep 1
# Software Vulkan (lavapipe, package mesa-vulkan-drivers) on the private display.
export DISPLAY=$disp CGEOCAD_GPU_ADAPTER=${CGEOCAD_GPU_ADAPTER:-llvmpipe} CGEOCAD_MCP_BINARY=cgeocad

# Each start opens the project files as they are: the working copies of the
# changes of an earlier section go away, so that no window offers them.
start() {
    rm -f "$XDG_CONFIG_HOME"/cgeocad/temp-projects/*.work.cgeocad
    # On the software renderer the app can stop with a wgpu error, when the
    # new window size comes while it draws its first frames. Then start it
    # again.
    local try
    for try in 1 2 3; do
        "$bin" "$@" &
        app=$!
        sleep 2
        xdotool search --name 'CgeoCAD' windowmove 0 0 windowsize "$width" "$height" windowfocus || true
        sleep 2
        if kill -0 "$app" 2>/dev/null; then
            return 0
        fi
        wait "$app" 2>/dev/null || true
    done
    echo "The app did not start: $*" >&2
    exit 1
}

quit() {
    kill "$app" 2>/dev/null || true
    wait "$app" 2>/dev/null || true
    app=
}

# mcp TOOL JSON_ARGS
mcp() {
    printf '%s\n' \
        '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}' \
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"$1\",\"arguments\":$2}}" \
        | "$bin" mcp >/dev/null
}

# object PROJECT ID: shows the object ID of the project PROJECT.
object() {
    mcp open_model "{\"path\":\"$models/$1.cgeocad\",\"object\":\"$2\",\"wait\":true}"
}

# left_tab Y: opens the tab of the strip at the left edge at height Y. The
# Project tab is the default. Then the pointer goes to the empty part of the
# menu bar, so that no tooltip shows.
left_tab() {
    xdotool mousemove 36 $(($1 - 2)) sleep 1 mousemove 36 "$1" sleep 1 mousedown 1 sleep 0.2 mouseup 1
    xdotool mousemove 600 17
    sleep 1
}

# The Parameters tab: the second icon.
params_tab() {
    left_tab 125
}

# shot NAME [SETTLE_SECONDS]
shot() {
    sleep "${2:-1}"
    # Without the app, the picture would show an empty display.
    if [ -n "$app" ] && ! kill -0 "$app" 2>/dev/null; then
        echo "The app stopped before the picture $1. Run the script again." >&2
        exit 1
    fi
    import -window root -quality 82 "$out/$1.jpg"
    echo "$1.jpg"
}

# Thumbnails of the recent list: open each entry once. A project gets the
# thumbnail of the object that shows. The last entry gets its thumbnail after
# its first build.
start "$models/honeycomb-tray.scad"
mcp open_model "{\"path\":\"$models/knob.scad\",\"wait\":true}"
object workbench gear
object desk vase
sleep 3
quit
# The opens changed the order of the recent list. Write it again.
recent

# Start page: new project, new model, open, and the Recent tab.
start
# The pointer must not show a tooltip in the shot.
xdotool mousemove $((width - 10)) $((height - 60))
shot 1-welcome
quit

# Projects: the Project tab (the first icon of the strip at the left edge)
# with the Objects list of the Storage room and the wall shelf selected.
start "$models/storage-room.cgeocad"
object storage-room shelf
# All objects of the scene, fitted when the other objects are built.
mcp set_view '{"mode":"model","view":"iso","all_objects":true}'
xdotool mousemove 36 67 sleep 1 mousemove 36 69 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 600 $((height - 20))
shot 14-project 6
quit

# Customizer: the agent changes values as a user would with the sliders.
start "$models/workbench.cgeocad"
object workbench gear
params_tab
mcp set_view '{"mode":"model"}'
mcp set_params '{"values":{"teeth":18,"gear_module":2.5,"hub_height":10}}'
mcp set_view '{"view":"iso","fit":true}'
shot 2-customizer

# Parameter sets.
mcp save_parameter_set '{"name":"small drive gear"}'
mcp set_params '{"values":{"teeth":40,"gear_module":1.5}}'
mcp save_parameter_set '{"name":"large idler"}'
mcp set_view '{"fit":true}'
shot 3-sets
quit

# Export: Export 3MF at the bottom of the Optimize tab, with the menu of
# the arrow open. The arrow is the narrow button at the right of Export 3MF,
# at the left of the tab strip (72 pixels with the names of the tabs).
start --optimize "$models/desk.cgeocad"
object desk lid_box
mcp set_view '{"view":"iso","fit":true}'
sleep 3
xdotool mousemove 610 380 click 4 click 4 click 4
sleep 1
xdotool mousemove $((width - 109)) $((height - 60)) sleep 0.5 click 1
# Move the pointer off the buttons, so that no tooltip shows. The menu stays
# open. Then put it back in the middle for the next shots.
xdotool mousemove 600 17
shot 4-export
xdotool mousemove $((width / 2)) $((height / 2))
quit

# Parts: colors, explode and a section cut, with the Parts tab at the left
# (the third icon). The parts job runs after the render.
start "$models/desk.cgeocad"
object desk lid_box
left_tab 181
sleep 2
mcp set_view '{"mode":"model","part_colors":true,"explode":24,"explode_axis":"z","section":{"y":{"keep":"+"}},"view":"iso","fit":true}'
shot 5-parts 3
quit

# A model with marks: the Parts list tab at the left (the third icon of the
# strip at the left edge). A click on the shelf board selects it, shows the
# Unit card and marks its row in the Parts list.
start "$models/storage-room.cgeocad"
object storage-room shelf
sleep 2
mcp set_view '{"part_colors":true,"all_objects":false,"view":"iso","fit":true}'
sleep 1
xdotool mousemove 36 179 sleep 1 mousemove 36 181 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 680 390 sleep 0.3 click 1
xdotool mousemove 600 $((height - 20))
shot 11-marks 2
quit

# Plugins: a storage rack from the template of the slotted angle plugin. Its
# project includes the plugin and the price list, as after a click on Include.
# The project price book has some prices and one proposal of an agent.
cp plugins/slotted-angle/templates/storage-rack.scad "$models/storage-rack.scad"
cat > "$models/storage-rack.cgeocad" <<'YML'
cgeocad_project: 1
title: Storage rack
models:
  storage-rack.scad:
    plugins: { slotted-angle: 0.1.0, price-list: 0.1.0 }
objects:
  - id: rack
    name: Storage rack
    type: scad
    file: storage-rack.scad
YML
cat > "$models/prices.yml" <<'YML'
cgeocad_prices: 1
currency: EUR
items:
  bolt-m8x16:
    name: Bolt M8 x 16
    unit: pcs
    offers:
      - shop: Local store
        price: 0.12
        date: 2026-11-20
        product: Bolt M8 x 16, zinc
        by: user
  nut-m8:
    name: Nut M8
    unit: pcs
    offers:
      - shop: Local store
        price: 0.05
        date: 2026-11-20
        product: Nut M8, zinc
        by: user
  steel/angle-36:
    name: Raw slotted angle
    unit: mm
    proposals:
      - shop: Local store
        price: 18.9
        pack: { amount: 2438.4, text: 2438 mm }
        date: 2026-11-24
        product: Slotted angle 2438 mm
        by: agent
YML
start "$models/storage-rack.cgeocad"
# The rack is large: wait for its build, so that the clicks below do not
# come while the window is busy.
object storage-rack rack
sleep 4
mcp set_view '{"view":"iso","fit":true}'
# The plugin tabs are in the tab strip at the right edge, below the
# tabs of the app: Beams, then Prices.
xdotool mousemove $((width - 36)) 240 sleep 1 mousemove $((width - 36)) 244 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 600 $((height - 20))
shot 12-beams 4
xdotool mousemove $((width - 36)) 296 sleep 1 mousemove $((width - 36)) 300 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 600 $((height - 20))
shot 13-prices 4
quit

# Optimize tab: the desk dock on the plate, with the print fixes on, the
# clips flat on the bed (Auto) and the base plate split in two pieces.
# The desk dock is the first OpenSCAD object of the Desk.
start --optimize "$models/desk.cgeocad"
mcp set_optimize '{"fixes":{"chamfer":true,"teardrops":true,"bridges":true,"brim":true},"parts":{"Cable clip 1":{"orient":"auto"},"Base plate":{"split":{"joint":"dovetail","cuts":[[0,130]],"clearance":0.2}}}}'
mcp set_view '{"view":"iso","fit":true}'
shot 6-slice 3

# Photo render.
quit
start --render "$models/workbench.cgeocad"
object workbench gear
# The Render tab starts no render by itself: start it as the Render button
# does. The mode is also set, because the model can have a stored tab.
mcp set_view '{"mode":"render","render":true}'
shot 7-photo 60
quit

# Agent control: the message in the view names the change.
start "$models/desk.cgeocad"
object desk vase
params_tab
mcp set_params '{"values":{"sides":5,"twist":240,"taper":0.8}}'
mcp set_view '{"mode":"model","view":"iso","fit":true}'
shot 8-agent

# The Settings view on the MCP server section (the first one of the group
# Connections in the list of the panel at the left).
xdotool key ctrl+comma
sleep 1
xdotool mousemove 240 258 sleep 0.5 click 1
shot 9-connect
xdotool key Escape
sleep 0.5

# Help menu with the tour item.
xdotool key alt+h
shot 10-menu
