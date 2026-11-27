# First steps

This page shows how to start a model, how to open a model and how to look at it.

## The welcome tour

At the first start, a welcome tour shows the main features one step at a time. Click **Next** and **Back**, or press the Right and Left arrow keys. Press Esc to close the tour.

To see the tour again, use **Help > Welcome tour**.

## The start page

![The start page](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/1-welcome.jpg)

When no model is open, the window shows the start page. The start page has:

- **New model…**: make a new model.
- **Open model…**: open a `.scad` file.
- **Work with an agent**: the state of the MCP server, and the steps to connect an AI assistant. See [AI assistant](AI-assistant).
- A card with two tabs:
  - **Recent**: the last 8 models that you opened. Each row shows a picture of the model, its title and its description. A model with no title shows its file name. A model with no description shows its folder.
  - **Examples**: the sample models, each with a picture, in three example projects: Desk, Workbench and Storage room.

The title and the description come from the `title` and `description` fields of the [model definition](Model-definition), the `.yml` file next to the model. The picture is the Iso view of the model. CgeoCAD makes it again when the model opens (after the first build) and when it closes, so the picture shows your last values.

When you have no recent models, for example at the first start, the card shows **Examples**. Otherwise it shows **Recent**.

## Make a new model

1. Press Ctrl+N, or click **New model…** on the start page, or use **File > New model…**.
2. Type a file name and select a folder.
3. CgeoCAD writes the file and opens it.

The new model is a box with four parameters: width, depth, height and corner radius. Change the file in a text editor, or let an AI assistant write it. CgeoCAD builds the model again when the file changes on disk.

## Open a model

A model is a file with the extension `.scad`. You can open it in four ways:

- Press Ctrl+O, or use **File > Open…**, and select the file.
- Drop the file on the CgeoCAD window.
- Select a model in the list of recent models. The **File** menu shows the last 10 models. The **Recent** tab of the start page shows the last 8 models.
- Use **File > Examples**, or the **Examples** tab of the start page, to open a sample model.

If you have no model, start with an example. **File > Examples > Gear** is a good first model. **File > Examples > Desk dock** shows the print preparation. See [Prepare a model for printing](Prepare-a-model-for-printing).

> The examples are copies in the settings folder of CgeoCAD. You can change them. Your changes stay.

## The window

![The CgeoCAD window](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/2-customizer.jpg)

| Area | Position | Content |
|---|---|---|
| Menu bar | Top | All commands: **File**, **Model**, **View** and **Help** |
| Tab strip | Left edge | An icon for each tab of the left panel: **Project**, **Parameters**, **Parts list** and **Checks** |
| Left panel | Left | The cards of the tab that you selected in the strip at the left edge |
| 3D view | Middle | The model |
| Sidebar | Right | The cards of the tab that you selected in the strip at the right edge |
| Tab strip | Right edge | An icon for each tab: **Model**, **Optimize**, **Render**, the tabs of the [plugins](Plugins), and the **OpenSCAD console** at the bottom |
| Status bar | Bottom | The CgeoCAD version and the state of the build. Point to the state to see the OpenSCAD version. |

Each side panel has a handle at the middle of its edge at the 3D view. Drag the grip to make the panel wider or narrower. Click the round button below the grip to hide the panel or to show it again. See [Keyboard and mouse](Keyboard-and-mouse).

The tabs show only an icon. Point to an icon to see the name of the tab and its key.

The tabs of the left panel show the data of the model:

- **Project** (a folder): the name, the description and all information about the model: for example the author, the license, the model file and the number of parameters and sets.
- **Parameters** (three sliders): the parameter sets and the values that you can change. See [Change the parameters](Parameters). This tab is open when you start CgeoCAD for the first time.
- **Parts list** (a list): the parts to buy, cut, print and own. See [Parts list](Parts-list).
- **Checks** (a check mark in a circle): the warnings and notes of the model. A red dot on the icon tells that the model has warnings. See [Parts list](Parts-list#checks).

The **Parts list** and **Checks** tabs show data only for a model that names its parts with the [CgeoCAD library](Library). CgeoCAD keeps the open tab of the left panel when you close it.

The three tabs of CgeoCAD at the right edge change what the 3D view shows:

- **Model** (a cube): the shape of the model and its [parts](Parts).
- **Optimize** (a print nozzle): the parts on the bed of your printer, and the print layers. Press `O`. See [Optimize](Optimize).
- **Render** (a camera): a [photo](Render) of the part. Press `R`.

Press the same key again to go back to the **Model** tab.

Each tab has cards. Click the header of a card to close it or to open it. Some cards have an **i** icon after the name. Put the mouse on the icon to read what the card does. The **Optimize** tab has **Export 3MF** at the bottom, and the **Render** tab has **Render** and **Save PNG** at the bottom. These bars do not close. The **Model** menu also has the export commands. See [Export](Export).

## Move the view

| You do this | The view does this |
|---|---|
| Drag with the left mouse button | Turns around the model |
| Drag with the right or the middle button | Moves to the side |
| Hold Shift and drag with the left button | Moves to the side |
| Turn the mouse wheel | Moves nearer or farther |
| Double click, or press `F` | Shows the full model |

The buttons at the bottom right of the 3D view:

- **Top**, **Front** and **Right** set a fixed direction. **View > Iso** in the menu goes back to the start direction.
- **Fit** shows the full model.
- **Section** opens a menu that cuts the model. See [Section](Parts#section).

The buttons at the bottom left of the 3D view turn a display on or off:

- **Iso** shows the model with no perspective: parallel lines stay parallel. Off, the view has perspective. The [Render](Render) tab always uses perspective.
- **Wire** shows the triangles of the model.
- **Grid** shows or hides the floor grid.

## The status bar

At the left, the status bar shows:

- The CgeoCAD version.
- The parameter set that you selected, if you selected one. See [Parameter sets](Parameter-sets).

At the right, the status bar shows, from left to right:

- The number of open edges, if the model has some. See [Export](Export#check-the-model-before-you-export).
- The state of the build and the time it took. **Ready** means that the model is up to date. CgeoCAD calls the OpenSCAD step "build". Click an error to open the console.

Point to the state of the build to see the OpenSCAD version, the path of the program and its backend. The line "No Manifold backend" is red. See [Install](Install).

The **OpenSCAD console** tab shows the messages of OpenSCAD. Look there when a model shows an error. Its icon is at the bottom of the tab strip at the right edge. **View > OpenSCAD console** also opens it. Click another tab to close it.

The bar at the bottom of the right panel shows the data of the tab: in the **Model** tab the size, the volume and the triangles of the model, in the **Optimize** tab the print time and the plate, in the **Render** tab the samples and the image size.

## When the model file changes

If you or another program change the `.scad` file on disk, CgeoCAD loads the model again. The values that you changed in CgeoCAD stay.

## Next step

Go to [Change the parameters](Parameters).
