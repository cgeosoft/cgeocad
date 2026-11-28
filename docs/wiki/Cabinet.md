# Cabinet

The plugin **Cabinet** makes wood furniture: carcasses, shelves, doors, drawers, trays and cases. The same drawer module works in a wood cabinet and in a steel frame of the [Slotted angle](Slotted-angle) plugin. See [Plugins](Plugins) for how a model includes a plugin.

In a steel frame, the drawers, trays and cases bring their own carcass. It stands behind the flanges of the frame, and the drawer fronts are flush with the front of the frame.

## Start with a template

On the start page, the card **New from a template** has:

- **New: Drawer cabinet**: a wood cabinet with drawers.
- **New: Wardrobe**: a wardrobe with doors and shelves.
- **New: Drawers in a steel frame**: a slotted angle frame with drawers in it. It uses two plugins. The model shows a notice to include the second one.

## The Cabinet card

Click a part of the cabinet in the 3D view. The **Cabinet** card shows below the **Unit** card:

- **Count**: the number of drawers.
- **Slide**: the slide type, its length and its travel.
- **Pull**: the handle of the fronts.
- **Drawer 1 open**, **Drawer 2 open** and more: open or close one drawer in the model.
- **Open all** and **Close all**.

Each change goes to `units:` in the data of the model in the project file, and the model builds again. The `.scad` file does not change.

## Checks

The **Checks** tab shows the problems that the plugin finds, for example a slide travel that is not known, or a drawer that has not enough room.

## Parts list

The slides show as pairs to buy, with their length. The wood parts are sheet parts: the [Sheet cutting](Sheet-cutting) plugin makes the plan to cut them.

## Settings

**File > Settings > Plugins > Cabinet**:

- **Tolerance of the slide gap**, in mm.
- **Free room in front of the cabinet**, in mm.
