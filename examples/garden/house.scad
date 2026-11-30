// A small house with floors, windows and a door, and a block for the roof.
// The parts have names (cgeocad_part), so that a sculpt step can find the
// roof also after a change of the floors or of the size.

use <cgeocad/core.scad>

/* [Size] */
floors = 2; // [1:1:6]
floor_h = 30; // [20:1:50]
width = 80; // [40:1:160]
depth = 60; // [40:1:120]
wall = 2.4; // [1.2:0.2:5]

/* [Windows] */
// Windows on the front and on the back of each floor
windows = 3; // [0:1:8]
win_w = 10; // [4:1:20]
win_h = 12; // [4:1:25]
door = true;

/* [Roof] */
overhang = 6; // [0:1:20]
roof_h = 24; // [4:1:60]

/* [Hidden] */
height = floors * floor_h;
door_w = 14;
door_h = min(24, floor_h - 4);

// The x of the middle of window i.
function window_x(i) = (i + 1) * width / (windows + 1);

// A window of the ground floor in the place of the door does not come.
function free(f, i) = !(door && f == 0 && abs(window_x(i) - width / 2) < (win_w + door_w) / 2 + 2);

module openings() {
    for (f = [0 : floors - 1], i = [0 : max(windows - 1, 0)])
        if (windows > 0 && free(f, i))
            for (y = [-1, depth - wall - 1])
                translate([window_x(i) - win_w / 2, y, f * floor_h + (floor_h - win_h) / 2])
                    cube([win_w, wall + 2, win_h]);
    if (door)
        translate([width / 2 - door_w / 2, -1, -1]) cube([door_w, wall + 2, door_h + 1]);
}

module walls() {
    difference() {
        cube([width, depth, height]);
        translate([wall, wall, wall]) cube([width - 2 * wall, depth - 2 * wall, height]);
        openings();
    }
}

module roof() {
    translate([-overhang, -overhang, height])
        cube([width + 2 * overhang, depth + 2 * overhang, roof_h]);
}

cgeocad_part("Walls") walls();
cgeocad_part("Roof") roof();
