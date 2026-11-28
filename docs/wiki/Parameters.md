# Change the parameters

A parameter is a value of the model that you can change, for example a width, a wall thickness or a text. The author of the model decides which parameters exist and which limits they have.

The **Parameters** tab of the panel at the left shows all parameters of the open model. Its icon (three sliders) is in the tab strip at the left edge of the window.

The **Project** tab (a folder) shows the name and the description of the model, and all information about the model: for example the author, the license, the model file and the number of parameters and sets.

![The Parameters tab](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/2-customizer.jpg)

## The controls

| Control | Use |
|---|---|
| Slider | A number between two limits. Drag the slider, or type the number in the box. |
| Dropdown list | One value from a fixed list |
| Switch | On or off |
| Text box | A text, for example a label on the part |
| Number boxes in a row | A value with more than one number, for example a position with X and Y |

The parameters are in groups. Click the header of a group to close or open it. The button with two chevrons at the right of the set list closes all groups. When all groups are closed, the same button opens them again. CgeoCAD remembers the closed groups for each model.

A group can show the name of a plugin after its title, for example **Slotted angle**. The values of this group go into the modules of that plugin. Point to the name to read it in full. See [Plugins](Plugins#plugin-names-on-the-parameter-groups).

If the author wrote a description for a parameter, the panel shows the description as the label.

A parameter can have a unit. The unit shows after the value, for example "600 mm". A parameter that counts steps shows the length for its value at the left of the value: the bay width 7 of a storage rack shows "578.9 mm". Point to the length to see how it comes from the value. The author of the model writes the unit in the description (see [Write models for CgeoCAD](Write-models-for-CgeoCAD#customizer-parameters)).

## See the result

When you change a value, CgeoCAD makes the model again. This is the "build". The status bar at the bottom shows the state and the time.

A build of a large model can take a long time. In that case you can stop the automatic build:

1. Open the **Parameters** tab on the left.
2. Turn off **Auto build** in the bar at the bottom of the tab.
3. Change all the values that you want.
4. Click **Build**, or press `F5`. With **Auto build** off, **Build** is the wide button of the bar.

While **Auto build** is off, the status bar shows "Parameters changed. Press F5." after a change.

**Export 3MF** at the bottom of the tab writes the model for a slicer. The arrow at its right opens a menu with the other files. See [Export](Export).

## Go back to the initial values

**Edit > Undo** (Ctrl+Z) takes the last change of a value back. See [Projects](Projects#undo-and-redo).

- An orange dot marks a value that you changed.
- The arrow next to the value sets this one value back.
- The header of a group shows how many values you changed in it, for example "2 edited".
- **Reset all** sets all values back. It is the button with the round arrow at the right of the set list.

## Keep your values

Your values stay while the model is open. To keep them for later, save them as a [parameter set](Parameter-sets).

## When a model has no parameters

Some models have no parameters. You can still look at the model, prepare it for printing, export it and make a photo.

---

**For technical readers.** CgeoCAD reads the same comments as the OpenSCAD Customizer. See [Write models for CgeoCAD](Write-models-for-CgeoCAD).
