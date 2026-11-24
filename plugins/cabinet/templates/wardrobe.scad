// Wardrobe: a wood carcass with a back, two doors and a divider. Left: drawers under two shelves.
// Right: a hanging rail under a shelf.
use <cocad/core.scad>
use <cocad/cabinet.scad>

width = 1000;       // [600:10:1600]
depth = 600;        // [400:10:700]
height = 2000;      // [1200:10:2400]
drawers = 2;        // [0:1:4]
drawer_zone = 500;  // [200:10:800]
joint = "confirmat"; // [screws, confirmat, dowels]
doors = true;

module rail() {
  s = cocad_opening_get("size", [400, 500, 1500]);
  translate([0, s[1] / 2, s[2] - 60]) rotate([0, 90, 0])
    cocad_part("Wardrobe rail", "buy", size = [20, 20, s[0]]) translate([10, 10, 0]) cylinder(d = 20, h = s[0], $fn = 32);
}

module inside() {
  cocad_cabinet_divider(joint = joint) {
    cocad_cabinet_shelf(drawer_zone) {
      if (drawers > 0) cocad_cabinet_drawers(drawers, joint = joint, id = "wardrobe_drawers");
      cocad_cabinet_shelf(round((height - drawer_zone) / 2));
    }
    cocad_cabinet_shelf(height - 350, first = "below") rail();
  }
}

cocad_cabinet(width, depth, height, joint = joint)
  cocad_cabinet_back()
    if (doors) cocad_cabinet_door(2) inside(); else inside();
