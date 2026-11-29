# Slotted angle

The plugin **Slotted angle** makes frames, racks and shelves from slotted steel angle, the steel angle with rows of holes. It also makes a plan to cut the angles from raw beams. See [Plugins](Plugins) for how a model includes a plugin.

## Start with a template

1. On the start page, click **Storage rack** in the card **New from a template**.
2. Select a file name. CgeoCAD writes the model and opens it, with the plugin included.
3. Change **Bays**, **Height** or **Levels** in the parameters at the left.

The other templates are **Storage wall**, **Workbench** and **Trolley**. In the **Examples** tab of the start page, the last row **Storage room** (an example model of the Slotted angle plugin) opens a rack along two walls of a room.

A size is in units of 76.2 mm (4 hole steps). A frame of 7 × 7 × 3 units is 578.9 × 578.9 × 274.1 mm. In the templates, the **Parameters** tab shows this outside size of the frame at the left of each size value, for example "578.9 mm" for a bay width of 7. Panels, plates and a base add to it: the bar at the bottom of the tab shows the full size of the model.

## Modules

A `.scad` file needs these two lines:

```openscad
use <cgeocad/core.scad>
use <cgeocad/slotted-angle.scad>
```

| Module | Makes |
|---|---|
| `cgeocad_slotted_angle(units)` | One angle |
| `cgeocad_slotted_angle_frame(w, d, h)` | A box frame of 4 posts and 8 rails |
| `cgeocad_slotted_angle_stack(nx, ny, nz)` | Box frames next to and on top of each other |
| `cgeocad_slotted_angle_rack(bays, depth, height, levels)` | A rack of bays with posts over the full height |
| `cgeocad_slotted_angle_shelf()`, `cgeocad_slotted_angle_panel()`, `cgeocad_slotted_angle_top()` | Sheets on a frame |
| `cgeocad_slotted_angle_feet()`, `cgeocad_slotted_angle_legs()`, `cgeocad_slotted_angle_casters()` | Bases |
| `cgeocad_slotted_angle_clearance(size)` | A box that must stay free, for example under a frame |

An AI assistant gets the full list with values and examples from the MCP tool `list_library`.

## The Beams tab

The tab **Beams** shows how many raw beams to buy and how to cut them:

- **Raw beam length**, **First round hole** and **Saw kerf** of the raw beam, and **Plan for**: this model or the whole project. **File > Settings > Plugins** has the same four values for all models. A change in the tab is saved in the data of the model in the project file. The line below these values tells which of them come from the settings (see [Plugins](Plugins#settings-of-a-plugin)).
- **Raw beam length** and **First round hole** are fields: click a field and type the value that you measured.
- **To buy**: the number of raw beams. **Steel**, **In pieces** and **Waste** tell how much of the steel you use.
- **Pieces**: each angle length with its number. Click a row: CgeoCAD selects these angles in the 3D view. Click an angle in the 3D view: its row shows in the selection color.

The [Parts list](Parts-list) shows the raw beams to buy in place of the single angles.

## The cutting plan

Click **Cutting plan**. A window shows one bar for each group of equal beams, with the cuts at the holes and the offcuts hatched. You can move this window to a second screen.

Click **Save PDF** to save the beam cut list. The PDF prints at 1:1 where it fits. **Plugins > Slotted angle > Save beam cut list…** saves it too.

## Change a bay

A rack has a unit for each bay. Click an angle of the rack in the 3D view. The **Unit** card shows its values, for example **Levels**. A change goes to `units:` in the data of the model in the project file, and the model builds again. The `.scad` file does not change. See [Units](Units).

## Checks

The **Checks** tab shows the problems that the plugin finds, for example a bolt that does not go through two holes. The 3D view shows a label at the place of such a bolt.

## Command line

```bash
cgeocad run slotted-angle cut_plan rack.scad --json   # the cut plan as JSON
cgeocad documents rack.scad -o out/                   # the beam cut list PDF
```

See [Command line](Command-line).
