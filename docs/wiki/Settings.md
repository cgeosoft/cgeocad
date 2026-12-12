# Settings

Open the settings with the **Settings** tab (a gear) at the bottom of the tab strip at the left edge, with **File > Settings**, or with Ctrl+, (Ctrl and the comma key).

The settings fill the window. The panel at the left lists the sections in three groups:

| Group | Sections |
|---|---|
| **App** | **General**, **OpenSCAD** |
| **Connections** | **MCP server**, **Privacy** |
| **Extensions** | **Plugins** |

The rest of the window shows the page of the section that you select. The section **Plugins** adds a second list: the printer and the plugins. See [Plugins](#plugins).

There is no **Save** button. A change saves itself 0.6 s after your last change. While a text field has the cursor, the save waits until you leave the field, for example with Enter, Tab or a click at another place. A message at the bottom right names the settings that changed, for example "Saved: Theme". Click **Undo** in the message, or press Ctrl+Z, to put the values from before back. Each Undo takes one more save back. The message stays while the pointer is on it. The two switches of the **Privacy** page apply at once and have no **Undo**.

To leave the settings, press Esc, click the gear again, or click another tab of the strip. A change that waits for its save is saved first.

![The menu and the settings](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/10-menu.jpg)

## General

The page has four cards.

### Appearance

- **Theme**: **Light**, **Dark** or **System**. **System** follows the theme of your computer.
- **Text size**: **Small**, **Normal** or **Large**. It changes the size of the text and of all controls of the window: **Large** is 20 % larger than **Normal**, **Small** is 10 % smaller. With **Large**, the panels use more of the window, and the 3D view is narrower.

### Parameter sets

- **Auto save**: saves your values to the selected set when you change them. It is off by default. With **Model defaults** selected, nothing is saved. See [Parameter sets](Parameter-sets#auto-save).

### Projects

- **Ask at close**: asks at the close of a project with changes that are not in its file. It is on by default. Off: CgeoCAD keeps the changes and offers them at the next open. See [Projects](Projects#save-a-project).

### Updates

- **Check for new versions**: when the window opens and each hour after that, CgeoCAD asks GitHub for the list of releases.
  - If a newer version exists, a small notice shows at the bottom right of the window.
  - Click the notice to see the changes. The button in that window opens the download section of the website.
  - Click × to hide the notice until a newer version comes.
  - CgeoCAD does not download or install anything.

  For this check, GitHub sees your IP address and the app version. Turn off **Check for new versions** to stop the check.

## OpenSCAD

This page shows if CgeoCAD found OpenSCAD, and its version. The version shows in green when the program has the Manifold backend, and in red when it does not.

- **Binary**: the OpenSCAD program. Leave it empty and CgeoCAD finds the program itself. Click **Browse** to select a program, for example a development snapshot that you downloaded.
- **Extra arguments**: options that CgeoCAD gives to OpenSCAD. Most users leave this empty.

CgeoCAD needs an OpenSCAD development snapshot with the Manifold backend. It always adds `--backend=manifold`. When the program has no Manifold backend, the page says so and shows a link to the development snapshots. When you type `--backend=cgal` in **Extra arguments**, the page shows a warning: the builds are much slower, and CgeoCAD needs Manifold.

If the page shows "Not found. Set the binary.", see [Install](Install#if-cgeocad-does-not-find-openscad-with-manifold).

The card **Text editor** on this page sets the program for **Model > Edit source**:

- **Command**: the program and its options, for example `code` or `gedit`. CgeoCAD adds the `.scad` file as the last word. Leave it empty for the text editor of your system.

## MCP server

The page has three cards:

- **MCP server**: **Allow MCP clients** lets programs on this computer, such as Claude Desktop, control this window. It is on by default. The card also shows the state of the server: **Running** or **Off**. See [AI assistant](AI-assistant).
- **Connect a client**: select your AI tool (**Claude Desktop**, **Claude Code**, **Cursor**, **VS Code**, **Codex**, **Gemini CLI** or **Other client**) to see its steps and copy the command or the settings text with the path of this CgeoCAD binary.
- **Use it**: short notes on how to start working with an assistant, and a link to [AI assistant](AI-assistant).

## Plugins

The section **Plugins** has a second list at the right of the sections:

- **Printer**, in the group **Print**: the default print area. See [Printer](#printer).
- The group **Installed**: each plugin that CgeoCAD has, with its icon, its newest version, and "in the app" or "installed". Point to a row to read what the plugin does.
- **Install plugins…** at the bottom of the list opens the window that installs a plugin from a folder on your computer. See [Installed plugins](Plugins#installed-plugins).

The page of a plugin has two cards:

- **About**: what the plugin does, the versions that CgeoCAD has, the licence, the id, and if the model of the selected object includes the plugin.
- **Settings**: the settings of the [plugin](Plugins) for all your models, for example the length of a raw beam or the saw kerf. A model can have its own values in the project file: they win. A plugin that is only installed shows its settings when the selected model includes it.

### Printer

The default print area of your printer: width, depth and height in mm. Select a printer in the dropdown, or type the values. When the values are not the same as a printer in the list, the dropdown shows **Custom**.

A model that you open for the first time gets this print area. To change the print area of one model, use the **Printer** card of the [Optimize](Optimize#printer) tab. The default is 220 × 220 × 250 mm.

## Privacy

Two switches: **Usage analytics** and **Error reports**. Both are optional. A change of a switch applies at once, and **Undo** does not take it back. When CgeoCAD cannot record your choice, the switch goes back and the page tells why. The page also shows your install ID, with **Copy** and **Reset**. See [Privacy](Privacy).

This page shows only in a build that can send data. See the note on the [Privacy](Privacy) page.

---

**For technical readers.** The environment variables `$OPENSCAD` and `$OPENSCAD_ARGS` override the saved values. For the Manifold backend and the place of the settings file, see [OpenSCAD engine and files](OpenSCAD-engine-and-files).
