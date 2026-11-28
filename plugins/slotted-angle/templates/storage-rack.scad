// Storage rack: bays of shelves on posts over the full height.
// Sizes are in units of 76.2 mm (4 hole steps). The levels stand on round
// post holes, at equal distances from the floor to the top.
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>

/* [Size] */
bays = 3;            // [1:1:6]
// Bay width (steps of 76.2 mm + 45.5 mm)
bay_width = 7;       // [3:1:12]
// Depth (steps of 76.2 mm + 45.5 mm)
depth = 5;           // [2:1:8]
// Height (steps of 76.2 mm + 45.5 mm)
height = 24;         // [6:1:31]
levels = 5;          // [2:1:10]

/* [Build] */
stiff = "panel";     // [panel, plates, brace, none]
sides = "back";      // [back, all]
base = "none";       // [none, feet, legs, casters]
shelves = true;

// A brace needs free post holes between the levels: at least 8 steps.
count = min(levels, stiff == "brace" ? floor(height / 2) + 1 : height + 1);
ks = [for (j = [0 : count - 1]) 4 * round(j * height / (count - 1))];

cgeocad_slotted_angle_rack(bays, depth, height, ks, stiff, width = bay_width, id = "rack",
  sides = sides, shelves = shelves, base = base);
