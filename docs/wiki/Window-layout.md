# Window layout

*Advanced topic. This page is for developers of CgeoCAD and of plugins.*

This page has the rules of the window layout: what is at the left, what is at the right, what is in the 3D view, and where a plugin puts its things. The user page of the window is [First steps](First-steps#the-window).

A change of the layout starts here. Do the steps in this sequence:

1. Change this page.
2. Change the code.
3. Change the tour (`src/app/tour.rs`), the user pages and the tour pictures (`scripts/tour-shots.sh`).

A user finds a command at the place where it was the last time. Thus move a thing only when a rule of this page tells that it is at the wrong place.

## The areas

| Area | Position | What it has |
|---|---|---|
| Start page | The full window, when no project is open | New project, new model and open. The templates of the plugins, the recent projects and the examples. **File > Close project** shows it |
| Menu bar | Top, 34 points | The menus **File**, **Edit**, **Model**, **View**, **Plugins** and **Help**. At the right, the name of the project and its save state |
| Left tab strip | Left edge | The tabs **Project**, **Parameters**, **Parts** and **Checks**. The name of the Parameters tab in the strip is **Params**. At the bottom, the gear of the **Settings** |
| Left panel | Left | The cards of the open tab of the left strip |
| 3D view | Middle | The model, and the controls of the view |
| Right panel | Right | The cards of the open tab of the right strip |
| Right tab strip | Right edge | The tabs **Model**, **Optimize** and **Render**, then the tabs of the plugins. At the bottom, the **Console** |
| Status bar | Bottom, 28 points | At the left, the name and the version of the app. At the right, the state of the build and the problems of the mesh |

## What goes where

### The left panel: what the project has

The tabs at the left show the project and the selected object. They are the input of the work.

| Tab | Content |
|---|---|
| **Project** | The project card with the save state and the **Scene** list. The **Objects** list: each row has an eye that shows or hides the object in the scene, and the buttons below the list add an object and copy, rename and remove the selected object. Then the description and the details of the selected object |
| **Parameters** | The **Object** list, the parameter sets and the values of the selected object. The offers of plugins |
| **Parts** | **Part colors**, **Explode** and the **Parts list** of the selected object |
| **Checks** | The warnings and the notes of the selected object |

A list of the things of an object goes to the left. For this reason the Parts list and the Checks are at the left, and not in the **Model** tab at the right.

### The right panel: what you do with the object

The tabs of the app at the right change what the 3D view shows. The tabs of the plugins show what a plugin makes from the model.

| Tab | Content |
|---|---|
| **Model** | The cards of the selection: **Object**, **Part** and **Unit**, then the cards of the plugins |
| **Optimize** | The parts on the plate of the printer, the print fixes and the export for the print |
| **Render** | The photo of the object |
| Tabs of plugins | The plans and the lists of a plugin, for example **Beams**, **Sheets** and **Prices** |
| **Console** | The output of OpenSCAD |

A card for the thing that the user selected in the 3D view goes to the **Model** tab.

### The 3D view: only the controls of the view

| Control | Position |
|---|---|
| The view cube and the reset of the view | Top right |
| **Top**, **Front**, **Right**, **Fit** and **Section** | Below the view cube |
| **Parallel**, **Wire**, **Grid** with the size of a cell, and **Measure** | Bottom left |
| A message, for example "Removed Crate" with **Undo**. A plain message goes away after 4 seconds, a message with a button after 8 seconds. A failure is red and stays until the user closes it, as a message with a note does | Bottom center |
| A notice that the view cannot show the model, for example a plugin that the model needs | Center |

The center of the 3D view is the center of its free area: the area below the controls at the top right, or at the left of them, whichever shows a fitted model larger. **Fit** shows the model in this area, and the camera turns around its center. A new control at an edge of the view must be in the areas that the fit keeps clear (`clear_area` in `src/app.rs`).

A selected part has a white outline with a dark border. The outline does not use a part color or the accent color, so it shows on each part.

A command that changes the project or the model does not go into the 3D view. The buttons in the view are text buttons in a group (`ui::ghost`). All other buttons of the window have a filled shape.

### The bar at the bottom of a tab: the main action

The main action of a tab is in a bar at the bottom of the tab. The bar does not scroll and does not close.

| Tab | Bar |
|---|---|
| **Parameters** | The size of the model, **Auto build**, **Build** and **Export 3MF** |
| **Optimize** | **Export 3MF** |
| **Render** | **Render** and **Save PNG** |

### Windows

| Kind | Use | Example |
|---|---|---|
| The full window | The settings. The gear of the left strip opens them: the left panel has the sections in groups, each section with an icon, and the other area has the page. The section **Plugins** adds a second list at the right of the first: the printer, the installed plugins and the button that installs a plugin. All pages have one rule: a change saves itself 0.6 s after the last change. While a text field has the cursor, the save waits until you leave the field. A message at the bottom right names the change and has **Undo**. The two privacy switches apply at once and have no **Undo**, as the Privacy Notice tells | **Settings** |
| A question in the center | A question that needs an answer before the work continues | **Discard changes**, **Unsaved changes** |
| A menu below a gear | The commands of a list that are not used often | The sets of the **Parameters** tab, the scenes of the project card |
| A window of its own | A large drawing of a plugin | **Beam cutting plan**, **Sheet plan** |
| A window in the app | A table that is too wide for its panel | **Show full table** |
| A window in the center with a list | A list to select from that needs more room than a page | **Install plugins** |

## Where a plugin puts its things

| Thing | Place |
|---|---|
| A tab | The right tab strip, below the tabs of the app |
| A card for the selection | The **Model** tab, below the **Unit** card |
| A large drawing | A window of its own |
| Its commands | Its menu in the **Plugins** menu |
| Its settings | **Settings > Plugins**, in the list of the plugins |
| Templates and examples | The start page |
| The offer of a plugin that the model can use | The card **Plugins for this model** in the **Parameters** tab |
| The question to include a plugin | A notice above the tabs of the left panel. In the 3D view too, when the model does not build without the plugin |

A plugin does not add a tab at the left, a control in the 3D view or an item in the status bar. See [Plugin development](Plugin-development).

## Where the code of a panel is

Each panel of the window has its own file in `src/app/`, with the methods of `App` that draw it. `src/app.rs` has the state of the window and the frame that calls the panels. A new panel gets a new file of at most 400 lines. [Build from source](Build-from-source#source-layout) has the list of the files.

## Sizes

| Thing | Size in points |
|---|---|
| Left panel | 340 at the start, from 320 to 560 |
| Settings: the list of the sections, and the list of the plugins | 240 each |
| Right panel | 320 at the start, from 320 to 480 |
| A side panel in a narrow window | At most 40 % of the width of the window, but not less than 320 |
| Tab strip | 72 with the names of the tabs, 48 with the icons only |
| 3D view with both panels open | At least 360. In a narrower window, the right panel hides by itself |
| 3D view that shows the names **Top**, **Front** and **Right** | At least 330 |

A narrow window first shows only the icons in the tab strips. Then the right panel hides.

## Rules for the content of a panel

1. One card for each topic. A card has a header that closes and opens it. An **i** icon after the name tells what the card does. A click on the icon opens the page of the card in the documentation: `src/app/docs.rs` has the page of each card. A new card with an **i** icon gets a row there.
2. All content fits in a panel of 320 points. A panel gets wider when the content of its tab is wider, and the 3D view then gets narrower. The panel gets its width back only when the user opens another tab.
3. A text that can be long ends with "…" when it does not fit, and the pointer shows the full text. Such texts are the names that the user gives and the names from a file. A file path shows its last folder and its name in one line, with a button that copies the full path. A web address shows its host and its last part (`src/app/short_text.rs`).
4. A change of a state does not move the cards below. Keep the line of the state and its button in each state, as the project card does.
5. A state shows as text. A dot or a color alone is not sufficient.
6. Each action has a button with a filled shape (`ui::secondary`). The accent color is for the main action (`ui::primary`), and only while that action has something to do: a button without work is off, and its tooltip tells why. Red is for an action that loses work (`ui::danger`).
7. A command that loses work asks first, or its message has **Undo**.
8. A table shows its columns in the width of the panel. See [Plugins](Plugins#the-tables-of-a-plugin-tab).
9. A new name is typed at the place of the name: a field shows there with the old name. Enter or a click at another place gives the name, Esc keeps the old name. The field has the size of the name, so that the rows below do not move (`src/app/rename.rs`).
10. A row of a list can have one small button with an icon at its right end, for the state of that row. Its tooltip tells the state and what a click does. The other commands of the selected row are buttons below the list.
11. A number with a unit has one form in all places. The functions are in `cgeocad_plugin_api::quantity` (`libs/plugin-api/src/quantity.rs`):

    | Kind | Form | Function |
    |---|---|---|
    | Sizes | `578.9 × 368.3 × 1264.7 mm`: the sign × between the sizes, at most one decimal, the unit one time | `size`, `sizes` |
    | Length | `533.4 mm` below 10 000 mm, `14.63 m` from 10 000 mm | `length` |
    | Area | `1.31 m²` | `area` |
    | Volume | `8.21 cm³`, `115.8 cm³`, `11 583 cm³` | `volume` |
    | Count | `141 258`: a space between each three digits, from five digits | `count` |
    | Amount with a unit | `6.1 m²`, `180 pcs`, `56.08 m` for an amount in mm | `amount`, `unit` |
    | A size or a name from the data | `570.9 x 342.3` shows as `570.9 × 342.3` | `times` |

    A number has no zeros at its end: `50 mm`, not `50.0 mm`. A file keeps its own form: a CSV file, a project file and the key of a row do not use these functions.
12. A color has one meaning. Red (`ui::c().danger`) is for an error: a model that does not build, a program that is missing, a failed action, a part that does not fit the printer. Amber (`ui::c().warning`) is for a warning: the work continues, but the user must look at it, for example a check of the model, open edges, or a notice of a plugin. Orange (`ui::ACCENT`) is the accent: the selection, the main action, a value that the user changed. Green (`ui::GOOD`) tells that a thing is ready. A color is never the only sign: the text tells the state too.

## Test a change with a person

Before a change of the layout, give these five tasks to a person who does not know the app. Do not help.

1. Change a value of a model and export the model.
2. Prepare one part for a print and export it.
3. Make a storage rack and open its cutting plan.
4. Add a second object to a project.
5. Set a price of a part.

For each task, write down:

- the first place where the person looks,
- each place where the person stops for more than some seconds,
- each question of the person.

Change the layout only where two or more persons stop at the same place, or where a rule of this page tells it.
