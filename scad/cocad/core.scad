// CoCAD core library. See PLAN.md section 5.
//
// A mark is a small background (%) text in the model tree. OpenSCAD keeps it
// in the CSG tree and leaves it out of the geometry. CoCAD reads the marks and
// makes the parts list, the units and the checks from them.
//
// Mark text: cocad:<version>:<kind>?key=value;key=value
// The reserved characters % ; = | " \ ? and the control characters in a value
// are written as %XX. All other characters stay as they are.
//
// Use it with: use <cocad/core.scad>

// ---------------------------------------------------------------------------
// Private helpers. Names that start with "_cocad_" are not part of the API.

function _cocad_hex(n) = let (h = "0123456789ABCDEF") str(h[floor(n / 16)], h[n % 16]);
function _cocad_bad(c) = ord(c) < 32 || c == "%" || c == ";" || c == "=" || c == "|"
  || c == "\"" || c == "\\" || c == "?";
function _cocad_join(v, i = 0) = i >= len(v) ? "" : str(v[i], _cocad_join(v, i + 1));
function _cocad_esc(v) = let (s = str(v))
  len([for (c = s) if (_cocad_bad(c)) 1]) == 0 ? s
  : _cocad_join([for (c = s) _cocad_bad(c) ? str("%", _cocad_hex(ord(c))) : c]);
function _cocad_data(v, i = 0) = i >= len(v) ? ""
  : str(i ? ";" : "", v[i][0], "=", _cocad_esc(v[i][1]), _cocad_data(v, i + 1));
function _cocad_find(list, key, default) =
  let (m = [for (v = list) if (v[0] == key) v[1]]) len(m) ? m[0] : default;

// ---------------------------------------------------------------------------
// Marks

// cocad_mark: writes one mark into the model tree. It has no geometry. Use it
// in plugin libraries. The kind of a plugin mark is "<plugin>/<name>".
// Values:
//   kind  text. Core kinds: part, sheet, hardware, unit, field, warn, note.
//   data  list of [key, value]. The value can be a number, a text, a bool or a list.
// Example:
//   cocad_mark("slotted-angle/angle", [["units", 7]]);
module cocad_mark(kind, data = []) {
  %linear_extrude(height = 0.001) text(str("cocad:1:", kind, "?", _cocad_data(data)), size = 0.001);
}

// cocad_mark_text: gives the text that cocad_mark() writes, for tests and for
// your own checks.
// Values:
//   kind  text, the mark kind.
//   data  list of [key, value].
// Example:
//   echo(cocad_mark_text("note", [["code", "a"], ["text", "b; c"]]));   // "cocad:1:note?code=a;text=b%3B c"
function cocad_mark_text(kind, data = []) = str("cocad:1:", kind, "?", _cocad_data(data));

// ---------------------------------------------------------------------------
// Parts

// cocad_part: names the children as one part of your own (O26). The parts
// list counts equal parts with the same name and size.
// Values:
//   name  text, the name in the parts list.
//   make  "buy", "cut", "print" or "own". Only "print" parts go to the print plate.
//   size  optional, a number or a list, for example [100, 40, 3].
//   data  optional list of [key, value] with more facts.
// Example:
//   cocad_part("Cable clip", make = "print") cube([20, 10, 5]);
module cocad_part(name, make = "print", size = undef, data = []) {
  cocad_mark("part", concat([["name", name], ["make", make]], is_undef(size) ? [] : [["size", size]], data));
  children();
}

// cocad_sheet: a flat part, for example a panel of plywood. The smallest of the
// three values is the thickness, in any direction. The sheet plugin cuts it.
// Without children it is a plain box from [0, 0, 0] to size. Children replace
// the box, for holes and cut-outs. The mark keeps the size of the full sheet.
// Values:
//   size      [x, y, z] in mm.
//   material  text, for example "ply-18" or "osb-12".
// Example:
//   cocad_sheet([600, 400, 18], "ply-18");
//   cocad_sheet([600, 400, 18], "ply-18") difference() { cube([600, 400, 18]); translate([300, 200, -1]) cylinder(d = 35, h = 20); }
module cocad_sheet(size, material) {
  cocad_mark("sheet", [["size", size], ["material", material]]);
  if ($children) children(); else cube(size);
}

// ---------------------------------------------------------------------------
// Hardware. Small parts to buy, with simple geometry. The axis is +z.

// cocad_bolt_head: gives the size of the hex head of a bolt or a nut for a
// thread d: [width across flats, height of a bolt head, height of a nut].
// Values:
//   d  thread diameter in mm, for example 8 for M8.
// Example:
//   echo(cocad_bolt_head(8));   // [13, 5.3, 6.5]
function cocad_bolt_head(d) = d == 8 ? [13, 5.3, 6.5] : d == 6 ? [10, 4, 5]
  : d == 5 ? [8, 3.5, 4] : d == 4 ? [7, 2.8, 3.2] : d == 10 ? [16, 6.4, 8]
  : [1.5 * d + 1, 0.65 * d, 0.8 * d];

// cocad_bolt: a hex bolt. The shank goes from z = 0 to z = l, the head is
// under z = 0. One row "Bolt Md x l" in the parts list.
// Values:
//   d  thread diameter in mm.
//   l  length of the shank in mm.
// Example:
//   cocad_bolt(8, 16);
module cocad_bolt(d, l) {
  h = cocad_bolt_head(d);
  cocad_mark("hardware", [["key", str("bolt-m", d, "x", l)], ["name", str("Bolt M", d, " x ", l)],
    ["qty", 1], ["make", "buy"], ["type", "bolt"], ["d", d], ["l", l]]);
  color("#9aa0a6") union() {
    translate([0, 0, -h[1]]) cylinder(d = h[0] / cos(30), h = h[1], $fn = 6);
    cylinder(d = d, h = l, $fn = 16);
  }
}

// cocad_nut: a hex nut from z = 0 up. One row "Nut Md" in the parts list.
// Values:
//   d  thread diameter in mm.
// Example:
//   translate([0, 0, 3]) cocad_nut(8);
module cocad_nut(d) {
  h = cocad_bolt_head(d);
  cocad_mark("hardware", [["key", str("nut-m", d)], ["name", str("Nut M", d)],
    ["qty", 1], ["make", "buy"], ["type", "nut"], ["d", d]]);
  color("#9aa0a6") difference() {
    cylinder(d = h[0] / cos(30), h = h[2], $fn = 6);
    translate([0, 0, -1]) cylinder(d = d, h = h[2] + 2, $fn = 16);
  }
}

// cocad_washer: a flat washer from z = 0 up: inside d + 0.4, outside 2 d,
// thickness 0.2 d. One row "Washer Md" in the parts list.
// Values:
//   d  thread diameter in mm.
// Example:
//   cocad_washer(8);
module cocad_washer(d) {
  cocad_mark("hardware", [["key", str("washer-m", d)], ["name", str("Washer M", d)],
    ["qty", 1], ["make", "buy"], ["type", "washer"], ["d", d]]);
  color("#9aa0a6") difference() {
    cylinder(d = 2 * d, h = 0.2 * d, $fn = 24);
    translate([0, 0, -1]) cylinder(d = d + 0.4, h = 0.2 * d + 2, $fn = 16);
  }
}

// cocad_screw: a countersunk wood screw. The head face is at z = 0, the tip
// at z = l. The length includes the head. One row "Screw d x l".
// Values:
//   d  diameter in mm.
//   l  length in mm.
// Example:
//   cocad_screw(4, 30);
module cocad_screw(d, l) {
  cocad_mark("hardware", [["key", str("screw-", d, "x", l)], ["name", str("Screw ", d, " x ", l)],
    ["qty", 1], ["make", "buy"], ["type", "screw"], ["d", d], ["l", l]]);
  color("#c8a95a") union() {
    cylinder(d1 = 2 * d, d2 = d, h = d / 2, $fn = 16);
    cylinder(d = d, h = l - d, $fn = 12);
    translate([0, 0, l - d]) cylinder(d1 = d, d2 = 0.2 * d, h = d, $fn = 12);
  }
}

// cocad_hardware: a row of the parts list without geometry, for example a
// pack of slide screws. The mark has "geometry=none": it owns no geometry.
// Values:
//   key   text, the same key gives the same row.
//   name  text, the name in the parts list.
//   qty   number of pieces.
//   size  optional: a text such as "M8 x 16", or numbers such as [500, 45].
//         The parts list shows it next to the name.
// Example:
//   cocad_hardware("slide-screws", "Screws for one pair of slides", qty = 12);
module cocad_hardware(key, name, qty = 1, size = undef) {
  cocad_mark("hardware", concat(
    [["key", key], ["name", name], ["qty", qty], ["make", "buy"], ["geometry", "none"]],
    is_undef(size) ? [] : [["size", size]]));
}

// ---------------------------------------------------------------------------
// Units, values and settings

// cocad_value: the value of a field of a unit. CoCAD gives the values as
// $cocad_values = [[id, key, value], ...]. Without a value it gives the default.
// Call it inside a module: a top-level assignment does not see the values,
// because OpenSCAD sets the -D values after the top-level assignments.
// Values:
//   id       text, the id of the unit.
//   key      text, the key of the field.
//   default  the value of the code.
// Example:
//   count = cocad_value("bay_1", "count", 2);
function cocad_value(id, key, default) = is_undef($cocad_values) ? default
  : let (m = [for (v = $cocad_values) if (v[0] == id && v[1] == key) v[2]]) len(m) ? m[0] : default;

// cocad_setting: a plugin setting or a profile value. CoCAD gives them as
// $cocad_settings = [[plugin, key, value], ...]. Without one it gives the default.
// Values:
//   plugin   text, the plugin id, for example "slotted-angle".
//   key      text, for example "step".
//   default  the default of the library.
// Example:
//   step = cocad_setting("slotted-angle", "step", 19.05);
function cocad_setting(plugin, key, default) = is_undef($cocad_settings) ? default
  : let (m = [for (v = $cocad_settings) if (v[0] == plugin && v[1] == key) v[2]]) len(m) ? m[0] : default;

// cocad_unit: a thing that the user can click and change (O33). It writes one
// "unit" mark and one "field" mark for each field, then the children. A unit
// with id "" is no unit: only the children. Ids must be unique in a model. A
// module that makes units inside a unit uses str(id, "_", n).
// Values:
//   id      text, the unit id. The same id is the key in the .yml.
//   fields  list of [key, type, default]. type: "1:1:6" (min:step:max),
//           "a,b,c" (choice), "bool" or "text".
// Example:
//   cocad_unit("bay_1", [["count", "1:1:4", 2], ["fill", "shelf,drawers", "shelf"]])
//     cube([100, 100, cocad_value("bay_1", "count", 2) * 50]);
module cocad_unit(id, fields = []) {
  if (id == "") children();
  else {
    cocad_mark("unit", [["id", id]]);
    for (f = fields) cocad_mark("field", [["id", id], ["key", f[0]], ["type", f[1]], ["default", f[2]],
      ["value", cocad_value(id, f[0], f[2])]]);
    children();
  }
}

// ---------------------------------------------------------------------------
// Opening (O39). A module with room inside it sets the opening for its
// children. A module that fills the room reads it with cocad_opening_get().

// cocad_opening_version: the version of the opening standard of this library.
// Values: none.
// Example:
//   echo(cocad_opening_version());   // 1
function cocad_opening_version() = 1;

// cocad_opening: gives the opening to the children. The children start at
// the low corner of the opening.
// Values:
//   size   [width, depth, height] inside, in mm.
//   mount  "hole" (steel with holes), "wood" (screw into a panel) or "none".
//   lines  for "hole": list of [x side, y side, hole line, step, z0, kinds],
//          one for each post. The opening box is between the inner faces of
//          the post flanges. x side 0 is the post at x = 0, 1 the post at
//          x = width. y side 0 is the post at y = 0, 1 the post at y = depth.
//          The holes of a line are in the post flange that lies on the side
//          face of the opening (x = 0 or x = width). A bolt through them goes
//          along x. hole line: the distance in mm of the hole centers from
//          the face y = 0 (y side 0) or y = depth (y side 1) of the opening.
//          Hole k is at the height z0 + k * step in the opening (z0 can be
//          negative). kinds: the hole kinds by k modulo 4, for example
//          ["along", "round", "along", "across"]. See docs/plan/opening-lines.md.
//   thick  for "wood": the panel thickness in mm.
//   front  the open side: "x-", "x+", "y-" or "y+".
//   keep   list of boxes [[min], [max]] in the opening that a fill must leave free,
//          for example the bolt ends of joints on the post holes. They count for
//          the box behind too.
//   behind optional, undef or a box [[min], [max]] in the coordinates of the
//          opening: the larger room behind the flanges of a steel frame. A steel
//          frame gives it, a wood cabinet does not. A fill uses it when it is
//          there. See docs/plan/opening-lines.md.
// Example:
//   cocad_opening([500, 400, 300], "wood", thick = 18) my_drawers();
module cocad_opening(size, mount = "none", lines = [], thick = 0, front = "y-", keep = [], behind = undef) {
  $cocad_opening = [["version", cocad_opening_version()], ["size", size], ["mount", mount],
    ["lines", lines], ["thick", thick], ["front", front], ["keep", keep], ["behind", behind]];
  children();
}

// cocad_opening_get: reads one key of the opening of the parent. Keys:
// version, size, mount, lines, thick, front, keep, behind (undef when the
// opening has no box behind).
// Values:
//   key      text, the key.
//   default  the value when there is no opening.
// Example:
//   o = cocad_opening_get("size", [500, 500, 300]);
function cocad_opening_get(key, default = undef) = is_undef($cocad_opening) ? default
  : _cocad_find($cocad_opening, key, default);

// ---------------------------------------------------------------------------
// Checks (O36). They belong to the nearest marked part or unit above them.

// cocad_warn: a design warning, for example a shelf that does not fit.
// Values:
//   code  text, a short code, for example "shelf-fit".
//   text  text for the user.
// Example:
//   if (w > 1000) cocad_warn("shelf-long", "The shelf is longer than 1000 mm");
module cocad_warn(code, text) { cocad_mark("warn", [["code", code], ["text", text]]); }

// cocad_note: a design note, for example an advice.
// Values:
//   code  text, a short code.
//   text  text for the user.
// Example:
//   cocad_note("wall", "Fix a tall rack to the wall");
module cocad_note(code, text) { cocad_mark("note", [["code", code], ["text", text]]); }
