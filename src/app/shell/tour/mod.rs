//! Welcome tour: a modal wizard with a small number of steps. At the first
//! step the user selects a way: print a part, or design furniture. Each way
//! has four steps, and the two ways end at the same last step. The tour
//! opens by itself at the first start. Help > Welcome tour opens it again.
//!
//! The screenshots are in `assets/tour/` (see `scripts/tour-shots.sh`). Each
//! step shows only the area of the window that it tells about, so that the
//! text in the picture is large enough to read.

use crate::app::tour_steps::{CONNECT, MORE, Step, WELCOME, Way};
use crate::app::{App, card_header};
use crate::ui;
use eframe::egui::{self, RichText, Vec2};

mod window;
#[cfg(all(test, feature = "suite"))]
#[allow(unused_imports)]
use window::*;

use serde_json::json;
use std::path::Path;
use zune_core::bytestream::ZCursor;
use zune_jpeg::JpegDecoder;

const TEXT_WIDTH: f32 = 300.0;
const MARGIN: f32 = 18.0;

pub(crate) struct Tour {
    pub(super) way: Way,
    /// The page: 0 is the welcome page, then the steps of the way, then the
    /// last page.
    pub(super) page: usize,
    /// True while the page that shows how to connect an MCP client shows.
    pub(super) connect: bool,
    /// The texture of a screenshot, with the address of its bytes.
    pub(super) image: Option<(usize, egui::TextureHandle)>,
    /// This program, for the MCP client config.
    pub(super) binary: String,
    /// The text that was copied last, for the button label.
    pub(super) copied: Option<String>,
}

impl Tour {
    pub fn new() -> Tour {
        Tour {
            way: Way::Print,
            page: 0,
            connect: false,
            image: None,
            binary: crate::app::settings_mcp::mcp_binary(),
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

    pub(crate) fn last(&self) -> usize {
        self.way.pages() - 1
    }

    /// The step of the page that shows.
    pub(crate) fn step(&self) -> &'static Step {
        let steps = self.way.steps();
        match self.page {
            _ if self.connect => &CONNECT,
            0 => &WELCOME,
            n if n <= steps.len() => &steps[n - 1],
            _ => &MORE,
        }
    }

    /// The title of the page `n`, for the dots.
    pub(crate) fn title(&self, n: usize) -> &'static str {
        let steps = self.way.steps();
        match n {
            0 => WELCOME.title,
            n if n <= steps.len() => steps[n - 1].title,
            _ => MORE.title,
        }
    }

    /// Goes to the page `n` of the way. The connect page closes.
    pub(crate) fn go(&mut self, n: usize) {
        self.page = n.min(self.last());
        self.connect = false;
        self.copied = None;
    }

    /// Starts the steps of `way`.
    pub(crate) fn start(&mut self, way: Way) {
        self.way = way;
        self.go(1);
    }

    /// The page before this one. From the connect page it is the last page.
    pub(crate) fn back(&mut self) {
        if self.connect {
            self.go(self.last());
        } else {
            self.go(self.page.saturating_sub(1));
        }
    }

    pub(crate) fn texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureHandle> {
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

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/app/tour.rs"]
mod tests;
