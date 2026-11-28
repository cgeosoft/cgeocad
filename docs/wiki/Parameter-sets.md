# Parameter sets

A parameter set is a named group of values for one model. For example, a box model can have the sets "small", "big" and "for the workshop". You select a set and all sliders move to the saved values.

![The parameter sets](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/3-sets.jpg)

## Where to find them

The top of the **Parameters** panel has one box for the sets:

- A **list** of the sets.
- The **disk button** that saves the values.
- The **reset button** that sets all values back to the model defaults, and the button that closes or opens all parameter groups.
- The **gear button** at the end, with **New set…** and **Delete**.
- Below them, the description of the selected set, when the set has one.

The sets of a model are in its project file, with the title, the description and the part names of the model. A model that you open alone is in an unsaved project. See [Projects](Projects) and [Project file](Project-file#models).

## Usual tasks

| Task | How |
|---|---|
| Load a set | Select it in the list. |
| Go back to the values of the model file | Select **Model defaults** in the list. |
| Save your values as a new set | Click the gear button, then **New set…**. Type a name. |
| Save your changes to the selected set | Click the disk button. |
| Delete the selected set | Click the gear button, then **Delete**. Confirm in the window that opens. |

The disk button is orange while the set has changes that are not saved.

If no set is selected, the disk button asks for a name and makes a new set.

## What CgeoCAD remembers

- Each object of a project keeps its set and the values that you changed. They are in the project, so the next open shows them again. A model that you open alone keeps them in its unsaved project.
- The first time that you open a model alone, CgeoCAD loads the first set of the model. When version 0.9 used another set last, it loads that set and your last values of 0.9.
- If **Model defaults** is selected, the values are the defaults of the model and your changes.
- CgeoCAD also remembers the settings of the right panel for each project: the tab (Model, Optimize or Render), auto build, the Optimize values, the print settings, the photo settings, part colors and explode.

## Auto save

With auto save, CgeoCAD writes your changes to the selected set a moment after your last change (0.6 seconds).

1. Open **File > Settings**.
2. Select the **Parameter sets** page.
3. Turn on **Auto save**.
4. Click **Save**.

Auto save is off by default. With **Model defaults** selected, it saves nothing.

## Descriptions

When you select a set that has a description, an **info box** below the list shows it. CgeoCAD only shows this text. To add it, edit the project file in a text editor (see below).

## When the file changes on disk

If another program changes the data of the model in the project, the list of sets updates. The active set gets the new values, unless you have changes in it that are not saved.

## The examples

Each example in **File > Examples** has some sets. Select them to see how the values change the model. The first set of each example has the default values.

---

**For technical readers.** The sets are the `sets` key of the entry of the model in `models` of the [project file](Project-file#models):

```yaml
models:
  box.scad:
    sets:
      Big:
        description: For the workshop. Prints in 6 hours.
        values:
          width: 80
          shape: round
          offset: [0, 5]
          lid: true
```

- A parameter that is not in the set keeps the default of the model.
- When CgeoCAD saves a set, it writes all parameters of the model to the set. The description of the set stays.
- CgeoCAD writes only the `sets` key of the entry again. The other keys, the other entries and their comments stay as they are. Comments in the `sets` key are lost.
- The sets go to the working copy of the project. **File > Save project** writes them to the project file.
- The selected set of an object is `set` of the object, and its changed values are `values` of the object.
- The [command line](Command-line) uses the same sets with `-P`. `cgeocad sets model.scad` lists them.
- CgeoCAD does not read the `.yml` files of version 0.9 or the `.json` files of the OpenSCAD Customizer. See [Model data of version 0.9](Project-file#model-data-of-version-09).
