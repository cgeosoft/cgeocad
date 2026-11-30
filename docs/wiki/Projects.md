# Projects

A project puts many objects into one room. For example: a steel rack, a drawer cabinet, a crate and a printed knob. Each object has its own place. The window shows all objects at their places, and the command line makes one parts list for all objects.

## What a project holds

- **Objects.** An object is an OpenSCAD model, a mesh file (STL or 3MF) or a simple box. Each object has a place: a move in mm and a turn in degrees.
- **Values.** Two objects can use the same model with different values. For example, a narrow and a wide shelf from one file.
- **The data of the models.** The title, the part names, the [parameter sets](Parameter-sets), the [units](Units) and the [plugins](Plugins) of each model.
- **Scenes.** A scene is a list of the objects that you see. A scene can also change values. For example, the same rack with one bay and with two bays.
- **Materials.** A material gives an object its color and surface.

The project is one file that ends in `.cgeocad`, in the folder of its models. The [Project file](Project-file) page tells the format.

## Open a project

Use **File > Open…** (Ctrl+O) and select a `.cgeocad` file, or select it in the recent list. In a terminal, `cgeocad room.cgeocad` opens the window with the project, and `cgeocad room.cgeocad --scene wide` opens it in the scene `wide`.

The 3D view shows the selected object. With **Show all** on, it shows all objects of the active scene at their places, and after the open it fits all objects one time. The menu bar shows the name of the project at the right. The next open shows the same scene, the same selected object and the same **Show all** state again.

## The Project tab

![The Project tab with the Objects list](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/14-project.jpg)

The **Project** tab (the folder icon at the left edge) has three parts:

- **The project card**: the name of the project and the state of its file. Point to the **i** icon to see the file, the number of objects and the scenes. A project with two or more scenes has a **Scene** list, and a gear at its right with the commands of the scenes (see [Scenes](#scenes)). **Save project** shows when the project has changes that are not saved.
- **Objects**: **Show all**, then one row for each object of the project, with its name and its kind (Model, Mesh or Box). The eye at the right of a row shows the object in the scene, or hides it (see [Hide an object](#hide-an-object)). An object that does not build shows the reason in place of its kind, for example **Needs Cabinet** (the model needs a plugin: click **Include all** in the notice at the top of the tab) or **Error in line 3** (the `.scad` file has an error). Point to the row to read the reason in full. Select the object to see **Edit source** and **Show details** in the 3D view: with **Show all** on, this message is at the top left of the view, so that it does not cover the other objects. **Add object…** opens a menu: **File…** adds a `.scad`, STL or 3MF file, **Box** adds a box, **New model…** writes a new small model and adds it, and each row below **New from a template** writes a model from a template of a [plugin](Plugins) and adds it with its plugin. **Add box** adds a box of 100 × 100 × 100 mm. **Duplicate** adds a copy of the selected object. **Rename** gives it a new name. **Remove** removes the selected object from the project. No file changes.
- **The selected object**: the title, the description and the data of a model, or the file and the size of a mesh or a box. The **Details** card shows a file with its last folder and its name. Point to it to see the full path. The button at its right copies the path.

The **Object** card of the **Model** tab at the right has fields for the selected object:

- **Name**: type a name and press Tab or Enter. A double click on the row of the object in the **Objects** list does the same there.
- **Place (mm)**: the move of the object from the origin of the project, in x, y and z. Drag a field to the left or to the right, or click it two times and type a number.
- **Turn (degrees)**: the turn about x, then y, then z.
- **Material**: a material of the project file, or **None**.

With **Show all** on, you see the other objects move relative to the selected object while you change its place. Each change is one step of **Edit > Undo**. A model that you open alone has no **Object** card.

A new object goes 100 mm to the right (+X) of the other objects, at their front edge (the least Y). After its first build, CgeoCAD moves it so that its own bounds start at that point. A model that goes below the floor (Z = 0) goes up to it. When no other object is built, the new object goes to the origin of the scene. To change its place, use **Place (mm)** in the **Object** card, change `place` in the project file (see [Project file](Project-file#places)), or let an [AI assistant](AI-assistant) move it with `place_object`.

## Rename and copy an object

- **Rename**: click the row of the object two times fast in the **Objects** list, or select it and click **Rename**. A field shows at the place of the name. Type the name and press Enter, or click at another place. Esc keeps the old name. An empty name shows the id of the object. The id does not change, so the scenes keep the object.
- **Duplicate**: select the object and click **Duplicate**. The copy has the same file, set, values, material and turn. Its name is the name of the object with a number: a copy of **Steel rack** is **Steel rack 2**. It goes 100 mm to the right of the other objects, with the Y and the Z of the object. With **Show all** on, the view then fits all objects. The message has **Undo**.

## Hide an object

Click the eye at the right of the row of an object. The scene then does not show the object: the row is dim, and it shows **Hidden** in place of the kind. Click the eye again to show the object.

- Each scene has its own list of the objects that it shows. The eye changes only the scene that shows now.
- The object stays in the project with its values and its place.
- On the [command line](Command-line#projects), the parts list, the checks and the GLB export of a project are for the objects that the scene shows.
- The 3D view shows the selected object always. When you hide the selected object, the first object of the scene becomes the selected object. A click on the row of a hidden object selects it, and the view shows it while it is selected.
- A model that is open alone has no eye.

## Select an object

Click its row in the **Objects** list. In the **Parameters** tab, the **Object** list at the top does the same. The 3D view shows the object and fits it.

The selected object shows in its own colors. Its parameters, its sets, its parts, the **Parts list**, the **Checks**, the **Optimize** tab and the **Render** tab are for the selected object. A mesh or a box has no parameters. **Fit** (`F` or a double click) shows the selected object.

The other objects build in the background. A change of a value builds only the object that has the value. A new place needs no build.

## Show all objects

Turn on **Show all** in the **Objects** card, or use **View > All objects**. The 3D view then shows all objects of the active scene at their places, and fits them. Click an object in the 3D view to select it. The view does not move. **Reset** at the top right of the 3D view fits all objects again. Turn off **Show all** to see only the selected object.

## Scenes

A scene shows some of the objects and can give them other values. Select the scene in the **Scene** list of the project card. The selected object stays when the new scene shows it.

- **New scene**: use **File > New scene**, or the gear at the right of the **Scene** list. The new scene shows the objects of the scene that showed before, with the values of that scene. The **Scene** list shows a field for its name: type the name and press Enter. Then use the eyes of the **Objects** list to select what the new scene shows.
- **Rename scene**: click the gear and **Rename scene**.
- **Remove**: click the gear and **Remove**, with the name of the scene. The objects stay in the project. The scene before it shows. The message has **Undo**.

A project file has one scene or more. The **Scene** list and its gear show when the project has two scenes or more. A model that is open alone has no scenes: save it as a project first.

A value that the scene gives the selected object shows in its parameters. When you change that value, the change goes to the scene, not to the object.

## Save a project

CgeoCAD does not change the project file until you save. It keeps each change in a working copy in the [settings folder](OpenSCAD-engine-and-files).

The menu bar shows the state next to the name of the project, and the project card of the **Project** tab shows it in one line:

| State | Meaning |
|---|---|
| **Saved** | The project file has all changes. The **Save project** button of the card is off |
| **Changes not in the file**, with a dot | The working copy has changes that the project file does not have |
| **No project file** | The project is in the settings folder until you save it. Its name starts with "Unsaved project" |
| **Model alone** | A `.scad` file that is open alone. CgeoCAD keeps its values and its sets (see [A model alone](#a-model-alone)) |

Point to the state to see what you can do.

- **File > Save project** (Ctrl+S) writes the project file.
- **File > Save project as…** (Ctrl+Shift+S) writes the project to a new file.
- **File > Discard changes…** opens the project as its file has it. CgeoCAD asks first, because all changes since the last save go away and **Undo** cannot bring them back.
- **File > Close project** (Ctrl+W) closes the project and shows the start page, with the templates and the examples.

When you close a project, or the window, with changes that are not in the file, CgeoCAD asks one time. The question tells what changed, for example "1 changed object":

| Answer | Result |
|---|---|
| **Save** | Writes the changes to the project file, then closes |
| **Keep for later** | Closes. The changes stay in the working copy: the next open of the project asks if you want them back |
| **Discard** | Takes the changes away, then closes. **Undo** cannot bring them back |
| **Cancel**, or Esc | The project stays open |

**Do not ask again** in the question turns it off: CgeoCAD then keeps the changes for later at each close. **Ask at close** in **File > Settings > General** turns it on again.
- After a crash, or after **Keep for later**, the next open of the project tells how old the changes are and what changed, for example "1 changed object", and asks: **Restore** them, or **Discard…** them. **Discard…** asks one more time before the changes go away.

## Undo and redo

**Edit > Undo** (Ctrl+Z) takes the last change of the project back. **Edit > Redo** (Ctrl+Shift+Z) does it again. A change is, for example:

- an object that you added or removed,
- a new value of a parameter, or another parameter set of an object,
- a plugin that you included, a value of a unit, or a saved set of a model.

The values of one parameter that you change in a short time are one step. Thus one undo takes back the full move of a slider. The messages "Removed …" and "Loaded set …" have an **Undo** button. CgeoCAD keeps the last 200 steps until you open another project, discard the changes or close the window.

Undo does not change the price books, the part colors and the values of the Optimize tab. A text field has its own undo while you type in it.

## A model alone

A `.scad` file that you open alone is in an unsaved project with one object. The window shows the model first: the panel at the left opens on the **Parameters** tab, and the menu bar shows the name of the file, for example `gear.scad`. CgeoCAD keeps this project in the settings folder. Your values and sets stay for the next open of the same file. Nothing is written next to the model.

- **File > Save project**, or **Save as project…** in the **Project** tab, writes the project as a `.cgeocad` file. The folder and the name of the model are the default. You need a project file only to add objects and scenes, or to give the project to another person.
- When a project in the folder of the model lists it, the unsaved project starts with the data of that project, for example its sets. A notice names the project and has **Open project**.
- **Add object…** adds more objects to the unsaved project too. The menu bar then shows **Unsaved project:** and the name of the model.

## Make your own project

In the window:

1. Use **File > New project…** (Ctrl+Shift+N). Type a name and select a folder.
2. Click **Add object…** in the **Project** tab for each object. Its menu adds a file, a box, a new model or a model from a template.
3. Use **File > Save project**.

In a terminal:

```bash
cgeocad project new garage.cgeocad --title Garage
cgeocad project add garage.cgeocad shelf.scad --at 0,0,0
cgeocad project add garage.cgeocad box:400x300x250 --id crate --at 1500,50,0
```

Each `project add` adds one object and shows it in the first scene. The [Command line](Command-line#projects) page has all options.

## Try the examples

CgeoCAD has four example projects. Each project is a folder with a `.cgeocad` file and its models:

| Project | Objects |
|---|---|
| Desk (`desk/desk.cgeocad`) | A desk top with a phone dock, a vase, a tray, a pencil tray, two boxes and a badge |
| Workbench (`workbench/workbench.cgeocad`) | A bench top with a bracket, a gear, a knob, a box with a reference screw and a cube with an open face |
| Storage room (`storage-room/storage-room.cgeocad`) | A steel rack, a drawer cabinet, a crate, a knob from an STL file and a wall shelf |
| Garden (`garden/garden.cgeocad`) | A garden plate with a small house and a rabbit. [Sculpt steps](Sculpt) give the roof the shape of a mushroom cap and make the rabbit one soft body |

**File > Examples** shows the models of each project. A click opens the project and selects the model. CgeoCAD writes the four project folders to the `examples` folder of the [settings folder](OpenSCAD-engine-and-files). The folder `examples/` of the source has the same projects.

The rack and the cabinet of the Storage room use plugins. Their rows show **Needs Slotted angle** and **Needs Cabinet** until you click **Include all** in the notice of the project. The house and the rabbit of the Garden have steps of the plugin Sculpt: their notice asks for Sculpt. See [Plugins](Plugins#include-a-plugin).

In a terminal, in the folder `storage-room`:

```bash
cgeocad project check storage-room.cgeocad
cgeocad parts-list storage-room.cgeocad --include-plugins
cgeocad checks storage-room.cgeocad --include-plugins
cgeocad export storage-room.cgeocad -o room.glb --include-plugins
```

- `project check` tells if all files are there.
- `parts-list` gives one list for the whole room.
- `checks` gives the checks of all objects. The example has two scenes that show the rack with different parts, so you get a warning: the two forms of one object do not use the same parts.
- `export ... -o room.glb` writes the room as a 3D file that many viewers can open.

## Plugins

Plugins run code. A project can come from another person. Thus CgeoCAD does not include the plugins of a project by itself. In the window, the notice of the project names the plugins of all its models: click **Include all**. In the command line, add `--include-plugins` to the command when you trust the file.

## Share a project

`cgeocad export garage.cgeocad -o garage.zip` writes the project folder as one zip file. The zip holds the project file, the models and the SCAD libraries that the models use.
