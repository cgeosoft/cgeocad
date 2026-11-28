// Storage rack of slotted angle for the example project: one or more bays
// of shelves. Sizes are in units of 76.2 mm (4 hole steps).
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>

bays = 1;            // [1:1:4]
// Bay width (steps of 76.2 mm + 45.5 mm)
bay_width = 7;       // [3:1:12]
// Depth (steps of 76.2 mm + 45.5 mm)
depth = 4;           // [2:1:8]
// Height (steps of 76.2 mm + 45.5 mm)
height = 16;         // [6:1:31]
levels = 4;          // [2:1:10]

ks = [for (j = [0 : levels - 1]) 4 * round(j * height / (levels - 1))];

cgeocad_slotted_angle_rack(bays, depth, height, ks, "panel", width = bay_width, id = "rack",
  sides = "back", shelves = true, base = "none");
