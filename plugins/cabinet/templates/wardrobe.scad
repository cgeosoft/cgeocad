// Wardrobe: a wood carcass with a back, two doors and a divider. Left: drawers under two shelves.
// Right: a hanging rail under a shelf.
use <cgeocad/core.scad>
use <cgeocad/cabinet.scad>

// Width (mm)
width = 1000;       // [600:10:1600]
// Depth (mm)
depth = 600;        // [400:10:700]
// Height (mm)
height = 2000;      // [1200:10:2400]
drawers = 2;        // [0:1:4]
// Drawer zone (mm)
drawer_zone = 500;  // [200:10:800]
joint = "confirmat"; // [screws, confirmat, dowels]
doors = true;

module rail() {
  s = cgeocad_opening_get("size", [400, 500, 1500]);
  translate([0, s[1] / 2, s[2] - 60]) rotate([0, 90, 0])
    cgeocad_part("Wardrobe rail", "buy", size = [20, 20, s[0]]) translate([10, 10, 0]) cylinder(d = 20, h = s[0], $fn = 32);
}

module inside() {
  cgeocad_cabinet_divider(joint = joint) {
    cgeocad_cabinet_shelf(drawer_zone) {
      if (drawers > 0) cgeocad_cabinet_drawers(drawers, joint = joint, id = "wardrobe_drawers");
      cgeocad_cabinet_shelf(round((height - drawer_zone) / 2));
    }
    cgeocad_cabinet_shelf(height - 350, first = "below") rail();
  }
}

cgeocad_cabinet(width, depth, height, joint = joint)
  cgeocad_cabinet_back()
    if (doors) cgeocad_cabinet_door(2) inside(); else inside();
