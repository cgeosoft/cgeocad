// Storage wall: box frames side by side and on top of each other, with side
// and back panels. Each frame is a unit with its own values. The levels come
// apart: the frames stand on spacer plugs with bolts.
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>

/* [Size] */
columns = 3;         // [1:1:6]
rows = 4;            // [1:1:8]
// Frame width (steps of 76.2 mm + 45.5 mm)
frame_width = 7;     // [3:1:10]
// Frame depth (steps of 76.2 mm + 45.5 mm)
frame_depth = 5;     // [2:1:8]
// Frame height (steps of 76.2 mm + 45.5 mm)
frame_height = 4;    // [2:1:8]

/* [Build] */
panels = "back";     // [none, sides, back]
shelves = true;
base = "feet";       // [none, feet, legs, casters]

cgeocad_slotted_angle_stack(columns, 1, rows, frame_width, frame_depth, frame_height, id = "wall",
    sides = panels, base = base)
  if (shelves) cgeocad_slotted_angle_shelf();
