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
| `src/main.rs` | Entry point: Windows console setup, CLI check, and window start |
| `src/cli/` | Command-line interface: argument routing (`mod.rs`), batch arguments (`batch.rs`), `export` and `slice` (`commands.rs`), `project` (`project.rs`), `parts-list` and `checks` (`marks.rs`), plugin commands (`plugins.rs`, `plugin_store.rs`, `plugin_preview.rs`), and `gpu-test` (`gpu.rs`) |
| `src/mcp/` | MCP stdio server (`mod.rs`), window IPC (`instance.rs`), JSON Schema helpers and core tools (`schema.rs`), model and object tools (`model_tools.rs`), plugin tools (`plugins.rs`), and mesh step tool definitions (`steps.rs`) |
| `src/services/` | Non-UI app services: settings (`settings.rs`), example projects (`examples.rs`), update check (`update.rs`), file export writers (`export.rs`), and plugin setup (`plugin_setup.rs`) |
| `src/ui/` | Shared egui palette and widgets: dark and light themes (`theme.rs`), cards and panels (`containers.rs`), buttons and controls (`controls.rs`), vector icons (`icons.rs`), and tab navigation (`nav.rs`) |
| `src/app/mod.rs` | egui application root (`App`), state types, and main frame layout |
| `src/app/shell/` | Window chrome and navigation: menus (`menus.rs`), left and right tab strips (`left_tabs.rs`, `tabs.rs`, `fold.rs`), status and build bars (`status_bar.rs`, `build_bar.rs`), notices (`notices.rs`), shortcuts (`shortcuts.rs`), undo (`undo.rs`), file drop and open (`drop_file.rs`, `open_file.rs`), wiki links (`docs.rs`), short path rows (`short_text.rs`), and welcome tour (`tour/`, `tour_steps.rs`) |
| `src/app/jobs/` | Background worker orchestration, OpenSCAD build jobs (`build.rs`, `marks_job.rs`), export jobs (`export.rs`), thumbnails (`thumb.rs`), and per-project window state (`state.rs`) |
| `src/app/viewport/` | 3D viewport (`viewport.rs`), camera and clear-area fit (`camera.rs`), view cube (`view_cube.rs`), part colors and explode (`view3d/`), part selection (`select/`), section cut (`section/`), measure tool (`measure.rs`), and multi-object scene view (`scene_view/`) |
| `src/app/project/` | Project workspace UI: start page (`start/`), open and save (`file/`, `menu.rs`, `close_ask.rs`), values and autosave (`values.rs`), project cards and objects list (`panel.rs`, `objects_card.rs`, `actions.rs`), scenes (`scenes.rs`), and inline rename (`rename.rs`) |
| `src/app/model/` | Model inspection and parameters: Parameters tab (`params_tab.rs`, `sets_bar.rs`), Model tab cards (`part_card.rs`, `object_fields.rs`, `part_kinds.rs`), CgeoCAD library marks (`marks/`), and mesh steps (`steps.rs`) |
| `src/app/optimize/` | Optimize tab: cards and plate view (`mod.rs`, `cards.rs`, `plate_view.rs`), background pipeline and export (`jobs.rs`), fix info windows (`fix_info.rs`), and MCP state (`mcp.rs`) |
| `src/app/render_photo/` | Render tab (`render_tab.rs`) and photo render job, frame, and PNG save (`photo.rs`) |
| `src/app/plugins/` | Plugin integration in the window: host lifecycle (`host.rs`), tabs and widgets (`tabs.rs`, `widgets/`), include notices (`notices/`), menu (`menu.rs`), settings (`settings.rs`), and local installer (`market.rs`) |
| `src/app/settings/` | Settings view (`view.rs`, `pages.rs`), privacy consent and Install ID (`privacy.rs`), MCP connection guide (`mcp.rs`), plugin settings section (`plugins.rs`), and autosave with undo (`save.rs`) |
| `src/app/remote/` | MCP tools executed inside the window: view and export tools (`mod.rs`, `tools.rs`), object and scene tools (`objects.rs`), and mesh step tools (`steps.rs`) |
| `src/engine/model/` | Model geometry helpers: marks (`marks.rs`), part list builds (`part_param.rs`), 3D view assembly and shells (`assembly/`), and CSG module split (`csg_split/`) |
| `src/engine/render/` | 3D renderer bridge on `sys-gpu` (`mod.rs`) and `wgpu` window and thumbnail setup (`screen.rs`) |
| `src/engine/pathtrace/` | Path tracer for photo renders: scene and materials (`mod.rs`), BVH (`bvh.rs`), CPU renderer (`cpu.rs`), and GPU compute worker (`gpu.rs`) |
| `src/engine/slicer/` | Preview slicer (`mod.rs`) and toolpath builder (`paths.rs`) |
| `src/engine/printer.rs` | Printer presets and print area editor |
| `src/engine/optimize/` | Print preparation engine: pipeline and cache (`pipeline/`), plate layout (`plate/`), auto-orientation (`orient/`), plane split and connectors (`split/`), printability checks (`check/`), mesh fixes (`fixes/`: `teardrop/`, `holes.rs`, `bridges/`, `brim.rs`, `ears.rs`, `scad.rs`), and headless batch runner (`headless/`) |
| `sys-gpu/` | `cgeocad-sys-gpu`: the `wgpu` renderer (own texture, meshes and instances, lines as quads, section caps, overlay, shadow, picking) and the path tracer as a WGSL compute shader |
| `libs/geom/` | `cgeocad-geom`: indexed mesh, STL reader, checks, moves of a mesh, sections |
| `libs/params/` | `cgeocad-params`: Customizer parameter parser, part list, multicolor part list and colors, the data of a model (`parse_entry` of an entry of `models`: text, part names and colors, parameter sets, units, plugins, settings, and the writers of an entry), apply a parameter set |
| `libs/model-tree/` | `cgeocad-model-tree`: reads the marks of the CgeoCAD library in the CSG tree: facts, shapes, copies, the rest, units, findings. The doc blocks of a SCAD library |
| `libs/parts-list/` | `cgeocad-parts-list`: the rows of the parts list, join, groups, totals, CSV, Markdown and JSON |
| `libs/export/` | `cgeocad-export`: STL, 3MF, multicolor 3MF and STEP writers, the face colors of a multicolor model |
| `integrations/openscad/` | `cgeocad-openscad`: finds and runs `openscad`, reads the STL, exports the CSG tree, builds `.csg` pieces and the parts of a multicolor model. The CgeoCAD library on the library path of each run (`library.rs`), the shape cache (`shapes.rs`) |
| `app/session/` | `cgeocad-session`: the use cases without egui that the window, the CLI and the MCP server share, organized into `model/` (tree build, parts list, checks, units, library, mesh steps), `plugins/` (plugin reports and local install), and `project/` (objects, changes, scene builds, undo, save, working copy, plugins, joined results, GLB, and package) |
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
