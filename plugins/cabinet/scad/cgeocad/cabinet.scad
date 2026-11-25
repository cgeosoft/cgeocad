// <cgeocad/cabinet.scad>: wood furniture and fills for any opening. Plugin `cabinet` 0.1.0.
// A carcass gives an opening (cgeocad_opening). A fill (drawers, trays, cases, shelf, divider, back, door) reads the
// opening of its parent and works in a steel opening (mount "hole"), a wood opening (mount "wood") or alone.
// All panels are cgeocad_sheet parts. All bought parts are hardware rows or bought parts. Printed parts have
// make = "print". So a parts list and a sheet cut plan come from the marks alone.
// This library uses only the core library <cgeocad/core.scad>. It does not know other plugins.
//
// Frame of a fill: the fill turns the opening so that its front is at y = 0, the width is along x and z is up.
// Steel opening: the fill takes the side faces of the opening (x = 0 and x = width) as the faces of the post
// flanges. The hole line of a post is the distance of its holes from the front face (y side 0) or from the back
// face (y side 1). The hole k is at z0 + k * step. This is the definition of the key "lines" of the core library
// (`cgeocad_opening` in core.scad). The spacers start at the post flange and keep out of the keep boxes of the opening.
use <cgeocad/core.scad>

// ---------------------------------------------------------------------------------------------------------------
// Data

// Value of a key in a list of [key, value].
function _cab_k(v, key, dflt = undef) = let (m = [for (e = v) if (e[0] == key) e[1]]) len(m) ? m[0] : dflt;

// The two built-in slide types. The same values are in data/slides.yml.
function _cab_slides() = [
  [["type", "roller"], ["name", "Drawer slide, roller, part extension"], ["side", 12.5], ["height", 35], ["under", 3],
   ["lengths", [250, 300, 350, 400, 450, 500, 550, 600]], ["loss", [[550, 86]]], ["full", false], ["load", 20], ["extra", 3]],
  [["type", "ball"], ["name", "Drawer slide, ball bearing, full extension"], ["side", 12.7], ["height", 45], ["under", 0],
   ["lengths", [250, 300, 350, 400, 450, 500, 550, 600]], ["loss", []], ["full", true], ["load", undef], ["extra", 3]]];

// cgeocad_cabinet_slide_data: the data of a slide type, a list of [key, value].
// Values: type: "roller", "ball", the type of a slide in the setting cgeocad_setting("cabinet", "slides", [...]),
//   or a data list (then the function gives it back). Keys of the data: type, name, side (gap on each side of the
//   drawer, mm), height, under (slide bottom under the drawer bottom), lengths, loss ([[length, loss of extension]]),
//   full (full extension), load (kg or undef), extra (cabinet depth at least length + extra).
// Example: echo(cgeocad_cabinet_slide_data("ball"));
function cgeocad_cabinet_slide_data(type = "roller") = is_list(type) ? type
  : let (all = concat(_cab_slides(), cgeocad_setting("cabinet", "slides", [])),
         m = [for (s = all) if (_cab_k(s, "type") == type) s]) len(m) ? m[len(m) - 1] : undef;

// cgeocad_cabinet_hinge_data: the data of the 35 mm cup hinge, a list of [key, value]. The same values are in data/hinges.yml.
// Values: none. The setting cgeocad_setting("cabinet", "hinge", [[key, value], ...]) changes single keys.
//   Keys: cup (mm), cup_depth (11 to 13), hole_line (37), spacing (32), cup_edge (door edge to cup edge).
// Example: echo(cgeocad_cabinet_hinge_data());
function cgeocad_cabinet_hinge_data() = concat(cgeocad_setting("cabinet", "hinge", []),
  [["type", "cup-35"], ["name", "Hinge, cup 35 mm, with mounting plate"], ["cup", 35], ["cup_depth", 12],
   ["hole_line", 37], ["spacing", 32], ["cup_edge", 4]]);

// cgeocad_cabinet_material: the material name of a sheet of thickness t, for the sheet cut plan.
// Values: t (mm), base (the setting "material" of the plugin, default "ply").
// Example: cgeocad_sheet([500, 300, 18], cgeocad_cabinet_material(18));
function cgeocad_cabinet_material(t, base = undef) = str(is_undef(base) ? cgeocad_setting("cabinet", "material", "ply") : base, "-", t);

// Travel of a slide of length l: [travel, known]. A loss that the data does not give is not known (a note).
function _cab_travel(s, l, given) = !is_undef(given) ? [given, true]
  : _cab_k(s, "full", false) ? [l, true]
  : let (all = _cab_k(s, "loss", []), m = [for (e = all) if (e[0] == l) e[1]])
    len(m) ? [l - m[0], true] : [l - (len(all) ? all[0][1] : round(l / 4)), false];

// cgeocad_cabinet_pull_depth: how far a pull stands out of the front face (mm).
// Values: type: "bar" (30), "edge" (20), "recessed" or "none" (0).
// Example: echo(cgeocad_cabinet_pull_depth("edge"));
function cgeocad_cabinet_pull_depth(type) = type == "bar" ? 30 : type == "edge" ? 20 : 0;

// Whole numbers in a text such as "1, 3". A list or a number stays as it is.
function _cab_ints(s) = is_list(s) ? s : is_num(s) ? [s] : _cab_ints_r(str(s), 0, 0, false, []);
function _cab_ints_r(s, i, n, inn, acc) = i >= len(s) ? (inn ? concat(acc, [n]) : acc)
  : let (c = ord(s[i])) (c >= 48 && c <= 57) ? _cab_ints_r(s, i + 1, n * 10 + c - 48, true, acc)
  : _cab_ints_r(s, i + 1, 0, false, inn ? concat(acc, [n]) : acc);
function _cab_has(v, x) = len([for (e = v) if (e == x) 1]) > 0;

// ---------------------------------------------------------------------------------------------------------------
// Opening

// World to fill frame (front at y = 0). f: front of the opening, ws: its size.
function _cab_w2l(f, ws, p) = f == "y+" ? [ws[0] - p[0], ws[1] - p[1], p[2]]
  : f == "x-" ? [ws[1] - p[1], p[0], p[2]] : f == "x+" ? [p[1], ws[0] - p[0], p[2]] : p;
function _cab_box_w2l(f, ws, k) = let (a = _cab_w2l(f, ws, k[0]), b = _cab_w2l(f, ws, k[1]))
  [[for (i = [0 : 2]) min(a[i], b[i])], [for (i = [0 : 2]) max(a[i], b[i])]];

// The opening of the parent in the frame of the fill. own: the size when there is no opening.
function _cab_ctx(own) = let (
  s = cgeocad_opening_get("size", undef), has = !is_undef(s), ws = has ? s : own,
  f = has ? cgeocad_opening_get("front", "y-") : "y-",
  ls = (f == "x-" || f == "x+") ? [ws[1], ws[0], ws[2]] : ws,
  lines = [for (q = has ? cgeocad_opening_get("lines", []) : [])
    let (c = _cab_w2l(f, ws, [q[0] * ws[0], q[1] * ws[1], 0]))
    [c[0] > ls[0] / 2 ? 1 : 0, c[1] > ls[1] / 2 ? 1 : 0, q[2], q[3], q[4], q[5]]],
  keep = [for (k = has ? cgeocad_opening_get("keep", []) : []) _cab_box_w2l(f, ws, k)],
  bh = has ? cgeocad_opening_get("behind", undef) : undef)
  [["has", has], ["size", ls], ["wsize", ws], ["front", f], ["mount", has ? cgeocad_opening_get("mount", "none") : "none"],
   ["lines", lines], ["thick", has ? cgeocad_opening_get("thick", 0) : 0], ["keep", keep],
   ["behind", is_undef(bh) ? undef : _cab_box_w2l(f, ws, bh)]];

// The opening without its keep boxes, for a fill whose spacers share the bolts of the panel plugs, and without its
// box behind when the fill does not use it.
function _cab_shared(c, shared, behind = true) = [for (e = c) e[0] == "keep" && shared ? ["keep", []]
  : e[0] == "behind" && !behind ? ["behind", undef] : e];

// Gaps of a carcass in the box behind: behind the upright rail flanges (y) and over the nuts on the flat rail
// flanges (z). The front of the fill is flush with the front plane of the steel: as far in front of the opening
// (y = 0) as the box behind starts behind it. A tray plate starts _cab_plate_front() behind the front plane.
function _cab_gap_y() = 0.5;
function _cab_gap_z() = 1;
function _cab_plate_front() = 4;

// Places the children (made in the frame of the fill) into the opening of the parent.
module _cab_place(c) {
  f = _cab_k(c, "front"); ws = _cab_k(c, "wsize");
  if (f == "y+") multmatrix([[-1, 0, 0, ws[0]], [0, -1, 0, ws[1]], [0, 0, 1, 0]]) children();
  else if (f == "x-") multmatrix([[0, 1, 0, 0], [-1, 0, 0, ws[1]], [0, 0, 1, 0]]) children();
  else if (f == "x+") multmatrix([[0, -1, 0, ws[0]], [1, 0, 0, 0], [0, 0, 1, 0]]) children();
  else children();
}

// Free box: the opening less the keep boxes. Each keep box moves the one face that keeps the most volume.
function _cab_vol(b) = max(0, b[1][0] - b[0][0]) * max(0, b[1][1] - b[0][1]) * max(0, b[1][2] - b[0][2]);
function _cab_hit(b, k, e = 0.001) = k[0][0] < b[1][0] - e && k[1][0] > b[0][0] + e && k[0][1] < b[1][1] - e
  && k[1][1] > b[0][1] + e && k[0][2] < b[1][2] - e && k[1][2] > b[0][2] + e;
function _cab_cut(b, k) = let (o = [
    [[b[0][0], b[0][1], k[1][2]], b[1]], [b[0], [b[1][0], b[1][1], k[0][2]]],
    [[k[1][0], b[0][1], b[0][2]], b[1]], [b[0], [k[0][0], b[1][1], b[1][2]]],
    [[b[0][0], k[1][1], b[0][2]], b[1]], [b[0], [b[1][0], k[0][1], b[1][2]]]],
  v = [for (x = o) _cab_vol(x)], i = [for (j = [0 : 5]) if (v[j] == max(v)) j][0]) o[i];
function _cab_free(b, keep, i = 0) = i >= len(keep) ? b : _cab_free(_cab_hit(b, keep[i]) ? _cab_cut(b, keep[i]) : b, keep, i + 1);

// Keep boxes for a part of the opening: moved by -o and clipped to [0, s].
function _cab_keep_in(keep, o, s) = [for (k = keep) let (a = k[0] - o, b = k[1] - o)
  if (_cab_hit([[0, 0, 0], s], [a, b])) [[for (i = [0 : 2]) max(0, a[i])], [for (i = [0 : 2]) min(s[i], b[i])]]];

// Gives a wood opening of size s at o (fill frame) to the children.
module _cab_sub(c, o, s) {
  translate(o) cgeocad_opening(s, "wood", [], _cab_k(c, "thick"), "y-", _cab_keep_in(_cab_k(c, "keep"), o, s)) children();
}

// ---------------------------------------------------------------------------------------------------------------
// Sheets, holes and joints

// Turns +z to the axis direction d (a unit vector along x, y or z).
module _cab_dir(d) {
  if (d[0] > 0.5) rotate([0, 90, 0]) children(); else if (d[0] < -0.5) rotate([0, -90, 0]) children();
  else if (d[1] > 0.5) rotate([-90, 0, 0]) children(); else if (d[1] < -0.5) rotate([90, 0, 0]) children();
  else if (d[2] < -0.5) rotate([180, 0, 0]) children(); else children();
}
// One drilled hole: from p along d, diameter dd, length l.
module _cab_hole(p, d, dd, l) { translate(p) _cab_dir(d) translate([0, 0, -0.01]) cylinder(d = dd, h = l + 0.02, $fn = 16); }

// A panel at o with size s. holes: [[p, d, diameter, length]] and cuts: [[min, size]], both in the frame of o.
module _cab_sheet(o, s, mat, holes = [], cuts = []) {
  translate(o) if (len(holes) + len(cuts) == 0) cgeocad_sheet(s, mat);
  else cgeocad_sheet(s, mat) difference() {
    cube(s);
    translate(-o) { for (h = holes) _cab_hole(h[0], h[1], h[2], h[3]); for (c = cuts) translate(c[0]) cube(c[1]); }
  }
}

// Joint data of one fastener: [diameter in A, length in A, diameter in B, length in B, length of the fastener].
// A joint j = [q, d, ta, tb]: the fastener goes along d through panel A (thickness ta) and stops in panel B
// at the depth tb that B gives. q is the face between A and B.
function _cab_screw_l(ta, tb) = let (l = min(ta <= 12 ? 30 : 40, floor((ta + tb - 3) / 5) * 5)) max(l, ta + 5);
function _cab_jspec(kind, ta, tb) = kind == "confirmat" ? [7, ta, 5, 50 - ta, 50]
  : kind == "dowels" ? let (a = min(round(ta * 0.6), 12)) [8, a, 8, 35 - a, 35]
  : let (l = _cab_screw_l(ta, tb)) [ta <= 12 ? 4 : 4.5, ta, ta <= 12 ? 2.5 : 3, l - ta, l];
// Holes of a list of joints in panel A and in panel B.
function _cab_holes_a(js, kind) = [for (j = js) let (s = _cab_jspec(kind, j[2], j[3])) [j[0] - j[1] * s[1], j[1], s[0], s[1]]];
function _cab_holes_b(js, kind) = [for (j = js) let (s = _cab_jspec(kind, j[2], j[3])) [j[0], j[1], s[2], s[3]]];
// The fasteners of a list of joints. Screws have geometry; confirmat screws and dowels are hardware rows.
module _cab_fasteners(js, kind) {
  for (j = js) let (s = _cab_jspec(kind, j[2], j[3])) {
    if (kind == "confirmat") cgeocad_hardware("confirmat-7x50", "Confirmat screw 7 x 50");
    else if (kind == "dowels") cgeocad_hardware("dowel-8x35", "Wood dowel 8 x 35");
    else translate(j[0] - j[1] * j[2]) _cab_dir(j[1]) cgeocad_screw(j[2] <= 12 ? 3.5 : 4, s[4]);
  }
}
// Places along an edge from a to b: at inset from each end, not more than gap apart.
function _cab_jpos(a, b, inset = 40, gap = 250) = let (l = b - a) l < 2 * inset + 10 ? [a + l / 2]
  : let (n = max(2, ceil((l - 2 * inset) / gap) + 1)) [for (i = [0 : n - 1]) a + inset + i * (l - 2 * inset) / (n - 1)];

// ---------------------------------------------------------------------------------------------------------------
// Pulls

// cgeocad_cabinet_pull: one printed pull, made = "print". The pull lies in [0, size]. Its back face (the mount face)
// is at y = depth, and it stands out to y = 0. A recessed pull is an insert for a cut-out of the front: it lies in
// [0, length] x [0, t] x [0, height], with its face at y = 0.
// Values: type: "bar", "edge" or "recessed". length (mm, along x). t: front thickness (for "recessed").
//   Screw holes: bar and edge pulls have two, at cgeocad_cabinet_pull_holes(type, length).
// Example: cgeocad_cabinet_pull("bar", 128);
module cgeocad_cabinet_pull(type = "bar", length = 128, t = 18) {
  L = length; h = _cab_pull_h(type); d = type == "recessed" ? t : cgeocad_cabinet_pull_depth(type);
  cgeocad_part(str("Pull, ", type, ", ", L, " mm"), "print", size = [L, d, h],
             data = concat([["pull", type]], type == "recessed" ? [["fits", "cut-out"]] : [])) {
    if (type == "bar") difference() {
      union() {
        for (x = [12, L - 12]) translate([x, 8, 8]) rotate([-90, 0, 0]) cylinder(d = 10, h = d - 8, $fn = 24);
        hull() for (x = [5, L - 5]) translate([x, 5, 8]) sphere(d = 10, $fn = 24);
      }
      for (x = cgeocad_cabinet_pull_holes(type, L)) translate([x + L / 2, d + 0.01, 8]) rotate([90, 0, 0]) cylinder(d = 3, h = 12, $fn = 12);
    } else if (type == "edge") difference() {
      union() { translate([0, d - 3, 0]) cube([L, 3, h]); translate([0, 0, h - 3]) cube([L, d, 3]); cube([L, 3, h - 6]); translate([0, 0, h - 12]) cube([L, 3, 12]); }
      for (x = cgeocad_cabinet_pull_holes(type, L)) translate([x + L / 2, d + 0.01, h / 2]) rotate([90, 0, 0]) cylinder(d = 3, h = 4, $fn = 12);
    } else difference() {
      cube([L, d, h]);
      translate([3, -0.01, 3]) cube([L - 6, d - 3, h - 6]);
    }
  }
}
function _cab_pull_h(type) = type == "bar" ? 16 : type == "edge" ? 25 : 30;
// cgeocad_cabinet_pull_holes: x of the screw holes of a pull, from its middle.
// Values: type, length (mm). A recessed pull has no screws.
// Example: echo(cgeocad_cabinet_pull_holes("bar", 128));
function cgeocad_cabinet_pull_holes(type, length) = type == "bar" ? [-(length - 24) / 2, (length - 24) / 2]
  : type == "edge" ? [-(length / 2 - 15), length / 2 - 15] : [];

// A pull on a front: the front face at y = yf, the middle at x = cx, the bottom of the pull at zb.
// Screws go from y = yf + tf (the inner face) to the pull through panels of total thickness tf. ft: the front.
module _cab_front_pull(type, L, cx, yf, zb, tf, ft) {
  d = cgeocad_cabinet_pull_depth(type);
  if (type == "recessed") translate([cx - L / 2, yf, zb]) cgeocad_cabinet_pull("recessed", L, ft);
  else if (type == "bar" || type == "edge") {
    translate([cx - L / 2, yf - d, zb]) cgeocad_cabinet_pull(type, L);
    for (x = cgeocad_cabinet_pull_holes(type, L)) translate([cx + x, yf + tf, zb + _cab_pull_h(type) / 2]) _cab_dir([0, -1, 0]) cgeocad_screw(3.5, floor((tf + 10) / 5) * 5);
  }
}
// Holes for the screws of a pull, in the panels between yf and yf + tf.
function _cab_pull_holes_at(type, L, cx, yf, zb, tf) = [for (x = cgeocad_cabinet_pull_holes(type, L))
  [[cx + x, yf + tf, zb + _cab_pull_h(type) / 2], [0, -1, 0], 4, tf]];

// ---------------------------------------------------------------------------------------------------------------
// Carcass

// cgeocad_cabinet: a wood carcass: two sides, a top and a bottom between the sides. It gives the inside as an
// opening with mount = "wood" and front = "y-" to the children. The joints are screws, confirmat screws or dowels:
// the module drills the holes in both panels and gives one hardware row for each fastener.
// Values: w, d, h (outside size, mm), t (panel thickness), joint ("screws", "confirmat", "dowels"), material
//   (default cgeocad_cabinet_material(t)), inset (fasteners from each end, mm), gap (fasteners not more than gap apart).
// Example: cgeocad_cabinet(600, 500, 700) cgeocad_cabinet_drawers(4);
module cgeocad_cabinet(w, d, h, t = 18, joint = "screws", material = undef, inset = 50, gap = 250) {
  m = is_undef(material) ? cgeocad_cabinet_material(t) : material;
  ys = _cab_jpos(0, d, inset, gap);
  jl = [for (z = [t / 2, h - t / 2], y = ys) [[t, y, z], [1, 0, 0], t, w - 2 * t]];
  jr = [for (z = [t / 2, h - t / 2], y = ys) [[w - t, y, z], [-1, 0, 0], t, w - 2 * t]];
  cgeocad_mark("cabinet/carcass", [["size", [w, d, h]], ["t", t], ["joint", joint]]);
  _cab_sheet([0, 0, 0], [t, d, h], m, _cab_holes_a(jl, joint));
  _cab_sheet([w - t, 0, 0], [t, d, h], m, _cab_holes_a(jr, joint));
  for (z = [0, h - t]) _cab_sheet([t, 0, z], [w - 2 * t, d, t], m,
    _cab_holes_b([for (j = concat(jl, jr)) if (abs(j[0][2] - (z + t / 2)) < 0.01) j], joint));
  _cab_fasteners(concat(jl, jr), joint);
  translate([t, 0, t]) cgeocad_opening([w - 2 * t, d, h - 2 * t], "wood", [], t, "y-", []) children();
}

// Carcass of a fill in a steel opening or alone: two sides, and between them four flat stretchers
// (style "stretchers") or a bottom and a top panel (style "panels"). In a steel opening, printed spacers on
// the post holes hold the sides. L: layout from _cab_frame().
module _cab_carcass(c, L, tc, joint, style = "stretchers") {
  F = _cab_k(L, "free"); xi = _cab_k(L, "xi"); xr = _cab_k(L, "xr"); sp = _cab_k(L, "spacer");
  y0 = F[0][1]; y1 = F[1][1]; z0 = F[0][2]; z1 = F[1][2]; m = cgeocad_cabinet_material(tc);
  st = min(100, (y1 - y0) / 3);
  strs = style == "panels" ? [[y0, y1, z0], [y0, y1, z1 - tc]]
    : [[y0, y0 + st, z0], [y1 - st, y1, z0], [y0, y0 + st, z1 - tc], [y1 - st, y1, z1 - tc]];
  inset = style == "panels" ? 50 : 25;
  jl = [for (s = strs, y = _cab_jpos(s[0], s[1], inset)) [[xi, y, s[2] + tc / 2], [1, 0, 0], tc, xr - xi]];
  jr = [for (s = strs, y = _cab_jpos(s[0], s[1], inset)) [[xr, y, s[2] + tc / 2], [-1, 0, 0], tc, xr - xi]];
  sps = [for (side = [0, 1]) _cab_k(L, side ? "holes_r" : "holes_l")];
  sh = [for (side = [0, 1]) [for (p = sps[side], dz = [-10, 10])
    [[side ? xr : xi, p[0], p[1] + dz], [side ? 1 : -1, 0, 0], 4, tc]]];
  cgeocad_mark("cabinet/carcass", [["size", [xr - xi + 2 * tc, y1 - y0, z1 - z0]], ["t", tc], ["joint", joint], ["style", style]]);
  _cab_sheet([xi - tc, y0, z0], [tc, y1 - y0, z1 - z0], m, concat(_cab_holes_a(jl, joint), sh[0]));
  _cab_sheet([xr, y0, z0], [tc, y1 - y0, z1 - z0], m, concat(_cab_holes_a(jr, joint), sh[1]));
  for (s = strs) _cab_sheet([xi, s[0], s[2]], [xr - xi, s[1] - s[0], tc], m,
    _cab_holes_b([for (j = concat(jl, jr)) if (abs(j[0][2] - (s[2] + tc / 2)) < 0.01 && j[0][1] > s[0] && j[0][1] < s[1]) j], joint));
  _cab_fasteners(concat(jl, jr), joint);
  // spacers: printed blocks from the post flange to the side, a bolt through the post hole, two screws from inside
  ls = _cab_k(c, "size");
  for (side = [0, 1], p = sps[side]) let (b = _cab_spacer_box(side, ls, F, sp, p))
    if (side) translate([ls[0], 0, 0]) mirror([1, 0, 0]) _cab_spacer(b[1][0] - b[0][0], p, tc);
    else _cab_spacer(b[1][0] - b[0][0], p, tc);
}

// Bolt length for a spacer of length sl: the longest of the list whose end stays 0.5 mm in the spacer.
function _cab_spacer_bolt(sl) = let (w = 0.2 * 8, l = [for (x = [10, 12, 16, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80])
  if (x - w - 1.5 <= sl - 0.5) x]) len(l) ? l[len(l) - 1] : 10;

// One spacer on the left post (side 0): the post flange is at x = -1.5 to 0, the carcass side starts at x = sl.
// An M8 bolt with a washer goes from the outside through the post hole into a nut in a pocket of the spacer.
module _cab_spacer(sl, p, tc) {
  w = 0.2 * 8; hb = cgeocad_bolt_head(8); l = is_undef($_cab_sbolt) ? _cab_spacer_bolt(sl) : $_cab_sbolt; x0 = -1.5 - w; xn = x0 + l - hb[2];
  translate([0, p[0] - 12, p[1] - 20]) cgeocad_part("Spacer block", "print", size = [sl, 24, 40]) difference() {
    cube([sl, 24, 40]);
    translate([-0.01, 12, 20]) rotate([0, 90, 0]) cylinder(d = 8.5, h = sl + 0.02, $fn = 24);
    translate([xn - 0.2, 12, 20]) rotate([0, 90, 0]) cylinder(d = hb[0] / cos(30) + 0.4, h = sl - xn + 0.21, $fn = 6);
    for (dz = [-10, 10]) translate([sl + 0.01, 12, 20 + dz]) rotate([0, -90, 0]) cylinder(d = 3, h = min(12, sl - 1), $fn = 12);
  }
  translate([x0, p[0], p[1]]) rotate([0, 90, 0]) { cgeocad_bolt(8, l); cgeocad_washer(8); }
  translate([xn, p[0], p[1]]) rotate([0, 90, 0]) cgeocad_nut(8);
  for (dz = [-10, 10]) translate([sl + tc, p[0], p[1] + dz]) rotate([0, -90, 0]) cgeocad_screw(4, tc + 10);
}

// The box of a spacer on side 0 or 1 at [y, z]: from the post flange (the side face of the opening) to the
// carcass side at the free box F, 24 mm wide and 40 mm high. sp: the spacer length from F.
function _cab_spacer_box(side, ls, F, sp, p) = side
  ? [[F[1][0] - sp, p[0] - 12, p[1] - 20], [ls[0], p[0] + 12, p[1] + 20]]
  : [[0, p[0] - 12, p[1] - 20], [F[0][0] + sp, p[0] + 12, p[1] + 20]];
// Spacer places [y, z] on one side (0 left, 1 right) of a steel opening: on round holes (else along slots),
// the first and the last that a spacer of 24 x 40 mm can use: in the opening, with its screws on the carcass side
// in the free box F, out of the keep boxes (only the first when they are closer than 40 mm).
function _cab_spacer_pts(lines, side, ls, F, sp, keep, zr = undef) = let (
  pts = [for (q = lines) if (q[0] == side) let (y = q[1] ? ls[1] - q[2] : q[2])
    if (y - 12 >= 0 && y + 12 <= ls[1] && y - 5 >= F[0][1] && y + 5 <= F[1][1])
    let (free = function (z) len([for (k = keep) if (_cab_hit(_cab_spacer_box(side, ls, F, sp, [y, z]), k)) 1]) == 0,
         zs = _cab_hole_zs(q, (is_undef(zr) ? F[0][2] : zr[0]) + 20, (is_undef(zr) ? F[1][2] : zr[1]) - 20, free))
    if (len(zs)) for (z = zs[len(zs) - 1] - zs[0] >= 40 ? [zs[0], zs[len(zs) - 1]] : [zs[0]]) [y, z]])
  pts;
function _cab_hole_zs(q, lo, hi, free) = let (z0 = q[4], s = q[3], k0 = ceil((lo - z0) / s), k1 = floor((hi - z0) / s),
    ks = k1 < k0 ? [] : [k0 : k1], kind = function (k) q[5][((k % 4) + 4) % 4],
    r = [for (k = ks) if (kind(k) == "round" && free(z0 + k * s)) z0 + k * s],
    a = [for (k = ks) if (kind(k) == "along" && free(z0 + k * s)) z0 + k * s])
  len(r) ? r : a;

// Layout of the frame of a fill: free box, inner faces xi and xr of the carcass or the opening, inner bottom and top.
// In a steel opening with a box behind, the carcass takes y and z from the box behind (less the gaps) and x
// from the opening: the spacers start at the post flanges, the side faces of the opening, and reach at least to
// the box behind.
function _cab_frame(c, tc, sp, room = [0, 0]) = let (
  ls = _cab_k(c, "size"), m = _cab_k(c, "mount"), kp = _cab_k(c, "keep"), Fo = _cab_free([[0, 0, 0], ls], kp),
  B = m == "hole" ? _cab_k(c, "behind") : undef, bh = !is_undef(B),
  Fb = bh ? _cab_free([[B[0][0], B[0][1] + _cab_gap_y(), B[0][2] + _cab_gap_z()],
    [B[1][0], B[1][1] - _cab_gap_y(), B[1][2] - _cab_gap_z()]], kp) : Fo,
  F = bh ? [[Fo[0][0], Fb[0][1], Fb[0][2]], [Fo[1][0], Fb[1][1], Fb[1][2]]] : Fo,
  // with a box behind, the spacers are at least as long as the room between the post flange and the free box behind
  car = m != "wood", spl = m == "hole" ? (bh ? max(sp, Fb[0][0] - Fo[0][0], Fo[1][0] - Fb[1][0]) : sp) : 0,
  xi = car ? F[0][0] + spl + tc : F[0][0], xr = car ? F[1][0] - spl - tc : F[1][0],
  zr = [Fo[0][2], Fo[1][2]],
  hl = m == "hole" ? _cab_spacer_pts(_cab_k(c, "lines"), 0, ls, F, spl, kp, zr) : [],
  hr = m == "hole" ? _cab_spacer_pts(_cab_k(c, "lines"), 1, ls, F, spl, kp, zr) : [])
  [["free", F], ["behind", bh], ["front", bh ? -B[0][1] : F[0][1]], ["carcass", car], ["xi", xi], ["xr", xr],
   ["zb", car ? F[0][2] + tc : F[0][2]],
   ["zt", car ? F[1][2] - tc : F[1][2]], ["spacer", spl], ["holes_l", hl], ["holes_r", hr],
   ["ok", _cab_vol(F) > 0 && xr - xi > room[0] && F[1][2] - F[0][2] > room[1]],
   ["fixed", m != "hole" || (len(hl) > 0 && len(hr) > 0)]];

// Rows of a slide fill: [slide bottom, height] for n rows from zlo to zhi, fewer when n do not fit.
function _cab_rows(zlo, zhi, n, under, cl, hmin) = n < 1 ? []
  : let (h = floor((zhi - zlo - n * under - (n - 1) * cl) / n)) h >= hmin ? [for (i = [0 : n - 1]) [zlo + i * (h + under + cl), h]]
  : _cab_rows(zlo, zhi, n - 1, under, cl, hmin);

// ---------------------------------------------------------------------------------------------------------------
// Slides

// cgeocad_cabinet_slide: one drawer slide (both members as one part, make = "buy"), from its data.
// It lies in [0, side] x [0, length] x [0, height]. The channel is on the side x = side, or x = 0 when inner = false.
// Values: data (a type name or a data list, see cgeocad_cabinet_slide_data), length (mm, one of the lengths of the data).
// Example: cgeocad_cabinet_slide("roller", 550);
module cgeocad_cabinet_slide(data = "roller", length = 550, inner = true) {
  s = cgeocad_cabinet_slide_data(data); t = _cab_k(s, "side"); h = _cab_k(s, "height");
  cgeocad_part(str(_cab_k(s, "name"), ", ", length, " mm"), "buy", size = [t, length, h],
             data = [["slide", _cab_k(s, "type")], ["length", length]]) difference() {
    cube([t, length, h]);
    translate([inner ? t / 2 : -0.01, -0.01, h * 0.25]) cube([t / 2 + 0.01, length + 0.02, h * 0.5]);
  }
}

// One slide fill (drawers or trays) in the fill frame. kind: "box" or "tray".
module _cab_slide_fill(c, kind, n, sdata, front, pulled, joint, wall, ft, tc, sp, cl, pull_len, travel, hmin, content, opts) {
  s = cgeocad_cabinet_slide_data(sdata);
  ftype = kind == "tray" && front == "recessed" ? "edge" : front;
  pr = _cab_k(opts, "flush", false) ? 0 : cgeocad_cabinet_pull_depth(ftype); ftk = kind == "box" ? ft : 0;
  side = _cab_k(s, "side"); sh = _cab_k(s, "height"); un = _cab_k(s, "under");
  L = _cab_frame(c, tc, sp, [2 * side + 2 * wall + 30, 2 * tc + 2 * cl + 40]);
  F = _cab_k(L, "free"); xi = _cab_k(L, "xi"); xr = _cab_k(L, "xr"); bh = _cab_k(L, "behind"); yfr = _cab_k(L, "front");
  ls = _cab_k(c, "size");
  // behind: the slides start behind the room of a drawer front (a tray keeps the same room)
  ys = yfr + pr + (bh ? (kind == "box" ? ft : _cab_k(opts, "front_t", 18)) : ftk);
  lens = [for (l = _cab_k(s, "lengths")) if (l <= F[1][1] - ys - _cab_k(s, "extra", 3)) l];
  sl = len(lens) ? max(lens) : 0;
  bl = kind == "box" && !is_undef(_cab_k(opts, "box_len")) ? min(sl, _cab_k(opts, "box_len")) : sl;
  // the rows stay in the opening, so that the boxes slide out over the front rails
  rows = _cab_rows(max(_cab_k(L, "zb"), 0) + cl, min(_cab_k(L, "zt"), ls[2]) - cl, n, un, cl, max(hmin, sh - un, 40));
  tr = _cab_travel(s, sl, travel);
  bw = xr - xi - 2 * side;
  what = kind == "box" ? "drawers" : "trays";
  err = !_cab_k(L, "ok") ? ["no-room", str("The opening is too small for ", what)]
    : sl == 0 ? ["no-slide", str("The opening is too shallow for the shortest slide (", min(_cab_k(s, "lengths")), " mm)")]
    : len(rows) == 0 ? ["too-low", str("The opening is too low for one row of ", what)]
    : !_cab_k(L, "fixed") ? ["no-holes", str("The posts have no hole for the spacers of the ", what)]
    : len(rows) < n ? ["count", str("Only ", len(rows), " of ", n, " ", what, " fit in the opening")] : undef;
  stop = !is_undef(err) && err[0] != "count";
  cgeocad_mark(str("cabinet/", what), [["count", stop ? 0 : len(rows)], ["mount", _cab_k(c, "mount")], ["slide", _cab_k(s, "type")],
    ["length", sl], ["travel", tr[0]], ["inside", xr - xi], ["side", side]]);
  if (!is_undef(err)) cgeocad_warn(str(what, "-", err[0]), err[1]);
  if (!stop) {
    if (!tr[1]) cgeocad_note("slide-travel", str("The travel of this slide at ", sl, " mm is not known. ", tr[0], " mm is used. Give the travel"));
    if (_cab_k(c, "mount") == "wood" && _cab_k(c, "thick") > 0 && _cab_k(c, "thick") < 16)
      cgeocad_note("slide-screws", str("Slide screws of 16 mm need panels of 16 mm or more. The panel is ", _cab_k(c, "thick"), " mm"));
    if (_cab_k(L, "carcass")) _cab_carcass(c, L, tc, joint);
    cgeocad_hardware("screw-4x16", "Screw 4 x 16 for slides", 12 * len(rows));
    for (i = [0 : len(rows) - 1]) {
      zs = rows[i][0]; h = rows[i][1];
      translate([xi, ys, zs]) cgeocad_cabinet_slide(s, sl, true);
      translate([xr - side, ys, zs]) cgeocad_cabinet_slide(s, sl, false);
      translate([0, _cab_has(pulled, i + 1) ? -tr[0] : 0, 0]) {
        if (kind == "box") _cab_box(i + 1, xi + side, xr - side, yfr, ys, bl, zs + un, h, xi, xr, wall, ft, ftype, pr, joint, pull_len, s, tr[0]);
        else _cab_tray(i + 1, xi + side, xr - side, yfr, bh ? yfr + pr + _cab_plate_front() : ys, sl, zs + un, h, ftype, pr, tr[0], content, opts, s);
      }
    }
  }
}

// One drawer box with its front and pull. x from bx0 to bx1, front face of the front at yf0 + pr, box from ys.
module _cab_box(i, bx0, bx1, yf0, ys, l, zb, h, xi, xr, bt, ft, ptype, pr, joint, pull_len, s, travel) {
  m = cgeocad_cabinet_material(bt); mf = cgeocad_cabinet_material(ft); yb = ys + l;
  zz = _cab_jpos(zb, zb + h, min(20, h / 4));
  jc = [for (y = [ys + bt / 2, yb - bt / 2], z = zz) each [[[bx0 + bt, y, z], [1, 0, 0], bt, bx1 - bx0], [[bx1 - bt, y, z], [-1, 0, 0], bt, bx1 - bx0]]];
  cx = (bx0 + bx1) / 2; fw = xr - xi - 2;
  pl = min(pull_len, fw - 40); pt = pl >= 40 ? ptype : "none";
  pzb = pt == "bar" ? zb + h / 2 - 8 : pt == "edge" ? zb + h - 27 : zb + h - 40;
  pt2 = pt == "recessed" && h < 50 ? "none" : pt;
  jf = [for (x = [cx - (bx1 - bx0) / 4, cx + (bx1 - bx0) / 4]) [[x, ys, zb + h / 4], [0, -1, 0], bt, ft]];
  ph = _cab_pull_holes_at(pt2, pl, cx, yf0 + pr, pzb, ft + bt);
  rc = pt2 == "recessed" ? [[[cx - pl / 2, yf0 + pr - 0.01, pzb], [pl, ft + 0.02, _cab_pull_h("recessed")]]] : [];
  cgeocad_mark("cabinet/drawer", [["index", i], ["width", bx1 - bx0], ["depth", l], ["height", h], ["inside", xr - xi],
    ["side", _cab_k(s, "side")], ["slide", _cab_k(s, "type")], ["travel", travel], ["pull", pt2]]);
  _cab_sheet([bx0, ys, zb], [bt, l, h], m, _cab_holes_a([for (j = jc) if (j[1][0] > 0) j], joint));
  _cab_sheet([bx1 - bt, ys, zb], [bt, l, h], m, _cab_holes_a([for (j = jc) if (j[1][0] < 0) j], joint));
  _cab_sheet([bx0 + bt, ys, zb], [bx1 - bx0 - 2 * bt, bt, h], m,
    concat(_cab_holes_b([for (j = jc) if (j[0][1] < ys + bt) j], joint), _cab_holes_a(jf, "screws"), [for (q = ph) [q[0], q[1], q[2], bt]]));
  _cab_sheet([bx0 + bt, yb - bt, zb], [bx1 - bx0 - 2 * bt, bt, h], m, _cab_holes_b([for (j = jc) if (j[0][1] > ys + bt) j], joint));
  _cab_sheet([bx0 + bt, ys + bt, zb], [bx1 - bx0 - 2 * bt, l - 2 * bt, bt], m);
  _cab_fasteners(jc, joint);
  _cab_sheet([xi + 1, yf0 + pr, zb], [fw, ft, h], mf,
    concat(_cab_holes_b(jf, "screws"), [for (q = ph) [q[0] - [0, bt, 0], q[1], q[2], ft]]), rc);
  _cab_fasteners(jf, "screws");
  _cab_front_pull(pt2, pl, cx, yf0 + pr, pzb, ft + bt, ft);
}

// One tray: a plate on the slides, a printed pull at its front edge and the content on it.
module _cab_tray(i, x0, x1, yf0, ys, l, zb, h, ptype, pr, travel, content, opts, s) {
  pt = _cab_k(opts, "plate", 12); tw = floor((x1 - x0) / 10) * 10; tl = max(10, min(l, round((travel - 4) / 10) * 10));
  px = (x0 + x1) / 2 - tw / 2; cx = (x0 + x1) / 2;
  pl = min(_cab_k(opts, "pull_len", 128), tw - 20); ptp = pl >= 40 ? ptype : "none";
  ph = [for (x = cgeocad_cabinet_pull_holes(ptp, pl)) [[cx + x, ys - 0.01, zb + 6 + _cab_pull_h(ptp) / 2 - 8], [0, 1, 0], 2.5, 15]];
  cgeocad_mark("cabinet/tray", [["index", i], ["width", tw], ["length", tl], ["height", h], ["content", content],
    ["side", _cab_k(s, "side")], ["slide", _cab_k(s, "type")], ["travel", travel]]);
  _cab_sheet([px, ys, zb], [tw, tl, pt], cgeocad_cabinet_material(pt), ph);
  if (ptp != "none") {
    translate([cx - pl / 2, ys - pr, zb - 2]) cgeocad_cabinet_pull(ptp, pl);
    for (q = ph) translate([q[0][0], ys - 10, q[0][2]]) _cab_dir([0, 1, 0]) cgeocad_screw(3.5, 25);
  }
  top = zb + h; zp = zb + pt;
  if (content == "grid") _cab_grid(px, ys, zp, tw, tl, top - zp, _cab_k(opts, "grid", 42), _cab_k(opts, "tile", 5));
  else if (content == "spools") _cab_spools(px, ys, zp, tw, tl, top - zp, _cab_k(opts, "spool", [200, 68]), i);
}

// Grid content: printed baseplate tiles of pitch g, at most tile x tile cells each, on the plate.
module _cab_grid(x0, y0, z, w, l, hh, g, tile) {
  cols = floor((w - 2) / g); rows = floor((l - 2) / g);
  gx = x0 + w / 2 - cols * g / 2; gy = y0 + 2;
  if (cols < 1 || rows < 1) cgeocad_note("grid-small", str("The tray is too small for one grid cell of ", g, " mm"));
  else {
    bins = floor((hh - 5) / 7);
    cgeocad_note("grid-bins", str("Grid ", cols, " x ", rows, " cells of ", g, " mm. Bins up to ", bins, " units of 7 mm"));
    for (tc = [0 : tile : cols - 1], tr = [0 : tile : rows - 1]) {
      tw = min(tile, cols - tc); td = min(tile, rows - tr);
      translate([gx + tc * g, gy + tr * g, z]) cgeocad_part(str("Grid baseplate ", tw, " x ", td), "print", size = [tw * g, td * g, 5],
          data = [["cells", [tw, td]], ["pitch", g]]) difference() {
        cube([tw * g, td * g, 5]);
        for (a = [0 : tw - 1], b = [0 : td - 1]) translate([a * g + 1.5, b * g + 1.5, 1]) cube([g - 3, g - 3, 5]);
      }
    }
  }
}

// Spool content: two printed cradle bars across the plate for each row of spools. The spools show as background.
module _cab_spools(x0, y0, z, w, l, hh, sp, i) {
  R = sp[0] / 2; sw = sp[1]; gap = 4; bw = 12; bh = 15; half = 50;
  per = floor((w - gap) / (sw + gap)); rows = l >= 2 * sp[0] + gap + 2 ? 2 : l >= sp[0] + 2 ? 1 : 0;
  need = bh + sqrt(R * R - half * half) + R;
  if (per < 1 || rows < 1) cgeocad_note("spools-small", "The tray is too small for one spool");
  else {
    if (need > hh) cgeocad_note("spools-high", str("The spools need ", ceil(need), " mm over the plate. The tray has ", floor(hh), " mm"));
    for (r = [0 : rows - 1]) {
      yc = y0 + R + 1 + r * (sp[0] + gap);
      for (q = [-1, 1]) translate([x0, yc + q * (half + bw / 2) - bw / 2, z]) cgeocad_part("Spool cradle bar", "print", size = [w, bw, bh]) cube([w, bw, bh]);
      xs = x0 + w / 2 - (per * (sw + gap) - gap) / 2;
      for (k = [0 : per - 1]) %translate([xs + k * (sw + gap), yc, z + bh + sqrt(R * R - half * half)]) rotate([0, 90, 0]) cylinder(r = R, h = sw, $fn = 48);
    }
  }
}

// Unit wrapper: a unit with the values count, pull and front when id is not "".
module _cab_unit(id, count, pull, front, maxc) {
  if (id == "") children();
  else cgeocad_unit(id, [["count", str("1:1:", maxc), count], ["pull", "text", pull], ["front", "bar,edge,recessed,none", front]]) children();
}

// ---------------------------------------------------------------------------------------------------------------
// Fills

// cgeocad_cabinet_drawers: box drawers on slides, for any opening. In a steel opening (mount "hole") the drawers
// bring their own carcass, held by printed spacers on the round holes of the posts. In a wood opening the slides
// screw to the panels. Without an opening the drawers use their own size, with a carcass, and give a note.
// The drawers share the height. When fewer than count fit, the fill makes the ones that fit and gives one warning.
// The drawer box is the inside width less 2 x the side value of the slide wide. Its length is the slide length.
// Values: count, slide ("roller", "ball" or data), front (pull type: "bar", "edge", "recessed", "none"),
//   pull (the open drawers, 1 is the lowest: "1,3" or [1, 3]), id (unit id with the values count, pull, front),
//   size (own size without an opening), joint ("screws", "confirmat", "dowels"), wall (box panels), front_t,
//   carcass_t, spacer (spacer length in a steel opening), clear (gap between drawers), pull_len, travel (mm, undef:
//   from the slide data), flush (false: the front stands back by the depth of the pull, so the pull stays in the
//   opening; true: the front is at the front of the opening and the pull stands out of it), shared (false: the fill
//   keeps out of the keep boxes of the opening; true: it does not, so that a spacer can use the post hole of a panel
//   plug, with one longer bolt through the panel, the plug, the post and the spacer), spacer_bolt (length of the
//   M8 bolt of a spacer, mm; undef: the longest that ends 0.5 mm in the spacer), behind (true: in a steel opening
//   with a box behind, the carcass is in that box: behind the upright rail flanges and over the nuts on the flat
//   rail flanges, and the fronts are flush with the front plane of the steel; false: the carcass stays in the
//   opening), box_len (length of the drawer box, mm; undef: the slide length).
// Example: cgeocad_cabinet(600, 500, 700) cgeocad_cabinet_drawers(4, slide = "ball", front = "edge");
module cgeocad_cabinet_drawers(count = 2, slide = "roller", front = "bar", pull = "", id = "", size = [500, 550, 400],
    joint = "screws", wall = 12, front_t = 18, carcass_t = 12, spacer = 16, clear = 3, pull_len = 128, travel = undef,
    flush = false, shared = false, spacer_bolt = undef, behind = true, box_len = undef) {
  c = _cab_shared(_cab_ctx(size), shared, behind);
  $_cab_sbolt = spacer_bolt;
  n = id == "" ? count : cgeocad_value(id, "count", count);
  fr = id == "" ? front : cgeocad_value(id, "front", front);
  pu = id == "" ? pull : cgeocad_value(id, "pull", pull);
  _cab_unit(id, count, is_list(pull) ? str(pull) : pull, front, 8) {
    if (!_cab_k(c, "has")) cgeocad_note("no-opening", str("Drawers without an opening use their own size ", size));
    _cab_place(c) _cab_slide_fill(c, "box", n, slide, fr, _cab_ints(pu), joint, wall, front_t, carcass_t, spacer, clear,
      pull_len, travel, 40, "none", [["flush", flush], ["box_len", box_len]]);
  }
}

// cgeocad_cabinet_trays: plates on slides, for any opening, the same as cgeocad_cabinet_drawers but with a plate and no
// box. The plate is the part that comes out at full travel (to the nearest 10 mm) and as wide as the box to 10 mm.
// content: "grid" (printed baseplate tiles of the grid, 42 mm by default), "spools" (two printed cradle bars for each
// row of spools; the spools show as background) or "none".
// Values: count, content, grid (pitch, mm), tile (largest tile in cells), spool ([diameter, width]), slide, front
//   ("bar", "edge", "none"; "recessed" gives "edge"), pull, id, size, joint, plate (thickness), carcass_t, spacer,
//   clear, pull_len, travel, flush, shared, spacer_bolt, behind (as for cgeocad_cabinet_drawers), front_t (with a box
//   behind: the slides start front_t behind the front plane, as behind a drawer front; the plate starts 4 mm
//   behind it).
// Example: cgeocad_cabinet(600, 600, 500) cgeocad_cabinet_trays(3, "grid");
module cgeocad_cabinet_trays(count = 2, content = "grid", grid = 42, tile = 5, spool = [200, 68], slide = "roller",
    front = "bar", pull = "", id = "", size = [500, 550, 400], joint = "screws", plate = 12, carcass_t = 12,
    spacer = 16, clear = 3, pull_len = 128, travel = undef, flush = false, shared = false, spacer_bolt = undef,
    behind = true, front_t = 18) {
  c = _cab_shared(_cab_ctx(size), shared, behind);
  $_cab_sbolt = spacer_bolt;
  n = id == "" ? count : cgeocad_value(id, "count", count);
  fr = id == "" ? front : cgeocad_value(id, "front", front);
  pu = id == "" ? pull : cgeocad_value(id, "pull", pull);
  R = spool[0] / 2;
  hmin = content == "spools" ? ceil(plate + 15 + sqrt(R * R - 2500) + R + 1) : content == "grid" ? plate + 5 + 7 : 40;
  _cab_unit(id, count, is_list(pull) ? str(pull) : pull, front, 8) {
    if (!_cab_k(c, "has")) cgeocad_note("no-opening", str("Trays without an opening use their own size ", size));
    _cab_place(c) _cab_slide_fill(c, "tray", n, slide, fr, _cab_ints(pu), joint, 0, 0, carcass_t, spacer, clear,
      pull_len, travel, hmin, content, [["plate", plate], ["grid", grid], ["tile", tile], ["spool", spool], ["pull_len", pull_len], ["flush", flush],
        ["front_t", front_t]]);
  }
}

// cgeocad_cabinet_cases: tool cases on edge, side by side in a rack: a bottom and a top panel with rails between
// the cases. In a steel opening the rack has its own sides on spacers; in a wood opening the rails screw to the
// floor and the top of the opening. The cases are the user's own parts (make = "own"). A note gives their size.
// Values: count, rail (rail width, mm), rail_h (rail height), clear (over the case), min_t (thinnest case),
//   pull (the cases that are out, 1 is the left one), id, size, joint, panel_t, spacer, shared, spacer_bolt, behind
//   (as for cgeocad_cabinet_drawers).
// Example: cgeocad_cabinet(800, 500, 400) cgeocad_cabinet_cases(5);
module cgeocad_cabinet_cases(count = 4, rail = 12, rail_h = 12, clear = 3, min_t = 40, pull = "", id = "",
    size = [600, 500, 350], joint = "screws", panel_t = 12, spacer = 16, shared = false, spacer_bolt = undef,
    behind = true) {
  c = _cab_shared(_cab_ctx(size), shared, behind);
  $_cab_sbolt = spacer_bolt;
  n = id == "" ? count : cgeocad_value(id, "count", count);
  pu = _cab_ints(id == "" ? pull : cgeocad_value(id, "pull", pull));
  _cab_unit(id, count, is_list(pull) ? str(pull) : pull, "none", 12) {
    if (!_cab_k(c, "has")) cgeocad_note("no-opening", str("Cases without an opening use their own size ", size));
    _cab_place(c) {
      L = _cab_frame(c, panel_t, spacer, [rail * 2 + min_t, 2 * panel_t + 2 * rail_h + 50]);
      F = _cab_k(L, "free"); xi = _cab_k(L, "xi"); xr = _cab_k(L, "xr"); zb = _cab_k(L, "zb"); zt = _cab_k(L, "zt");
      fit = max(0, floor((xr - xi - rail) / (min_t + 2 + rail)));
      k = min(n, fit); cw = k > 0 ? (xr - xi - rail * (k + 1)) / k : 0;
      dep = F[1][1] - F[0][1] - 10; ch = zt - zb - clear;
      err = !_cab_k(L, "ok") || ch < 2 * rail_h + 50 || fit < 1 ? ["no-room", "The opening is too small for cases"]
        : !_cab_k(L, "fixed") ? ["no-holes", "The posts have no hole for the spacers of the cases"]
        : k < n ? ["count", str("Only ", k, " of ", n, " cases fit in the opening")] : undef;
      stop = !is_undef(err) && err[0] != "count";
      cgeocad_mark("cabinet/cases", [["count", stop ? 0 : k], ["mount", _cab_k(c, "mount")], ["case", [round(dep), floor(ch), floor(cw - 2)]]]);
      if (!is_undef(err)) cgeocad_warn(str("cases-", err[0]), err[1]);
      if (!stop) {
        cgeocad_note("case-size", str("Each case: up to ", round(dep), " x ", floor(ch), " x ", floor(cw - 2), " mm (length x height x thickness)"));
        if (_cab_k(L, "carcass")) _cab_carcass(c, L, panel_t, joint, "panels");
        m = cgeocad_cabinet_material(panel_t);
        for (top = [false, true], r = [0 : k]) {
          x = xi + r * (cw + rail);
          _cab_sheet([x, F[0][1], top ? zt - rail_h : zb], [rail, F[1][1] - F[0][1], rail_h], m);
        }
        cgeocad_hardware("screw-3.5x25", "Screw 3.5 x 25 for rails", 2 * 3 * (k + 1));
        for (i = [0 : k - 1]) translate([xi + rail + i * (cw + rail) + 1, F[0][1] + 2 - (_cab_has(pu, i + 1) ? 0.8 * dep : 0), zb])
          cgeocad_part("Tool case", "own", size = [cw - 2, dep, ch]) cube([cw - 2, dep, ch]);
      }
    }
  }
}

// cgeocad_cabinet_shelf: a loose shelf on four shelf pins, in a wood opening. Children: the first goes below the
// shelf and the second above it, as wood openings. With one child, first = "above" puts it above.
// Values: z (top of the shelf from the floor of the opening, mm; undef: the middle), t, setback (from the front),
//   gap (to each side), material, first ("below" or "above").
// Example: cgeocad_cabinet(600, 400, 900) cgeocad_cabinet_shelf(400) { cgeocad_cabinet_drawers(2); cgeocad_cabinet_shelf(); }
module cgeocad_cabinet_shelf(z = undef, t = 18, setback = 20, gap = 1, material = undef, first = "below") {
  c = _cab_ctx([500, 400, 600]); ls = _cab_k(c, "size");
  zt = is_undef(z) ? round((ls[2] + t) / 2) : z;
  m = is_undef(material) ? cgeocad_cabinet_material(t) : material;
  if (!_cab_k(c, "has")) cgeocad_note("no-opening", "A shelf without an opening uses its own size");
  if (zt - t < 0 || zt > ls[2] || ls[1] <= setback) cgeocad_warn("shelf-fit", str("The shelf at ", zt, " mm is not in the opening"));
  else _cab_place(c) {
    _cab_sheet([gap, setback, zt - t], [ls[0] - 2 * gap, ls[1] - setback, t], m);
    cgeocad_hardware("shelf-pin-5", "Shelf pin 5 mm", 4);
    if ($children > 0) {
      below = $children > 1 || first == "below";
      if (below) _cab_sub(c, [0, 0, 0], [ls[0], ls[1], zt - t]) children(0);
      else _cab_sub(c, [0, 0, zt], [ls[0], ls[1], ls[2] - zt]) children(0);
      if ($children > 1) _cab_sub(c, [0, 0, zt], [ls[0], ls[1], ls[2] - zt]) children(1);
    }
  }
}

// cgeocad_cabinet_divider: an upright panel from the floor to the top of a wood opening. Two fasteners at the top
// and two at the bottom go into its edges. Children: the first goes left of it, the second right of it.
// Values: x (left face, mm; undef: the middle), t, setback (from the front), joint, material.
// Example: cgeocad_cabinet(1000, 500, 800) cgeocad_cabinet_divider() { cgeocad_cabinet_drawers(3); cgeocad_cabinet_shelf(); }
module cgeocad_cabinet_divider(x = undef, t = 18, setback = 0, joint = "screws", material = undef) {
  c = _cab_ctx([800, 400, 600]); ls = _cab_k(c, "size"); th = max(_cab_k(c, "thick"), 12);
  x0 = is_undef(x) ? (ls[0] - t) / 2 : x;
  m = is_undef(material) ? cgeocad_cabinet_material(t) : material;
  if (!_cab_k(c, "has")) cgeocad_note("no-opening", "A divider without an opening uses its own size");
  if (x0 < 0 || x0 + t > ls[0]) cgeocad_warn("divider-fit", str("The divider at ", x0, " mm is not in the opening"));
  else _cab_place(c) {
    js = [for (z = [0, ls[2]], y = _cab_jpos(setback, ls[1], 50, 10000)) [[x0 + t / 2, y, z], [0, 0, z > 0 ? -1 : 1], th, ls[2]]];
    _cab_sheet([x0, setback, 0], [t, ls[1] - setback, ls[2]], m, _cab_holes_b(js, joint));
    _cab_fasteners(js, joint);
    if ($children > 0) _cab_sub(c, [0, 0, 0], [x0, ls[1], ls[2]]) children(0);
    if ($children > 1) _cab_sub(c, [x0 + t, 0, 0], [ls[0] - x0 - t, ls[1], ls[2]]) children(1);
  }
}

// cgeocad_cabinet_back: a back panel in the back of a wood opening, screwed to the panels around it. The children
// get the opening less the back.
// Values: t (mm), material, gap (to each side).
// Example: cgeocad_cabinet(600, 500, 700) cgeocad_cabinet_back() cgeocad_cabinet_drawers(3);
module cgeocad_cabinet_back(t = 6, material = undef, gap = 0) {
  c = _cab_ctx([500, 400, 600]); ls = _cab_k(c, "size");
  m = is_undef(material) ? cgeocad_cabinet_material(t) : material;
  if (!_cab_k(c, "has")) cgeocad_note("no-opening", "A back without an opening uses its own size");
  if (ls[1] <= t) cgeocad_warn("back-fit", "The opening is too shallow for the back");
  else _cab_place(c) {
    _cab_sheet([gap, ls[1] - t, gap], [ls[0] - 2 * gap, t, ls[2] - 2 * gap], m);
    cgeocad_hardware("screw-3x16", "Screw 3 x 16 for the back", 2 * ceil((ls[0] + ls[2]) / 200));
    _cab_sub(c, [0, 0, 0], [ls[0], ls[1] - t, ls[2]]) children();
  }
}

// cgeocad_cabinet_door: one or two doors on 35 mm cup hinges, in front of a wood opening (style "overlay": the door
// covers the panel edges less the gap) or in it (style "inset"). The module drills the cups and gives the hinges
// and their screws as hardware rows. The children get the opening (less the door for "inset").
// Values: count (1 or 2), side (hinge side of one door: "left" or "right"), t, gap, style, pull (pull type),
//   pull_len, material, hinge (data, default cgeocad_cabinet_hinge_data()).
// Example: cgeocad_cabinet(600, 500, 800) cgeocad_cabinet_door(side = "right");
module cgeocad_cabinet_door(count = 1, side = "left", t = 18, gap = 2, style = "overlay", pull = "bar", pull_len = 128,
    material = undef, hinge = undef) {
  c = _cab_ctx([500, 400, 700]); ls = _cab_k(c, "size"); th = _cab_k(c, "thick");
  hd = is_undef(hinge) ? cgeocad_cabinet_hinge_data() : hinge;
  cup = _cab_k(hd, "cup"); cd = _cab_k(hd, "cup_depth"); ce = _cab_k(hd, "cup_edge");
  m = is_undef(material) ? cgeocad_cabinet_material(t) : material;
  ov = style == "overlay" ? max(0, th - gap) : -gap;
  W = ls[0] + 2 * ov; H = ls[2] + 2 * ov; y = style == "overlay" ? -t : 0;
  dw = count > 1 ? (W - gap) / 2 : W;
  nh = H <= 900 ? 2 : H <= 1600 ? 3 : H <= 2000 ? 4 : 5;
  zs = [for (i = [0 : nh - 1]) 100 + i * (H - 200) / (nh - 1)];
  if (!_cab_k(c, "has")) cgeocad_note("no-opening", "A door without an opening uses its own size");
  if (cd > t - 3) cgeocad_warn("door-thin", str("A door of ", t, " mm is too thin for a hinge cup of ", cd, " mm"));
  else if (H < 250 || dw < 100) cgeocad_warn("door-fit", "The opening is too small for a door");
  else _cab_place(c) {
    if (dw > 600) cgeocad_note("door-wide", str("A door of ", round(dw), " mm is wide. Two doors are better"));
    for (k = [0 : count - 1]) {
      left = count > 1 ? k == 0 : side == "left";
      x0 = -ov + k * (dw + gap);
      hx = left ? x0 + ce + cup / 2 : x0 + dw - ce - cup / 2;
      px = left ? x0 + dw - 40 : x0 + 40;
      holes = concat([for (z = zs) [[hx, y + t, -ov + z], [0, -1, 0], cup, cd]],
        pull == "bar" ? [for (q = cgeocad_cabinet_pull_holes("bar", min(pull_len, H - 100))) [[px, y + t, -ov + H / 2 + q], [0, -1, 0], 4, t]] : []);
      cgeocad_mark("cabinet/door", [["index", k + 1], ["size", [dw, t, H]], ["hinges", nh], ["side", left ? "left" : "right"], ["style", style]]);
      _cab_sheet([x0, y, -ov], [dw, t, H], m, holes);
      cgeocad_hardware("hinge-cup-35", _cab_k(hd, "name"), nh);
      cgeocad_hardware("screw-4x16", "Screw 4 x 16 for hinges", 4 * nh);
      if (pull == "bar") {
        pl = min(pull_len, H - 100);
        translate([px - 8, y - cgeocad_cabinet_pull_depth("bar"), -ov + H / 2 - pl / 2]) multmatrix([[0, 0, 1, 0], [0, 1, 0, 0], [-1, 0, 0, pl]]) cgeocad_cabinet_pull("bar", pl);
        for (q = cgeocad_cabinet_pull_holes("bar", pl)) translate([px, y + t, -ov + H / 2 + q]) _cab_dir([0, -1, 0]) cgeocad_screw(3.5, floor((t + 10) / 5) * 5);
      }
    }
    if (style == "inset") _cab_sub(c, [0, t, 0], [ls[0], ls[1] - t, ls[2]]) children();
    else _cab_sub(c, [0, 0, 0], ls) children();
  }
}
