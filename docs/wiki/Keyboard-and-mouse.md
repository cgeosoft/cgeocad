# Keyboard and mouse

**Help > About and shortcuts** shows the keys in the app.

## Mouse in the 3D view

| Input | Action |
|---|---|
| Left drag | Turn the view around the model (orbit). After a zoom with the wheel, the view turns around the point of the zoom, until the next **Fit** |
| Right drag or middle drag | Move the view to the side (pan) |
| Shift + left drag | Move the view to the side (pan) |
| Wheel | Move nearer or farther (zoom). The point of the model below the pointer stays at its place |
| Double click | Fit the selected object in the view, or the part in focus |
| Click on a part | Select the part. In the Optimize tab, select the print part. With **Select face** on for the selected part, a click on that part puts the clicked face on the bed. |
| Click on another object | In the Model tab: select that object of the project. The view does not move. See [Projects](Projects#select-an-object). |
| Click on the background | Clear the selection |
| Right click on a part | In the Model and Render tabs: open the part menu: **Focus**, **Change color…** |

## Mouse on the side panels

The panel at the left and the panel at the right each have a handle at the middle of the edge at the 3D view. The handle has a grip with dots and a round button below the grip.

| Input | Action |
|---|---|
| Drag the grip | Change the width of the panel |
| Drag the grip near the tab strip | Hide the panel |
| Click the button below the grip | Hide the panel, or show it again with its last width |
| Double click on the grip | Hide the panel, or show it again |

A hidden panel keeps its handle at the edge of its tab strip. Click a tab in the strip to show the panel again. CgeoCAD keeps the widths and the hidden panels when you close it.

In a narrow window, for example on half of the screen, the two panels leave too little room for the 3D view. CgeoCAD then hides the panel at the right by itself, and shows it again when the window is wide again. Click a tab in the strip at the right to show the panel in the narrow window: it then stays. While the 3D view is very narrow, the bar below the view cube shows only **Fit** and **Section**. Click a face of the cube for the views **Top**, **Front** and **Right**.

## Keys

The keys do nothing while a text field has the focus. Point to a tab in the strip at the right edge to see its key.

| Key | Action |
|---|---|
| `F` | Fit the selected object in the view, or the part in focus. In the Optimize tab, show the full bed. |
| `F5` | Build now |
| `W` | Wireframe on or off |
| `E` | Explode the parts, on or off |
| `M` | The measure tool of the 3D view, on or off. Esc also ends it |
| `1`, `2`, `3`, `4` | Open a tab of the left panel: Project, Parameters, Parts, Checks |
| `O` | Open the Optimize tab. Press again to go back to the Model tab. |
| `R` | Open the Render tab. Press again to go back to the Model tab. |
| Up / Down | In the Optimize tab: the next or the previous layer |
| PgUp / PgDn | In the Optimize tab: 10 layers up or down |
| Esc | Clear the selection and leave the focus. Close a menu or a window, for example **About and shortcuts**. |

## Keys for the menus and the app

| Key | Action |
|---|---|
| Ctrl+Shift+N | Make a new project |
| Ctrl+N | Make a new model |
| Ctrl+O | Open a file |
| Ctrl+S | Save the project |
| Ctrl+Shift+S | Save the project to a new file |
| Ctrl+W | Close the project and show the start page |
| Ctrl+Z | Undo the last change of the project |
| Ctrl+Shift+Z or Ctrl+Y | Redo the change that the last undo took back |
| Ctrl+, | Settings |
| Ctrl+Q | Quit |
| F11 | Full screen, on or off |
| Alt+F | Open the File menu |
| Alt+E | Open the Edit menu |
| Alt+M | Open the Model menu |
| Alt+V | Open the View menu |
| Alt+P | Open the Plugins menu |
| Alt+H | Open the Help menu |

## Keys of the desktop

The window uses the window keys of your desktop. On GNOME, `Super+Left` and `Super+Right` put the window on the left or the right half of the screen. `Super+Up` makes the window full size, and `Super+Down` makes it small again. The window is at least 900 × 600 pixels, so half of the screen must be at least 900 pixels wide.

## Keys in the welcome tour

| Key | Action |
|---|---|
| Left / Right | Go to the step before or the next step |
| Enter | Go on. At the first step, start the way **Print a part**. At the last step, close the tour. |
| Esc | Close the tour |

## The menus

| Menu | Commands |
|---|---|
| **File** | New project…, New model…, Open…, Add object…, New scene, Save project, Save project as…, Discard changes…, Close project, Examples, Recent, Clear list, Settings, Quit |
| **Edit** | Undo, Redo |
| **Model** | Build now, Auto build, Edit source, Show in folder, Export 3MF: the plate, Export STL: the plate, Export STL: the model as built, Export STEP: the model as built. For a model with named parts, also the multicolor 3MF exports. |
| **View** | Model, Optimize, Render, Fit, Iso, Top, Front, Right, Wireframe, Grid, Shadow, Explode, All objects, OpenSCAD console, Tab names, Full screen |
| **Plugins** | A menu for each plugin of the selected model, with its tabs, windows, documents and actions. Plugin settings |
| **Help** | Welcome tour, Documentation, GitHub page, About and shortcuts |
