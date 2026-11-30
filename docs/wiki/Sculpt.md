# Sculpt

The plugin **Sculpt** changes the shape of an object after OpenSCAD builds it. It can make a dome, a mushroom cap, an onion dome, a twist, a bend, a smooth surface or a rough surface. These shapes are difficult to write in OpenSCAD.

## How it works

- A **step** is one change of the shape, with a name, for example "Mushroom roof".
- The steps are data of the object in the [project](Projects). The `.scad` file does not change.
- At each build, OpenSCAD makes the mesh of the object first. Then the steps change the mesh, in their order.
- When you change a parameter, the object builds again, and the same steps run again on the new mesh. The AI assistant is not necessary for this.
- A step finds its place on the object by the name of a part, for example **Roof**. When the house gets more floors, the step finds the roof at its new height.

The names of the parts come from the `.scad` file. The module `cgeocad_part` of the [CgeoCAD library](Library) gives a part its name:

```openscad
use <cgeocad/core.scad>

cgeocad_part("Walls") walls();
cgeocad_part("Roof") roof();
```

A step can also use a box, for example "all above a height". The limits of the box can be formulas of the parameters, so that the box follows a change too.

## Include the plugin

A step runs only when the model includes the plugin. When an object has steps and the model does not include Sculpt, the window shows "This model uses Sculpt. Include it?". Click **Include**. See [Plugins](Plugins#include-a-plugin).

## Ask the AI assistant

The easy way to make a step is to ask the [AI assistant](AI-assistant), for example:

- "Give the roof a mushroom shape."
- "Make the top of the tower an onion dome."
- "Make the walls look like rough stone."
- "Twist the top half of the vase."

The assistant reads the guide of the plugin, adds a step with a clear name, and looks at the result. When the step has a problem, for example a part name that the model does not have, the assistant gets the reason and can correct the step.

## The Sculpt tab

The plugin adds the tab **Sculpt** at the right edge of the window.

**Steps** lists the steps of the selected object:

| Column | What it shows |
|---|---|
| Step | The name of the step |
| Where | The part, **Box** or **All** |
| Result | **Done**, **Problem**, **Off** or **Waits** (the build is not done) |

Click a row to select a step. The buttons below the list change the selected step: **Switch off** or **Switch on**, **Remove**, **Move up** and **Move down**. A step with a problem shows the reason below the list. The **Checks** tab shows it too.

**Step** shows the values of the selected step:

- **The step changes the object**: switch the step on or off.
- **Name**, **Part**.
- **Blend**: the width of the change at the border of the part, in mm. The border does not move, so the part stays joined to the rest of the object.
- **Detail**: the longest edge of the new triangles, in mm. A flat face has few triangles, so a step makes more of them. A small detail gives a smooth surface and a slower build.
- The values of each operation, for example the angle of a twist.

A value can be a number or a formula, for example `rsize / 20`. `rsize` is the largest size of the part. A formula can also use the parameters of the model, for example `floors * floor_h`.

**Add a ready step** adds a step without the assistant. Select a **Shape** and a **Part**, then click **Add step**.

| Shape | What it does |
|---|---|
| Mushroom cap | A round cap that is wider than its base |
| Dome | Half of a sphere on the part |
| Onion dome | A dome that is wide at the bottom and has a point at the top |
| Round | Makes the part round |
| Smooth | Makes the edges and the corners round |
| Inflate | Makes the part larger along its surface |
| Twist | Turns the part from the bottom to the top |
| Bend | Bends the part to the side |
| Taper | Makes the part narrow at the top |
| Rough surface | A surface like stone or bark |

**Edit > Undo** removes the last change of the steps.

## Limits

- Only an OpenSCAD object can have steps. A mesh file and a box cannot.
- A part inside a boolean of the model, for example an `intersection` or a `difference` around `cgeocad_part`, has no mesh of its own. A step on that part gives a warning. Put the boolean inside the part, as `bunny.scad` of the Garden example does for its feet.
- The steps move the points of the mesh. They do not cut holes and do not add parts. A very large change can make the surface go through itself.
- An object with steps shows as one mesh. The parts of a module split do not show, and **Export multicolor 3MF** for a slicer is not available for it.
- A step makes more triangles. **Most triangles of a step** in **File > Settings > Plugins** sets the limit. When a step stops at the limit, the **Checks** tab tells it.
- The steps are in the project file. `cgeocad export` of a `.scad` file alone does not run them. The export of a project to GLB runs them. See [Command line](Command-line#projects).

## Example

**File > Examples > Garden** has two models with steps:

- **Mushroom house**: a small house with the step "Mushroom roof". Include the plugin, then change **floors** or **width** in the **Parameters** tab: the roof keeps its shape.
- **Bunny**: a sitting rabbit in the pose of the Stanford bunny, the test model of 3D scans and printers. OpenSCAD makes it from spheres. Three steps bend the ears to the back, blend all parts into one soft body and give the surface the small bumps of a scan. Change **ear_length** or **head_turn**: the steps run again.

## For authors

The format of the steps in the project file is in [Project file](Project-file#steps). The MCP tools are in [MCP reference](MCP-reference). A plugin that changes meshes is described in [Plugin development](Plugin-development#mesh-steps).
