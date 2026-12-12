//! Welcome tour: a modal wizard with a small number of steps. At the first
//! step the user selects a way: print a part, or design furniture. Each way
//! has four steps, and the two ways end at the same last step. The tour
//! opens by itself at the first start. Help > Welcome tour opens it again.
//!
//! The screenshots are in `assets/tour/` (see `scripts/tour-shots.sh`). Each
//! step shows only the area of the window that it tells about, so that the
//! text in the picture is large enough to read.

use super::tour_steps::{CONNECT, MORE, Step, WELCOME, Way};
use super::{App, card_header};
use crate::ui;
use eframe::egui::{self, RichText, Vec2};
use serde_json::json;
use std::path::Path;
use zune_core::bytestream::ZCursor;
use zune_jpeg::JpegDecoder;

const TEXT_WIDTH: f32 = 300.0;
const MARGIN: f32 = 18.0;

pub struct Tour {
    way: Way,
    /// The page: 0 is the welcome page, then the steps of the way, then the
    /// last page.
    page: usize,
    /// True while the page that shows how to connect an MCP client shows.
    connect: bool,
    /// The texture of a screenshot, with the address of its bytes.
    image: Option<(usize, egui::TextureHandle)>,
    /// This program, for the MCP client config.
    binary: String,
    /// The text that was copied last, for the button label.
    copied: Option<String>,
}

impl Tour {
    pub fn new() -> Tour {
        Tour {
            way: Way::Print,
            page: 0,
            connect: false,
            image: None,
            binary: super::settings_mcp::mcp_binary(),
            copied: None,
        }
    }

    /// The tour at the page that shows how to connect an MCP client. Back
    /// goes to the last page of the tour.
    pub fn connect() -> Tour {
        let mut tour = Tour::new();
        tour.page = tour.way.pages() - 1;
        tour.connect = true;
        tour
    }

    fn last(&self) -> usize {
        self.way.pages() - 1
    }

    /// The step of the page that shows.
    fn step(&self) -> &'static Step {
        let steps = self.way.steps();
        match self.page {
            _ if self.connect => &CONNECT,
            0 => &WELCOME,
            n if n <= steps.len() => &steps[n - 1],
            _ => &MORE,
        }
    }

    /// The title of the page `n`, for the dots.
    fn title(&self, n: usize) -> &'static str {
        let steps = self.way.steps();
        match n {
            0 => WELCOME.title,
            n if n <= steps.len() => steps[n - 1].title,
            _ => MORE.title,
        }
    }

    /// Goes to the page `n` of the way. The connect page closes.
    fn go(&mut self, n: usize) {
        self.page = n.min(self.last());
        self.connect = false;
        self.copied = None;
    }

    /// Starts the steps of `way`.
    fn start(&mut self, way: Way) {
        self.way = way;
        self.go(1);
    }

    /// The page before this one. From the connect page it is the last page.
    fn back(&mut self) {
        if self.connect {
            self.go(self.last());
        } else {
            self.go(self.page.saturating_sub(1));
        }
    }

    fn texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
        let image = self.step().image;
        let key = image.as_ptr() as usize;
        if self.image.as_ref().is_none_or(|(k, _)| *k != key) {
            let (size, rgb) = decode(image).ok()?;
            let options = egui::TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..egui::TextureOptions::LINEAR
            };
            let image = egui::ColorImage::from_rgb(size, &rgb);
            let tex = ctx.load_texture("tour", image, options);
            self.image = Some((key, tex));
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
        let last = tour.last();
        let mut close = false;
        let focused = ctx.memory(|m| m.focused().is_some());
        let (mut back, mut next) = (false, false);
        ctx.input(|i| {
            close |= i.key_pressed(egui::Key::Escape);
            back |= i.key_pressed(egui::Key::ArrowLeft);
            next |= i.key_pressed(egui::Key::ArrowRight);
            if i.key_pressed(egui::Key::Enter) && !focused {
                close |= tour.page == last;
                next = true;
            }
        });
        // What a click in the window asks for.
        let mut page = None;
        let mut way = None;
        let mut connect = false;
        let mut open_mcp_settings = false;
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
        let current = tour.step();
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
                        if !tour.connect {
                            let count = format!("Step {} of {}", tour.page + 1, last + 1);
                            ui.label(ui::dim(count).size(12.5));
                        }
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
                            .uv(crop_uv(current.crop, tex.size()))
                            .fit_to_exact_size(fit)
                            .corner_radius(8);
                        ui.put(rect, image);
                    }
                    ui.add_space(20.0);
                    ui.vertical(|ui| {
                        ui.set_width(TEXT_WIDTH);
                        egui::ScrollArea::vertical()
                            .id_salt((tour.way.name(), tour.page, tour.connect))
                            .max_height(height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui::bar_room(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    ui.label(current.intro);
                                    ui.add_space(4.0);
                                    // The choice of the way is the main thing of the welcome
                                    // page: it comes before the points.
                                    if tour.page == 0 && !tour.connect {
                                        way = ways(ui);
                                        ui.add_space(4.0);
                                    }
                                    for point in current.points {
                                        bullet(ui, point);
                                    }
                                    if tour.connect {
                                        open_mcp_settings = connect_text(
                                            ui,
                                            running,
                                            &tour.binary,
                                            &mut tour.copied,
                                        );
                                    } else if tour.page == last {
                                        ui.add_space(4.0);
                                        let other = tour.way.other();
                                        let label = format!("Tour: {}", other.name());
                                        if ui.add(ui::secondary(&label)).clicked() {
                                            way = Some(other);
                                        }
                                        connect = ui.add(ui::secondary("Connect an agent")).clicked();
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
                    let end = tour.page == last || tour.connect;
                    // The welcome page has no Next: its two buttons start a way.
                    if end {
                        close |= ui.add(ui::primary("Done")).clicked();
                    } else if tour.page > 0 {
                        next |= ui.add(ui::primary("Next")).clicked();
                    }
                    let can_back = tour.page > 0 || tour.connect;
                    back |= ui.add_enabled(can_back, ui::secondary("Back")).clicked();
                    if !end {
                        close |= ui.add(ui::secondary("Skip")).clicked();
                    }
                    let ltr = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(ltr, |ui| {
                        page = dots(ui, tour);
                    });
                });
            });
        if close || open_mcp_settings {
            self.tour = None;
            if open_mcp_settings {
                self.open_settings();
                self.settings_page = super::SettingsPage::Mcp;
            }
            return;
        }
        let Some(tour) = &mut self.tour else { return };
        if let Some(way) = way {
            tour.start(way);
        } else if connect {
            tour.connect = true;
            tour.copied = None;
        } else if let Some(n) = page {
            tour.go(n);
        } else if back {
            tour.back();
        } else if next && !tour.connect {
            tour.go(tour.page + 1);
        }
    }
}

/// The part of a texture of `size` that shows the area `crop`, as UV
/// coordinates from 0 to 1.
fn crop_uv(crop: [u16; 4], size: [usize; 2]) -> egui::Rect {
    let [x, y, w, h] = crop.map(f32::from);
    let (tw, th) = (size[0] as f32, size[1] as f32);
    egui::Rect::from_min_max(
        egui::pos2(x / tw, y / th),
        egui::pos2((x + w) / tw, (y + h) / th),
    )
}

/// The question of the welcome page, with one button for each way. Gives
/// the way of a click.
fn ways(ui: &mut egui::Ui) -> Option<Way> {
    let mut picked = None;
    ui.label(RichText::new("What do you want to do first?").strong());
    for way in [Way::Print, Way::Furniture] {
        let size = Vec2::new(ui.available_width(), 54.0);
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        let fill = if resp.hovered() {
            ui::c().input_hover
        } else {
            ui::c().input
        };
        let p = ui.painter();
        p.rect_filled(rect, 8.0, fill);
        let left = rect.left() + 12.0;
        p.text(
            egui::pos2(left, rect.top() + 9.0),
            egui::Align2::LEFT_TOP,
            way.name(),
            egui::FontId::proportional(14.5),
            ui::ACCENT,
        );
        let about = ui::one_line(
            ui,
            way.about(),
            egui::FontId::proportional(12.5),
            rect.width() - 24.0,
        );
        p.galley(egui::pos2(left, rect.top() + 30.0), about, ui::c().dim);
        let resp = resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(way.about());
        if resp.clicked() {
            picked = Some(way);
        }
    }
    picked
}

fn bullet(ui: &mut egui::Ui, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), egui::Sense::hover());
        let dot = egui::pos2(rect.left() + 3.0, rect.center().y);
        ui.painter().circle_filled(dot, 2.5, ui::ACCENT);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// The page indicator. Gives the page of the dot that the user clicked.
fn dots(ui: &mut egui::Ui, tour: &Tour) -> Option<usize> {
    let mut picked = None;
    ui.spacing_mut().item_spacing.x = 2.0;
    for n in 0..tour.way.pages() {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::click());
        let response = response.on_hover_text(tour.title(n));
        let color = match (n == tour.page && !tour.connect, response.hovered()) {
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

/// MCP state, and the texts to paste in a client. Returns true when the user
/// asks to open Settings > MCP server for more clients.
fn connect_text(
    ui: &mut egui::Ui,
    running: bool,
    binary: &str,
    copied: &mut Option<String>,
) -> bool {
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
    ui.add_space(4.0);
    ui.add(ui::secondary("More clients in Settings")).clicked()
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
