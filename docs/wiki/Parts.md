# Parts

Many models have more than one part, for example a box, a lid and a knob. CgeoCAD finds the separate parts of a model. Then you can give each part a color, move the parts away from each other, and cut the model open to see the inside.

![A box with a lid and a knob, with part colors and explode](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/5-parts.jpg)

These functions change only what you see. They do not change the files that you [export](Export). To put the parts on the bed of your printer, use the [Optimize](Optimize) tab.

The settings for all parts of the selected object are in the **Parts** tab at the left: **Part colors** and **Explode**, then the [Parts list](Parts-list). The settings of one part are in the **Model** tab at the right, in the **Part** card: select the part first.

## The Parts card

The **Parts** card is at the top of the **Parts** tab at the left. It shows the number of parts. When the model has [reference parts](#reference-parts), it also shows their number, for example "5 parts, 3 not printed".

While CgeoCAD looks for the parts, the card shows "Finding the parts…" or "Building the parts…". The parts have the names "Part 1", "Part 2" and so on, unless the model gives them names. A model with a `part` list, for example `part = "all"; // [all:All, lid:Lid]`, gives each part the name from the list. See [Write models for CgeoCAD](Write-models-for-CgeoCAD#names-for-the-parts).

## Part colors

- Turn on **Part colors** to show each part in a different color.
- A model can give its parts their colors in its [data in the project file](Project-file#parts). The 3D view shows these parts in their colors, also with **Part colors** off. The other parts are orange. With **Part colors** on, they each get a different color.
- Click **Colors…** to see the list of all parts with their volumes. Click a color to change it. **Reset** gives the part its default color again.
- In a model with a [Parts list](Parts-list), equal parts have one color, and **Colors…** has one row for each row of the Parts list, for example "15 × Sheet osb 8 mm". A color of this row is for all its parts. To give one part another color, select the part and use **Change…** in the **Part** card: the row then tells "1 own color". A new color of the row, or **Reset**, takes this color away.
- A color change turns on **Part colors**.
- The colors stay when the model builds again. When you open a different model, CgeoCAD clears them.

The [photo](Render) also uses the part colors when **Part colors** is on. In the **Render** tab, **Each part** in the **Material** card is the same switch, with the list of part colors in the card.

## Select a part

Click a part in the 3D view, or a row of the [Parts list](Parts-list), to select it. The part gets a white outline with a dark border along its edges, and it shows a little brighter. Its color does not change, so you see the selection on a part of any color. The **Part** card of the **Model** tab at the right shows its name, size and volume, and its settings: **Printable**, **Opacity**, **Color** and **Focus**. With no part selected, the card tells how to select one.

When a part is selected, the view commands (**View > Iso**, and the buttons **Top**, **Front** and **Right**) turn the view around the center of that part. The distance stays. It increases only when the part does not fit.

To clear the selection, click the background or press Esc.

## Printable parts

The **Part** card in the **Model** tab has a **Printable** switch below the size of the selected part. All parts are printable at the start.

- Turn off **Printable** for a part that you do not want to print, for example a part that you buy. The part then does not go to the [Optimize](Optimize) tab: it is not a print part, it is not on the plate, and the STL and 3MF export do not have it.
- The part stays in the 3D view of the **Model** tab and in the photo. The **Part** card shows "not printed" after the name, and the **Parts** card counts the part as not printed.
- Turn on **Printable** again to put the part back on the plate.
- CgeoCAD keeps the switch by part name, with the Optimize values of the model. `cgeocad export` and `cgeocad slice` also leave the part out. A STEP file and `--as-built` write the model as built, with all parts.
- [Reference parts](#reference-parts) and the parts that the marks of the model do not print have no switch. They are never printed.

The **Plate** card of the Optimize tab also has a switch for each print part. That switch keeps the print part in the list of the card, but not on the plate.

## Opacity of a part

The **Part** card in the **Model** tab has an **Opacity** slider for the selected part. Use it to see the parts behind that part.

- 100 % is opaque. The lowest value is 10 %, so that the part does not disappear.
- A click on an opaque part behind a transparent part selects the opaque part.
- Each part keeps its own opacity. The opacity stays when the model builds again, and it comes back when you open the model again later. When you open a different model, the parts of that model are opaque.
- Only the 3D view of the **Model** tab uses the opacity. The [photo](Render) and the files that you [export](Export) do not change.
- [Reference parts](#reference-parts) are always transparent gray. They have no **Opacity** slider.

## Focus on a part

Focus helps you to look at one part of a model with many parts. Select the part, then click **Focus** in the **Part** card of the **Model** tab. Or:

1. Right click the part. A menu opens.
2. Click **Focus**.

The other parts become transparent, and the view turns around the part in focus. `F`, a double click and the view buttons now fit this part in the view.

To stop, press Esc, click **Leave focus** in the **Part** card, or right click and choose **Leave focus**. While a part has the focus, a right click on the background opens a menu with only **Leave focus**.

A right drag still moves the view. If the part menu or the color window is open, Esc closes it first.

The same menu has **Change color…**, as **Change…** in the **Part** card. It opens a color window for this one part, at the top left of the 3D view.

## Explode

Explode moves the parts away from each other, as in an assembly drawing. The model must have two or more parts. A model with one part has no **Explode** card.

1. Open the **Parts** tab at the left. The **Explode** card is below the **Parts** card.
2. Turn on **Explode**, or press `E`. When the parts then go out of the view, the view fits them again.
3. Set the **Distance** in mm.
4. Set the **Direction**: **All** moves the parts away from the center. **X**, **Y** and **Z** move them along one axis only.

A change of the distance or the direction also turns on the explode.

The camera moves only when you turn on Explode and the parts go out of the view. After a change of the distance, press `F` to fit the exploded model in the view.

Details:

- The part that is farthest from the center moves the full distance. The other parts move less. A part at the center does not move.
- When all parts have the same center, for example rings inside rings, the parts make a stack. The largest part does not move. The smallest part moves the full distance.
- The [Optimize tab](Optimize) shows no explode.

## Section

Section cuts the model open, so that you can see the inside. You can cut across the X, Y and Z axes.

1. Click **Section** at the top right of the 3D view, below the view cube. The Section menu opens below the button.
2. Click **X**, **Y** or **Z** to turn on a cut. A row for the cut shows below.
3. Move the slider of the row, or type the position in mm. A blue rectangle shows where the cut is.
4. Click the side button at the end of the row, for example **+X**, to keep the other side (**−X**).

Details:

- With two or three cuts on, you see only the space that all cuts keep. For example, cuts on X and Y keep one quarter of the model.
- The cut faces show in the color of the part, a little darker.
- **Reset** turns off all cuts and moves them to the center. It shows when a cut is on.
- Click **Section** again, or press Esc, to close the menu. The cuts stay on. The **Section** button is orange while a cut is on.
- The cuts stay when you change the tab. The **Model** and **Render** tabs cut the model. The photo shows the cut.
- The **Optimize** tab cuts the plate, across the axes of the bed. The cuts and the sides to keep are the same as in the other tabs. The plate has its own positions. At first, they are at the center of the plate. The **Layers** view shows the cut too.
- No export uses the cut. **Export 3MF** writes the full parts.

## Reference parts

A model can show objects that you do not print, for example a screw, a magnet or the phone on a phone stand. The author of the model marks them with `%`. See [Write models for CgeoCAD](Write-models-for-CgeoCAD#parts-that-are-not-printed).

- The **Model** tab shows them in transparent gray.
- The **Parts** card counts them apart from the other parts, for example "5 parts, 3 not printed". When you select one, the **Part** card shows "not printed" and has no **Opacity** slider.
- They have the name "Reference", or "Reference 1", "Reference 2" and so on.
- They are never on a plate of the [Optimize](Optimize) tab, in an export, in the slice or in the photo.

To see an example, open **File > Examples > Reference part** or **File > Examples > Desk dock**.

## What stays and what goes

| Item | When the model builds again | When you open a different model |
|---|---|---|
| Part colors | Stay | Cleared |
| Part opacity | Stays | Cleared |
| Printable switch | Stays | Cleared |
| Selection and focus | Stay, if a part with the same name exists | Cleared |
| Explode distance | Stays | Goes back to the default |
| Section cuts and positions | Stay | Positions go back to the center |

When you change the tab, all of these stay.

---

**For technical readers.** CgeoCAD finds the parts from the part list of the [data of the model](Project-file#parts), from the module calls of the model, or from the solids of the mesh. A part that is not closed can show no cut face or a wrong cut face. See [How CgeoCAD finds the parts](How-CgeoCAD-finds-the-parts).
