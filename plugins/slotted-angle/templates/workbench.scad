// Workbench: box frames in a row with a worktop on plugs, a shelf in each
// lower frame and a base. A clearance box can check that a floor robot or a
// case passes under the bench.
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>

/* [Size] */
modules = 3;         // [1:1:5]
// Module width (steps of 76.2 mm + 45.5 mm)
module_width = 7;    // [4:1:10]
// Module depth (steps of 76.2 mm + 45.5 mm)
module_depth = 7;    // [4:1:10]
// Module height (steps of 76.2 mm + 45.5 mm)
module_height = 3;   // [2:1:6]
tiers = 2;           // [1:1:3]

/* [Build] */
panels = "back";     // [none, sides, back]
base = "casters";    // [none, feet, legs, casters]
// Base height (mm)
base_height = 116;   // [0:1:300]
check_clearance = false;
clearance_size = [350, 350, 95];

cgeocad_slotted_angle_stack(modules, 1, tiers, module_width, module_depth, module_height, id = "bench",
    sides = panels, top = true, base = base, base_h = base_height,
    clearance = check_clearance ? clearance_size : undef)
  if ($cgeocad_slotted_angle_cell[2] < tiers - 1 || tiers == 1) cgeocad_slotted_angle_shelf(thick = 12, material = "osb-12");
