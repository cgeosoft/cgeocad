---
trimmedAt: 2026-11-05
---

# CLAUDE.md

## Project

CgeoCAD (cgeosoft) is a Rust desktop app for OpenSCAD models. It edits Customizer parameters, exports STL, 3MF and STEP, and shows slice and photo previews. The `openscad` CLI makes the geometry. The UI is egui with an own `wgpu` renderer (`sys-gpu/`).

## Modules

- `src/`: the app. See the "Source layout" table in `docs/wiki/Build-from-source.md`.
- `libs/`, `integrations/`, `app/session/`, `sys-gpu/`, `plugins/`: workspace crates. See "Layers" below.
- `suite/`: the private test suite, a git submodule with its own Cargo workspace. A public clone has an empty folder. Fetch it with `git submodule update --init --checkout suite`. Its `CLAUDE.md` has its rules.
- `examples/`: example projects. Each folder is a project: `<folder>/<folder>.cgeocad` and its models. Each model is in the File menu. Its title, part names and parameter sets are its entry in `models` of the project file. The `.scad` files hold only OpenSCAD code. An example does not include a plugin in its entry: the user clicks Include.
- `scripts/`: build, package, smoke test, release gate and asset scripts. Packages go to `dist/`.
- `packaging/`: desktop entry, icon and MIME type for the `.deb`.
- `assets/preview.png`: the only README image.
- `assets/tour/`: the tour screenshots. The binary embeds them.
- `assets/fixes/`: the pictures of the print fix info windows. The binary embeds them. `scripts/showcase-shots.sh` makes them.
- `assets/examples/`: thumbnails of the examples. The binary embeds them. Run `scripts/example-thumbs.sh` when an example changes.
- `extras/website/images/`: full-size screenshots and renders for the website.
- `.github/workflows/build.yml`: builds Linux, Windows and macOS on a `v*` tag or a manual start. A tag also makes the release.
- `extras/website/`: static site for cad.cgeosoft.com.
- `extras/website/public/schema/model-1.json`: the published JSON Schema of the model definition (`libs/params/src/definition.rs`).

## Docs and skills

- `README.md`: short overview with links to the wiki.
- `docs/wiki/`: source of the GitHub wiki. Features, CLI, MCP tools, build, CI and tests. The user pages are for non-technical readers. `scripts/check-wiki.sh` checks the links. `scripts/publish-wiki.sh` pushes the pages to the wiki.
- `extras/website/README.md`: website and deploy.
- `gui-test` skill: screenshots, click tests and MCP tests on a private display.

## Commands

```bash
scripts/suite.sh                  # all tests (needs the private suite), -p CRATE for one crate
target/debug/cgeocad params|export|slice|photo model.scad   # without the GUI
scripts/smoke.sh                  # public smoke test of a built binary, also `cgeocad gpu-test`
scripts/release-check.sh          # the local gate of a release: all checks, then the annotated tag
cargo clippy --workspace --all-targets -- -D warnings
cargo check --target x86_64-pc-windows-msvc
cargo check --target aarch64-apple-darwin --no-default-features   # without the wasm loader: wasmtime needs the macOS SDK
```

## Rules

1. Run `scripts/suite.sh` after changes. Without the suite, `cargo test --workspace` runs no tests.
2. Keep clippy clean. Make a release tag only with `scripts/release-check.sh`: the GitHub workflow stops without its result lines.
3. Linux (Debian) comes first. Check Windows and macOS with the `cargo check` commands.
4. Do not send mouse or key input to the user's desktop. Use the `gui-test` skill.
5. When a major feature or its UI changes, update the steps in `src/app/shell/tour/` and `src/app/shell/tour_steps.rs`, and the pages in `docs/wiki/`. For a change of the window layout, change `docs/wiki/Window-layout.md` first.
6. Then run `scripts/tour-shots.sh`. Build again after it.
7. Keep `Depends` in `scripts/package-deb.sh` in sync with new runtime libraries.
8. The repo is public (MIT). Do not commit secrets, personal paths or host names.
9. Git LFS stores JPG, PNG, MP4, STL and 3MF files. Keep them small.
10. `/assets/preview.png`, `assets/tour/`, `assets/fixes/`, `assets/examples/`, the STL files of `examples/`, `extras/website/images/` and website PNG files are plain git.
11. Warn before you delete files. Push only when the owner asks.
12. `origin` is the private main repo. `github` is the public mirror. The branch is `main`.
13. A release bumps the minor version by default. Bump the patch only when the owner says so.
14. When `integrations/http/src/telemetry.rs` sends new data, follow `docs/telemetry-consent.md`. Raise `NOTICE_VERSION` and update the consent text in `src/app/shell/notices.rs`, `README.md`, `docs/wiki/Privacy.md` and the website Privacy Notice.
15. Write all repo text in ASD-STE100. Do not use em-dashes, emojis or hype. State only verified facts.
16. A change of the model definition format that old files cannot read needs a new `VERSION` in `libs/params/src/definition.rs` and a new schema file. Keep the reader and `schema/model-1.json` in sync: a test compares their keys. Update `docs/wiki/Model-definition.md`.
17. Tests go only into the private suite. Do not put a test into a code file. A code file that has tests has only the hook `#[cfg(all(test, feature = "suite"))] #[path = "..."] mod tests;` to its file in `suite/inline/`. Helpers that only tests use go into the suite too.
18. Nothing of the suite goes into this repository, its docs or its commit messages: no test names, no test data, no notes of the suite.
19. One change of code and tests has two commits: first in `suite/` (push it), then here with the new submodule pointer. Never commit a pointer to a suite commit that is not pushed.
20. Parallel agents: one suite branch for each code branch, with the same name. The agent that merges merges the suite branches first and then sets the pointer one time.

## Layers

From left to right: the app (`src/`, `app/session/`), `integrations/` and `sys-gpu/`, `libs/`. A crate does not depend on a layer to its left. Plugin code in `plugins/` depends only on `libs/plugin-api` and on the other crates of `libs/`. Only the plugin host (`integrations/plugin-host`) can depend on the crates of `plugins/`.

1. `libs/` do no I/O: no files, no process, no clock, no network. They get these as parameters. Readers take bytes or text, writers give bytes or text.
2. `app/session` has no egui. Each user operation is one function there. GUI, CLI and MCP call it.
3. `forbid(unsafe_code)` in all crates. Exceptions, with `deny(unsafe_code)` and an `allow` at the place: the Windows console code of `src/main.rs` and the boundary of the plugin loader (`integrations/plugin-wasm`, `libs/plugin-sdk` and the `wasm` wrappers in `plugins/<id>/wasm`).
4. File limit for new files: 400 lines for interfaces and session, 800 lines for geometry.
5. Each SCAD module of a library has a doc block: what it does, its values, one example.
6. A new dependency needs a permissive licence (MIT, Apache-2.0, BSD, ISC, Zlib) and the go-ahead of the owner. Write small functions yourself when a specification or test vectors exist.
