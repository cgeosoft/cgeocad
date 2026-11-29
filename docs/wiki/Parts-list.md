# Parts list

A model can name its parts with the [CgeoCAD library](Library). CgeoCAD then makes a parts list: what to buy, what to cut, what to print and what you have. Equal parts are on one row with their number.

The example **Wall shelf** (**File > Examples**) is a wall shelf with brackets, a board, screws, a bolt and a box. Open it to try the parts list.

## The Parts list

The **Parts list** card is in the **Parts** tab of the panel at the left, below the **Parts** and **Explode** cards. The icon of the tab (a list) is in the tab strip at the left edge of the window. The card shows a list only for a model that names its parts. The list has four groups:

| Group | Parts |
|---|---|
| Buy | Parts to buy, for example screws, bolts and wall plugs |
| Cut | Parts to cut, for example panels from a sheet of plywood |
| Print | Parts to print |
| Own | Parts that you have already |

Each row shows the number, the name and the size in mm. A sheet shows its two large sizes. The name of a sheet has its material and its thickness. A name that is too long for the row ends with "…". Point to the row to see the full name and the size.

## Select the parts of a row

- Click a row. CgeoCAD selects all parts of this row in the 3D view.
- Click a part in the 3D view. Its row in the parts list shows in the selection color.

The **Part** card of the **Model** tab shows the selected part and the number of equal parts, for example "4 equal".

## Checks

The **Checks** tab shows warnings and notes about the model. Its icon (a check mark in a circle) is in the tab strip at the left edge, below the **Parts list** icon. When the model has warnings, the icon has an amber dot. The tab shows the warnings first, then the notes. The word **Warning** is amber, too. Red is only for an error, for example a model that does not build:

- The model can give them, for example "The span between the brackets is more than 600 mm".
- CgeoCAD can give them, for example when a value in the data of the model is not used. See [Units](Units).

A check that is about parts shows a hand when you point to it. Click it, or click **Show parts** below it, to select these parts in the 3D view. A check of a plugin has a button that opens the tab of the plugin, for example **Open Sheets** or **Open Prices**. Checks with the same text show one time, with a count. Hold the pointer on a check to see its code.

## Plugins

A [plugin](Plugins) can change the rows of its own parts. For example, the [Slotted angle](Slotted-angle) plugin shows the raw beams to buy in place of the single angles, and the [Cabinet](Cabinet) plugin shows the slides as pairs. The findings of the plugins show in the **Checks** tab.

A part to buy can have a size, for example `cgeocad_hardware("bolt-m8x16", "Bolt M8", qty = 4, size = "M8 x 16")`.

## Print plate

Only the parts in the **Print** group, and the parts that the model does not name, go to the print plate of the [Optimize](Optimize) tab. Screws, sheets and the other parts to buy or to cut do not go to the plate.

## Export the parts list

- In the window: **Copy** below the list copies it as a Markdown table, for a message or a note. **Save CSV…** writes a file that a spreadsheet can open, with the columns make, label, size, quantity and key.
- On the command line: `cgeocad parts-list model.scad` writes the list. Add `--csv` for a table that a spreadsheet can open. See [Command line](Command-line).
- An AI assistant can read the list with the tool `get_parts_list`. See [AI assistant](AI-assistant).

The parts list stays on your computer. CgeoCAD does not send it to a shop or to a server. An AI assistant that you connect gets the list when it asks for it.

A model that does not name its parts has no parts list. Its parts show as before. See [Parts](Parts).
