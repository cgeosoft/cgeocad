# Plugin development

*Advanced topic. This page is for plugin authors and developers.*

**State:** the app has the `wasm` loader (`integrations/plugin-wasm`) and installs packages from a local folder (`integrations/plugin-store`, `cgeocad plugin install`). The install window of the store and a download from the internet come later.

A CgeoCAD plugin is a Rust crate that implements the `Plugin` trait of `cgeocad-plugin-api`. The same source compiles two ways:

- As a Rust crate. CgeoCAD links it into the app (the `builtin` loader). Use this for fast debug and normal tests.
- As a WebAssembly module. CgeoCAD runs it in a sandbox (the `wasm` loader). The store gives plugins in this form.

A plugin can also bring a SCAD library, data files and templates. A plugin with only a SCAD library needs no code (`runtime = "none"`).

## Files of a plugin

```
plugins/<id>/
  plugin.toml          the manifest
  Cargo.toml           the plugin crate (pure, no WASM code)
  src/                 the Plugin implementation
  scad/cgeocad/<id>.scad the SCAD library: use <cgeocad/<id>.scad>
  data/                data files of the manifest
  templates/           .scad files for the start page
  examples/            example models
  wasm/                a small cdylib crate for the module
```

The crate of the plugin depends only on `cgeocad-plugin-api` and on other crates of `libs/`. It does no I/O. All access to the outside goes through the `Host` that each call gets: log, progress, store, shape meshes, OpenSCAD builds and fetch.

## Tabs of a plugin

[Window layout](Window-layout#where-a-plugin-puts-its-things) tells the place of each thing of a plugin in the window.

Each `[[tabs]]` table of `plugin.toml` adds a tab to the tab strip at the right edge of the window. The tab shows an icon and its title. Keep the title short: one word of about 10 letters fits below the icon. A small window shows only the icon, and the tooltip shows the title.

```toml
[[tabs]]
id = "beams"      # the panel id that the plugin gets
title = "Beams"   # the name in the tooltip
icon = "angle"    # angle, sheet, tag or sculpt
```

Without `icon`, or with a name that CgeoCAD does not know, the tab shows the first letter of its title.

Rules for the values of a tab:

- Use the same label for a setting in the tab and in `describe`. Keep the label in one constant. A setting of the type `a,b,c` gives the text of each option in `option_texts`, as pairs of value and text: use the texts of the `Choice` widget of the tab.
- The window adds a line to a card that has settings: it tells which values come from **Settings > Plugins**. For this, the id of the widget is the key of the setting.
- A `Number` without a `style` gets a slider only when its range has 300 steps or less. With more steps it is a field that the user types into. Set `style` to select one of the two.
- A `Button` that has nothing to do gets a text in `off`, for example `No item has a proposal to accept.`. The window then shows the button without the accent color, the user cannot click it, and the pointer shows the text. Do not remove the button: the rows below must not move.

A panel writes a number with its unit with the functions of `cgeocad_plugin_api::quantity`, so that a size, a length, an area and a count have the same form as in the window. [Window layout](Window-layout#rules-for-the-content-of-a-panel) has the table of the forms.

The window labels the parameter groups whose values go into the modules of the plugin (the names that start with `prefix` of `[scad]`). It reads the `.scad` file and follows each value through assignments, functions, `for`, `let` and `if` conditions and the modules of the file.

## The WASM wrapper crate

The folder `plugins/<id>/wasm/` has a crate of type `cdylib` with one line of code:

```rust
cgeocad_plugin_sdk::export_plugin!(cgeocad_plugin_slotted_angle::SlottedAngle);
```

The type must implement `Plugin` and `Default`. On other targets than `wasm32` the macro makes nothing, so `cargo test --workspace` builds the crate on the host.

## Build the modules and the packages

```bash
rustup target add wasm32-unknown-unknown    # one time
scripts/build-plugins.sh                    # all plugins
scripts/build-plugins.sh slotted-angle      # one plugin
```

The script builds each wrapper crate for `wasm32-unknown-unknown` with the profile `plugin` (release, `opt-level = 3`, full LTO, strip) and `simd128` in `target/plugins/`. Then it writes the store package `dist/plugins/<id>-<version>.cgeocad-plugin`.

The package is a zip file:

| Path | Content |
|---|---|
| `plugin.toml` | The manifest, with `runtime = "wasm"` (or `"none"`) |
| `plugin.wasm` | The module |
| `scad/` | The SCAD library |
| `data/`, `templates/`, `examples/`, `docs/` | The other files |
| `README.md`, `LICENSE` | Text for the user |

Other paths are refused. The same files give the same bytes, so a package has a stable SHA-256.

## The index and the signatures

```bash
scripts/make-plugin-index.sh                         # unsigned
CGEOCAD_PLUGIN_KEY=path/to/key scripts/make-plugin-index.sh
```

The script writes `dist/plugins/index-1.json`. Each version has the contract version, the URL, the SHA-256, the size, the licence and the minisign signature. The JSON Schema is `https://cad.cgeosoft.com/schema/plugin-index-1.json`. With `CGEOCAD_PLUGIN_KEY`, the script signs each package with `minisign -S` first. The signing key is not in the repository.

CgeoCAD installs a package only when the SHA-256 and the signature agree with the index and the store key. A changed byte stops the install.

## Rules for a SCAD library from the store

A library uses only its own folder and the core library:

- `include` and `use` of `cgeocad/core.scad`, `cgeocad/core/...`, `cgeocad/<id>.scad`, `cgeocad/<id>/...` or a file of the package relative to the file.
- `import` and `surface` of a file of the package relative to the file, with a plain text path.
- No absolute paths, no `..`, no files of other plugins.

Templates and examples are models of the user. They can use other plugins, but also without absolute paths and `..`.

## Develop with `cgeocad plugin dev`

```bash
cgeocad plugin dev plugins/slotted-angle                          # the files and the SCAD warnings
cgeocad plugin dev plugins/slotted-angle rack.scad --wasm FILE    # and the analysis of a model
```

`cgeocad plugin dev FOLDER` reads a plugin folder with the layout of a package. The first call counts the files. Each later call tells the files that changed since the call before, and the findings of the SCAD check as warnings. A dev plugin has no signature check, because you chose the folder.

With a model file, the command runs the analysis of the plugin on the model one time and writes the rows and findings as JSON. The code is the module of `--wasm FILE` (for example the output of `scripts/build-plugins.sh`) or `FOLDER/plugin.wasm`. Without a module, the builtin code of the plugin id runs with the SCAD library and data of the folder. The model does not need to include the plugin: the command includes it for this run only and writes nothing to the project.

A reload in the window after each change comes later.

## The guest ABI

The module is a plain core module, not a WebAssembly component. Version 1 of the ABI:

| Export | Type | What it does |
|---|---|---|
| `memory` | memory | The linear memory |
| `cgeocad_abi` | `() -> i32` | Gives 1 |
| `cgeocad_alloc` | `(len) -> ptr` | Gives a buffer. 0: no memory |
| `cgeocad_free` | `(ptr, len)` | Releases a buffer |
| `cgeocad_call` | `(op, ptr, len) -> i64` | Runs one function of the contract |

The ops are 1 `describe`, 2 `analyze`, 3 `panel`, 4 `event`, 5 `act`, 6 `document` and 7 `reshape`. The input is JSON: `{}`, `{ "facts", "settings" }`, `{ "id", "state" }`, `{ "id", "event", "state" }`, `{ "id", "input" }` or `{ "mesh", "input" }`. The result of `cgeocad_call` is the pointer (high 32 bits) and the length (low 32 bits) of the reply. The reply starts with a tag byte: 0 and the JSON value, or 1 and the JSON of a failure `{ "code", "text" }`.

The imports of the module `cgeocad` are the host functions of the contract: `log`, `progress`, `store_get`, `store_set`, `shape_mesh`, `build_scad` and `fetch`. The JSON shapes are those of the serde types of `cgeocad-plugin-api`. Thus the WIT file `libs/plugin-api/wit/cgeocad-plugin.wit` stays the description of the contract.

The SDK makes all of this. A plugin author writes only the `Plugin` implementation.

## Mesh steps

A plugin with `reshape = true` in `plugin.toml` changes the mesh of an object after the build. The plugin **Sculpt** is one. The steps of the plugin are in `steps` of the object in the project file (see [Project file](Project-file#steps)). The host calls the function `reshape` of the contract (op 7) after each build of the object:

| Key of the input | Value |
|---|---|
| `steps` | The steps of the plugin in their order. Each step has its keys and `index`, its place in all steps of the object |
| `facts` | The facts of the object. `shape_mesh` gives the mesh of a fact in the frame of its mark |
| `values` | The values of the parameters of the object |
| `settings` | The settings of the plugin |

The answer is `{ "mesh", "findings", "report" }`: the new mesh, the findings for the **Checks** tab, and a JSON value that the panels of the plugin get as the state key `report`. The panels also get `steps` (the steps of the plugin on the selected object) and `parts` (the part names of its facts). A panel answer with `set_steps` (the new list of the steps of the plugin) changes the steps of the object as one undo step, and the object builds again.

Rules for `reshape`:

- It must be pure: the same mesh and input give the same mesh. The host runs it again after each build.
- Keep the mesh closed: move points and split edges, but do not cut it. The export uses the mesh as it is.
- Give the same bytes in the `builtin` and the `wasm` form. The functions `sin`, `cos`, `exp` and `ln` of the standard library can differ in the last bit between systems. The plugin Sculpt has its own (`plugins/sculpt/src/math.rs`).
- A plugin without `reshape = true` never gets op 7. A module of an older SDK answers op 7 with a failure of the code `abi`.

## The sandbox

| Limit | Value |
|---|---|
| Files, clock, network, processes | None. No WASI imports |
| Memory of one instance | 256 MB (the host can change it) |
| Time of one call | 10 s (the host can change it) |
| Cancel | `progress` gives `false`. The plugin has 200 ms to return |
| `fetch` | Only `https` URLs of the hosts in `[permissions] net` |
| `build_scad` | Only with `[permissions] engine = true` |

A trap, a timeout or too much memory stops only that instance of the plugin. The call gives a failure with the code `trap`, `timeout`, `memory` or `cancelled`, and the host can make a new instance. The geometry comes from OpenSCAD. Only a plugin with `reshape = true` changes it after the build, and only for objects with its steps (see [Mesh steps](#mesh-steps)). When that plugin stops, the object shows the mesh of OpenSCAD and a finding.

`analyze` must be pure: the same facts and settings give the same result. The host can run more instances of one module at the same time, for example for the layers of the slicer. Each instance starts with `Default::default()`.

## Tests

The test suite of CgeoCAD is private. It builds the modules of the plugins of this repository and compares them with the builtin plugins: the JSON of all functions must be equal. Test your own plugin as a normal Rust crate, with `cargo test` on the host. `cgeocad plugin dev FOLDER FILE.scad --wasm FILE` runs the analysis of your module on a model.
