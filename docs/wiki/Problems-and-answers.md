# Problems and answers

## Start and install

**At the start, CgeoCAD shows "CgeoCAD did not find OpenSCAD" or "CgeoCAD needs OpenSCAD with Manifold".**
CgeoCAD did not find an OpenSCAD development snapshot. The release 2021.01 and the `openscad` package of Debian 13 do not work with CgeoCAD. Install a development snapshot with the steps in the notice, then click **Check again**. If the snapshot is in an unusual place, or if it is an AppImage file, click **Select the program…** and select it. See [Install](Install#if-cgeocad-does-not-find-openscad-with-manifold).

**The status bar shows "Not built: OpenSCAD not found" or "Not built: OpenSCAD does not run".**
CgeoCAD found no OpenSCAD program, or the file of the settings does not run as a program. The notice at the start has the steps and the button **Select the program…**. See [Install](Install#if-cgeocad-does-not-find-openscad-with-manifold).

**The status bar shows "Not built: OpenSCAD has no Manifold".**
The OpenSCAD program in **File > Settings > OpenSCAD** has no Manifold backend. Select a development snapshot, or clear the **Binary** field so that CgeoCAD finds the program itself.

**macOS does not open the app.**
The app is not signed. The first time, right-click the app and choose **Open**.

**How do I see the welcome tour again?**
Use **Help > Welcome tour**.

**How do I get a newer version?**
CgeoCAD does not install updates. Download the new version from the [releases page](https://github.com/cgeosoft/cgeocad/releases) and install it as before.

## The model

**The model takes a long time to show.**
Make sure that **Extra arguments** in **File > Settings > OpenSCAD** has no `--backend=cgal`. See [OpenSCAD engine and files](OpenSCAD-engine-and-files).

You can also turn off **Auto build** at the bottom of the **Parameters** tab. Then the model builds only when you click **Build** or press `F5`.

**The model shows an error.**
The message in the 3D view tells the cause in short, for example "The file gear.scad has an error in line 3." or "The model uses the unknown module rack in line 12 of shelf.scad.". The status bar shows the same text. The message has two buttons: **Edit source** opens the `.scad` file in a text editor, and **Show details** shows the full text of OpenSCAD in the **Console** tab. You can also click the error in the status bar, click the **Console** tab at the bottom of the tab strip, or use **View > OpenSCAD console**.

| Message | Cause |
|---|---|
| The file … has an error in line … | A syntax error: OpenSCAD cannot read the file from this line |
| A check of the model stopped the build in line …: … | An `assert()` of the model failed. The text after the colon is the text of the model |
| The model uses the unknown module … | The file calls a module or a function that it does not have. Possibly a `use` or an `include` line is missing |
| The model cannot find the file … | The file of a `use` or an `include` line is not there |
| The module … calls itself and does not stop | A recursion without an end |
| The model makes no shape | The file has no 3D shape at its top level |

**A model shows an error, but it is a 2D drawing.**
CgeoCAD needs a 3D shape. A model that contains only 2D shapes, or no shape, gives an error.

**Some faces are purple.**
Purple faces point the wrong way: you see the back of the surface. This is a problem in the model. While a [section](Parts#section) cut is on, the inside faces show in a dark part color and not in purple.

**The status bar shows open edges.**
The surface of the model has holes, so the model is not a closed solid. A slicer can give wrong results for such a model. Repair the model in its `.scad` file.

**I changed the `.scad` file in an editor. Must I open it again?**
No. CgeoCAD loads the file again when it changes on disk. Your edited values stay.

## Parts

**The Explode card is not there.**
CgeoCAD found only one part in the model. Explode has nothing to move, so the card does not show.

**CgeoCAD shows two parts as one, or one part as many.**
CgeoCAD finds the parts from the structure of the model. See the limits in [How CgeoCAD finds the parts](How-CgeoCAD-finds-the-parts).

**My part colors are not in the exported file.**
That is correct. The part colors are for the view and the photo only. For a file with colors, see [Multicolor prints](Multicolor-prints).

## Parameter sets

**The disk button is orange.**
The selected set has changes that are not saved. Click the button to save them.

**My sets of version 0.9 are gone.**
Version 0.9 kept them in a `.yml` file next to the model. This version does not read it. Copy its keys into the project file: see [Model data of version 0.9](Project-file#model-data-of-version-09). The `.yml` file stays on the disk.

**A message names the data of the model.**
The data of the model in the project file has a problem, for example an unknown key or a part without an `id`. The message and the top of the OpenSCAD output tell what is wrong. CgeoCAD does not use that item. See [Project file](Project-file#problems-in-an-entry).

**My changes are not in the project file.**
CgeoCAD writes changes to a working copy. Use **File > Save project** (Ctrl+S). See [Projects](Projects#save-a-project).

**Auto save does not save.**
With **Model defaults** selected, auto save saves nothing. Select a set, or make a new one.

## Optimize and print

**The Plate card says "Too large for the print area".**
The part does not fit the print area of the **Printer** card. Do one of these:
- Check the print area. Select your printer in the **Printer** card.
- Put the part on a different side: click **Select face** in the **Orientation** card. When the part fits on a different side, the **Plate** card tells you so.
- Click **Split** in the **Split** section below the row. See [Optimize](Optimize#split-a-part-that-is-too-large).

A part that is too large is on no plate, so it is not in the STL or 3MF export.

**The Split section says that no parallel cuts make the part fit.**
CgeoCAD cuts only with parallel planes across one axis. Turn the part with a custom orientation, or use a larger print area.

**The Plate card says that a cut "has no room for pins" or "has no room for tabs".**
The cut face is too small for the pins or the dovetail tabs, so that cut is a flat cut. Glue the pieces, or move the cut with its number field to a place with more material.

**My STL does not contain the whole model.**
The STL and 3MF export write the plate of the Optimize tab. Parts with the `%` mark and parts that you turned off are not on the plate. A part that is too large for the print area is on the plate, but your printer cannot print it: split it in the Optimize tab. For the model as OpenSCAD built it, click the arrow at the right of **Export 3MF**, then **STEP: the model as built**, or `cgeocad export --as-built` on the [command line](Command-line).

**I use the Bed chamfer. Must I change a setting in my slicer?**
Yes. With the **Bed chamfer** on, set the elephant foot compensation of your slicer to 0. In PrusaSlicer and OrcaSlicer, the setting is "Elephant foot compensation". In Cura, it is "Initial Layer Horizontal Expansion". Without this, the bed edges get two corrections.

**The Print fixes card shows "1 place skipped".**
A fix found a place that it cannot change, for example a hole with a wall above it that is too thin for the teardrop point. Hold the mouse on the text to see the place and the reason.

**Can I print the slice preview?**
No. The preview is for checks only and writes no G-code. Export the plate and use a slicer program.

## Render

**The photo is grainy.**
Wait. The image gets cleaner with each sample. You can also set more **Samples** in the **Quality** section.

**The Render tab shows no photo.**
The tab does not start a render by itself. Click **Render** at the bottom of the tab.

**The photo stops.**
The render stops when you move the view or change a setting, because the image does not show the new view. Click **Render** again.

## Multicolor

**All parts have one color in PrusaSlicer.**
The file for PrusaSlicer contains no colors, only the extruder of each part. Use a printer profile with more than one filament.

**The file does not load correctly in my slicer.**
Use the export for your slicer. The file for PrusaSlicer does not work in OrcaSlicer, and the reverse. PrusaSlicer 3.0 alpha is not supported.

## AI assistant

**The assistant does not get an answer from CgeoCAD.**
- Make sure that the CgeoCAD window is not minimized.
- Make sure that **Allow MCP clients** is on in **File > Settings > MCP server**.
- If the client cannot find `cgeocad`, use the full path of the program. **Connect an agent** on the start page shows it.

**The assistant says that a file exists.**
The assistant does not replace a file by default. Tell it to overwrite the file, or give a different name.

## More help

If your problem is not here, open an issue at <https://github.com/cgeosoft/cgeocad/issues>.
