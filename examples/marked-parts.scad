// A wall shelf with marks of the CgeoCAD core library: parts, sheets,
// hardware, a unit with fields, an opening, a warning and a note.
// The marks have no effect on the geometry. CgeoCAD reads them for the parts
// list, the unit card and the checks.
use <cgeocad/core.scad>

width = 600;         // [300:10:1200]
depth = 200;         // [120:10:300]
brackets = 2;        // [2:1:4]
thickness = 18;      // [12, 15, 18]
box = true;

shelf();

module bracket() cgeocad_part("Shelf bracket", make = "print", size = [depth - 10, 30, 150])
  color("#4e8fd6") difference() {
    union() {
      cube([depth - 10, 30, 6]);
      translate([0, 0, -150]) cube([6, 30, 150]);
      translate([6, 0, -6]) rotate([90, 0, 0]) mirror([0, 0, 1]) linear_extrude(30)
        polygon([[0, 0], [depth - 40, 0], [0, -120]]);
    }
    for (z = [-40, -120]) translate([-1, 15, z]) rotate([0, 90, 0]) cylinder(d = 5, h = 8, $fn = 16);
    translate([depth / 2, 15, -1]) cylinder(d = 4.5, h = 8, $fn = 16);
  }

// The unit "shelf": a click on the shelf shows these fields. CgeoCAD gives
// the values of the unit to cgeocad_value(). Call it inside a module: a
// top-level assignment does not see the values.
module shelf() cgeocad_unit("shelf", [["brackets", "2:1:4", brackets], ["width", "300:10:1200", width]]) {
  n = cgeocad_value("shelf", "brackets", brackets);
  w = cgeocad_value("shelf", "width", width);
  if ((w - 60) / (n - 1) > 600) cgeocad_warn("span", "The span between the brackets is more than 600 mm. Add a bracket");
  cgeocad_note("wall", "Use wall plugs that suit the wall");
  // brackets, with two screws in the wall and one in the shelf each
  for (i = [0 : n - 1]) translate([0, 30 + i * (w - 90) / (n - 1), 0]) {
    bracket();
    for (z = [-40, -120]) translate([6, 15, z]) rotate([0, -90, 0]) cgeocad_screw(5, 60);
    translate([depth / 2, 15, 0]) cgeocad_screw(4, 16);
  }
  cgeocad_hardware("wall-plug-8", "Wall plug 8 mm", qty = 2 * n);
  // the shelf board, with a hole for the hook bolt
  translate([0, 0, 6]) color("#c8a165") cgeocad_sheet([depth, w, thickness], str("ply-", thickness))
    difference() { cube([depth, w, thickness]); translate([depth - 30, w / 2, -1]) cylinder(d = 6.5, h = thickness + 2, $fn = 16); }
  // a box on the shelf, with an opening that a tray fills
  if (box) translate([20, 40, 6 + thickness]) {
    color("#7f6a4f") {
      cgeocad_sheet([depth - 40, 6, 120], "ply-6");
      translate([0, 154, 0]) cgeocad_sheet([depth - 40, 6, 120], "ply-6");
      translate([0, 6, 0]) cgeocad_sheet([depth - 40, 148, 6], "ply-6");
    }
    translate([0, 6, 6]) cgeocad_opening([depth - 40, 148, 114], "wood", thick = 6, front = "x+") tray();
  }
  // a bolt, a nut and a washer that hold a hook under the shelf
  translate([depth - 30, w / 2, 6]) {
    translate([0, 0, thickness]) rotate([180, 0, 0]) cgeocad_bolt(6, 40);
    translate([0, 0, -1.2]) cgeocad_washer(6);
    translate([0, 0, -6.2]) cgeocad_nut(6);
  }
}

// A tray that takes the size of the opening it is in.
module tray() {
  o = cgeocad_opening_get("size", [100, 100, 50]);
  if (cgeocad_opening_get("mount", "none") == "none") cgeocad_note("tray-alone", "The tray has no opening. It uses its own size");
  cgeocad_part("Tray", make = "print", size = [o[0] - 2, o[1] - 2, 40])
    color("#e15759") translate([1, 1, 0]) difference() {
      cube([o[0] - 2, o[1] - 2, 40]);
      translate([2, 2, 2]) cube([o[0] - 6, o[1] - 6, 40]);
    }
}
