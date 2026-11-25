# Plugins

A plugin adds functions to CoCAD for one type of furniture or work. For example, the plugin **Slotted angle** adds frames and racks of steel angle, and a plan to cut the angles from long beams.

A plugin can add:

- modules for your `.scad` files, for example `cocad_slotted_angle_rack()`,
- a tab at the right of the window, for example **Beams**, **Sheets** or **Prices**,
- a card below the **Unit** card, for example the **Cabinet** card,
- its own windows, for example **Beam cutting plan** and **Sheet plan**,
- documents that you can save, for example a cut list as PDF,
- templates and examples on the start page,
- settings in **File > Settings > Plugins**.

## The plugins of CoCAD

| Plugin | What it does | Page |
|---|---|---|
| Slotted angle | Frames, racks, shelves and bases of slotted steel angle. A plan to cut the angles from raw beams | [Slotted angle](Slotted-angle) |
| Cabinet | Wood carcasses, shelves, doors and drawers, in a wood cabinet or in a steel frame | [Cabinet](Cabinet) |
| Sheet cutting | A plan to cut the sheet parts from whole sheets, and drawings of each part | [Sheet cutting](Sheet-cutting) |
| Price list | The prices of the parts to buy, the totals and a shopping list | [Prices](Prices) |

These plugins are in the app. CoCAD has no plugin store yet.

## Include a plugin

A plugin works only for a model that includes it. A model without plugins looks as before: it has no new tabs and no new menu.

1. Open a model that uses a plugin, for example a file with `use <cocad/slotted-angle.scad>`.
2. The **Model** tab shows a notice: "This model uses Slotted angle 0.1. Include it?"
3. Click **Include**. CoCAD writes the plugin and its version to `plugins:` in the `.yml` file of the model, and builds the model again.

CoCAD never includes a plugin when it opens a file. A file from another person can use a plugin, but only your click includes it. **Not now** hides the notice until you open the model again.

Some plugins have no modules. CoCAD offers them when the model can use them:

- **Sheet cutting**, for a model with sheet parts.
- **Price list**, for a model with a plugin and parts to buy.

The `.yml` file then has a block like this:

```yaml
plugins:
  slotted-angle: 0.1.0
  price-list: 0.1.0
```

To remove a plugin, delete its line from the `.yml` file.

## New model from a template

The start page has the card **New from a template**. Click a template, for example **New: Storage rack**, and select a file name. CoCAD writes the template to this file, includes its plugin and opens the model.

An **Example** row opens an example of a plugin. It opens without the plugin, so that you see the include notice.

## The Furniture menu

The menu **Furniture** shows when the model includes a plugin with windows, documents or actions. It opens the windows of the plugins, for example **Beam cutting plan**, and saves their documents.

## Settings of a plugin

- **File > Settings > Plugins** has the settings of each plugin for all your models. A change is saved at once.
- A tab of a plugin can change a setting for this model only. CoCAD writes it to `settings:` in the `.yml` file. The value of the model wins over the value of the Settings window.

## When a plugin stops

If the code of a plugin stops with an error, its tab shows the error and a **Restart** button. The model still builds, because OpenSCAD makes the geometry.

## Command line and AI assistant

- `cocad plugin list` lists the plugins. See [Command line](Command-line).
- An AI assistant can list the plugins and run their actions. It cannot include a plugin. See [MCP reference](MCP-reference).
