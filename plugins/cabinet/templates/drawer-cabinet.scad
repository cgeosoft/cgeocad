// Drawer cabinet: a wood carcass with a back and drawers on slides.
use <cocad/core.scad>
use <cocad/cabinet.scad>

width = 600;        // [300:10:1200]
depth = 500;        // [300:10:700]
height = 700;       // [200:10:1200]
drawers = 4;        // [1:1:8]
slide = "roller";   // [roller, ball]
pull = "bar";       // [bar, edge, recessed, none]
joint = "screws";   // [screws, confirmat, dowels]
panel = 18;         // [12, 15, 16, 18, 19, 22, 25]

cocad_cabinet(width, depth, height, t = panel, joint = joint)
  cocad_cabinet_back()
    cocad_cabinet_drawers(drawers, slide = slide, front = pull, joint = joint, id = "drawers", flush = true);
