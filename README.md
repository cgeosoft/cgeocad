# CgeoCAD

[![Build](https://github.com/cgeosoft/cgeocad/actions/workflows/build.yml/badge.svg)](https://github.com/cgeosoft/cgeocad/actions/workflows/build.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-orange.svg)](LICENSE)
![Platforms](https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-555.svg)

A fast desktop viewer for OpenSCAD models. Open a `.scad` file, change its Customizer parameters with sliders, and see the model update. Prepare the parts for your 3D printer, check the print layers, export STL, 3MF or STEP, and render a photo of the part.

![CgeoCAD](assets/preview.png)

OpenSCAD does the geometry. CgeoCAD runs the `openscad` CLI in the background (the build), reads the mesh and does the rest. CgeoCAD needs an OpenSCAD development snapshot with the Manifold backend.

The model file needs only the assembled model. The **Optimize** tab does the print preparation: it puts the parts on the bed, turns them, adds teardrop holes, hole size and bridge fixes, a bed chamfer, brims and mouse ears, and splits parts that are too large. Open **File > Examples > Desk dock** and follow the guide [Prepare a model for printing](https://github.com/cgeosoft/cgeocad/wiki/Prepare-a-model-for-printing).

**The full documentation is in the [wiki](https://github.com/cgeosoft/cgeocad/wiki).**

## Features

| Feature | Wiki page |
|---|---|
| Sliders, lists and switches for the Customizer parameters | [Change the parameters](https://github.com/cgeosoft/cgeocad/wiki/Parameters) |
| Projects: many models, mesh files and boxes at their places, with scenes, in one `.cgeocad` file | [Projects](https://github.com/cgeosoft/cgeocad/wiki/Projects) |
| Named sets of values, with the title and the part names of the model, in the project file | [Parameter sets](https://github.com/cgeosoft/cgeocad/wiki/Parameter-sets) |
| Part colors, select, focus, explode, section cut, and `%` reference parts that are not printed | [Parts](https://github.com/cgeosoft/cgeocad/wiki/Parts) |
| A print plate for your printer: same parts with copies, custom orientation, print fixes, a print check and a split with flat, pin or dovetail joints | [Optimize](https://github.com/cgeosoft/cgeocad/wiki/Optimize) |
| Print layers of the plate with a time, length and weight estimate | [Optimize](https://github.com/cgeosoft/cgeocad/wiki/Optimize#layers) |
| STL and 3MF of the print plate, STEP of the model, with a mesh check | [Export](https://github.com/cgeosoft/cgeocad/wiki/Export) |
| Multicolor 3MF for PrusaSlicer 2.9 and OrcaSlicer | [Multicolor prints](https://github.com/cgeosoft/cgeocad/wiki/Multicolor-prints) |
| Path traced studio photo of the part | [Render](https://github.com/cgeosoft/cgeocad/wiki/Render) |
| Plugins for furniture: slotted angle racks with a beam cut plan, cabinets and drawers, sheet cut plans and panel drawings, prices | [Plugins](https://github.com/cgeosoft/cgeocad/wiki/Plugins), [Prices](https://github.com/cgeosoft/cgeocad/wiki/Prices) |
| Sculpt steps after the build: domes, mushroom caps, twists, bends, smooth and rough surfaces. The steps run again after each change of the parameters | [Sculpt](https://github.com/cgeosoft/cgeocad/wiki/Sculpt) |
| MCP server for Claude Desktop and other AI clients | [AI assistant](https://github.com/cgeosoft/cgeocad/wiki/AI-assistant), [MCP reference](https://github.com/cgeosoft/cgeocad/wiki/MCP-reference) |
| Batch export, slice and photo without the window, with the print options | [Command line](https://github.com/cgeosoft/cgeocad/wiki/Command-line) |

Linux, Windows and macOS. Dark and light themes.

## Install

1. Install an OpenSCAD development snapshot (nightly build): <https://openscad.org/downloads.html#snapshots>. CgeoCAD needs its Manifold backend. The release 2021.01 does not work. At the start, CgeoCAD shows the install steps when it finds no snapshot.
2. Download CgeoCAD for your system from the [releases page](https://github.com/cgeosoft/cgeocad/releases).

The steps for each system are on the [Install](https://github.com/cgeosoft/cgeocad/wiki/Install) page.

## Use

```bash
cgeocad model.scad
cgeocad room.cgeocad
```

You can also press Ctrl+O, drop a file on the window, or open an example project with **File > Examples**. At the first start, a welcome tour shows the main features. See [First steps](https://github.com/cgeosoft/cgeocad/wiki/First-steps).

## Privacy

Usage analytics and error reports are optional. Each stays off until you accept it. CgeoCAD does not send model contents, file names, parameter values or OpenSCAD output. The update check asks GitHub for the list of releases, and you can turn it off. See [Privacy](https://github.com/cgeosoft/cgeocad/wiki/Privacy) and the [Privacy Notice](https://cad.cgeosoft.com/privacy/).

## Build

Requirements: Rust (stable, 1.97 or later), an OpenSCAD development snapshot and a graphics driver with Vulkan (Linux, Windows), Metal (macOS) or DirectX 12 (Windows).

```bash
cargo run --release -- examples/desk/demo-box.scad
```

For the system packages, the scripts, CI and the source layout, see [Build from source](https://github.com/cgeosoft/cgeocad/wiki/Build-from-source).

## Tests

The code is open source under the MIT License. The test suite is private, so a clone has no tests. Each release says how many tests passed. The owner tests pull requests. `scripts/smoke.sh` is a public smoke test of a built binary.

## Roadmap

What comes next is in [ROADMAP.md](ROADMAP.md).

## Documentation source

The wiki pages are the files in [`docs/wiki/`](docs/wiki). Edit them there. `scripts/publish-wiki.sh` copies them to the GitHub wiki.

## License

MIT. See [LICENSE](LICENSE).
