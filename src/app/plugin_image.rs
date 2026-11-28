//! PNG images of the plugin widget tree. The plugin gives a PNG as base64 text.

use super::plugin_ui::Frame;
use crate::ui;
use cgeocad_plugin_api::EventKind;
use eframe::egui::{self, Sense, vec2};

/// The bytes of base64 text (standard alphabet, with or without `=`). `None` for a bad text.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf[..w * h * 4].to_vec(),
        png::ColorType::Rgb => buf[..w * h * 3]
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf[..w * h * 2]
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf[..w * h].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// A PNG image. The texture stays until the tree changes. A click gives a `click` event when it has an id.
pub(crate) fn image(
    ui: &mut egui::Ui,
    id: Option<&str>,
    png: &str,
    size: Option<[f64; 2]>,
    f: &mut Frame,
) {
    let key = f.id(id.unwrap_or("image")).with("png");
    let have: Option<(u64, egui::TextureHandle)> = ui.data(|d| d.get_temp(key));
    let tex = match have {
        Some((g, t)) if g == f.generation => t,
        _ => {
            let Some(img) = base64(png).as_deref().and_then(decode_png) else {
                ui.label(ui::dim("The image does not read."));
                return;
            };
            let t = ui
                .ctx()
                .load_texture(format!("{key:?}"), img, egui::TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(key, (f.generation, t.clone())));
            t
        }
    };
    let natural = tex.size_vec2();
    let mut want = size.map_or(natural, |s| vec2(s[0] as f32, s[1] as f32));
    if want.x > ui.available_width() {
        want *= ui.available_width() / want.x;
    }
    let r = ui.add(egui::Image::new((tex.id(), want)).sense(Sense::click()));
    if let Some(id) = id
        && r.clicked()
    {
        f.push(id, EventKind::Click);
    }
}
