//! Welcome tour: a modal wizard that shows the main features, one step at a
//! time. It opens by itself at the first start. Help > Welcome tour opens it
//! again. The screenshots are in `assets/tour/` (see `scripts/tour-shots.sh`).

use super::{App, card_header};
use crate::ui;
use eframe::egui::{self, RichText, Vec2};
use serde_json::json;
use std::path::{Path, PathBuf};
use zune_core::bytestream::ZCursor;
use zune_jpeg::JpegDecoder;

const TEXT_WIDTH: f32 = 300.0;
const MARGIN: f32 = 18.0;

struct Step {
    title: &'static str,
    intro: &'static str,
    points: &'static [&'static str],
    image: &'static [u8],
}

macro_rules! shot {
    ($name:literal) => {
        include_bytes!(concat!("../../assets/tour/", $name, ".jpg"))
    };
}

/// The step that also shows how to connect an MCP client.
const CONNECT: usize = 12;

const STEPS: [Step; 14] = [
    Step {
        title: "Welcome to CgeoCAD",
        intro: "View and change OpenSCAD models. OpenSCAD does the geometry in the background.",
        points: &[
            "The start page makes a new project or a new model, opens a project or a .scad file, or opens an example project.",
            "Press Ctrl+Shift+N for a new project, Ctrl+N for a new model and Ctrl+O to open a file. You can also drop a .scad file on the window.",
            "The start page and the File menu list your recent projects.",
            "When the file changes on disk, the model reloads and keeps your values.",
            "Left drag orbits. Right drag pans. The wheel zooms. The view cube at the top right turns with the view: click a face or a corner to look at it. Reset gives the start view.",
            "The tab strips at the left and the right edge open the tabs. A small window shows only their icons: point to an icon to see its name. The button in the header of a panel closes or opens all its cards.",
        ],
        image: shot!("1-welcome"),
    },
    Step {
        title: "Projects and objects",
        intro: "A project file (.cgeocad) keeps your models, their sets and their values. The Project tab at the left edge shows the project.",
        points: &[
            "The Objects list shows the OpenSCAD models, the STL and 3MF meshes and the boxes of the project. Click an object to select it. The 3D view shows it, with its parameters and its parts.",
            "Show all shows all objects of the scene at their places. Then a click in the 3D view also selects an object, and the camera stays where it is.",
            "A project with two or more scenes has a Scene list in the project card. A scene shows some of the objects and can give them other values.",
            "Add object adds a file, a box, a new model or a model from a template of a plugin. A new object goes at the right of the other objects. The Object card of the Model tab at the right has its name, its place, its turn and its material.",
            "A .scad file that you open alone shows its parameters first. It is in an unsaved project: File > Save project writes it as a .cgeocad file.",
            "Your changes stay in a working copy until you save. The menu bar tells the state next to the project name: Saved, or Changes not in the file. File > Discard changes… goes back to the file. It asks first.",
            "File > Examples opens an example project with the model that you select.",
        ],
        image: shot!("14-project"),
    },
    Step {
        title: "Change the parameters",
        intro: "The Parameters tab at the left shows the Customizer parameters of the model.",
        points: &[
            "In a project with two or more objects, the Object list at the top selects the object.",
            "Sliders, dropdowns, switches, text and vectors are in collapsible groups.",
            "A parameter with a description comment shows the description as its label.",
            "The model builds again when you change a value. Auto build, Build and Export 3MF are at the bottom of this tab.",
            "Offers of plugins that the model can use show at the top.",
            "A dot marks a changed value. The arrow sets it back.",
            "A label after a group title names the plugin that uses the values of the group.",
        ],
        image: shot!("2-customizer"),
    },
    Step {
        title: "Save parameter sets",
        intro: "Keep named sets of values for one model.",
        points: &[
            "Select a set to load it. Model defaults resets all values.",
            "The disk button saves to the selected set. The gear menu at the end makes a new set.",
            "The project keeps the set and the values of each object.",
            "The sets are in the project file, with the title and the part names of the model.",
        ],
        image: shot!("3-sets"),
    },
    Step {
        title: "Check and export",
        intro: "The bar at the bottom of the Parameters tab shows the mesh data and has Export 3MF. The Optimize tab has the same button.",
        points: &[
            "Check the size, volume, triangles and open edges.",
            "Back faces show in purple. Press W for the wireframe.",
            "Export 3MF writes the print plate. The arrow opens a menu: STL of the plate, STL of the model as built and STEP of the model as built. Each name tells what the file has.",
            "A model with a multicolor part list shows each part in its color and exports a multicolor 3MF.",
            "The Model menu has the export commands in all tabs.",
        ],
        image: shot!("4-export"),
    },
    Step {
        title: "See the parts",
        intro: "CgeoCAD finds the parts of the model. The Parts tab at the left colors them and moves them apart. The Model tab at the right shows the selected part.",
        points: &[
            "Part colors gives each part a different color. Colors… sets your own colors.",
            "Explode moves the parts apart. Press E.",
            "Section, at the top right of the 3D view, cuts the view on the X, Y and Z axes. The cut stays in all tabs.",
            "Click a part to select it. The Part card of the Model tab shows its size, Printable, Opacity, its color and Focus.",
        ],
        image: shot!("5-parts"),
    },
    Step {
        title: "Parts list and units",
        intro: "A model can name its parts with the CgeoCAD library. The Parts tab and the Checks tab at the left then show its parts list and its checks.",
        points: &[
            "The Parts list has the groups Buy, Cut, Print and Own. Click a row to select its parts in the 3D view.",
            "The Checks tab shows the warnings and notes of the model. A red dot on its icon tells that the model has warnings. Click a check to see its parts.",
            "Click a part of a unit to open the Unit card in the Model tab. A change goes to the data of the model, not to the code.",
            "Only the Print parts go to the plate of the Optimize tab. Open File > Examples > Wall shelf to try it.",
        ],
        image: shot!("11-marks"),
    },
    Step {
        title: "Plugins: the Beams tab",
        intro: "A plugin adds furniture modules, tabs and windows. The start page has templates, for example New: Storage rack.",
        points: &[
            "A model that uses a plugin shows a notice above the tabs at the left, and in the 3D view when it does not build. Include writes the plugin to the data of the model. A project asks one time for the plugins of all its models. Opening a file never includes a plugin.",
            "The plugin tabs are below the tabs of CgeoCAD in the strip at the right edge. They stay when you select another object of the project. The Beams tab of the slotted angle plugin shows the raw beams to buy, the waste and the pieces.",
            "Click a piece row to select its angles in the 3D view. Cutting plan opens a window with the cuts. Save PDF prints it at 1:1.",
            "Click an angle of a bay to change its levels in the Unit card. The model builds again.",
            "The Plugins menu has a menu for each plugin of the model, with its tabs, windows and documents.",
        ],
        image: shot!("12-beams"),
    },
    Step {
        title: "Prices",
        intro: "The Prices tab of the price list plugin gives the prices of the parts to buy and the totals.",
        points: &[
            "Each item has a state: set, proposed, old or missing. A missing price does not count as 0.",
            "A long text in a table ends with \"…\": point to the row to read it. Show full table opens all columns in a window.",
            "An AI agent can find prices with MCP and propose them. You accept them here. A typed or locked price stays.",
            "The prices are in prices.yml files on your computer. CgeoCAD sends no prices or parts lists to a shop.",
        ],
        image: shot!("13-prices"),
    },
    Step {
        title: "Optimize for the printer",
        intro: "The Optimize tab puts the parts on the bed of your printer. Press O to open it.",
        points: &[
            "All parts go on one plate. Same parts show as one row with a count. Your slicer arranges the parts on its plates.",
            "CgeoCAD puts each part on its best face. You can also click the face that goes on the bed.",
            "Turn on print fixes: teardrop holes, hole size, bridges, bed chamfer, brims and mouse ears. The info button of a fix tells what it does and why.",
            "A part that is too large has a split button. Change the split later and click Apply. The Check card lists the problems.",
            "Layers, in the Layers card, shows the slice of the plate. Export 3MF at the bottom writes the plate.",
        ],
        image: shot!("6-slice"),
    },
    Step {
        title: "Render a photo",
        intro: "The Render tab path-traces the current view on the GPU, or on all CPU cores. Press R to open it.",
        points: &[
            "Click Render at the bottom. The image gets cleaner with each sample.",
            "Material sets one color for the model or a color for each part, and the finish.",
            "Save PNG writes the image at its full size. A change of the view stops the render.",
        ],
        image: shot!("7-photo"),
    },
    Step {
        title: "Let an agent change the model",
        intro: "An AI agent can work with the open window through MCP. You see each change live.",
        points: &[
            "The agent reads the model, its parameters and its source.",
            "It changes values, builds the model, and gets the result as an image.",
            "It slices, exports, and saves photos and parameter sets.",
            "It lists, adds, places and changes the objects of a project, and shows a scene.",
            "A message in the view names each change.",
            "It cannot delete a file or a parameter set.",
        ],
        image: shot!("8-agent"),
    },
    Step {
        title: "Connect an agent",
        intro: "Add CgeoCAD to your MCP client. The tool calls go to the open window.",
        points: &[],
        image: shot!("9-connect"),
    },
    Step {
        title: "Settings and shortcuts",
        intro: "You are ready to start.",
        points: &[
            "The gear at the bottom of the left tab strip, or File > Settings, opens the settings in the full window: the theme, auto save of sets, the OpenSCAD binary, the default \
             print area and your privacy choices.",
            "CgeoCAD needs an OpenSCAD development snapshot with the Manifold backend.",
            "Edit > Undo (Ctrl+Z) takes the last change of the project back. Help > About and shortcuts lists all keys. The Console tab at the bottom of the tab strip shows the messages of OpenSCAD.",
            "The CLI exports, slices and makes photos without the window. Run cgeocad --help.",
            "Help > Welcome tour shows this tour again.",
        ],
        image: shot!("10-menu"),
    },
];

pub struct Tour {
    step: usize,
    image: Option<(usize, egui::TextureHandle)>,
    /// This program, for the MCP client config.
    binary: String,
    /// The text that was copied last, for the button label.
    copied: Option<String>,
}

impl Tour {
    pub fn new() -> Tour {
        Tour {
            step: 0,
            image: None,
            binary: binary_path(std::env::current_exe().ok()),
            copied: None,
        }
    }

    /// The tour at the step that shows how to connect an MCP client.
    pub fn connect() -> Tour {
        Tour {
            step: CONNECT,
            ..Tour::new()
        }
    }

    fn texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        if self.image.as_ref().is_none_or(|(s, _)| *s != self.step) {
            let (size, rgb) = decode(STEPS[self.step].image).ok()?;
            let options = egui::TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..egui::TextureOptions::LINEAR
            };
            let image = egui::ColorImage::from_rgb(size, &rgb);
            let tex = ctx.load_texture("tour", image, options);
            self.image = Some((self.step, tex));
        }
        self.image.as_ref().map(|(_, t)| t.clone())
    }
}

/// True at the first start for this user. A later start finds the marker file,
/// also when the user closed the app in the middle of the tour.
pub fn first_start() -> bool {
    crate::openscad::config_dir().is_some_and(|d| claim(&d.join("tour_seen")))
}

fn claim(marker: &Path) -> bool {
    if marker.exists() {
        return false;
    }
    if let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(marker, "");
    true
}

fn binary_path(exe: Option<PathBuf>) -> String {
    exe.map_or("cgeocad".into(), |p| p.display().to_string())
}

fn client_config(binary: &str) -> String {
    let config = json!({
        "mcpServers": { "cgeocad": { "command": binary, "args": ["mcp"] } }
    });
    serde_json::to_string_pretty(&config).unwrap_or_default()
}

fn claude_code_command(binary: &str) -> String {
    format!("claude mcp add cgeocad -- \"{binary}\" mcp")
}

fn decode(jpeg: &[u8]) -> Result<([usize; 2], Vec<u8>), String> {
    let mut decoder = JpegDecoder::new(ZCursor::new(jpeg));
    let rgb = decoder.decode().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions().ok_or("no JPEG header")?;
    Ok(([w, h], rgb))
}

impl App {
    pub(super) fn tour_window(&mut self, ctx: &egui::Context) {
        let running = self.server.is_some();
        let Some(tour) = &mut self.tour else {
            return;
        };
        let last = STEPS.len() - 1;
        let mut step = tour.step;
        let mut close = false;
        let focused = ctx.memory(|m| m.focused().is_some());
        ctx.input(|i| {
            close |= i.key_pressed(egui::Key::Escape);
            if i.key_pressed(egui::Key::ArrowLeft) {
                step = step.saturating_sub(1);
            }
            if i.key_pressed(egui::Key::ArrowRight) {
                step = (step + 1).min(last);
            }
            if i.key_pressed(egui::Key::Enter) && !focused {
                close |= step == last;
                step = (step + 1).min(last);
            }
        });
        let texture = tour.texture(ctx);

        let screen = ctx.content_rect().size();
        let width = (screen.x - 48.0).clamp(520.0, 940.0) - 2.0 * MARGIN;
        let image_width = width - TEXT_WIDTH - 20.0;
        let height = (image_width * 10.0 / 16.0).min((screen.y - 190.0).max(120.0));
        let frame = egui::Frame::NONE
            .fill(ui::c().panel)
            .corner_radius(14)
            .inner_margin(egui::Margin::same(MARGIN as i8))
            .stroke(egui::Stroke::new(1.0_f32, ui::c().line));
        let current = &STEPS[tour.step];
        egui::Modal::new(egui::Id::unique("tour"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.horizontal(|ui| {
                    ui.heading(current.title);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let x = RichText::new("×").size(20.0).color(ui::c().dim);
                        close |= ui
                            .add(egui::Button::new(x).frame(false))
                            .on_hover_text("Close (Esc)")
                            .clicked();
                        let count = format!("Step {} of {}", tour.step + 1, STEPS.len());
                        ui.label(ui::dim(count).size(12.5));
                    });
                });
                ui.add_space(12.0);
                ui.horizontal_top(|ui| {
                    let (rect, _) = ui
                        .allocate_exact_size(Vec2::new(image_width, height), egui::Sense::hover());
                    if let Some(tex) = &texture {
                        let fit = Vec2::new(16.0, 10.0) * (image_width / 16.0).min(height / 10.0);
                        let rect = egui::Rect::from_center_size(rect.center(), fit);
                        let image = egui::Image::new(tex)
                            .fit_to_exact_size(fit)
                            .corner_radius(8);
                        ui.put(rect, image);
                    }
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        ui.set_width(TEXT_WIDTH);
                        egui::ScrollArea::vertical()
                            .id_salt(tour.step)
                            .max_height(height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui::bar_room(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    ui.label(current.intro);
                                    ui.add_space(4.0);
                                    for point in current.points {
                                        bullet(ui, point);
                                    }
                                    if tour.step == CONNECT {
                                        connect(ui, running, &tour.binary, &mut tour.copied);
                                    }
                                });
                            });
                    });
                });
                ui.add_space(14.0);
                let row = Vec2::new(ui.available_width(), 34.0);
                let rtl = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, rtl, |ui| {
                    ui.spacing_mut().button_padding = Vec2::new(16.0, 7.0);
                    if tour.step == last {
                        close |= ui.add(ui::primary("Done")).clicked();
                    } else if ui.add(ui::primary("Next")).clicked() {
                        step = tour.step + 1;
                    }
                    if ui
                        .add_enabled(tour.step > 0, ui::secondary("Back"))
                        .clicked()
                    {
                        step = tour.step - 1;
                    }
                    if tour.step != last {
                        close |= ui.add(ui::secondary("Skip")).clicked();
                    }
                    let ltr = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(ltr, |ui| {
                        if let Some(n) = dots(ui, tour.step) {
                            step = n;
                        }
                    });
                });
            });
        if close {
            self.tour = None;
        } else if let Some(tour) = &mut self.tour {
            if step != tour.step {
                tour.copied = None;
            }
            tour.step = step;
        }
    }
}

fn bullet(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), egui::Sense::hover());
        let dot = egui::pos2(rect.left() + 3.0, rect.center().y);
        ui.painter().circle_filled(dot, 2.5, ui::ACCENT);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// Step indicator. Returns the step of the dot that the user clicked.
fn dots(ui: &mut egui::Ui, current: usize) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.x = 2.0;
    for (n, step) in STEPS.iter().enumerate() {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::click());
        let response = response.on_hover_text(step.title);
        let color = match (n == current, response.hovered()) {
            (true, _) => ui::ACCENT,
            (false, true) => ui::c().text,
            (false, false) => ui::c().line,
        };
        ui.painter().circle_filled(rect.center(), 4.0, color);
        if response.clicked() {
            picked = Some(n);
        }
    }
    picked
}

/// MCP state, and the texts to paste in a client.
fn connect(ui: &mut egui::Ui, running: bool, binary: &str, copied: &mut Option<String>) {
    let (color, state) = if running {
        (ui::GOOD, "Running")
    } else {
        (ui::c().dim, "Off")
    };
    card_header(ui, "MCP server", color, state);
    if !running {
        ui.label(ui::dim("Turn it on in File > Settings."));
    }
    ui.add_space(2.0);
    code_block(
        ui,
        "Claude Desktop and other clients",
        &client_config(binary),
        copied,
    );
    code_block(ui, "Claude Code", &claude_code_command(binary), copied);
}

fn code_block(ui: &mut egui::Ui, title: &str, code: &str, copied: &mut Option<String>) {
    ui.horizontal(|ui| {
        ui.label(ui::dim(title).size(12.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let done = copied.as_deref() == Some(code);
            let label = if done { "Copied" } else { "Copy" };
            if ui.add(ui::ghost(label, done)).clicked() {
                ui.ctx().copy_text(code.to_string());
                *copied = Some(code.to_string());
            }
        });
    });
    egui::Frame::NONE
        .fill(ui::c().card)
        .corner_radius(8)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = RichText::new(code).monospace().size(11.5);
            ui.add(egui::Label::new(text).wrap().selectable(true));
        });
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/tour.rs"]
mod tests;
