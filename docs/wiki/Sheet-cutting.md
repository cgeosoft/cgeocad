# Sheet cutting

The plugin **Sheet cutting** makes a plan to cut the sheet parts of a model from whole sheets, for example plywood or OSB. It also makes a drawing of each part. See [Plugins](Plugins) for how a model includes a plugin.

The plugin has no modules. It reads the sheet parts of the model: the parts of `cgeocad_sheet()` of the [CgeoCAD library](Library), and the sheets of the other plugins. When a model has sheet parts, the **Parameters** tab offers to include it.

## The Sheets tab

- **Saw kerf**: the width of the saw cut.
- **Trim edge**: the edge that you cut off each sheet first.
- **Keep the grain along the length**: the parts do not turn.
- One line for each material: the number of sheets, their size and the waste.
- **Parts**: each part with a letter, its size, its material and its number. Click a row to select the part in the 3D view. **Show full table** opens the table in a window when the panel is too narrow for all columns.

A change of a setting is saved in the data of the model in the project file.

## The sheet plan

Click **Sheet plan**. A window shows each sheet with its parts, their letters and the saw cuts in their order. The parts are cut in strips. A part with a shape that is not a rectangle uses its bounding rectangle.

- **Save PDF** saves the sheet plan.
- **Panel drawings** saves a drawing of each different part: its outline, its sizes, its number and its material, as PDF or DXF. A DXF file has one page; CgeoCAD writes `name.dxf`, `name-2.dxf` and more.

**Plugins > Sheet cutting** has the same documents.

## Command line

```bash
cgeocad documents cabinet.scad -o out/
```

This writes the sheet plan PDF, the panel drawings PDF and the DXF files of all included plugins. See [Command line](Command-line).
