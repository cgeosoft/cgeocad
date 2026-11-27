#!/usr/bin/env bash
# Makes the screenshots of the welcome tour in assets/tour/.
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
width=1120
height=700

work=$(mktemp -d)
models=$work/models
export XDG_CONFIG_HOME=$work/config XDG_DATA_HOME=$work/data
mkdir -p "$models" "$XDG_CONFIG_HOME/cgeocad" "$out"
# The models of all example projects in one folder.
cp examples/*/*.scad examples/*/*.cgeocad "$models/"
cp -r examples/desk/lib "$models/"
# The tour must not cover the app in its own screenshots.
touch "$XDG_CONFIG_HOME/cgeocad/tour_seen"
echo 'theme = dark' > "$XDG_CONFIG_HOME/cgeocad/config"
for m in vase gear knob honeycomb-tray; do
    echo "$models/$m.scad"
done > "$XDG_CONFIG_HOME/cgeocad/recent"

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
export DISPLAY=$disp CGEOCAD_GPU_ADAPTER=${CGEOCAD_GPU_ADAPTER:-llvmpipe}

start() {
    "$bin" "$@" &
    app=$!
    sleep 2
    xdotool search --name 'CgeoCAD' windowmove 0 0 windowsize "$width" "$height" windowfocus
    sleep 1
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

# shot NAME [SETTLE_SECONDS]
shot() {
    sleep "${2:-1}"
    import -window root -quality 82 "$out/$1.jpg"
    echo "$1.jpg"
}

# Thumbnails of the recent models: open each model once. The last model gets
# its thumbnail after its first build.
start "$models/honeycomb-tray.scad"
for m in knob gear vase; do
    mcp open_model "{\"path\":\"$models/$m.scad\",\"wait\":true}"
done
sleep 3
quit
# The opens changed the order of the recent list. Write it again.
for m in vase gear knob honeycomb-tray; do
    echo "$models/$m.scad"
done > "$XDG_CONFIG_HOME/cgeocad/recent"

# Start page: new model, open, agent card, and the Recent tab.
start
# The pointer must not show a tooltip in the shot.
xdotool mousemove $((width - 10)) $((height - 60))
shot 1-welcome
quit

# Customizer: the agent changes values as a user would with the sliders.
start "$models/gear.scad"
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
# at the left of the tab strip (48 pixels).
start --optimize "$models/lid-box.scad"
mcp set_view '{"view":"iso","fit":true}'
sleep 3
xdotool mousemove 565 360 click 4 click 4 click 4
sleep 1
xdotool mousemove $((width - 87)) $((height - 60)) sleep 0.5 click 1
# Move the pointer off the buttons, so that no tooltip shows. The menu stays
# open. Then put it back in the middle for the next shots.
xdotool mousemove 600 17
shot 4-export
xdotool mousemove $((width / 2)) $((height / 2))
quit

# Parts: colors, explode and a section cut. The parts job runs after the render.
start "$models/lid-box.scad"
sleep 2
mcp set_view '{"part_colors":true,"explode":24,"explode_axis":"z","section":{"y":{"keep":"+"}},"view":"iso","fit":true}'
shot 5-parts 3
quit

# A model with marks: the Parts list tab at the left (the third icon of the
# strip at the left edge). A click on the shelf board selects it, shows the
# Unit card and marks its row in the Parts list.
start "$models/wall-shelf.scad"
sleep 2
mcp set_view '{"part_colors":true,"view":"iso","fit":true}'
sleep 1
xdotool mousemove 24 143 sleep 1 mousemove 24 145 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 600 330 sleep 0.3 click 1
xdotool mousemove 600 680
shot 11-marks 2
# Open the Parameters tab again (the second icon), so that the next shots
# show it.
xdotool mousemove 24 101 sleep 1 mousemove 24 103 sleep 1 mousedown 1 sleep 0.2 mouseup 1
sleep 1
quit

# Plugins: a storage rack from the template of the slotted angle plugin. Its
# project includes the plugin and the price list, as after a click on Include.
# The project price book has some prices and one proposal of an agent.
cp plugins/slotted-angle/templates/storage-rack.scad "$models/storage-rack.scad"
printf 'cgeocad_project: 1\nmodels:\n  storage-rack.scad:\n    plugins: { slotted-angle: 0.1.0, price-list: 0.1.0 }\n' > "$models/storage-rack.cgeocad"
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
start "$models/storage-rack.scad"
sleep 6
mcp set_view '{"view":"iso","fit":true}'
# The plugin tabs are icons in the tab strip at the right edge, below the
# tabs of the app: Beams, then Prices.
xdotool mousemove $((width - 24)) 190 sleep 1 mousemove $((width - 24)) 195 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 600 680
shot 12-beams 2
xdotool mousemove $((width - 24)) 232 sleep 1 mousemove $((width - 24)) 237 sleep 1 mousedown 1 sleep 0.2 mouseup 1
xdotool mousemove 600 680
shot 13-prices 2
quit

# Optimize tab: the desk dock on the plate, with the print fixes on, the
# clips flat on the bed (Auto) and the base plate split in two pieces.
start --optimize "$models/desk-dock.scad"
mcp set_optimize '{"fixes":{"chamfer":true,"teardrops":true,"bridges":true,"brim":true},"parts":{"Cable clip 1":{"orient":"auto"},"Base plate":{"split":{"joint":"dovetail","cuts":[[0,130]],"clearance":0.2}}}}'
mcp set_view '{"view":"iso","fit":true}'
shot 6-slice 3

# Photo render.
quit
start --render "$models/gear.scad"
# The Render tab starts no render by itself: start it as the Render button
# does. The mode is also set, because the model can have a stored tab.
mcp set_view '{"mode":"render","render":true}'
shot 7-photo 60
quit

# Agent control: the message in the view names the change.
start "$models/vase.scad"
mcp set_params '{"values":{"sides":5,"twist":240,"taper":0.8}}'
mcp set_view '{"view":"iso","fit":true}'
shot 8-agent

# Settings on the MCP server page (the fifth page in the list).
xdotool key ctrl+comma
sleep 1
xdotool mousemove 300 334 sleep 0.5 click 1
shot 9-connect
xdotool key Escape
sleep 0.5

# Help menu with the tour item.
xdotool key alt+h
shot 10-menu
