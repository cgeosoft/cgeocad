# Project file

*Advanced topic. This page is for persons who write project files or tools for them.*

*The crate `libs/scene` reads and writes this format. The window, the command line and the MCP tools use it: see [Projects](Projects) and [Command line](Command-line#projects).*

A project is a folder with a `.cgeocad` file. The file is YAML. It holds the data of the OpenSCAD models, the objects of the project, their places and values, the scenes and the saved views. The objects are OpenSCAD models, mesh files and boxes. The `.scad` files hold only OpenSCAD code.

## Example

```yaml
# yaml-language-server: $schema=https://cad.cgeosoft.com/schema/project-1.json
cgeocad_project: 1
title: Storage room
length_unit: mm

plugins:
  slotted-angle: "^0.1"
  cabinet: "^0.1"

settings:
  slotted-angle: { kerf: 1 }

materials:
  steel: { color: "#5f636a", roughness: 0.6, metal: 0.15 }

models:
  wall-rack.scad:
    title: Wall rack
    description: A rack of slotted angle for the long wall.
    sets:
      Tall:
        values: { height: 2400 }
    plugins: { slotted-angle: 0.1.0 }
  workbench.scad:
    title: Workbench
    sets:
      wide:
        values: { width: 1800 }

objects:
  - id: wall
    name: Wall rack
    type: scad
    file: wall-rack.scad
    material: steel
    values: { length: 2400, height: 2000 }
    place: { at: [0, 0, 0], turn: [0, 0, 0] }
    units: { bay_1: { levels: 5 } }
  - id: bench
    type: scad
    file: workbench.scad
    set: wide
    place: { at: [2600, 0, 0], turn: [0, 0, 90] }
  - id: printer
    type: mesh
    file: models/printer.stl
    place: { at: [2700, 100, 990] }
  - id: crate
    type: box
    size: [400, 300, 200]

scenes:
  - id: room
    show: [wall, bench, printer, crate]
  - id: bed
    show: [bench]
    values: { bench: { mode: bed } }

views:
  - { name: Front, yaw: -1.571, pitch: 0, fit: true }
```

## The keys

| Key | Value |
|---|---|
| `cgeocad_project` | The version of the format: `1`. This key is necessary. CgeoCAD does not read a file with a newer version. |
| `title` | The name of the project. |
| `length_unit` | The unit that the window shows for lengths: `mm`, `cm`, `m` or `in`. Default: `mm`. The file always holds millimeters. |
| `plugins` | Plugin id and version range. See [Plugins and the lock file](#plugins-and-the-lock-file). |
| `settings` | Plugin settings of the project: plugin id to a mapping of settings. |
| `materials` | Material name to a material. See [Materials](#materials). |
| `models` | The data of each OpenSCAD model: `.scad` path to an entry. See [Models](#models). |
| `objects` | The list of objects. See [Objects](#objects). |
| `scenes` | The list of scenes. See [Scenes](#scenes). |
| `views` | The list of saved cameras. See [Views](#views). |
| `x-...` | A key for other tools. CgeoCAD keeps it but does not read it. |

## Objects

| Key | Value |
|---|---|
| `id` | The unique id of the object. Letters, digits, `_` and `-`. Scenes use it. Necessary. |
| `name` | The name that CgeoCAD shows. Default: the id. |
| `type` | `scad` (an OpenSCAD model), `mesh` (an STL or 3MF file) or `box`. Necessary. |
| `file` | The `.scad` or mesh file. Necessary for `scad` and `mesh`. |
| `size` | Width, depth and height of a box in mm. Necessary for `box`. One corner of the box is at the origin of the object. |
| `material` | The name of a material of the project. |
| `set` | The name of a [parameter set](Parameter-sets) in the entry of the model in `models`. |
| `values` | Parameter values. They win over the set. |
| `place` | The fixed place. See [Places](#places). |
| `units` | Unit values: unit id to a mapping of values. They win over the `units` of the entry of the model. |
| `settings` | Plugin settings of this object. They win over the settings of the project. |
| `steps` | Mesh steps of plugins, in their order. See [Steps](#steps). |

- Paths are relative to the project file. An absolute path gives a warning, because the project then does not work on other computers.
- A new object gets its id from its name: `Wall rack` gives `wall_rack`. When the id is used, CgeoCAD adds `_2`, `_3` and so on. The id does not change when the name changes, so the scenes keep their objects.
- Two objects with the same id are an error.

## Steps

`steps` of an object is a list of mesh steps. After the build of the object, a plugin with mesh steps, for example [Sculpt](Sculpt), changes the mesh with its steps, in the order of the list. Only an OpenSCAD object (`type: scad`) runs steps.

```yaml
objects:
  - id: house
    type: scad
    file: house.scad
    steps:
      - plugin: sculpt
        name: Mushroom roof
        on: { part: Roof }
        ops:
          - { op: cast, shape: dome, fit: outside }
          - { op: flare, profile: [[0, 1], [0.2, 1.2], [0.55, 1.1], [1, 1]] }
          - { op: smooth, times: 2 }
```

| Key | Value |
|---|---|
| `plugin` | The id of the plugin that runs the step. Necessary. |
| `name` | The name that the window shows. |
| `off` | `true`: the step does nothing. Default: `false`. |

The plugin owns the other keys of a step. CgeoCAD keeps them as they are. The keys of Sculpt are in the guide that the MCP tool `sculpt_guide` gives (see [MCP reference](MCP-reference#steps)).

- A step runs only when the entry of the model includes its plugin (`plugins` in `models`). Else the window asks the user to include the plugin. See [Plugins](Plugins#include-a-plugin).
- An item without a text `plugin`, or a `steps` value that is not a list, gives a warning. CgeoCAD does not use it.
- A version of CgeoCAD before the steps keeps the key `steps` with a note, and does not run the steps.

## Models

`models` holds the data of the OpenSCAD models of the project. The key of an entry is the path of the `.scad` file, as in `file` of a `scad` object. All objects of one `.scad` file use its entry. The values of each object stay in the object.

```yaml
models:
  part-selector.scad:
    title: Part selector
    description: A box with a lid and four feet.
    author: Your name
    license: MIT
    url: https://example.com/part-selector
    parts:
      - id: box
        name: Box
        color: "#4e8fd6"
      - id: lid
        name: Lid
        color: "#59a14f"
      - id: feet
        name: Foot
        color: "#e15759"
    sets:
      Small box:
        description: The default box.
      Card box:
        description: A box for playing cards.
        values:
          width: 65
          depth: 80
          lid_t: 4
```

All keys of an entry are optional. A model without an entry works too.

| Key | Value |
|---|---|
| `title` | The name of the model. The **Project** tab and the start page show it. |
| `description` | What the model is. |
| `author`, `version`, `license`, `url` | More text about the model. |
| `parts` | The part names. See [Parts](#parts). |
| `part_parameter` | The parameter that selects a part. Default: `part`. |
| `multicolor` | `true`: the parts are the colors of one object. See [Multicolor prints](Multicolor-prints). Default: `false`. |
| `sets` | The parameter sets. See [Sets](#sets). |
| `units` | The values of the units of the model. See [Units](#units). |
| `plugins` | The plugins of the model, each with the exact version of its library. CgeoCAD writes it when you click **Include**. |
| `settings` | Plugin settings of this model, by plugin id. |
| `x-...` | A key for other tools. CgeoCAD does not read it. |

The window writes the sets, the units, the plugins and the settings of a model into its entry. It changes only the keys that changed. The comments of the other keys and entries stay.

### Parts

The model selects one part with a string parameter. The value `all` shows all parts:

```openscad
part = "all"; // [all, box, lid, feet]

if (part == "all" || part == "box") box();
if (part == "all" || part == "lid") lid();
if (part == "all" || part == "feet") feet();
```

The `parts` list of the entry gives each other value a name:

```yaml
    parts:
      - id: box        # the value of the part parameter
        name: Box      # the name that CgeoCAD shows
        color: "#4e8fd6"  # quotes: without them, # starts a comment
      - id: lid
        name: Lid
      - feet           # only the id: the name is "feet"
```

- The order of the list is the order in the dropdown list of the parameter. For a multicolor model, it also sets the filament number.
- `color` sets the color of a part: `#RRGGBB` or a color name (white, black, red, green, blue, yellow, orange, purple, pink, brown, cyan, magenta, gold, silver, gray). The 3D view, the thumbnail and the photo with **Part colors** on show the part in this color. **Colors…** in the **Parts** card can change it. In a multicolor model, it is also the color of the filament.
- The parameter must be a string parameter in the `.scad` file, not in the `Hidden` group. A dropdown list in the `.scad` file is optional. With the list, the part selection also works in the OpenSCAD Customizer. The names of the entry replace the labels of the list.
- Without `parts`, the labels of a `part` list in the `.scad` file are the part names, and a `cgeocad_part` list is a multicolor list. `echo(cgeocad_color = ...)` sets the color of a part without a `color`.
- For the rules of the parts, see [Write models for CgeoCAD](Write-models-for-CgeoCAD#names-for-the-parts).

### Sets

```yaml
    sets:
      Big:
        description: For the workshop.
        values:
          width: 80          # number
          shape: round       # text
          label: "5"         # text that looks like a number: use quotes
          lid: true          # true or false
          offset: [0, 5]     # vector
```

A parameter that is not in the set keeps the default of the model. A set without values gives the defaults. See [Parameter sets](Parameter-sets).

### Units

A model with the [CgeoCAD library](Library) can have units: parts that you click and change in the **Unit** card (see [Units](Units)). CgeoCAD writes the values into the `units` block of the entry:

```yaml
    units:
      shelf:             # the id of the unit in cgeocad_unit()
        brackets: 3      # the key of a field and its value
        width: 900
    plugins: { slotted-angle: 0.1.0 }
    settings:
      slotted-angle: { kerf: 1.5 }
```

- A value is a number, `true` or `false`, or a text.
- CgeoCAD gives the values to OpenSCAD as `$cgeocad_values`, and the settings as `$cgeocad_settings`. The `.scad` file does not change.
- A value for a unit that the model does not have stays in the file and gives a note. A value of the wrong type or out of the limits is not used and gives a note.

### Problems in an entry

- An unknown key, a part without an `id` or a wrong color gives a warning. CgeoCAD does not use that item. The warnings show in a message and at the top of the OpenSCAD output.
- A `parts` list for a parameter that the model does not have gives a warning. CgeoCAD then uses the dropdown list of the `.scad` file.

## Places

```yaml
place: { at: [2600, 0, 0], turn: [0, 0, 90] }
```

- `at` is the move in mm: x, y and z. Default: `[0, 0, 0]`.
- `turn` is the turn in degrees: first about x, then about y, then about z, about the fixed axes. This is the order of `rotate([x, y, z])` in OpenSCAD. Default: `[0, 0, 0]`.
- The turn is done first, then the move.
- A place is a number. It does not follow another object. What must move together is in one `.scad` file.

## Materials

| Key | Value |
|---|---|
| `color` | `#RRGGBB` or `#RRGGBBAA`. Use quotes: without them, `#` starts a comment. Default: `#cccccc`. |
| `roughness` | 0 (smooth) to 1 (rough). Default: 0.5. |
| `metal` | 0 (not metal) to 1 (metal). Default: 0. |

The view and the GLB export use the materials.

## Scenes

| Key | Value |
|---|---|
| `id` | The unique id of the scene. Necessary. |
| `name` | The name that CgeoCAD shows. Default: the id. |
| `show` | The ids of the visible objects, in order. |
| `values` | Values for each object: object id to a mapping of values. They win over the values of the object. |

One `.scad` file can show two forms of one object, for example a bench and a bed with a value `mode`. Two scenes show the two forms. CgeoCAD compares the parts of the two scenes and gives a warning when they are different.

## Views

| Key | Value |
|---|---|
| `name` | The unique name of the view. Necessary. |
| `yaw` | The turn about the vertical axis, in radians. Default: 0. |
| `pitch` | The angle above the horizontal, in radians. Default: 0. |
| `fit` | `true`: the camera fits the visible objects. Default: `false`. |
| `distance` | The distance from the camera to the target, in mm. Optional. |
| `target` | The point that the camera looks at, in mm. Optional. |
| `fov` | The vertical field of view, in degrees. Optional. |
| `ortho` | `true`: orthographic projection. Optional. |

## Values and settings

A value of an object comes from the first of these that has it:

1. The `values` of the scene for the object.
2. The `values` of the object.
3. The set of the object in the entry of the model.
4. The default in the `.scad` file.

A plugin setting comes from the first of these that has it:

1. The `settings` of the object.
2. The `settings` of the project.
3. The `settings` of the entry of the model.
4. The settings of the user.
5. The default of the plugin.

## Plugins and the lock file

`plugins` gives a version range for each plugin:

- `^0.1`: 0.1.0 and newer, below 0.2.0.
- `^1.2`: 1.2.0 and newer, below 2.0.0.
- `^0.0.3`: only 0.0.3.
- `0.1.0`: only this version.

Use quotes. Without them, YAML reads `0.1` as a number.

CgeoCAD writes the exact versions to `<name>.cgeocad.lock` next to the project file, for example `room.cgeocad.lock`. The lock file is YAML:

```yaml
# CgeoCAD writes this file. Do not change it.
cgeocad_lock: 1
plugins:
  cabinet: { version: "0.1.2", sha256: "<64 hex digits>" }
  slotted-angle: { version: "0.1.0", sha256: "<64 hex digits>" }
```

- `sha256` is the SHA-256 of the plugin package, in 64 lower case hex digits.
- The plugins are sorted by id.
- CgeoCAD tells when a version in the lock file is not in the range of the project, or when a plugin of the project is not in the lock file.
- For a plugin that is part of CgeoCAD, `sha256` is the SHA-256 of its manifest and its SCAD library files.
- CgeoCAD writes the lock file when it saves a project with included plugins.
- Opening a project never installs a plugin. CgeoCAD includes the plugins of a project only when the user accepts them. In the command line, this is the option `--include-plugins`. The lock file does not accept plugins.

## Save

A save writes only the blocks that changed. In `plugins`, `settings`, `materials`, `models`, `objects`, `scenes` and `views`, it writes only the entries that changed. In a changed entry of `models`, it writes only the keys that changed. Comments and the order of the other blocks and entries stay. A changed entry keeps the comments above it, but not the comments in it.

## Unsaved projects and working copies

- A `.scad` file that you open alone is in an unsaved project. CgeoCAD keeps it in the folder `temp-projects` of the [settings folder](OpenSCAD-engine-and-files), with one object at the origin. Its paths are absolute. Nothing is written next to the `.scad` file. The next open of the same file opens the same unsaved project. CgeoCAD keeps the 100 unsaved projects that you used last.
- When a project in the folder of the `.scad` file lists the model, the unsaved project starts with a copy of its entry, for example the title, the sets and the plugins. With two such projects, the first one in name order.
- **File > Save project** of an unsaved project asks for a file. The paths become relative to it.
- The window does not change a project file until **File > Save project**. It writes each change to a working copy in the same folder `temp-projects` after a short time, and when you open another file or close the window. After a crash, the next open of the project offers the changes: **Restore** or **Discard**. **Save project** and **File > Discard changes…** remove the working copy.

## Model data of version 0.9

Version 0.9 kept the data of a model in `<model>.yml` next to the `.scad` file. Later versions do not read `.yml` files or the `.json` files of the OpenSCAD Customizer. CgeoCAD does not delete them. To keep the data of a model:

1. Open the `.scad` file in CgeoCAD and use **File > Save project**. Or open your project file.
2. Open the project file and your `.yml` file in a text editor.
3. Under `models:`, find the entry of the `.scad` file. Make one if it is not there: the path of the `.scad` file as in `file` of its object, then a colon.
4. Copy all keys of the `.yml` file except `cgeocad` (or `cocad`) into the entry, with two more spaces at the start of each line.
5. Save the file, and open the project in CgeoCAD again.

The JSON Schema of the old format stays at <https://cad.cgeosoft.com/schema/model-1.json>. The keys of an entry are the keys of that format, without `cgeocad`. The old page [Model definition](Model-definition) points here.

## Problems in the file

- These problems stop the read, with the line number where it is known: text that is not YAML, no `cgeocad_project` key, a newer version, an object or a scene without a correct `id`, two objects or two scenes with the same id, an object without a correct `type`, `file` or `size`.
- These problems give a warning: an unknown `length_unit`, a wrong version range, a wrong material value, a material that does not exist, an absolute path, a wrong `place`, an object id in a scene that does not exist. CgeoCAD skips or changes the bad item.
- An unknown key gives a note. CgeoCAD keeps it in the file. Keys that start with `x-` give no note.

## Export > Package

**Export > Package** writes the project folder as one zip:

- The project file and its lock file.
- The files of the objects, at their paths relative to the project file. The data of the models is in the project file.
- Files outside the project folder in `external/`, with a warning.
- The SCAD libraries that the models use in `libraries/`, at their include paths, for example `libraries/BOSL2/std.scad`.

## GLB export

The GLB export writes the visible objects of a scene as a binary glTF 2.0 file, in meters with y up. Each different shape is in the file one time. Each copy is a node.

## Schema

The JSON Schema of the format is at <https://cad.cgeosoft.com/schema/project-1.json>. The first line of the example tells the YAML extension of VS Code and other editors to use it.
