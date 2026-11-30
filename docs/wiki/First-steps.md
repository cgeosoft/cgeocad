# First steps

This page shows how to start a project or a model, how to open it and how to look at it.

## The welcome tour

At the first start, a welcome tour opens. Its first step asks what you want to do first:

- **Print a part**: change the parameters, see the parts, prepare the print and export.
- **Design furniture**: projects and objects, plugins, the parts list with the checks, and prices.

Each way has four steps. Each step shows the area of the window that it tells about. The last step has more things to try, a button for the other way, and **Connect an agent**. Click **Next** and **Back**, or press the Right and Left arrow keys. Press Esc to close the tour.

To see the tour again, use **Help > Welcome tour**. **Help > Documentation** opens this documentation in your browser.

## The start page

![The start page](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/1-welcome.jpg)

When no project is open, the window shows the start page. **File > Close project** (Ctrl+W) closes the open project and shows the start page again. The start page has:

- **New project…**: make an empty project file. See [Projects](Projects).
- **New model…**: make a new model.
- **Open…**: open a project (`.cgeocad`) or a model (`.scad`).
- **Work with an agent**: the state of the MCP server, and the steps to connect an AI assistant. See [AI assistant](AI-assistant).
- A card with two tabs:
  - **Recent**: the last 8 projects and models that you opened. Each row shows a picture, the title and a second line. A project names its objects. A model shows its description. Without a title, the row shows the file name.
  - **Examples**: four example projects: Desk, Workbench, Storage room and Garden. Each project has a row with the number and the names of its objects: click it to open the project. Below it are its models, each with a picture: click a model to open the project with this model selected. The last rows are the example models of the plugins.

The title and the description of a model come from its data in the project file (see [Project file](Project-file#models)). The picture is the Iso view of the object that shows. CgeoCAD makes it again when the object builds the first time and when the project closes, so the picture shows your last values.

When you have nothing in the recent list, for example at the first start, the card shows **Examples**. Otherwise it shows **Recent**.

## Make a new project

1. Press Ctrl+Shift+N, or click **New project…** on the start page, or use **File > New project…**.
2. Type a file name and select a folder.
3. CgeoCAD writes an empty project and opens it.
4. Click **Add object…** in the **Project** tab. Its menu adds a `.scad`, STL or 3MF file, a box, a new model, or a model from a template.

## Make a new model

1. Press Ctrl+N, or click **New model…** on the start page, or use **File > New model…**.
2. Type a file name and select a folder.
3. CgeoCAD writes the file and opens it in an unsaved project.

While a project is open, **File > New model…** asks first: **Add to this project** adds the new model as an object, **Open alone** opens it in its own unsaved project.

The new model is a box with four parameters: width, depth, height and corner radius. Change the file in a text editor, or let an AI assistant write it. **Model > Edit source** opens the file in the text editor of your system, and **Model > Show in folder** shows it in the file manager. The **Details** card of the **Project** tab has the same two buttons. It shows the file with its last folder and its name. Point to the name to see the full path, and click the button at its right to copy the path. A web address in the data of a model shows as a short link, for example "github.com/…/rack.scad": click it to open the page. CgeoCAD builds the model again when the file changes on disk.

## Open a project or a model

A project is a file with the extension `.cgeocad`. A model is a file with the extension `.scad`. A model that you open alone is in an unsaved project with one object (see [Projects](Projects#a-model-alone)). You can open a file in four ways:

- Press Ctrl+O, or use **File > Open…**, and select the file.
- Drop the file on the CgeoCAD window. A dropped STL or 3MF file goes into the open project. For a dropped `.scad` file, a window asks while a project is open: **Add to this project** adds the model as an object, **Open alone** closes the project and opens the model alone. A model that is open alone has no question: the dropped model opens in its place.
- Select a file in the recent list. The **File** menu shows the last 10. The **Recent** tab of the start page shows the last 8. **File > Clear list** empties the list. Its message has an **Undo** button that puts the list back.
- Use **File > Examples**, or the **Examples** tab of the start page. CgeoCAD opens the example project and selects the model.

If you have no model, start with an example. **File > Examples > Gear** is a good first model. **File > Examples > Desk dock** shows the print preparation. See [Prepare a model for printing](Prepare-a-model-for-printing).

> The examples are copies in the settings folder of CgeoCAD. You can change them. Your changes stay.

## The window

![The CgeoCAD window](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/2-customizer.jpg)

| Area | Position | Content |
|---|---|---|
| Menu bar | Top | All commands: **File**, **Edit**, **Model**, **View**, **Plugins** and **Help**. At the right, the name of the project and its state: **Saved**, or **Changes not in the file** with a dot before the name. A model that is open alone shows **Model alone** |
| Tab strip | Left edge | An icon with its name for each tab of the left panel: **Project**, **Parameters**, **Parts** and **Checks**. At its bottom, **Settings** (a gear) opens the [settings](Settings) in the full window |
| Left panel | Left | The cards of the tab that you selected in the strip at the left edge |
| 3D view | Middle | The selected object. With **Show all** on, also the other objects of the scene at their places, in the color of their material, else gray |
| Sidebar | Right | The cards of the tab that you selected in the strip at the right edge |
| Tab strip | Right edge | An icon with its name for each tab: **Model**, **Optimize**, **Render**, the tabs of the [plugins](Plugins), and the **Console** of OpenSCAD at the bottom |
| Status bar | Bottom | The CgeoCAD version and the state of the build. Point to the state to see the OpenSCAD version. |

Each side panel has a handle at the middle of its edge at the 3D view. Drag the grip to make the panel wider or narrower. Click the round button below the grip to hide the panel or to show it again. See [Keyboard and mouse](Keyboard-and-mouse).

Each tab shows an icon and its name. Point to a tab to see its key. A window that is too narrow or too low for the names shows only the icons: point to an icon to see the name. **View > Tab names** turns the names off and on.

The tabs of the left panel show the project and the selected object:

- **Project** (a folder): the name of the project, the **Objects** list and the data of the selected object: for example its title, description, author, license, file and the number of parameters and sets. See [Projects](Projects). A project opens on this tab the first time.
- **Parameters** (three sliders): the offers of plugins, the parameter sets and the values of the selected object that you can change. A model that you open alone opens on this tab the first time. In a project with two or more objects, the **Object** list at the top selects the object. The bar at the bottom has the size of the model, **Auto build** and **Build**. See [Change the parameters](Parameters).
- **Parts** (a list): **Part colors** and **Explode** for all parts of the object, then the parts to buy, cut, print and own. See [Parts](Parts) and [Parts list](Parts-list).
- **Checks** (a check mark in a circle): the warnings and notes of the model. An amber dot on the icon tells that the model has warnings. See [Parts list](Parts-list#checks).

The **Parts list** in the **Parts** tab and the **Checks** tab show data only for a model that names its parts with the [CgeoCAD library](Library). For another model, they tell this and have two helps: **Copy an example** copies two lines that name one part, to paste in the `.scad` file, and **The CgeoCAD library** opens the page of the library. CgeoCAD keeps the open tab of the left panel when you close it.

The three tabs of CgeoCAD at the right edge change what the 3D view shows:

- **Model** (a cube): the model. In a project, the **Object** card has the name, the place, the turn and the material of the selected object (see [Projects](Projects)). The **Part** card shows the [part](Parts#select-a-part) that you selected in the 3D view.
- **Optimize** (a print nozzle): the parts on the bed of your printer, and the print layers. Press `O`. See [Optimize](Optimize).
- **Render** (a camera): a [photo](Render) of the part. Press `R`.

Press the same key again to go back to the **Model** tab.

Each side panel has a header with the name of the open tab. Each tab has cards. Click the header of a card to close it or to open it. The button at the right of the panel header closes all cards of the tab. When all cards are closed, it opens them all. Some cards have an **i** icon after the name. Put the mouse on the icon to read what the card does. Click the icon to open the page of that card in this documentation.

The main action of a tab is in a bar at the bottom of the tab. This bar does not close:

- **Parameters** at the left: the size of the model, **Auto build**, **Build** and **Export 3MF**. With **Auto build** on, the model builds when a parameter changes, and **Build** (`F5`) is a small button at the right. With **Auto build** off, **Build** is the wide button above **Export 3MF**.
- **Optimize**: **Export 3MF**.
- **Render**: **Render** and **Save PNG**.

The **Model** menu also has the export commands. See [Export](Export).

## Move the view

| You do this | The view does this |
|---|---|
| Drag with the left mouse button | Turns around the model |
| Drag with the right or the middle button | Moves to the side |
| Hold Shift and drag with the left button | Moves to the side |
| Turn the mouse wheel | Moves nearer or farther. The point below the pointer stays at its place, so point to the detail that you want to see |
| Double click, or press `F` | Shows the full selected object |
| Click another object, with **Show all** on | Selects it. The view does not move |

When you change the size of the window or of a side panel, the model keeps its size relative to the 3D view. A model that fills the view still fills it.

At the top right of the 3D view:

- The **view cube** turns with the view. The axes **X** (red), **Y** (green) and **Z** (blue) at its lower left turn with it. Click a face of the cube, for example **TOP**, to look at that face. Click a corner to look from that corner. Drag the cube to turn the view.
- The **Reset** button at the left of the cube gives the start view and shows the full model. With **Show all** on, it shows all objects.
- Below the cube: **Top**, **Front** and **Right** set a fixed direction. **Fit** shows the full selected object in the free area of the view: the object is not behind the cube, the buttons at the top right or the buttons at the bottom. **Section** opens a menu below the button that cuts the model. See [Section](Parts#section).

The buttons at the bottom left of the 3D view turn a display on or off:

- **Parallel** shows the model with no perspective: parallel lines stay parallel, and a part has the same size at each distance. Off, the view has perspective. **View > Iso** is a different command: it turns the camera to the start direction. The [Render](Render) tab always uses perspective.
- **Wire** shows the triangles of the model.
- **Grid** shows or hides the floor grid. A cell of the grid is 10 mm, and each fifth line is brighter (50 mm). The text "10 mm" next to the button tells the size of a cell.
- **Measure** (`M`) measures the distance between two points of the model. Click the first point, then the second point. A click near a corner of the shape takes the corner. The view shows a line between the points, the distance in mm and its parts along x, y and z. A third click starts a new measure. Click **Measure** again, or press Esc, to end. The button shows in the **Model** tab.

## The status bar

At the left, the status bar shows:

- The CgeoCAD version.
- The parameter set that you selected, if you selected one. See [Parameter sets](Parameter-sets).

At the right, the status bar shows, from left to right:

- The number of open edges, if the model has some. See [Export](Export#check-the-model-before-you-export).
- The state of the build and the time it took. **Ready** means that the model is up to date. CgeoCAD calls the OpenSCAD step "build". Click an error to open the console.

Point to the state of the build to see the OpenSCAD version, the path of the program and its backend. The line "No Manifold backend" is red. See [Install](Install).

The **OpenSCAD console** tab shows the messages of OpenSCAD. Look there when a model shows an error. Its icon is at the bottom of the tab strip at the right edge. **View > OpenSCAD console** also opens it. Click another tab to close it.

The bar at the bottom of a tab shows the data of the tab: in the **Parameters** tab the size, the volume and the triangles of the model, in the **Optimize** tab the print time and the plate, in the **Render** tab the samples and the image size.

## When the model file changes

If you or another program change the `.scad` file of the selected object on disk, CgeoCAD loads the model again. The values that you changed in CgeoCAD stay.

## Next step

Go to [Change the parameters](Parameters).
