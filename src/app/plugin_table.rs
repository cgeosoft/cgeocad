//! Tables with selectable rows, selectable lists, inner tabs and PNG images of the plugin widget tree.

use super::plugin_ui::{Frame, items};
use crate::ui;
use cgeocad_plugin_api::{EventKind, Tab, Widget};
use eframe::egui::{self, Align2, FontId, Rect, Sense, vec2};

const ROW_H: f32 = 24.0;
const PAD: f32 = 8.0;

/// A table or a list. A click on a row gives a `select` event with the number of the row.
pub(crate) fn table(ui: &mut egui::Ui, w: &Widget, f: &mut Frame) {
    type Rows = Vec<Vec<String>>;
    let (id, header, align, rows, selected): (&str, Vec<String>, Vec<String>, Rows, Option<usize>) =
        match w {
            Widget::Table {
                id,
                columns,
                align,
                rows,
                selected,
                ..
            } => (id, columns.clone(), align.clone(), rows.clone(), *selected),
            Widget::List {
                id,
                items,
                selected,
                ..
            } => (
                id,
                Vec::new(),
                Vec::new(),
                items.iter().map(|t| vec![t.clone()]).collect(),
                *selected,
            ),
            _ => return,
        };
    let font = FontId::proportional(13.5);
    let head_font = FontId::proportional(11.5);
    let n = header
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
        .max(1);
    // The width of each column: the widest cell.
    let mut widths = vec![0.0_f32; n];
    ui.fonts_mut(|fonts| {
        for (i, h) in header.iter().enumerate() {
            let g = fonts.layout_no_wrap(h.to_uppercase(), head_font.clone(), ui::c().dim);
            widths[i] = widths[i].max(g.size().x);
        }
        for r in &rows {
            for (i, cell) in r.iter().enumerate().take(n) {
                let g = fonts.layout_no_wrap(cell.clone(), font.clone(), ui::c().text);
                widths[i] = widths[i].max(g.size().x);
            }
        }
    });
    let need: f32 = widths.iter().map(|w| w + 2.0 * PAD).sum();
    let avail = ui.available_width();
    // Room left goes to the first column. When the room is too small, the first column gets narrower (its
    // text is cut) before the table scrolls.
    let mut need = need;
    if need < avail {
        widths[0] += avail - need;
    } else {
        let cut = (need - avail).min((widths[0] - (avail * 0.25).max(60.0)).max(0.0));
        widths[0] -= cut;
        need -= cut;
    }
    let total = need.max(avail);
    let first_cut = cut_first(&widths, &rows, ui, &font);
    let mut clicked = None;
    let mut draw = |ui: &mut egui::Ui| {
        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        if !header.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(total, ROW_H - 4.0), Sense::hover());
            cells(ui, rect, &widths, &header, &align, &head_font, true);
            ui.painter().hline(rect.x_range(), rect.bottom(), line);
        }
        for (r, cells_of) in rows.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(total, ROW_H), Sense::click());
            let sel = selected == Some(r);
            if sel {
                ui.painter().rect_filled(rect, 6.0, ui::c().selection);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, ui::c().input_hover);
            }
            cells(ui, rect, &widths, cells_of, &align, &font, false);
            let mut resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if first_cut && let Some(t) = cells_of.first() {
                resp = resp.on_hover_text(t);
            }
            if resp.clicked() {
                clicked = Some(r);
            }
        }
        if rows.is_empty() {
            ui.label(ui::dim("Nothing to show."));
        }
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if total > avail + 0.5 {
            egui::ScrollArea::horizontal()
                .id_salt(f.id(id).with("scroll"))
                .show(ui, |ui| draw(ui));
        } else {
            draw(ui);
        }
    });
    if let Some(row) = clicked {
        f.push(id, EventKind::Select { row });
    }
}

/// Tells if the first column is narrower than some of its texts.
fn cut_first(widths: &[f32], rows: &[Vec<String>], ui: &egui::Ui, font: &FontId) -> bool {
    ui.fonts_mut(|f| {
        rows.iter().filter_map(|r| r.first()).any(|t| {
            f.layout_no_wrap(t.clone(), font.clone(), ui::c().text)
                .size()
                .x
                > widths[0] + 0.5
        })
    })
}

fn cells(
    ui: &egui::Ui,
    rect: Rect,
    widths: &[f32],
    texts: &[String],
    align: &[String],
    font: &FontId,
    header: bool,
) {
    let p = ui.painter();
    let color = if header { ui::c().dim } else { ui::c().text };
    let mut x = rect.left();
    for (i, w) in widths.iter().enumerate() {
        let cell = Rect::from_min_size(
            egui::pos2(x, rect.top()),
            vec2(w + 2.0 * PAD, rect.height()),
        );
        if let Some(t) = texts.get(i) {
            let text = if header { t.to_uppercase() } else { t.clone() };
            let (anchor, at) = match align.get(i).map_or("l", String::as_str) {
                "r" => (
                    Align2::RIGHT_CENTER,
                    egui::pos2(cell.right() - PAD, cell.center().y),
                ),
                "c" => (Align2::CENTER_CENTER, cell.center()),
                _ => (
                    Align2::LEFT_CENTER,
                    egui::pos2(cell.left() + PAD, cell.center().y),
                ),
            };
            p.with_clip_rect(cell.shrink2(vec2(2.0, 0.0)).intersect(p.clip_rect()))
                .text(at, anchor, text, font.clone(), color);
        }
        x = cell.right();
    }
}

/// Inner tabs. A click on a tab gives a `select` event with the number of the page. The page shows at once;
/// the plugin can change it with `selected`.
pub(crate) fn tabs(ui: &mut egui::Ui, id: &str, pages: &[Tab], selected: usize, f: &mut Frame) {
    if pages.is_empty() {
        return;
    }
    let key = f.id(id).with("tab");
    let from_tree = f.id(id).with("tree");
    // A new `selected` of the plugin wins over the last click.
    let last_tree: Option<usize> = ui.data(|d| d.get_temp(from_tree));
    let mut at: usize = match last_tree {
        Some(t) if t == selected => ui.data(|d| d.get_temp(key)).unwrap_or(selected),
        _ => selected,
    };
    ui.data_mut(|d| d.insert_temp(from_tree, selected));
    at = at.min(pages.len() - 1);
    let options: Vec<(usize, &str, Option<usize>)> = pages
        .iter()
        .enumerate()
        .map(|(i, t)| (i, t.title.as_str(), None))
        .collect();
    if ui::tabs(ui, &mut at, &options) {
        f.push(id, EventKind::Select { row: at });
    }
    ui.data_mut(|d| d.insert_temp(key, at));
    ui.add_space(6.0);
    items(ui, &pages[at].items, f);
}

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
