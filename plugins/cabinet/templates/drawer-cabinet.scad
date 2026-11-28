// Drawer cabinet: a wood carcass with a back and drawers on slides.
use <cgeocad/core.scad>
use <cgeocad/cabinet.scad>

// Width (mm)
width = 600;        // [300:10:1200]
// Depth (mm)
depth = 500;        // [300:10:700]
// Height (mm)
height = 700;       // [200:10:1200]
drawers = 4;        // [1:1:8]
slide = "roller";   // [roller, ball]
pull = "bar";       // [bar, edge, recessed, none]
joint = "screws";   // [screws, confirmat, dowels]
panel = 18;         // [12, 15, 16, 18, 19, 22, 25]

cgeocad_cabinet(width, depth, height, t = panel, joint = joint)
  cgeocad_cabinet_back()
    cgeocad_cabinet_drawers(drawers, slide = slide, front = pull, joint = joint, id = "drawers", flush = true);
