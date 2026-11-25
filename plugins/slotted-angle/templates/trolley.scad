// Trolley: one bay on casters, with shelves and corner plates.
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>

/* [Size] */
width = 6;           // [3:1:10]
depth = 4;           // [2:1:8]
height = 10;         // [4:1:16]
levels = 3;          // [2:1:5]

/* [Build] */
stiff = "plates";    // [panel, plates, brace]
base_height = 116;   // [116:1:200]

count = min(levels, stiff == "brace" ? floor(height / 2) + 1 : height + 1);
ks = [for (j = [0 : count - 1]) 4 * round(j * height / (count - 1))];

cgeocad_slotted_angle_rack(1, depth, height, ks, stiff, width = width, id = "trolley",
  base = "casters", base_h = base_height);
