// Drawer cabinet for the example project: a wood carcass with drawers.
use <cgeocad/core.scad>
use <cgeocad/cabinet.scad>

// Width (mm)
width = 500;        // [300:10:1200]
// Depth (mm)
depth = 400;        // [300:10:700]
// Height (mm)
height = 500;       // [200:10:1200]
drawers = 3;        // [1:1:8]

cgeocad_cabinet(width, depth, height, t = 18, joint = "screws")
  cgeocad_cabinet_back()
    cgeocad_cabinet_drawers(drawers, slide = "roller", front = "bar", joint = "screws",
      id = "drawers", flush = true);
