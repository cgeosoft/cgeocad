// CgeoCAD slotted angle library: angles, frames, rails and the beam plan marks.
//
// Frames and racks from slotted steel angle. All sizes come from the holes:
// a piece of n units is cut through the middle of two along slots and has
// 4n + 2 hole steps from cut to cut. The profile values come from
// cgeocad_setting("slotted-angle", key, default). The defaults are the profile
// "angle-36" of data/profiles.yml.
//
// Axes: x is the width, y the depth (the front is y = 0), z is up.
// Units: "u" is one unit of 4 hole steps (76.2 mm). Lengths are in mm.
//
// Settings that are not profile values:
//   holes    "real" (default), "simple" (8 segments) or "none". For speed.
//   hole_fn  segments of a real hole, default 24.
//   hardware "rows" (default): the frame bolts and nuts are rows of the parts list only. "solid": each frame
//            bolt is a core bolt M8 x 16 with its head on the outer face and a nut on the inner face.
//
// Use it with: use <cgeocad/slotted-angle.scad>

use <cgeocad/core.scad>

// ---------------------------------------------------------------------------
// Profile values (private)

function _sa(key, d) = cgeocad_setting("slotted-angle", key, d);
function _sa_f() = _sa("flange", 36);
function _sa_t() = _sa("thickness", 1.5);
function _sa_g() = _sa("hole_line", 22);
function _sa_s() = _sa("step", 19.05);
function _sa_e() = _sa("share", 0.75);
function _sa_pat() = _sa("pattern", ["across", "along", "round", "along"]);
function _sa_n() = len(_sa_pat());
function _sa_zp() = _sa_g() + _sa_e();       // post hole k = 1 over the face plane
function _sa_ri() = let (p = _sa_pat(), r = [for (i = [0 : len(p) - 1]) if (p[i] == "round") i]) len(r) ? r[0] : 2;
function _sa_kinds() = [for (k = [0 : _sa_n() - 1]) cgeocad_slotted_angle_kind(k)];
// Free round holes of a piece of n units, without the end round holes.
function _sa_free(n) = [for (k = [_sa_n() + 1 : _sa_n() : _sa_n() * n - 3]) k];
function _sa_ends(v) = len(v) > 2 ? [v[0], v[len(v) - 1]] : v;
function _sa_bolt_len(stack) = ceil((stack + 6.5 + 3) / 5) * 5;
function _sa_sum(v, i = 0) = i >= len(v) ? 0 : v[i] + _sa_sum(v, i + 1);
function _sa_join(v, i = 0) = i >= len(v) ? "" : str(i ? "," : "", v[i], _sa_join(v, i + 1));
function _sa_int(d, i, acc = 0) = i >= len(d) || d[i] < 0 ? acc : _sa_int(d, i + 1, acc * 10 + d[i]);
// Whole numbers in a text such as "0, 12, 24". A list stays as it is.
function _sa_ints(v) = is_list(v) ? v : let (s = str(v), d = [for (c = s) ord(c) >= 48 && ord(c) <= 57 ? ord(c) - 48 : -1])
  [for (i = [0 : len(d) - 1]) if (d[i] >= 0 && (i == 0 || d[i - 1] < 0)) _sa_int(d, i)];
function _sa_sort(v) = len(v) <= 1 ? v : let (p = v[0])
  concat(_sa_sort([for (x = v) if (x < p) x]), [for (x = v) if (x == p) x], _sa_sort([for (x = v) if (x > p) x]));
function _sa_uniq(v) = [for (i = [0 : len(v) - 1]) if (i == 0 || v[i] != v[i - 1]) v[i]];

// ---------------------------------------------------------------------------
// Sizes for your own code

// cgeocad_slotted_angle_kind: the kind of hole k, counted in steps from a cut.
// Each cut goes through the middle of an along slot, so k = 0 is an along slot.
// Values:
//   k  whole number of steps from the cut.
// Example:
//   echo([for (k = [0 : 3]) cgeocad_slotted_angle_kind(k)]);   // ["along", "round", "along", "across"]
function cgeocad_slotted_angle_kind(k) = let (p = _sa_pat(), n = len(p)) p[((k + _sa_ri() - 1) % n + n) % n];

// cgeocad_slotted_angle_len: the cut length of a piece, cut to cut: (4 n + 2) steps.
// Values:
//   units  number of units n.
// Example:
//   echo(cgeocad_slotted_angle_len(7));   // 571.5
function cgeocad_slotted_angle_len(units) = (_sa_n() * units + 2) * _sa_s();

// cgeocad_slotted_angle_units: the largest number of units with a cut length of
// at most mm.
// Values:
//   mm  length in mm.
// Example:
//   echo(cgeocad_slotted_angle_units(600));   // 7
function cgeocad_slotted_angle_units(mm) = max(0, floor((mm / _sa_s() - 2) / _sa_n() + 1e-9));

// cgeocad_slotted_angle_hole: the place and the kind of hole i of a piece:
// [mm from the cut, kind]. The hole line is at hole_line mm from the outside
// corner, on both flanges.
// Values:
//   i  whole number of steps from the cut.
// Example:
//   echo(cgeocad_slotted_angle_hole(1));   // [19.05, "round"]
function cgeocad_slotted_angle_hole(i) = [i * _sa_s(), cgeocad_slotted_angle_kind(i)];

// cgeocad_slotted_angle_size: the outside size of a frame side of n units:
// 4 n steps + 2 hole lines + 2 shares. 7u is 578.9 mm, 3u is 274.1 mm.
// Values:
//   units  number of units n.
// Example:
//   echo(cgeocad_slotted_angle_size(7));   // 578.9
function cgeocad_slotted_angle_size(units) = _sa_n() * units * _sa_s() + 2 * _sa_g() + 2 * _sa_e();

// cgeocad_slotted_angle_fit: the largest number of units of a frame side with an
// outside size of at most mm.
// Values:
//   mm  length in mm.
// Example:
//   echo(cgeocad_slotted_angle_fit(600));   // 7
function cgeocad_slotted_angle_fit(mm) = max(1, floor((mm - 2 * _sa_g() - 2 * _sa_e()) / (_sa_n() * _sa_s()) + 1e-9));

// ---------------------------------------------------------------------------
// One angle

// One flange with its holes. Each hole is one circle or one hull of two circles at its place in the flange, with
// no module call around it. This keeps the model tree small: a tree has the text of each angle.
module _sa_flange(units) {
  L = cgeocad_slotted_angle_len(units); mode = _sa("holes", "real"); s = _sa_s(); n = _sa_n(); kinds = _sa_kinds(); g = _sa_g();
  fn = mode == "simple" ? 8 : _sa("hole_fn", 24); r = _sa("round", 9); al = _sa("along", [14, 9]); ac = _sa("across", [8, 12]);
  // per kind: [diameter, half offset of the two circles]
  hs = [for (k = kinds) k == "round" ? [r, [0, 0]]
    : let (a = k == "along" ? al : ac) [min(a), a[0] > a[1] ? [(a[0] - a[1]) / 2, 0] : [0, (a[1] - a[0]) / 2]]];
  linear_extrude(_sa_t()) difference() {
    square([L, _sa_f()]);
    if (mode != "none") {
      ks = [0 : n * units + 2];
      for (k = [for (k = ks) if (hs[k % n][1] == [0, 0]) k]) translate([k * s, g]) circle(d = hs[k % n][0], $fn = fn);
      for (k = [for (k = ks) if (hs[k % n][1] != [0, 0]) k], h = [hs[k % n]])
        hull() { translate([k * s, g] - h[1]) circle(d = h[0], $fn = fn); translate([k * s, g] + h[1]) circle(d = h[0], $fn = fn); }
    }
  }
}

// cgeocad_slotted_angle: one angle of n units, cut at the holes. The corner line
// goes along +x from the cut at [0, 0, 0]. One flange goes to +y, one to +z.
// Holes are at k steps from the cut on both flanges. One part of the kind
// "slotted-angle/angle" in the parts list and in the beam cut plan.
// Values:
//   units  number of units n. The cut length is (4 n + 2) steps.
// Example:
//   cgeocad_slotted_angle(7);   // 571.5 mm
module cgeocad_slotted_angle(units) {
  cgeocad_mark("slotted-angle/angle", [["units", units], ["length", cgeocad_slotted_angle_len(units)]]);
  color("#5f636a") union() { _sa_flange(units); mirror([0, 1, -1]) _sa_flange(units); }
}

// ---------------------------------------------------------------------------
// Corner (private). The corner (0, 0, 0) of a frame, bottom face:
//   post        corner line (0, 0, g - s + e), along z, flanges +x, +y
//   depth rail  corner line (t, g - s + e, 0), along y, flanges +z, +x
//   width rail  corner line (g - s + e, t, t), along x, flanges +z, +y
// e is the share: the 1.5 mm offset of the three bolts is shared in x, y and z.

module _sa_corner(W, D, H, cx, cy, cz) translate([cx * W, cy * D, cz * H]) mirror([cx, 0, 0]) mirror([0, cy, 0]) mirror([0, 0, cz]) children();
module _sa_post(h) translate([0, 0, _sa_g() - _sa_s() + _sa_e()]) multmatrix([[0, 1, 0, 0], [0, 0, 1, 0], [1, 0, 0, 0]]) cgeocad_slotted_angle(h);
module _sa_depth(d) translate([_sa_t(), _sa_g() - _sa_s() + _sa_e(), 0]) multmatrix([[0, 0, 1, 0], [1, 0, 0, 0], [0, 1, 0, 0]]) cgeocad_slotted_angle(d);
module _sa_width(w) translate([_sa_g() - _sa_s() + _sa_e(), _sa_t(), _sa_t()]) cgeocad_slotted_angle(w);
// A reversed rail is the normal rail mirrored on the post hole line k = 1. A rail one unit in is 4 steps higher.
module _sa_zop(rev, off) translate([0, 0, off ? _sa_n() * _sa_s() : 0])
  if (rev) translate([0, 0, 2 * _sa_zp()]) mirror([0, 0, 1]) children(); else children();
// One solid frame bolt M8 x 16 at p, its axis turned by r from +z: the head under the outer face, the nut on
// the inner face of the two flanges (2 t).
// The nut is turned 30 degrees so that a flat faces the middle of the frame: so the nuts of the bolts B keep out of
// the box behind of the opening (see _sa_open).
module _sa_hw(p, r) translate(p) rotate(r) { cgeocad_bolt(8, 16); translate([0, 0, 2 * _sa_t()]) rotate([0, 0, 30]) cgeocad_nut(8); }
module _sa_bolt(p, r, d) translate(p) rotate(r) cylinder(d = d, h = 13, $fn = 48);
// Face flags: [rev width, rev depth left, rev depth right, off, no front width rail]
function _sa_cbs(f, cx) = !f[3] && f[1 + cx] == f[0];
function _sa_cbolts(f) = len([for (cx = [0, 1], cy = [0, 1]) if (!(cy == 0 && f[4]) && _sa_cbs(f, cx)) 1]);
function _sa_bolts(f) = 4 + (f[4] ? 2 : 4) + _sa_cbolts(f);
// Top of the flat flanges where a sheet lies, over the face plane.
function _sa_seat(f) = let (t = _sa_t(), zp = _sa_zp(), o = f[3] ? _sa_n() * _sa_s() : 0, rd = f[1] || f[2])
  max(f[4] ? 0 : (f[0] ? 2 * zp - t : 2 * t), o + (rd ? 2 * zp : t));
// Floor of the opening over the face plane.
function _sa_floor(f) = let (t = _sa_t(), zp = _sa_zp(), fl = _sa_f(), o = f[3] ? _sa_n() * _sa_s() : 0)
  max(2 * t + fl, f[0] && !f[4] ? 2 * zp + t : 0, f[1] || f[2] ? o + 2 * zp + t : 0, f[3] ? o + fl + t : 0);
// Outer face of the depth rail flat flange, over the face plane.
function _sa_out(f, cx) = (f[3] ? _sa_n() * _sa_s() : 0) + (f[1 + cx] ? 2 * _sa_zp() - _sa_t() : 0);

// The rails of one face, at the face plane z = 0, rails up. bolts: test bolts of this diameter, or false.
module _sa_face(W, D, w, d, f, bolts = false, steel = true, cast = false) {
  g = _sa_g(); t = _sa_t(); e = _sa_e();
  if (steel && _sa("hardware", "rows") == "solid") for (cx = [0, 1], cy = [0, 1]) _sa_corner(W, D, 0, cx, cy, 0) {
    _sa_zop(f[1 + cx], f[3]) _sa_hw([0, g + e / 2, g + e / 2], [0, 90, 0]);                       // A: post, depth rail
    if (!(cy == 0 && f[4])) _sa_zop(f[0], false) {
      _sa_hw([g + e / 2, 0, g + (t + e) / 2], [-90, 0, 0]);                                        // B: post, width rail
      if (_sa_cbs(f, cx) && !cast) _sa_hw([g + (t + e) / 2, g + (t + e) / 2, 0], [0, 0, 0]);     // C: depth rail, width rail
    }
  }
  if (steel) {
    for (cx = [0, 1]) _sa_corner(W, D, 0, cx, 0, 0) _sa_zop(f[1 + cx], f[3]) _sa_depth(d);
    for (cy = [0, 1]) if (!(cy == 0 && f[4])) _sa_corner(W, D, 0, 0, cy, 0) _sa_zop(f[0], false) _sa_width(w);
  }
  if (bolts) for (cx = [0, 1], cy = [0, 1]) _sa_corner(W, D, 0, cx, cy, 0) {
    _sa_zop(f[1 + cx], f[3]) _sa_bolt([-5, g + e / 2, g + e / 2], [0, 90, 0], bolts);               // A: post, depth rail
    if (!(cy == 0 && f[4])) _sa_zop(f[0], false) {
      _sa_bolt([g + e / 2, -5, g + (t + e) / 2], [-90, 0, 0], bolts);                                // B: post, width rail
      if (_sa_cbs(f, cx)) _sa_bolt([g + (t + e) / 2, g + (t + e) / 2, -5], [0, 0, 0], bolts);       // C: depth rail, width rail
    }
  }
}

// Rows of the frame bolts and nuts.
module _sa_bolt_rows(n) if (n > 0) {
  cgeocad_hardware("bolt-m8x16", "Bolt M8 x 16", n);
  cgeocad_hardware("nut-m8", "Nut M8", n);
}
module _sa_corner_note(always = false) if (always || is_undef($cgeocad_slotted_angle_in))
  cgeocad_note("corner-bolt", "Each corner has three bolts. The offset of 1.5 mm is shared, so each joint is 1.06 mm off. If bolt C (depth rail to width rail) does not pass, leave it out or open its hole");

// The free box at the inner end of a bolt through a post hole: the nut or the head and the bolt end.
// side: the face of the frame with the flange ("left", "right", "front", "back"), u: the place of the hole
// along the face (y for left and right, x for front and back), z: its height. All in frame coords.
function _sa_bolt_end(side, W, D, u, z) = let (t = _sa_t(), a = 8, b = 13)
  side == "left" ? [[t, u - a, z - a], [t + b, u + a, z + a]]
  : side == "right" ? [[W - t - b, u - a, z - a], [W - t, u + a, z + a]]
  : side == "front" ? [[u - a, t, z - a], [u + a, t + b, z + a]]
  : [[u - a, D - t - b, z - a], [u + a, D - t, z + a]];
// The bolt ends of the joints and panel plugs on the given faces, at the plug heights zs.
function _sa_keep(sides, W, D, zs) = let (g = _sa_g())
  [for (sd = sides, z = zs, u = (sd == "left" || sd == "right") ? [g, D - g] : [g, W - g]) _sa_bolt_end(sd, W, D, u, z)];

// The opening between the posts and the rails of a box W x D from z0 to z1, with the frame data for sheet modules.
// outs: outer faces of the top depth rail flat flanges under the frame top, for a worktop.
// keep: boxes in frame coords that a fill must leave free, for example bolt ends of joints.
// The opening is the box between the inner faces of the post flanges (`cgeocad_opening` in core.scad):
// x from t to W - t, y from t to D - t. The holes of a line are on the side flange (x side) at hole_line - t
// from the front or back face of the opening.
// The box behind: in x between the nuts of the frame bolts B in the corners (hole line, half the share and
// half the width across flats of the nut from the side planes), in y inside the upright flanges of the width
// rails (2 t from the front and back planes), in z over the nuts on the flat flanges of the bottom face
// (seat + nut) and under those of the top face (bz1), but never lower than the opening.
module _sa_open(W, D, H, z0, z1, seat, cut, outs = [0, 0], keep = [], bz1 = undef) {
  t = _sa_t(); s = [W - 2 * t, D - 2 * t, z1 - z0]; o = [t, t, z0]; hb = cgeocad_bolt_head(8); nut = hb[2];
  xb = _sa_g() + _sa_e() / 2 + hb[0] / 2;
  $cgeocad_slotted_angle_frame = [[-t, -t, -z0], [W, D, H], seat, cut, outs];
  bh = [[xb, 2 * t, min(z0, seat + nut)] - o, [W - xb, D - 2 * t, max(z1, is_undef(bz1) ? z1 : bz1)] - o];
  lo = [for (i = [0 : 2]) min(0, bh[0][i])]; hi = [for (i = [0 : 2]) max(s[i], bh[1][i])];
  ks = [for (k = keep) let (a = k[0] - o, b = k[1] - o)
    if (a[0] < hi[0] && b[0] > lo[0] && a[1] < hi[1] && b[1] > lo[1] && a[2] < hi[2] && b[2] > lo[2])
      [[for (i = [0 : 2]) max(lo[i], a[i])], [for (i = [0 : 2]) min(hi[i], b[i])]]];
  translate(o) cgeocad_opening(s, "hole",
    [for (x = [0, 1], y = [0, 1]) [x, y, _sa_g() - t, _sa_s(), _sa_g() - _sa_s() + _sa_e() - z0, _sa_kinds()]],
    keep = ks, behind = bh) children();
}

// ---------------------------------------------------------------------------
// Frame

function _sa_frame_fields(a) = [
  ["no_front_top", "bool", a[0]], ["no_front_bottom", "bool", a[1]], ["rev_top", "bool", a[2]], ["rev_bottom", "bool", a[3]],
  ["rev_top_left", "bool", a[4]], ["rev_top_right", "bool", a[5]], ["rev_bottom_left", "bool", a[6]],
  ["rev_bottom_right", "bool", a[7]], ["off_top", "bool", a[8]], ["off_bottom", "bool", a[9]]];
function _sa_frame_values(id, a) = [for (x = _sa_frame_fields(a)) id == "" ? x[2] : cgeocad_value(id, x[0], x[2]) == true];
// [bottom face, top face] from the values
function _sa_frame_faces(v) = [[v[3], v[6], v[7], v[9], v[1]], [v[2], v[4], v[5], v[8], v[0]]];

// cgeocad_slotted_angle_frame: a box frame of 4 posts, 4 depth rails and 4
// width rails, with the shared corner. Outside size: 4 n steps + 2 hole lines
// + 2 shares in each direction (7u x 7u x 3u is 578.9 x 578.9 x 274.1 mm).
// The frame is a unit with the id. Its fields are the values below, all bool.
// It gives an opening (mount "hole") to the children.
// Values:
//   w, d, h           width, depth and height in units.
//   id                unit id, "" for no unit.
//   no_front_top      leave out the front top width rail.
//   no_front_bottom   leave out the front bottom width rail.
//   rev_top, rev_bottom   width rails of the top or bottom face reversed (turned over, upright flange out).
//   rev_top_left, rev_top_right, rev_bottom_left, rev_bottom_right   one depth rail reversed.
//   off_top, off_bottom   depth rails of the face one unit in.
//   bolts             false, or a diameter: test bolts at all joints.
//   steel             false: no angles (for the bolt test).
// Example:
//   cgeocad_slotted_angle_frame(7, 7, 3, id = "bay_1") cgeocad_slotted_angle_shelf();
module cgeocad_slotted_angle_frame(w, d, h, id = "", no_front_top = false, no_front_bottom = false,
    rev_top = false, rev_bottom = false, rev_top_left = false, rev_top_right = false,
    rev_bottom_left = false, rev_bottom_right = false, off_top = false, off_bottom = false,
    bolts = false, steel = true) {
  a = [no_front_top, no_front_bottom, rev_top, rev_bottom, rev_top_left, rev_top_right,
    rev_bottom_left, rev_bottom_right, off_top, off_bottom];
  F = _sa_frame_faces(_sa_frame_values(id, a));
  W = cgeocad_slotted_angle_size(w); D = cgeocad_slotted_angle_size(d); H = cgeocad_slotted_angle_size(h);
  cgeocad_unit(id, _sa_frame_fields(a)) {
    _sa_corner_note();
    if (steel) for (cx = [0, 1], cy = [0, 1]) _sa_corner(W, D, H, cx, cy, 0) _sa_post(h);
    cast = !is_undef($_sa_cast) && $_sa_cast;
    _sa_face(W, D, w, d, F[0], bolts, steel, cast);
    translate([0, 0, H]) mirror([0, 0, 1]) _sa_face(W, D, w, d, F[1], bolts, steel);
    // On a caster base the strip bolts go through the bottom corner holes: the casters give their rows.
    if (steel && _sa("hardware", "rows") != "solid") _sa_bolt_rows(_sa_bolts(F[0]) + _sa_bolts(F[1]) - (cast ? _sa_cbolts(F[0]) : 0));
    if (_sa_floor(F[0]) + _sa_floor(F[1]) >= H) cgeocad_warn("frame-low", "The rails of the top and the bottom face meet. Make the frame higher");
    _sa_open(W, D, H, _sa_floor(F[0]), H - _sa_floor(F[1]), _sa_seat(F[0]), _sa_cbs(F[0], 0) || _sa_cbs(F[0], 1),
      [_sa_out(F[1], 0), _sa_out(F[1], 1)], is_undef($_sa_keep) ? [] : $_sa_keep,
      H - _sa_seat(F[1]) - cgeocad_bolt_head(8)[2]) children();
  }
}

// ---------------------------------------------------------------------------
// Sheets: shelf, panel, top

// Post hole heights for plugs in a frame of h units, from the face plane: the first and the last free round hole.
function _sa_post_plugs(h) = [for (k = _sa_ends(_sa_free(h))) _sa_g() - _sa_s() + _sa_e() + k * _sa_s()];

module _sa_plug(len) cgeocad_part("Spacer plug", "print", size = [20, len])
  color("#d9d4c7") difference() { cylinder(d = 20, h = len, $fn = 24); translate([0, 0, -1]) cylinder(d = 8.5, h = len + 2, $fn = 12); }

// A panel on spacer plugs on one outside face of a box W x D, from z0 to z1. zs: plug heights.
module _sa_panel(side, W, D, z0, z1, zs, T, G, material, c = 1.5) {
  g = _sa_g();
  back = side == "back"; front = side == "front"; left = side == "left";
  along_x = back || front;
  L = along_x ? W : D;
  size = along_x ? [L - 2 * c, T, z1 - z0 - 2 * c] : [T, L - 2 * c, z1 - z0 - 2 * c];
  at = along_x ? [c, back ? D + G : -G - T, z0 + c] : [left ? -G - T : W + G, c, z0 + c];
  ps = [for (u = [g, L - g], z = zs) along_x ? [u, 0, z] : [0, u, z]];
  translate(at) cgeocad_sheet(size, material) difference() {
    cube(size);
    for (p = ps) translate(along_x ? [p[0] - c, -1, p[2] - z0 - c] : [-1, p[1] - c, p[2] - z0 - c])
      rotate(along_x ? [-90, 0, 0] : [0, 90, 0]) cylinder(d = 9, h = T + 2, $fn = 16);
  }
  for (p = ps) {
    if (back) translate([p[0], D, p[2]]) rotate([-90, 0, 0]) _sa_plug(G);
    if (front) translate([p[0], 0, p[2]]) rotate([90, 0, 0]) _sa_plug(G);
    if (left) translate([0, p[1], p[2]]) rotate([0, -90, 0]) _sa_plug(G);
    if (side == "right") translate([W, p[1], p[2]]) rotate([0, 90, 0]) _sa_plug(G);
  }
  if (len(ps)) {
    cgeocad_hardware(str("bolt-m8x", _sa_bolt_len(T + G + _sa_t())), str("Bolt M8 x ", _sa_bolt_len(T + G + _sa_t())), len(ps));
    cgeocad_hardware("nut-m8", "Nut M8", len(ps));
  }
}

// cgeocad_slotted_angle_shelf: a sheet that lies on the flat flanges of the
// bottom face of the parent frame or rack level, with corner cut-outs for the
// posts and the corner bolts. Use it as a child of a frame, a stack or a rack.
// Without a parent it uses size and gives a note.
// Values:
//   thick     sheet thickness in mm.
//   material  sheet material.
//   cut       size of the square corner cut-outs in mm.
//   clear     gap to the upright flanges in mm.
//   size      [x, y] when there is no parent frame.
// Example:
//   cgeocad_slotted_angle_frame(7, 7, 3) cgeocad_slotted_angle_shelf(thick = 12, material = "osb-12");
module cgeocad_slotted_angle_shelf(thick = 8, material = "osb-8", cut = 32, clear = 1, size = undef) {
  fr = is_undef($cgeocad_slotted_angle_frame) ? undef : $cgeocad_slotted_angle_frame; t = _sa_t();
  if (is_undef(fr)) {
    sz = is_undef(size) ? [500, 500] : size;
    cgeocad_note("shelf-alone", "The shelf has no frame. It uses its own size");
    _sa_shelf_sheet([sz[0], sz[1], thick], material, cut);
  } else {
    W = fr[1][0]; D = fr[1][1]; m = 2 * t + clear;
    if (W - 2 * m < 2 * cut || D - 2 * m < 2 * cut) cgeocad_warn("shelf-fit", "The shelf does not fit in the frame");
    else translate(fr[0]) translate([m, m, fr[2]]) _sa_shelf_sheet([W - 2 * m, D - 2 * m, thick], material, cut - m);
  }
}
module _sa_shelf_sheet(size, material, c) cgeocad_sheet(size, material) difference() {
  cube(size);
  if (c > 0) for (x = [0, 1], y = [0, 1]) translate([x * (size[0] - c) - (x ? 0 : 1), y * (size[1] - c) - (y ? 0 : 1), -1]) cube([c + 1, c + 1, size[2] + 2]);
}

// cgeocad_slotted_angle_panel: a side, back or front sheet of the parent frame,
// on printed spacer plugs at the first and the last free round post hole. The
// plugs keep the sheet clear of the bolt heads. Use it as a child of a frame.
// Values:
//   side      "back", "front", "left" or "right".
//   thick     sheet thickness in mm.
//   material  sheet material.
//   gap       length of the spacer plugs in mm.
// Example:
//   cgeocad_slotted_angle_frame(7, 7, 3) cgeocad_slotted_angle_panel("back");
module cgeocad_slotted_angle_panel(side = "back", thick = 8, material = "osb-8", gap = 10) {
  fr = is_undef($cgeocad_slotted_angle_frame) ? undef : $cgeocad_slotted_angle_frame;
  if (is_undef(fr)) cgeocad_warn("panel-alone", "A panel needs a parent frame");
  else let (W = fr[1][0], D = fr[1][1], H = fr[1][2], h = round((H - 2 * _sa_g() - 2 * _sa_e()) / (_sa_n() * _sa_s())))
    translate(fr[0]) _sa_panel(side, W, D, 0, H, _sa_post_plugs(h), thick, gap, material);
}

// A worktop on plugs over a box W x D x H. outs: outer face of each top depth rail flat flange, under the top.
module _sa_top(W, D, H, d, thick, material, gap, over, outs = [0, 0]) {
  t = _sa_t(); g = _sa_g();
  ky = _sa_ends(_sa_free(d)); ys = [for (k = len(ky) ? ky : [2, _sa_n() * d]) g - _sa_s() + _sa_e() + k * _sa_s()];
  translate([-over[0], -over[2], H + gap]) cgeocad_sheet([W + over[0] + over[1], D + over[2] + over[3], thick], material);
  for (cx = [0, 1], y = ys) translate([cx ? W - t - g : t + g, y, H - outs[cx]]) _sa_plug(gap + outs[cx]);
  cgeocad_hardware(str("bolt-m8x", _sa_bolt_len(thick + gap + t)), str("Countersunk bolt M8 x ", _sa_bolt_len(thick + gap + t)), 2 * len(ys));
  cgeocad_hardware("nut-m8", "Nut M8", 2 * len(ys));
}

// cgeocad_slotted_angle_top: a worktop over the parent frame, on printed spacer
// plugs on the top depth rails. Use it as a child of a frame.
// Values:
//   thick     sheet thickness in mm.
//   material  sheet material.
//   gap       height of the plugs over the frame in mm.
//   over      [left, right, front, back] overhang in mm.
// Example:
//   cgeocad_slotted_angle_frame(7, 7, 3) cgeocad_slotted_angle_top(19, "mdf-19");
module cgeocad_slotted_angle_top(thick = 19, material = "mdf-19", gap = 10, over = [0, 0, 0, 0]) {
  fr = is_undef($cgeocad_slotted_angle_frame) ? undef : $cgeocad_slotted_angle_frame;
  if (is_undef(fr)) cgeocad_warn("top-alone", "A top needs a parent frame");
  else let (W = fr[1][0], D = fr[1][1], d = round((D - 2 * _sa_g() - 2 * _sa_e()) / (_sa_n() * _sa_s())))
    translate(fr[0]) _sa_top(W, D, fr[1][2], d, thick, material, gap, over, fr[4]);
}

// ---------------------------------------------------------------------------
// Bases. A base stands from z = 0 to z = h. The frames stand on it at z = h.
// gaps: x of the middle of each gap between frames or bays.

// Free spans in x between the parts of a base of width TW: a list of [x0, x1].
function _sa_spans(TW, gaps, w) = let (xs = concat([0], gaps, [TW]))
  [for (i = [0 : len(xs) - 2]) [i == 0 ? w : xs[i] + w / 2, i == len(xs) - 2 ? TW - w : xs[i + 1] - w / 2]];

// cgeocad_slotted_angle_feet: printed feet under each corner of the footprint
// and under the gaps between frames.
// Values:
//   size  [x, y] footprint in mm.
//   h     height in mm.
//   gaps  x of the middle of each gap between frames.
//   d     diameter of a foot in mm.
// Example:
//   cgeocad_slotted_angle_feet([578.9, 578.9], 15);
module cgeocad_slotted_angle_feet(size, h = 15, gaps = [], d = 40) {
  for (x = concat([d / 2], gaps, [size[0] - d / 2]), y = [d / 2, size[1] - d / 2])
    translate([x, y, 0]) cgeocad_part("Foot", "print", size = [d, h]) color("#333") cylinder(d = d, h = h, $fn = 32);
}

// cgeocad_slotted_angle_legs: square legs under each corner of the footprint and
// under the gaps between frames.
// Values:
//   size  [x, y] footprint in mm.
//   h     height in mm.
//   gaps  x of the middle of each gap between frames.
//   a     side of a leg in mm.
// Example:
//   cgeocad_slotted_angle_legs([578.9, 578.9], 100);
module cgeocad_slotted_angle_legs(size, h = 100, gaps = [], a = 40) {
  for (x = concat([a / 2], gaps, [size[0] - a / 2]), y = [a / 2, size[1] - a / 2])
    translate([x - a / 2, y - a / 2, 0]) cgeocad_part("Leg", "cut", size = [a, a, h]) color("#7a5a3a") cube([a, a, h]);
}

// The caster positions of a caster base: [[x, y], ...]
function _sa_caster_xy(size, gaps, strip) = let (P = 60, py = _sa_g() + _sa_t() + 10 + P / 2)
  [for (x = concat([P / 2], gaps, [size[0] - P / 2]), y = [py, size[1] - py]) [x, y]];

// cgeocad_slotted_angle_casters: casters on sheet strips. A strip goes front to
// back under the bottom depth rails at each side and under each gap. A swivel
// caster is under each strip end, with a riser block when the base is higher.
// Values:
//   size    [x, y] footprint in mm.
//   h       height of the base in mm (strip top).
//   gaps    x of the middle of each gap between frames.
//   strip   [width, thickness] of a strip in mm.
//   caster  height of a caster in mm.
//   gap     gap between the frames in mm: the strip bolts of a gap strip are
//           on the depth rails of both frames.
// Strip bolts (M8, head under the strip, nut on the rail flange): on each
// depth rail over a strip the two corner bolts and the first round hole past
// each caster plate (k = 9 from the rail end), and on a side strip the width
// rail ends, one round hole in from the corner bolt (k = 5). With the setting
// hardware = "solid" they are core bolts and nuts, else rows.
// Example:
//   cgeocad_slotted_angle_casters([578.9, 578.9], 116);
module cgeocad_slotted_angle_casters(size, h = 116, gaps = [], strip = [100, 16], caster = 100, gap = 20) {
  sw = strip[0]; st = strip[1]; rz = h - st - caster;
  if (rz < 0) cgeocad_warn("caster-high", str("The base is too low for the casters. It must be at least ", st + caster, " mm"));
  for (x = concat([sw / 2], gaps, [size[0] - sw / 2])) translate([x - sw / 2, 0, h - st]) cgeocad_sheet([sw, size[1], st], str("mdf-", st));
  for (p = _sa_caster_xy(size, gaps, strip)) translate([p[0], p[1], 0]) {
    if (rz > 0.5) translate([-30, -30, caster]) cgeocad_part("Riser block", "cut", size = [60, 60, rz]) color("#a08060") cube([60, 60, rz]);
    // The wheel trails 35.5 mm behind the swivel axis, along the strip, toward the middle of the footprint.
    mirror([0, p[1] > size[1] / 2 ? 1 : 0, 0]) _sa_caster(caster);
  }
  cgeocad_hardware("caster-screw", "Screw for a caster plate", 4 * len(_sa_caster_xy(size, gaps, strip)));
  bs = _sa_strip_bolts(size, gaps, gap, _sa_caster_xy(size, gaps, strip)[0][1] + 30 + 10);
  bl = _sa_bolt_len(st + 2 * _sa_t());
  if (_sa("hardware", "rows") == "solid")
    for (b = bs) translate([b[0], b[1], h - st]) { cgeocad_bolt(8, bl); translate([0, 0, st + b[2]]) cgeocad_nut(8); }
  else {
    cgeocad_hardware(str("bolt-m8x", bl), str("Bolt M8 x ", bl), len(bs));
    cgeocad_hardware("nut-m8", "Nut M8", len(bs));
  }
}

// The strip bolts of a caster base: [x, y, steel over the strip]. pe: the first bolt past the caster plate is at
// least pe from the strip end. Lines: [frame edge x, direction into the frame, side strip].
function _sa_strip_bolts(size, gaps, gap, pe) = let (t = _sa_t(), g = _sa_g(), e = _sa_e(), y0 = g - _sa_s() + e, D = size[1],
    rk = [for (k = [1 : _sa_n() * 40]) if (cgeocad_slotted_angle_kind(k) == "round") k],
    kd = [for (k = rk) if (y0 + k * _sa_s() >= pe) k][0], kw = rk[1],
    lines = concat([[0, 1, true]], [for (x = gaps) each [[x - gap / 2, -1, false], [x + gap / 2, 1, false]]], [[size[0], -1, true]]))
  [for (L = lines) each concat(
    [for (y = [g + (t + e) / 2, D - g - (t + e) / 2]) [L[0] + L[1] * (g + (t + e) / 2), y, 2 * t]],   // corner bolts
    [for (y = [y0 + kd * _sa_s(), D - y0 - kd * _sa_s()]) [L[0] + L[1] * (t + g), y, t]],             // depth rail
    L[2] ? [for (y = [t + g, D - t - g]) [L[0] + L[1] * (y0 + kw * _sa_s()), y, 2 * t]] : [])];      // width rail ends

// One swivel caster of height h: a plate of 60 x 60 x 2 at the top, a swivel housing, a fork and a wheel of
// 75 x 24 mm. The swivel axis is at x = y = 0. The wheel axle trails 35.5 mm in +y.
module _sa_caster(h = 100) cgeocad_part("Swivel caster", "buy", size = [h]) color("#888") union() {
  r = 37.5; tr = 35.5; zt = h - 2 - 14;
  translate([-30, -30, h - 2]) cube([60, 60, 2]);
  translate([0, 0, zt]) cylinder(d1 = 52, d2 = 60, h = 14, $fn = 28);
  translate([-16, -14, zt - 2]) cube([32, tr + 22, 2]);
  for (sx = [-1, 1]) translate([sx > 0 ? 14 : -16, -14, r - 6]) cube([2, tr + 22, zt - r + 4]);
  translate([-12, tr, r]) rotate([0, 90, 0]) cylinder(r = r, h = 24, $fn = 32);
}

module _sa_base(type, size, h, gaps, gap = 20) {
  if (type == "feet") cgeocad_slotted_angle_feet(size, h, gaps);
  else if (type == "legs") cgeocad_slotted_angle_legs(size, h, gaps);
  else if (type == "casters") cgeocad_slotted_angle_casters(size, h, gaps, gap = gap);
}
function _sa_base_h(type, h) = type == "none" ? 0 : h > 0 ? h : type == "feet" ? 15 : type == "legs" ? 100 : 116;
// [free height, spans] under a base
function _sa_base_free(type, TW, h, gaps) = type == "none" ? [0, []]
  : type == "casters" ? [h - 16, _sa_spans(TW, gaps, 100)] : [h, _sa_spans(TW, gaps, 40)];

// cgeocad_slotted_angle_clearance: a box that must pass under the frames, for
// example a floor robot. It is a reference box (not built) and a mark of the
// kind "slotted-angle/clearance" for the plugin check. Inside a stack or a
// rack with a base (or with base data from the parent) it also checks the
// size and gives a warning when the box does not pass.
// Values:
//   size  [x, y, z] of the box in mm.
//   way   "under": the box goes under the frames, between the base parts.
//         "between": only the width between the base parts counts.
// Example:
//   cgeocad_slotted_angle_clearance([350, 350, 95], "under");
module cgeocad_slotted_angle_clearance(size, way = "under") {
  cgeocad_mark("slotted-angle/clearance", [["size", size], ["way", way]]);
  b = is_undef($cgeocad_slotted_angle_base) ? undef : $cgeocad_slotted_angle_base;
  if (!is_undef(b)) {
    widest = max(concat([0], [for (s = b[1]) s[1] - s[0]]));
    if (size[0] > widest || (way == "under" && size[2] > b[0]))
      cgeocad_warn("clearance", str("The box ", size, " does not pass ", way, " the frames. Free: ", widest, " mm wide, ", b[0], " mm high"));
  }
  %cube(size);
}

// ---------------------------------------------------------------------------
// Stack: box frames side by side, front to back and on top of each other.

// cgeocad_slotted_angle_stack: nx x ny x nz box frames. Frames stand gap apart
// on printed spacer plugs with M8 bolts: side by side and front to back on
// free post holes, stacked between the depth rail flanges. So the levels come
// apart. Each frame is a unit "<id>_<ix>_<iy>_<iz>". The children go into each
// frame. They see $cgeocad_slotted_angle_cell = [ix, iy, iz].
// Values:
//   nx, ny, nz   number of frames in x, y and z.
//   w, d, h      frame size in units.
//   id           id of the stack, "" for no units.
//   gap          gap between frames in mm (2 x panel gap).
//   sides        "none", "sides" (side panels) or "back" (side and back panels).
//   top          true: a worktop on the top frames.
//   base         "none", "feet", "legs" or "casters".
//   base_h       height of the base in mm, 0 for the default of the base.
//   clearance    undef, or [x, y, z] of a box that must pass under.
//   heights      undef, or a list of the frame heights in units, one for each level from the lowest. The last
//                value is for the levels over the list.
// Example:
//   cgeocad_slotted_angle_stack(3, 1, 2, id = "wall", sides = "back") cgeocad_slotted_angle_shelf();
module cgeocad_slotted_angle_stack(nx, ny, nz, w = 7, d = 7, h = 3, id = "", gap = 20, sides = "none",
    top = false, base = "none", base_h = 0, clearance = undef, bolts = false, steel = true, heights = undef) {
  W = cgeocad_slotted_angle_size(w); D = cgeocad_slotted_angle_size(d);
  hz = function (iz) is_undef(heights) ? h : heights[min(iz, len(heights) - 1)];
  HZ = function (iz) cgeocad_slotted_angle_size(hz(iz));
  zsz = function (iz) _sa_post_plugs(hz(iz));
  bh = _sa_base_h(base, base_h); TW = nx * W + (nx - 1) * gap; TD = ny * D + (ny - 1) * gap;
  gaps = [for (i = [1 : 1 : nx - 1]) i * (W + gap) - gap / 2];
  fid = function (ix, iy, iz) id == "" ? "" : str(id, "_", ix, "_", iy, "_", iz);
  faces = function (ix, iy, iz) _sa_frame_faces(_sa_frame_values(fid(ix, iy, iz), [for (i = [0 : 9]) false]));
  X = function (ix) ix * (W + gap); Y = function (iy) iy * (D + gap); Z = function (iz) bh + _sa_sum([for (k = [0 : 1 : iz - 1]) HZ(k) + gap]);
  t = _sa_t(); g = _sa_g();
  cgeocad_unit(id, []) {
    $cgeocad_slotted_angle_in = true;
    _sa_corner_note(true);
    for (ix = [0 : nx - 1], iy = [0 : ny - 1], iz = [0 : nz - 1]) translate([X(ix), Y(iy), Z(iz)]) {
      $cgeocad_slotted_angle_cell = [ix, iy, iz];
      $_sa_cast = iz == 0 && base == "casters";
      // bolt ends of the joints and panels in this frame, for the fill
      $_sa_keep = _sa_keep([each ix > 0 || (sides != "none") ? ["left"] : [],
          each ix < nx - 1 || (sides != "none") ? ["right"] : [], each iy > 0 ? ["front"] : [],
          each iy < ny - 1 || (sides == "back") ? ["back"] : []], W, D, zsz(iz));
      cgeocad_slotted_angle_frame(w, d, hz(iz), id = fid(ix, iy, iz), bolts = bolts, steel = steel) children();
    }
    if (steel) {
      // side by side and front to back
      for (iz = [0 : nz - 1], z = zsz(iz)) {
        for (ix = [0 : 1 : nx - 2], iy = [0 : ny - 1], y = [g, D - g]) translate([X(ix) + W, Y(iy) + y, Z(iz) + z]) rotate([0, 90, 0]) _sa_plug(gap);
        for (iy = [0 : 1 : ny - 2], ix = [0 : nx - 1], x = [g, W - g]) translate([X(ix) + x, Y(iy) + D, Z(iz) + z]) rotate([-90, 0, 0]) _sa_plug(gap);
      }
      nj = _sa_sum([for (iz = [0 : nz - 1]) len(zsz(iz))]) * 2 * ((nx - 1) * ny + nx * (ny - 1));
      if (nj > 0) { cgeocad_hardware(str("bolt-m8x", _sa_bolt_len(2 * t + gap)), str("Bolt M8 x ", _sa_bolt_len(2 * t + gap)), nj); cgeocad_hardware("nut-m8", "Nut M8", nj); }
      // stacked: between the depth rail flanges
      ky = _sa_ends(_sa_free(d)); ys = [for (k = len(ky) ? ky : [2, _sa_n() * d]) g - _sa_s() + _sa_e() + k * _sa_s()];
      for (iz = [1 : 1 : nz - 1], ix = [0 : nx - 1], iy = [0 : ny - 1], cx = [0, 1], y = ys) {
        lo = _sa_out(faces(ix, iy, iz - 1)[1], cx); up = _sa_out(faces(ix, iy, iz)[0], cx);
        translate([X(ix) + (cx ? W - t - g : t + g), Y(iy) + y, Z(iz) - gap - lo]) _sa_plug(gap + lo + up);
      }
      nv = (nz - 1) * nx * ny * 2 * len(ys);
      if (nv > 0) { cgeocad_hardware(str("bolt-m8x", _sa_bolt_len(2 * t + gap)), str("Bolt M8 x ", _sa_bolt_len(2 * t + gap)), nv); cgeocad_hardware("nut-m8", "Nut M8", nv); }
      // panels
      if (sides != "none") for (iz = [0 : nz - 1]) let (H = HZ(iz), zs = zsz(iz)) translate([0, 0, Z(iz)]) {
        for (iy = [0 : ny - 1]) {
          translate([0, Y(iy), 0]) _sa_panel("left", W, D, 0, H, zs, 8, gap / 2, "osb-8");
          translate([X(nx - 1), Y(iy), 0]) _sa_panel("right", W, D, 0, H, zs, 8, gap / 2, "osb-8");
        }
        if (sides == "back") for (ix = [0 : nx - 1]) translate([X(ix), Y(ny - 1), 0]) _sa_panel("back", W, D, 0, H, zs, 8, gap / 2, "osb-8");
      }
      if (top) for (ix = [0 : nx - 1], iy = [0 : ny - 1]) let (so = sides != "none" ? 8 + gap / 2 : 0, c = 1.5, F = faces(ix, iy, nz - 1)[1])
        translate([X(ix), Y(iy), Z(nz - 1)]) _sa_top(W, D, HZ(nz - 1), d, 19, "mdf-19", gap / 2,
          [ix == 0 ? so : gap / 2 - c, ix == nx - 1 ? so : gap / 2 - c, iy == 0 ? 0 : gap / 2 - c, iy == ny - 1 ? (sides == "back" ? so : 0) : gap / 2 - c],
          [_sa_out(F, 0), _sa_out(F, 1)]);
      _sa_base(base, [TW, TD], bh, gaps, gap);
    }
    if (!is_undef(clearance)) let ($cgeocad_slotted_angle_base = _sa_base_free(base, TW, bh, gaps), sp = $cgeocad_slotted_angle_base[1])
      translate([len(sp) ? sp[0][0] : 0, 0, 0]) cgeocad_slotted_angle_clearance(clearance, "under");
  }
}

// ---------------------------------------------------------------------------
// Rack: posts over the full height, levels at any allowed hole.

// True when height z of a post is near the rails (and plates) of a level: zone mm from the face plane, 12 mm margin.
// The top level at k = 4 h is a top face, its rails go down.
function _sa_busy(z, ks, n4, zone) = let (s = _sa_s(), zp = _sa_zp())
  len([for (k = ks) if (k == n4 ? z > k * s + 2 * zp - zone - 12 : z > k * s - 12 && z < k * s + zone + 12) 1]) > 0;
// Round post holes (from the post foot) that no level uses.
function _sa_free_post(h, ks, zone) = let (s = _sa_s(), z0 = _sa_g() - s + _sa_e())
  [for (p = [1 : _sa_n() : _sa_n() * h + 1]) let (z = z0 + p * s) if (!_sa_busy(z, ks, _sa_n() * h, zone)) z];
// Plug heights on the posts of a rack: the first and the last free round post hole in each opening.
function _sa_rack_plugs(h, ks, zone) = let (s = _sa_s(), free = _sa_free_post(h, ks, zone))
  _sa_uniq(_sa_sort([for (j = [0 : 1 : len(ks) - 2]) each _sa_ends([for (z = free) if (z > ks[j] * s && z < ks[j + 1] * s) z])]));

// The best diagonal from post hole z0 to one of the post holes zs over a span dx: [z1, steps, error].
function _sa_brace_fit(dx, z0, zs) = let (s = _sa_s(),
    c = [for (z = zs) if (z > z0 + 4 * s) let (L = sqrt(dx * dx + (z - z0) * (z - z0)), j = round(L / s))
      if (cgeocad_slotted_angle_kind(1 + j) != "across") [z, j, abs(L - j * s)]],
    m = min(concat([1e9], [for (x = c) x[2]])))
  len(c) ? [for (x = c) if (x[2] == m) x][0] : undef;

// A diagonal angle on a face plane: from (u0, z0) to its fit, in the plane of a box face. dir: matrix to the face.
module _sa_brace(dx, z0, zs, frame) {
  fit = _sa_brace_fit(dx, z0, zs); s = _sa_s(); g = _sa_g();
  if (is_undef(fit)) cgeocad_warn("brace-fit", "No post holes for a brace");
  else let (L = sqrt(dx * dx + (fit[0] - z0) * (fit[0] - z0)), u = [dx / L, (fit[0] - z0) / L], n = ceil(fit[1] / _sa_n()))
    multmatrix(frame) {
      if (fit[2] > 0.5) cgeocad_note("brace-hole", str("Open the top hole of the brace by ", round(fit[2] * 10) / 10, " mm"));
      // local x along the brace, local y out of the face, local z in the face across the brace
      translate([0, 0, z0] - s * [u[0], 0, u[1]] - g * [-u[1], 0, u[0]])
        multmatrix([[u[0], 0, -u[1], 0], [0, 1, 0, 0], [u[1], 0, u[0], 0]]) cgeocad_slotted_angle(n);
    }
}

// A corner plate on a face: legs of L mm from the corner of a level, 1.5 mm thick, in the plane x-z of the face.
module _sa_plate(L = 120) cgeocad_part("Corner plate", "buy", size = [L, L, 1.5])
  color("#8a8f96") rotate([90, 0, 0]) linear_extrude(1.5) polygon([[0, 0], [L, 0], [L, 36], [36, L], [0, L]]);

// cgeocad_slotted_angle_rack: a rack of bays with posts over the full height.
// Levels can be at any hole step, but not where the post hole is an across
// slot (k modulo 4 = 2, counted from the lowest level): there it gives a
// warning. The top level at k = 4 h is a top face (rails down). The rack, each
// bay and each level are units: "<id>", "<id>_<b>" (field "levels", a text
// with hole numbers) and "<id>_<b>_<j>" (field "no_front"). Each level gives
// an opening up to the next level. Bays stand gap apart on spacer plugs.
// Values:
//   bays    number of bays, or a list of bay widths in units.
//   depth   depth in units.
//   height  post length in units.
//   levels  list of hole numbers k of the levels, 0 is the lowest.
//   stiff   "panel" (sheets on the back, or the sides and the back), "plates"
//           (corner plates on the top, the bottom and one middle level),
//           "brace" (diagonal angles in the back and the sides) or "none".
//   width   bay width in units when bays is a number.
//   id      id of the rack, "" for no units.
//   sides   for "panel": "back" or "all" (sides and back).
//   shelves true: a shelf on each level that is not the top face.
//   gap     gap between bays in mm.
//   base, base_h, clearance   as in cgeocad_slotted_angle_stack.
// Example:
//   cgeocad_slotted_angle_rack(3, 5, 24, [0, 32, 64, 96], "panel", id = "rack");
module cgeocad_slotted_angle_rack(bays, depth, height, levels, stiff = "panel", width = 7, id = "", sides = "back",
    shelves = true, gap = 20, base = "none", base_h = 0, clearance = undef, bolts = false, steel = true) {
  ws = is_list(bays) ? bays : [for (i = [1 : bays]) width];
  nb = len(ws); s = _sa_s(); t = _sa_t(); g = _sa_g(); n4 = _sa_n() * height; fl = _sa_f();
  Ws = [for (w = ws) cgeocad_slotted_angle_size(w)]; D = cgeocad_slotted_angle_size(depth); H = cgeocad_slotted_angle_size(height);
  X = [for (b = [0 : nb - 1]) _sa_sum([for (i = [0 : 1 : b - 1]) Ws[i] + gap])];
  TW = X[nb - 1] + Ws[nb - 1]; bh = _sa_base_h(base, base_h);
  gaps = [for (b = [1 : 1 : nb - 1]) X[b] - gap / 2];
  st = id == "" ? stiff : cgeocad_value(id, "stiff", stiff);
  bid = function (b) id == "" ? "" : str(id, "_", b);
  lid = function (b, j) id == "" ? "" : str(id, "_", b, "_", j);
  kl = function (b) _sa_uniq(_sa_sort(_sa_ints(bid(b) == "" ? levels : cgeocad_value(bid(b), "levels", _sa_join(levels)))));
  ok = function (b) [for (k = kl(b)) if (k >= 0 && k <= n4) k];
  zone = 2 * t + fl + (st == "plates" ? 120 : 0);    // rails and corner plates over a level
  cgeocad_unit(id, [["stiff", "panel,plates,brace,none", stiff]]) translate([0, 0, bh]) {
    $cgeocad_slotted_angle_in = true;
    _sa_corner_note(true);
    cgeocad_note("strength", "Fix a tall rack to the wall, put heavy things low and add a brace. The library gives no load values");
    if (st == "none") cgeocad_warn("rack-fold", "The rack has no panel, plate or brace. It can fold");
    if (st == "panel" && H > 1200) cgeocad_note("not-tested", "Panels as the only stiffening of a tall rack are not tested");
    if (st == "plates") cgeocad_note("not-tested", "Corner plates as the stiffening of the rack are not tested");
    if (st == "plates" && H > 2460) cgeocad_warn("plates-height", "Corner plates are for racks of at most 2460 mm");
    if (st == "brace") cgeocad_note("not-tested", "Braces as the stiffening of the rack are not tested");
    for (b = [0 : nb - 1]) let (W = Ws[b], w = ws[b], ks = ok(b), L = len(ks), zs = _sa_rack_plugs(height, ks, zone),
        // bolt ends of the bay joints and the panel plugs, for the fills
        keep = _sa_keep([each b > 0 || (st == "panel" && sides == "all") ? ["left"] : [],
          each b < nb - 1 || (st == "panel" && sides == "all") ? ["right"] : [], each st == "panel" ? ["back"] : []], W, D, zs))
      translate([X[b], 0, 0]) cgeocad_unit(bid(b), [["levels", "text", _sa_join(levels)]]) {
        for (k = kl(b)) if (k < 0 || k > n4) cgeocad_warn("level-out", str("Level ", k, " is not on the posts (0 to ", n4, ")"));
        for (k = ks) if (k % 4 == 2) cgeocad_warn("level-across", str("Level ", k, ": the post hole is an across slot. A bolt does not pass"));
        for (j = [0 : 1 : L - 2]) if (ks[j + 1] - ks[j] < 3) cgeocad_warn("level-close", str("Levels ", ks[j], " and ", ks[j + 1], " are too close"));
        if (L < 2) cgeocad_warn("level-count", "A bay needs at least two levels");
        if (steel) for (cx = [0, 1], cy = [0, 1]) _sa_corner(W, D, 0, cx, cy, 0) _sa_post(height);
        for (j = [0 : 1 : L - 1]) let (k = ks[j], top = k == n4, f = [false, false, false, false,
            lid(b, j) == "" ? false : cgeocad_value(lid(b, j), "no_front", false) == true])
          cgeocad_unit(lid(b, j), [["no_front", "bool", false]]) {
            if (top) translate([0, 0, k * s + 2 * _sa_zp()]) mirror([0, 0, 1]) _sa_face(W, D, w, depth, f, bolts, steel);
            else translate([0, 0, k * s]) _sa_face(W, D, w, depth, f, bolts, steel);
            if (steel && _sa("hardware", "rows") != "solid") _sa_bolt_rows(_sa_bolts(f));
            // the heads of the corner bolts C of the next level are under its face plane, in the opening
            if (j < L - 1) let (k2 = ks[j + 1], z1 = k2 == n4 ? k2 * s + 2 * _sa_zp() - _sa_floor(f) : k2 * s,
                hb = cgeocad_bolt_head(8), c = _sa_g() + (t + _sa_e()) / 2, r = hb[0] / 2 / cos(30),
                heads = k2 == n4 ? [] : [for (x = [c, W - c], y = [c, D - c]) [[x - r, y - r, z1 - hb[1]], [x + r, y + r, z1]]])
              if (!top) _sa_open(W, D, H, k * s + _sa_floor(f), z1, k * s + _sa_seat(f), true, [0, 0], concat(keep, heads)) {
                $cgeocad_slotted_angle_cell = [b, j];
                if (shelves) cgeocad_slotted_angle_shelf();
                children();
              }
            if (st == "plates" && (j == 0 || j == L - 1 || j == floor(L / 2)) && steel)
              for (cx = [0, 1], cy = [0, 1]) translate([cx * W, cy * D, top ? k * s + 2 * _sa_zp() : k * s])
                mirror([cx, 0, 0]) mirror([0, cy, 0]) mirror([0, 0, top ? 1 : 0]) {
                  _sa_plate();                                                          // front or back face
                  rotate([0, 0, 90]) mirror([0, 1, 0]) translate([0, 0, 0]) _sa_plate();  // side face
                }
          }
        if (st == "plates" && steel) let (np = 8 * len([for (j = [0 : L - 1]) if (j == 0 || j == L - 1 || j == floor(L / 2)) 1]))
          { cgeocad_hardware("bolt-m8x16", "Bolt M8 x 16", 5 * np); cgeocad_hardware("nut-m8", "Nut M8", 5 * np); }
        if (steel && st == "panel") {
          _sa_panel("back", W, D, 0, H, zs, 8, 10, "osb-8");
          if (sides == "all" && b == 0) _sa_panel("left", W, D, 0, H, zs, 8, 10, "osb-8");
          if (sides == "all" && b == nb - 1) _sa_panel("right", W, D, 0, H, zs, 8, 10, "osb-8");
          if (H > 2440) cgeocad_note("panel-joint", "The rack is higher than one sheet. Join two sheets on the back");
        }
        if (steel && st == "brace" && L >= 2) let (free = _sa_free_post(height, ks, zone)) {
          if (len(free) < 2) cgeocad_warn("brace-fit", "No free post holes for a brace");
          else {
            _sa_brace(W - 2 * g, free[0], free, [[1, 0, 0, g], [0, 1, 0, D], [0, 0, 1, 0], [0, 0, 0, 1]]);   // back
            if (b == 0) _sa_brace(D - 2 * g, free[0], free, [[0, -1, 0, 0], [1, 0, 0, g], [0, 0, 1, 0], [0, 0, 0, 1]]);   // left side
            if (b == nb - 1) _sa_brace(D - 2 * g, free[0], free, [[0, 1, 0, W], [-1, 0, 0, D - g], [0, 0, 1, 0], [0, 0, 0, 1]]);   // right side
            cgeocad_hardware("bolt-m8x16", "Bolt M8 x 16", 2 * (1 + (b == 0 ? 1 : 0) + (b == nb - 1 ? 1 : 0)));
          }
        }
        if (steel && b < nb - 1) {
          for (z = zs, y = [g, D - g]) translate([W, y, z]) rotate([0, 90, 0]) _sa_plug(gap);
          if (len(zs)) { cgeocad_hardware(str("bolt-m8x", _sa_bolt_len(2 * t + gap)), str("Bolt M8 x ", _sa_bolt_len(2 * t + gap)), 2 * len(zs)); cgeocad_hardware("nut-m8", "Nut M8", 2 * len(zs)); }
        }
      }
    if (steel) translate([0, 0, -bh]) _sa_base(base, [TW, D], bh, gaps, gap);
  }
  if (!is_undef(clearance)) let ($cgeocad_slotted_angle_base = _sa_base_free(base, TW, bh, gaps), sp = $cgeocad_slotted_angle_base[1])
    translate([len(sp) ? sp[0][0] : 0, 0, 0]) cgeocad_slotted_angle_clearance(clearance, "under");
}
