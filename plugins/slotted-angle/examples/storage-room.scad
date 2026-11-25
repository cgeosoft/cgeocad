// Storage room: a rack along two walls of a room. The room corner
// is at [0, 0]. Wall A goes along x, wall B along y. Each rack fills its wall
// with as many bays as fit. The back panels are on the walls. The walls are
// reference parts: they are not built.
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>

/* [Room] */
room_x = 3000;       // [1500:10:8000]
room_y = 2400;       // [1500:10:8000]
room_h = 2500;       // [2000:10:3500]

/* [Rack] */
bay_width = 8;       // [4:1:12]
depth = 5;           // [3:1:8]
height = 26;         // [10:1:31]
levels = 6;          // [2:1:10]
stiff = "panel";     // [panel, brace]

gap = 20;                                   // between bays
out = 18;                                   // back panel and its plugs
W = cgeocad_slotted_angle_size(bay_width);
D = cgeocad_slotted_angle_size(depth) + out;
count = min(levels, stiff == "brace" ? floor(height / 2) + 1 : height + 1);
ks = [for (j = [0 : count - 1]) 4 * round(j * height / (count - 1))];
function bays(len) = max(1, floor((len + gap) / (W + gap)));
na = bays(room_x);
nb = bays(room_y - D - gap);

// Wall A, along x, back to the wall y = 0
translate([na * (W + gap) - gap, D, 0]) rotate([0, 0, 180])
  cgeocad_slotted_angle_rack(na, depth, height, ks, stiff, width = bay_width, id = "wall_a");
// Wall B, along y, back to the wall x = 0, after the rack of wall A
translate([D, D + gap, 0]) rotate([0, 0, 90])
  cgeocad_slotted_angle_rack(nb, depth, height, ks, stiff, width = bay_width, id = "wall_b");

if (na * (W + gap) - gap > room_x || D + gap + nb * (W + gap) - gap > room_y)
  cgeocad_warn("room-fit", "The racks are longer than the walls");
if (cgeocad_slotted_angle_size(height) > room_h) cgeocad_warn("room-height", "The rack is higher than the room");

// The walls of the room, for reference only
color("#d8d8d8") {
  %translate([0, -100, 0]) cube([room_x, 100, room_h]);
  %translate([-100, -100, 0]) cube([100, room_y + 100, room_h]);
}
