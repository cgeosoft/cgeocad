// Drawers in a steel frame: a frame of slotted angle with drawers or trays in it. The drawers bring their own
// carcass on spacers on the holes of the posts. Needs the slotted angle plugin.
use <cocad/core.scad>
use <cocad/slotted-angle.scad>
use <cocad/cabinet.scad>

width = 7;          // [3:1:12] units of the frame
depth = 7;          // [3:1:10]
height = 3;         // [2:1:8]
fill = "drawers";   // [drawers, trays, cases]
count = 2;          // [1:1:8]
content = "grid";   // [grid, spools, none]
slide = "roller";   // [roller, ball]

cocad_slotted_angle_frame(width, depth, height, id = "bay_1")
  if (fill == "drawers") cocad_cabinet_drawers(count, slide = slide, id = "bay_1_fill");
  else if (fill == "trays") cocad_cabinet_trays(count, content, slide = slide, id = "bay_1_fill");
  else cocad_cabinet_cases(count, id = "bay_1_fill");
