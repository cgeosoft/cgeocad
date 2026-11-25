// Drawer cabinet for the example project: a wood carcass with drawers.
use <cocad/core.scad>
use <cocad/cabinet.scad>

width = 500;        // [300:10:1200]
depth = 400;        // [300:10:700]
height = 500;       // [200:10:1200]
drawers = 3;        // [1:1:8]

cocad_cabinet(width, depth, height, t = 18, joint = "screws")
  cocad_cabinet_back()
    cocad_cabinet_drawers(drawers, slide = "roller", front = "bar", joint = "screws",
      id = "drawers", flush = true);
