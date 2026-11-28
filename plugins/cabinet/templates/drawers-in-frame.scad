// Drawers in a steel frame: a frame of slotted angle with drawers or trays in it. The drawers bring their own
// carcass on spacers on the holes of the posts. Needs the slotted angle plugin.
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>
use <cgeocad/cabinet.scad>

// Width (steps of 76.2 mm + 45.5 mm)
width = 7;          // [3:1:12]
// Depth (steps of 76.2 mm + 45.5 mm)
depth = 7;          // [3:1:10]
// Height (steps of 76.2 mm + 45.5 mm)
height = 3;         // [2:1:8]
fill = "drawers";   // [drawers, trays, cases]
count = 2;          // [1:1:8]
content = "grid";   // [grid, spools, none]
slide = "roller";   // [roller, ball]

cgeocad_slotted_angle_frame(width, depth, height, id = "bay_1")
  if (fill == "drawers") cgeocad_cabinet_drawers(count, slide = slide, id = "bay_1_fill");
  else if (fill == "trays") cgeocad_cabinet_trays(count, content, slide = slide, id = "bay_1_fill");
  else cgeocad_cabinet_cases(count, id = "bay_1_fill");
