# Plugins

A plugin adds functions to CgeoCAD for one type of furniture or work. For example, the plugin **Slotted angle** adds frames and racks of steel angle, and a plan to cut the angles from long beams.

A plugin can add:

- modules for your `.scad` files, for example `cgeocad_slotted_angle_rack()`,
- a tab in the tab strip at the right edge of the window, for example **Beams**, **Sheets** or **Prices**. The tab shows an icon and its name. A small window shows only the icon: point to it to see the name,
- a card below the **Unit** card, for example the **Cabinet** card,
- its own windows, for example **Beam cutting plan** and **Sheet plan**,
- documents that you can save, for example a cut list as PDF,
- templates and examples on the start page,
- settings in **File > Settings > Plugins**.

## The plugins of CgeoCAD

| Plugin | What it does | Page |
|---|---|---|
| Slotted angle | Frames, racks, shelves and bases of slotted steel angle. A plan to cut the angles from raw beams | [Slotted angle](Slotted-angle) |
| Cabinet | Wood carcasses, shelves, doors and drawers, in a wood cabinet or in a steel frame | [Cabinet](Cabinet) |
| Sheet cutting | A plan to cut the sheet parts from whole sheets, and drawings of each part | [Sheet cutting](Sheet-cutting) |
| Price list | The prices of the parts to buy, the totals and a shopping list | [Prices](Prices) |
| Sculpt | Steps that change the shape of an object after the build: domes, mushroom caps, twists, bends, smooth and rough surfaces | [Sculpt](Sculpt) |

These plugins are in the app. You can also install other versions of plugins from a folder on your computer. See [Installed plugins](#installed-plugins).

## The tables of a plugin tab

A table in a tab of a plugin shows all its columns in the width of the panel, when the panel has the room.

- A text that is longer than its column ends with "…". Point to the row to see the full text.
- When the panel cannot show all columns, a shadow at the edge of the table and a text below it, for example "5 more columns", tell that. Hold Shift and turn the mouse wheel to move the table to the side, or make the panel wider.
- **Show full table** below a table with cut text opens the table in a window with the full width of its columns. You can move the window and change its size. A click on a row selects the row in the window and in the tab. **Hide full table**, or the cross of the window, closes it.

## Include a plugin

A plugin works only for a model that includes it. A model without plugins looks as before: it has no new tabs and no new menu.

1. Open a model that uses a plugin, for example a file with `use <cgeocad/slotted-angle.scad>`.
2. The panel at the left shows a notice above each of its tabs: "This model uses Slotted angle 0.1. Include it?" A model that does not build without the plugin also shows "This model needs the plugin Slotted angle." in the 3D view.
3. Click **Include** in the notice or in the 3D view. CgeoCAD writes the plugin and its version to `plugins:` in the data of the model in the project file, and builds the model again.

CgeoCAD asks one time for a project. When two or more models of a project use plugins, the notice names all of them: "This project uses the plugins Slotted angle and Cabinet. Include them?" **Include all** writes each plugin to the data of the model that uses it. Point to the button to see the models and their plugins.

An object with [sculpt steps](Sculpt) also shows the notice when its model does not include the plugin of the steps. The steps do not run before your click.

CgeoCAD never includes a plugin when it opens a `.scad` file. A file from another person can use a plugin, but only your click includes it. **Not now** hides the notice until you open the model again. A project file keeps the plugins that a click included for its models: the 3D view then builds all objects of the scene with them.

Some plugins have no modules. CgeoCAD offers them in the card **Plugins for this model** of the **Parameters** tab when the model can use them. A dot on the icon of the tab tells that an offer waits. Each row of the card has its own **Include**:

- **Sheet cutting**, for a model with sheet parts.
- **Price list**, for a model with a plugin and parts to buy.

The tab strip at the right shows the tabs of the plugins of all models of the project. A tab stays in the strip when you select another object. When the selected object does not use the plugin of the open tab, the tab says so.

The entry of the model in the project file then has a block like this (see [Project file](Project-file#models)):

```yaml
models:
  rack.scad:
    plugins:
      slotted-angle: 0.1.0
      price-list: 0.1.0
```

To remove a plugin, delete its line from the project file.

## New model from a template

The start page has the card **New from a template**. Click a template, for example **Storage rack**, and select a file name. CgeoCAD writes the template to this file, includes its plugin in the unsaved project of the model and opens it.

In an open project, the menu of **Add object…** in the **Project** tab has the same templates. A template then goes into the project as a new object, with its plugin.

An **Example** row opens an example of a plugin. It opens without the plugin, so that you see the include notice.

## Plugin names on the parameter groups

A group of parameters shows the name of a plugin after its title when the values of the group go into the modules of that plugin. For example, the **Size** group of a storage rack shows **Slotted angle**. The name shows also before you include the plugin. See [Change the parameters](Parameters).

## The Plugins menu

The menu **Plugins** has a row for each plugin that the selected model includes. Point to a row to open the menu of that plugin: its tabs, its windows, its documents and its actions. For example, **Plugins > Slotted angle** has **Beams tab**, **Beam cutting plan** and **Save beam cut list…**. When the model includes no plugin, the menu says so. **Plugin settings…** opens the plugin settings in the Settings window.

## Settings of a plugin

- **File > Settings > Plugins** has the settings of each plugin for all your models: select the plugin in the list of the plugins. A change saves itself, as all changes in the Settings.
- A tab of a plugin can change a setting for this model only. CgeoCAD writes it to `settings:` in the data of the model in the project file. The value of the model wins over the value of the Settings window.
- A setting has the same name in the tab and in the Settings window.
- A card of a tab has a line below its settings that tells where the values come from: "These values are from Settings > Plugins", "From Settings > Plugins:" with the names of the values, or "This model has its own values". Point to the line to read it in full.
- A value with a small range has a slider. A value that you know and type, as the length of a raw beam, has only a field: click it and type the number, or drag it.
- A button that has nothing to do is off. Point to it to read why. For example, **Accept all** of the **Prices** tab is off while no item has a proposal.

## Installed plugins

CgeoCAD can install a plugin package (a `.cgeocad-plugin` file) from a folder on your computer. CgeoCAD has no download from the internet yet.

In the window:

1. Open **File > Settings > Plugins**. The list of the plugins shows the plugins that CgeoCAD has, with their versions.
2. Click **Install plugins…** below the list.
3. Click **Select a folder…** and select the folder with the packages. The folder can have the index `index-1.json`. Without it, CgeoCAD reads the packages of the folder.
4. CgeoCAD uses the public key of the store in `plugin-key.pub` of the settings folder. If it is not there, click **Select the key…** and select the key file.
5. Each plugin of the folder shows its newest version for this CgeoCAD, its licence and its size. Click **Install**, or **Update to** for a newer version of a plugin that CgeoCAD has. **Installed** tells that CgeoCAD has this version or a newer one.

On the command line:

```bash
cgeocad plugin install slotted-angle --index FOLDER --key store.pub
```

- `FOLDER` has the packages and the index `index-1.json`. `store.pub` is the public key of the store.
- CgeoCAD checks the SHA-256 and the signature of the package, the contract version and the SCAD library. A changed byte stops the install.
- The plugin goes to the plugin folder of CgeoCAD: `~/.local/share/cgeocad/plugins` on Linux, `~/Library/Application Support/cgeocad/plugins` on macOS, `%APPDATA%\cgeocad\data\plugins` on Windows. More than one version can be there.
- An install changes no model. A model keeps the version in the project file, also when a newer version is installed.

To use an installed version for one model:

```bash
cgeocad plugin update slotted-angle room.scad          # the newest version that CgeoCAD has
cgeocad plugin update slotted-angle room.scad --back   # one version back
```

CgeoCAD writes the version to `plugins:` in the data of this model only. Other models keep their version. A project lists a range of versions, for example `slotted-angle: "^0.2"`, and its lock file keeps the exact version. See [Project file](Project-file).

`cgeocad plugin list room.scad` shows all versions and the version that the model uses. `cgeocad plugin remove slotted-angle 0.2.0` removes a version.

A plugin of the store runs in a sandbox: it cannot read or write your files and it has no network access of its own. A call that takes more than 10 seconds stops.

## When a plugin stops

If the code of a plugin stops with an error, its tab shows the error and a **Restart** button. The model still builds, because OpenSCAD makes the geometry.

## Command line and AI assistant

- `cgeocad plugin list`, `install`, `update`, `remove` and `dev`. See [Command line](Command-line).
- An AI assistant can list the plugins and run their actions. It cannot include a plugin. See [MCP reference](MCP-reference).
