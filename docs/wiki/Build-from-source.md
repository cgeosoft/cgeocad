# Build from source

*Advanced topic. This page is for developers.*

## Requirements

- Rust (stable, 1.97 or later: the `wasm` loader uses `wasmtime` 51)
- An OpenSCAD development snapshot with the Manifold backend. See [Install](Install#step-1-install-an-openscad-development-snapshot).
- Debian and Ubuntu: the GTK 3 development files and a Vulkan driver
- A graphics driver with Vulkan (Linux and Windows), Metal (macOS) or DirectX 12 (Windows). CgeoCAD does not use OpenGL

```bash
sudo apt install libgtk-3-dev libxkbcommon-dev libvulkan1 mesa-vulkan-drivers
```

`mesa-vulkan-drivers` has lavapipe, a software Vulkan driver. `cgeocad gpu-test` and the screenshot scripts can use it (`CGEOCAD_GPU_ADAPTER=llvmpipe`).

- Windows: the Visual Studio C++ build tools
- macOS: the Xcode command line tools

## Cargo features

| Feature | Default | What it does |
|---|---|---|
| `wasm` | on | The `wasm` loader of plugins (`wasmtime` with its compiler). Without it, CgeoCAD loads only builtin plugins and plugins without code |

`cargo check --target aarch64-apple-darwin` from Linux needs `--no-default-features`, because `wasmtime` compiles a C file that needs the macOS SDK. This check then does not cover `integrations/plugin-wasm`. The macOS build in CI builds it on macOS.

## Build and run

```bash
cargo run --release -- examples/desk/demo-box.scad
```

On Linux, the scripts build and package:

```bash
scripts/build.sh            # release build. It runs the test suite first when it is there
scripts/build.sh --debug    # debug build
scripts/smoke.sh            # smoke test of the built binary
scripts/package-deb.sh      # writes dist/cgeocad_<version>_<arch>.deb
```

The `.deb` installs the binary, a desktop entry, an icon, the `.scad` MIME type and the examples. It does not depend on OpenSCAD, because Debian has no OpenSCAD package with Manifold. The notice at the start of the app tells the user how to install a development snapshot.

## Analytics key

A build reads the PostHog project key from `POSTHOG_API_KEY` at compile time. A debug build or a build with no key sends nothing and does not ask the privacy questions. CI uses the `POSTHOG_API_KEY` repository secret for tag builds only. `scripts/build.sh` also reads it from `extras/website/.env` for a release build.

## Continuous integration

GitHub Actions (`.github/workflows/build.yml`) builds on a version tag, or when you start it by hand. The first job reads the annotated tag: without the line `Suite-Result: pass`, or when the line `Code-Tree` is not the tree of the commit, the build stops. `scripts/release-check.sh` makes this tag after the test suite passed.

| System | Steps |
|---|---|
| Linux | clippy, release build, smoke test with OpenSCAD and `gpu-test` on lavapipe, a `.deb` and a `.tar.gz` |
| Windows | release build, smoke test (`version`, `params`, `gpu-test`) and a `.zip` (`scripts/package-windows.ps1`) |
| macOS | release build for both architectures, smoke test (`version`, `params`, `gpu-test`) and a universal `.app` in a `.zip` (`scripts/package-macos.sh`) |

`gpu-test` gives "not tested" on a runner without a graphics adapter. A fault on Windows or macOS stops the package of that system, not the release. A tag `v*` (for example `v0.2.0`) also makes a GitHub release with all files attached. The release notes give the number of tests that passed. A push to `main` starts no build.

## Tests

The code of CgeoCAD is open source under the MIT License. The test suite is private. It is the git submodule `suite/`, and a clone of the public repository has an empty folder there. The code builds and runs without it. Each release says how many tests passed. The owner tests pull requests.

- `cargo test --workspace` runs no tests without the suite.
- `scripts/suite.sh` runs the suite when you have access. Without access it prints "The test suite is private" and ends with exit code 2.
- `scripts/smoke.sh` is public. It runs `--version`, `params`, `export`, `slice` and `parts-list` of two examples, `project check` of the four example projects, the GLB export of one project, and `cgeocad gpu-test`. It does not compare values. `--no-openscad` runs only the commands that need no OpenSCAD.

## Example projects

Each folder of `examples/` is a [project](Projects): a `.cgeocad` file and its models. **File > Examples** shows the models of each project.

| Model | What it shows |
|---|---|
| **`desk/`** | **Printed parts on a desk top** |
| `demo-box.scad` | Every Customizer widget type, text, hull |
| `desk-dock.scad` | The showcase of the Optimize tab: a part too large for the bed, horizontal holes, counterbores with holes above, blind holes, a thin foot, three same parts in a tilted rotation, `%` reference parts |
| `honeycomb-tray.scad` | Many holes per layer, thin webs, `include <lib/hex.scad>` |
| `lid-box.scad` | A `part` list with names and colors in its entry of `desk.cgeocad`: a box, a lid and a knob that touch |
| `multicolor-badge.scad` | SVG inlays, one part for each color in touching solids |
| `part-selector.scad` | A `part` selector list: each value builds on its own, and the parts get the labels as names |
| `vase.scad` | linear_extrude with twist and scale, sloped walls, 450 layers |
| **`workbench/`** | **Test parts on a bench top** |
| `bracket.scad` | Holes, slots, a gusset, overhangs |
| `gear.scad` | Involute teeth from polygon math, many facets |
| `knob.scad` | rotate_extrude, ribs, D-shaft bore, text |
| `open-mesh.scad` | Open mesh: open-edge warning, STEP as an open shell |
| `reference-part.scad` | A `%` reference part that is not printed or exported |
| **`garden/`** | **A house and a rabbit with sculpt steps** |
| `bunny.scad` | A sitting rabbit in the pose of the Stanford bunny, from spheres and hulls, with the parts Body, Head, Ears, Tail and Feet. Its object has three steps of the plugin [Sculpt](Sculpt): the ears bend back, all parts above the base blend into one soft body, the surface gets the bumps of a scan. The base stays flat |
| `house.scad` | Floors, windows and a door, the parts Walls and Roof. The object has the step "Mushroom roof". The models do not include the plugin, so that the include notice shows |
| **`storage-room/`** | **Furniture with plugins, a box and a mesh** |
| `cabinet.scad` | A drawer cabinet of the cabinet plugin |
| `rack.scad` | A slotted angle rack of the slotted angle plugin |
| `wall-shelf.scad` | Marks of the [CgeoCAD library](Library): parts, sheets, hardware, a unit, an opening, a warning and a note |

## Source layout

The repository is a Cargo workspace. `src/` is the app crate. The crates in `libs/` do no I/O. The crates in `integrations/` read files, run programs and use the network.

| Path | Content |
|---|---|
| `src/main.rs` | CLI and window start |
| `src/cli_gpu.rs` | `cgeocad gpu-test` |
| `src/app.rs` | egui application: the state of the window (`App`), the camera, the load and the build of a model, the jobs, the exports and the frame of the window. Each panel is in its own file in `src/app/` |
| `src/app/menus.rs` | The menu bar and the menus File, Model, View and Help |
| `src/app/notices.rs` | The windows that the app shows by itself: the data question, the OpenSCAD notice, the notice of a new version, the changes, About and shortcuts |
| `src/app/build_bar.rs` | The bar at the bottom of the Parameters and the Optimize tab: the figures of the mesh or the plate, Auto build, Build and the exports |
| `src/app/params_tab.rs` | The Parameters tab: the groups of parameters and their controls |
| `src/app/sets_bar.rs` | The row of the parameter sets with its menu, and the windows that make and delete a set |
| `src/app/status_bar.rs` | The status bar |
| `src/app/photo.rs` | The photo of the Render tab: its job, the view with the frame, the save as PNG |
| `src/app/render_tab.rs` | The cards and the bar of the Render tab |
| `src/app/viewport.rs` | The 3D view and the display bar at its bottom left |
| `src/app/shortcuts.rs` | The keys of the window |
| `src/app/settings_view.rs` | The Settings view: the sections in groups at the left, and the page. `settings_pages.rs`: the rows and the cards of each page. `settings_mcp.rs`: the MCP server page with the guide to connect MCP clients |
| `src/app/settings_save.rs` | The auto save of the Settings view, its Undo and its message at the bottom right |
| `src/app/settings_plugins.rs` | The section Plugins of the Settings view: the list of the printer and the plugins, and the page of a plugin |
| `src/app/plugin_market.rs` | The window Install plugins: the packages of a folder on the computer |
| `src/app/tabs.rs` | The tab registry: each tab of the tab strip with its id, label, icon, key and owner. The tab names of `models.json`, the CLI and the MCP tools |
| `src/app/remote.rs` | MCP tools inside the window. `remote/objects.rs`: the object tools (`list_objects`, `add_object`, `set_object`, `place_object`, `remove_object`, `set_scene`). `remote/steps.rs`: the step tools (`sculpt_guide`, `list_steps`, `add_step`, `set_step`, `remove_step`) |
| `src/app/steps.rs` | The mesh steps of the selected object: the steps for the build job, a change from a plugin tab as one undo step, the state of the steps for the plugin panels |
| `src/app/project_file.rs` | The project of the window: the open of a `.scad` file (its unsaved project) or a `.cgeocad` file, the selected object, the scene and the object that show at the open |
| `src/app/project_values.rs` | The set and the values of the selected object in the project, and the autosave to the work file |
| `src/app/project_menu.rs` | Save project, Save project as, Discard changes and its question, the notice of a listing project, the offer of a working copy with its age |
| `src/app/project_panel.rs` | The project card, the card of a mesh or a box, the object picker of the Parameters tab, the project name of the menu bar |
| `src/app/objects_card.rs` | The Objects list: the rows with the eye, the rename of an object in its row, and the buttons below the list |
| `src/app/scenes.rs` | The Scene row of the project card with its menu: new scene, rename, remove. The eye of an object: show or hide it in the scene |
| `src/app/rename.rs` | The text field of a rename, at the place of the name of an object or of a scene |
| `src/app/project_actions.rs` | New project, Add object, Add box, Duplicate, Remove, the scene switch, the project of an example |
| `src/app/scene_view.rs` | The other objects of the scene in the 3D view with Show all: their build on another thread, their place in the frame of the selected object, the click that selects an object, the floor grid, the fit to all objects, the place of a new object |
| `src/app/view_cube.rs` | The controls at the top right of the 3D view: the view cube with the axes, Reset, the views, Fit and Section |
| `src/app/part_card.rs` | The Model tab: the Object card, the card of the selected part, then the Unit card and the cards of the plugins |
| `src/app/object_fields.rs` | The Object card of the Model tab: the fields for the name, the place, the turn and the material of the selected object |
| `src/app/open_file.rs` | Edit source and Show in folder: the commands for the text editor and the file manager of the system, and the message of a model that does not build |
| `src/app/undo.rs` | Undo and Redo on the undo stack of the session, the Edit menu, the message with an Undo button and the Undo of **Clear list** |
| `src/app/plugin_notices.rs` | The include notice for the plugins of a project, in the left panel and in the 3D view, and the card with the offers of plugins |
| `src/app/fold.rs` | The header of a side panel: the name of the tab, and the button that opens or closes all cards of the tab |
| `src/app/select.rs` | Select a part in the 3D view, part menu, focus, color window of one part |
| `src/app/tour.rs` | Welcome tour |
| `src/app/docs.rs` | The links to the wiki: Help > Documentation, and the page of each card for a click on its info icon |
| `src/app/drop_file.rs` | A file that the user drops on the window: open it, add it to the project, or ask for a `.scad` file while a project is open |
| `src/app/start.rs` | Start page when no project is open, new model and its template |
| `src/app/thumb.rs` | Thumbnails of the recent list: drawn when an object builds the first time and when a project closes, start page cache of thumbnails, titles and descriptions |
| `src/app/optimize_tab.rs` | The Optimize tab: cards, plate view, pipeline runs in the background, plate export, MCP Optimize state |
| `src/app/marks_job.rs` | The build job of the window: a model with marks shows its parts from the tree, the union build of the whole model follows |
| `src/app/short_text.rs` | A file path and a web address in a row of data: the short text, the full text in the tooltip, the button that copies a path |
| `src/app/left_tabs.rs` | The tab strip at the left edge and the tabs of the left panel: Project, Parameters (with the Build bar), Parts and Checks. The Project tab and the cards of a model |
| `src/app/marks_ui.rs` | The Unit card, the Parts list and Checks tabs, the offer of the `use` line of the CgeoCAD library |
| `src/marks.rs` | Models with marks: the parts of the 3D view from the facts, the parts of the print plate |
| `src/cli_marks.rs` | `cgeocad parts-list` and `cgeocad checks` |
| `src/cli_project.rs` | `cgeocad project new / add / check`, and `parts-list`, `checks` and `export` of a `.cgeocad` file |
| `src/app/fix_info.rs` | The info window of each print fix: text and the pictures in `assets/fixes/` |
| `src/mcp.rs` | MCP server, tool list, window listener. `src/mcp_steps.rs`: the definitions of the step tools |
| `src/app/view3d.rs` | 3D view options for the parts: part colors, explode, Parts and Explode cards, part colors window |
| `src/app/state.rs` | State of the window for each project: the right panel settings, the scene and the selected object. `cgeocad-store` writes them to `models.json` |
| `src/app/section.rs` | Section cut: planes on X, Y and Z in model or bed coordinates, the Section menu of the 3D view, MCP section state |
| `src/render.rs` | The 3D view on `sys-gpu`: one mesh and one instance for each part with its own color, offset and transparency, the meshes of the other objects of the scene, the section cut with cut faces, the grid and the overlay of tubes and lines. `render/screen.rs`: the `wgpu` setup of the window, the own texture of the 3D view, the renderer of the thumbnails |
| `src/assembly.rs` | Parts of the 3D view: shells, named parts, part palette, moved mesh for the photo |
| `src/csg_split.rs` | Module split: parses the CSG tree, finds the module calls and renders each one |
| `src/ui.rs` | Dark and light palettes and widgets |
| `src/examples.rs` | Example projects in the File menu and on the start page |
| `src/update.rs` | Update check of the window: the check every hour, the dismissed version |
| `src/part_param.rs` | Builds each value of a part list |
| `src/export.rs` | Writes the exports to files |
| `src/settings.rs` | Settings of the app: the settings of `cgeocad-store` and the default print area, in one file |
| `src/slicer.rs` | Preview slicer. Gives the toolpaths to the 3D view as an overlay |
| `src/optimize/` | Print preparation: `pipeline.rs` (print parts, plate, cache), `plate.rs` (same parts, overlap, layout), `orient.rs`, `split.rs`, `fixes.rs` with `teardrop.rs`, `holes.rs`, `bridges.rs`, `brim.rs` and `ears.rs`, `check.rs`, `scad.rs` (OpenSCAD runs on part meshes), `headless.rs` (CLI print options and report) |
| `src/printer.rs` | Printer presets and the print area editor |
| `src/pathtrace.rs` | Path tracer for photo renders (BVH, plastic material, studio light, section cut). A job runs on the GPU or on all CPU cores |
| `src/pathtrace/gpu.rs` | GPU path tracer: the compute shader of `sys-gpu` (`PathTracer`) on a thread for each job, bands of rows, CPU fallback when the GPU stops |
| `sys-gpu/` | `cgeocad-sys-gpu`: the `wgpu` renderer (own texture, meshes and instances, lines as quads, section caps, overlay, shadow, picking) and the path tracer as a WGSL compute shader |
| `libs/geom/` | `cgeocad-geom`: indexed mesh, STL reader, checks, moves of a mesh, sections |
| `libs/params/` | `cgeocad-params`: Customizer parameter parser, part list, multicolor part list and colors, the data of a model (`parse_entry` of an entry of `models`: text, part names and colors, parameter sets, units, plugins, settings, and the writers of an entry), apply a parameter set |
| `libs/model-tree/` | `cgeocad-model-tree`: reads the marks of the CgeoCAD library in the CSG tree: facts, shapes, copies, the rest, units, findings. The doc blocks of a SCAD library |
| `libs/parts-list/` | `cgeocad-parts-list`: the rows of the parts list, join, groups, totals, CSV, Markdown and JSON |
| `libs/export/` | `cgeocad-export`: STL, 3MF, multicolor 3MF and STEP writers, the face colors of a multicolor model |
| `integrations/openscad/` | `cgeocad-openscad`: finds and runs `openscad`, reads the STL, exports the CSG tree, builds `.csg` pieces and the parts of a multicolor model. The CgeoCAD library on the library path of each run (`library.rs`), the shape cache (`shapes.rs`) |
| `app/session/` | `cgeocad-session`: the use cases without egui that the window, the CLI and the MCP server share: the build from the tree, the parts list, the checks, the units, the library, and projects (`project*.rs`: objects and their changes, builds, the builder of the scene of the window, undo, save, working copy, plugins, results over all objects, GLB and package), and the mesh steps of an object (`steps.rs`) |
| `scad/cgeocad/core.scad` | The CgeoCAD library. The binary embeds it |
| `integrations/store/` | `cgeocad-store`: the settings folder: settings file, `models.json`, recent models, thumbnails (`thumbs/`), the last sets of 0.9, the unsaved projects and the working copies (`temp_projects.rs`). Reads and writes the data of a model in a project file (`definition.rs`) |
| `integrations/http/` | `cgeocad-http`: HTTP client, release list of GitHub, optional analytics and error reports (PostHog, `telemetry.rs`, `telemetry/consent.rs`, `telemetry/report.rs`) |
| `suite/` | The private test suite (git submodule, its own Cargo workspace). Empty in a public clone |
| `examples/` | The example projects: a folder with a `.cgeocad` file and its models for each. The binary embeds all their files. |
| `scripts/` | Build and packaging scripts |
| `packaging/` | Desktop entry, icon, MIME type for the `.deb` |
| `assets/tour/` | Tour screenshots, embedded in the binary |
| `assets/examples/` | Thumbnails of the examples (`scripts/example-thumbs.sh`), embedded in the binary |
| `assets/guide/` | Screenshots (`scripts/guide-shots.sh`) and before and after pictures of the guide [Prepare a model for printing](Prepare-a-model-for-printing) |
| `docs/wiki/` | The source of these wiki pages. `scripts/publish-wiki.sh` copies them to the GitHub wiki. |
| `libs/plugin-sdk/`, `integrations/plugin-wasm/`, `integrations/plugin-store/` | The plugin SDK, the `wasm` loader and the plugin store. See [Plugin development](Plugin-development) |
| `plugins/` | The builtin plugins: `slotted-angle`, `cabinet`, `sheet-cut`, `price-list` and `sculpt` (mesh steps: regions, refinement, operations, formulas, the Sculpt tab and the guide for an agent) |

Stack: Rust 2024, `eframe`/`egui` 0.37 on `wgpu` 30 (Vulkan, Metal, DirectX 12; no OpenGL). The 3D view draws into its own texture, and egui shows it. `glam` for math, `zip` for 3MF, `rfd` for file dialogs.

## Change these pages

Edit the files in `docs/wiki/` and run `scripts/publish-wiki.sh`. Do not edit the pages on the wiki website, because the script replaces them.
