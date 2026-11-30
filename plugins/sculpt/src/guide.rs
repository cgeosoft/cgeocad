//! The text for an AI agent: the MCP prompt `sculpt` and the answer of the MCP tool `sculpt_guide`.

/// The name of the MCP prompt.
pub const GUIDE_NAME: &str = "sculpt";

/// How an agent makes sculpt steps.
pub const GUIDE: &str = r#"Sculpt steps of CgeoCAD

A sculpt step changes the shape of an object after OpenSCAD builds it: a dome, a mushroom cap, a twist, a bend, a smooth or rough surface. The steps are data of the object in the project file. When the user changes a parameter, CgeoCAD builds the model again and runs the same steps on the new mesh. You are not needed for that. So make each step follow the model:

1. Find the region by a part name, not by numbers. In the .scad file, name the part with the CgeoCAD library:
     use <cgeocad/core.scad>
     cgeocad_part("Roof") roof();
   Then use on: { part: "Roof" }. The region is the triangles on the surface of the part (or inside it), also after a change of size or place. list_steps gives the part names of the object.
2. When there is no part, use a box with expressions of the parameters: on: { box: { z: ["floors * floor_h", null] } }. null is no limit.
3. Give sizes relative to the region: "rsize / 20" in place of 150.

Tools: sculpt_guide (this text), list_steps, add_step, set_step, remove_step. A change builds the object again and gives the findings of the steps. Read them: an empty region or a bad value gives a warning, and that step does not change the mesh. The model must include the plugin Sculpt. If it does not, the step is saved, and the window asks the user to include the plugin. Tell the user to click Include.

A step:
  {
    "name": "Mushroom roof",                  # the name in the Sculpt tab
    "on": { "part": "Roof", "soft": "rsize / 8" },
    "detail": "rsize / 40",
    "ops": [
      { "op": "cast", "shape": "dome" },
      { "op": "flare", "profile": [[0, 1.35], [0.45, 1.15], [1, 1]] },
      { "op": "lift", "profile": [[0, 0], [0.6, 0], [1, "-rz * 0.35"]] },
      { "op": "smooth", "times": 2 }
    ]
  }

Region "on" (all keys are optional; no "on" is the whole object):
  part   a part name or a list of names
  box    { x: [min, max], y: [min, max], z: [min, max] }, each limit a number, an expression or null
  soft   the blend at the border in mm (default rsize / 8). The border points do not move, so the region stays joined to the rest
  pin    false lets the border move too (for a part that touches nothing)
detail: the longest edge of the region in mm (default rsize / 48). A flat face has few triangles, so the operations need this detail. 0: no new triangles. A smaller detail gives more triangles and a slower build.

Operations, in their order. The frame of each one is the box of the region before it. t goes from 0 at the start to 1 at the end of the region along the axis.
  smooth   times (3), amount (0 to 1, 0.5)          rounds edges and corners, keeps the size
  inflate  amount mm (rsize / 20)                   moves the surface out along its normals, in for a negative amount
  cast     shape sphere | dome | cylinder, amount (0 to 1, 1), axis (z)
                                                    moves the region to the round shape that fits in its box. dome: half a sphere on the face at the start of the axis
  flare    profile [[t, scale], ...], axis (z)      scales across the axis: 1 keeps the size, 1.3 is 30 % wider
  lift     profile [[r, mm], ...], axis (z)         moves along the axis by the distance from the axis: r is 0 at the axis and 1 at the edge
  twist    angle degrees (90), axis (z)             turns each height by its part of the angle
  bend     angle degrees (45), axis (z), toward (x) bends the region along the axis into an arc
  noise    amount mm (rsize / 60), size mm (rsize / 10), seed (1), octaves (3)
                                                    a rough surface, for stone, bark or skin
  move     by [x, y, z] mm                          moves the region (with its blend)
  scale    by number or [x, y, z]                   scales the region about its middle
An axis can have a minus: "-z" starts at the top. A profile goes through its points with a smooth curve.

Numbers: each number can be a text with an expression: + - * / % ^, parentheses, min, max, abs, sqrt, sin, cos, tan (degrees), floor, ceil, round, pi. The names are the parameters of the object (true is 1), the bounds of the object before the step (xmin, xmax, ymin, ymax, zmin, zmax) and of the region (rxmin to rzmax, the sizes rx, ry, rz, and rsize, the largest size).

Ready steps (the Sculpt tab has them too): Mushroom cap, Dome, Onion dome, Round, Smooth, Inflate, Twist, Bend, Taper, Rough surface. Examples:
  Dome: [{ "op": "cast", "shape": "dome" }]
  Onion dome: cast dome, then flare [[0, 1], [0.3, 1.25], [0.75, 0.5], [1, 0.05]], then smooth 2
  Twisted tower: on { box: { z: ["zmin + 100", null] } }, [{ "op": "twist", "angle": 120 }]
  Rough rock: [{ "op": "noise", "amount": "rsize / 30", "size": "rsize / 6", "octaves": 4 }, { "op": "smooth", "times": 1 }]

Rules:
- Make a new step for each change that the user asks for, with a clear name. Change a step with set_step. Do not change the .scad file for a shape that a step can make.
- Keep the region small: a step on the whole object moves all of it.
- A part inside a boolean of the model (for example an intersection or a difference around cgeocad_part) has no mesh of its own, and a step on it gives a warning. Put the boolean inside the part: cgeocad_part("Feet") intersection() { feet(); floor(); }.
- The steps change the whole mesh of the object. The parts of a module split and the export of each part for a slicer are not available for an object with steps.
- Check the result: view_model after the build.
"#;
