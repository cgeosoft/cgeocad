//! Tables with selectable rows, selectable lists and inner tabs of the plugin widget tree.
//!
//! A table shows all its columns in the width of its panel. When the columns need more, the columns of
//! text get narrower and a cut text ends with "…". The pointer on a row shows the full texts. A table with
//! cut text has a button that shows it in a window with the full width.

use super::plugin_ui::{Frame, items};
use crate::ui;
use cgeocad_plugin_api::{EventKind, Tab, Widget};
use eframe::egui::{self, FontId, Rect, Sense, vec2};
use std::borrow::Cow;

const ROW_H: f32 = 24.0;
const PAD: f32 = 8.0;
/// The smallest width of a column of text.
const MIN_TEXT: f32 = 48.0;

/// The cells of a table or of a list.
struct Cells<'a> {
    id: &'a str,
    header: &'a [String],
    align: &'a [String],
    rows: Cow<'a, [Vec<String>]>,
    selected: Option<usize>,
}

impl<'a> Cells<'a> {
    fn of(w: &'a Widget) -> Option<Cells<'a>> {
        match w {
            Widget::Table {
                id,
                columns,
                align,
                rows,
                selected,
                ..
            } => Some(Cells {
                id,
                header: columns,
                align,
                rows: Cow::Borrowed(rows),
                selected: *selected,
            }),
            Widget::List {
                id,
                items,
                selected,
                ..
            } => Some(Cells {
                id,
                header: &[],
                align: &[],
                rows: Cow::Owned(items.iter().map(|t| vec![t.clone()]).collect()),
                selected: *selected,
            }),
            _ => None,
        }
    }

    /// The number of columns.
    fn columns(&self) -> usize {
        let widest = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        self.header.len().max(widest).max(1)
    }

    /// For each column, the width of its widest text.
    fn natural(&self, ui: &egui::Ui) -> Vec<f32> {
        let mut widths = vec![0.0_f32; self.columns()];
        ui.fonts_mut(|fonts| {
            let mut fit = |i: usize, text: String, font: FontId| {
                let g = fonts.layout_no_wrap(text, font, ui::c().text);
                widths[i] = widths[i].max(g.size().x);
            };
            for (i, h) in self.header.iter().enumerate() {
                fit(i, h.to_uppercase(), head_font());
            }
            for r in self.rows.iter() {
                for (i, cell) in r.iter().enumerate() {
                    fit(i, cell.clone(), cell_font());
                }
            }
        });
        widths
    }
}

fn cell_font() -> FontId {
    FontId::proportional(13.5)
}

fn head_font() -> FontId {
    FontId::proportional(11.5)
}

/// True for a column of text, which can get narrower. A column that aligns at the right or at the center
/// has numbers: it keeps its width, because a cut number is easy to read wrong.
pub(super) fn text_column(align: &[String], i: usize) -> bool {
    !matches!(align.get(i).map(String::as_str), Some("r" | "c"))
}

/// The smallest width of the first column when it is a column of text: it names the row.
fn first_min(room: f32) -> f32 {
    (room * 0.3).max(90.0)
}

/// The widths of the columns in a table that has `room` for its texts, and true when the table is wider
/// than the room and must scroll.
///
/// When the columns need more than the room, the columns of text (`text`) get narrower, the widest first.
/// A column of text does not go below `MIN_TEXT`, the first one not below `first_min`. When that is not
/// enough, only the first column is narrow and the table scrolls: more cut texts do not help then.
pub(super) fn fit(natural: &[f32], text: &[bool], room: f32) -> (Vec<f32>, bool) {
    if natural.iter().sum::<f32>() <= room {
        return (natural.to_vec(), false);
    }
    let is_text = |i: usize| text.get(i).copied().unwrap_or(true);
    let floor = |i: usize| match (is_text(i), i) {
        (false, _) => natural[i],
        (true, 0) => natural[i].min(first_min(room)),
        (true, _) => natural[i].min(MIN_TEXT),
    };
    let all = 0..natural.len();
    if all.clone().map(floor).sum::<f32>() > room {
        let widths = all.map(|i| if i == 0 { floor(i) } else { natural[i] });
        return (widths.collect(), true);
    }
    // The largest limit of a column of text with which the table fits.
    let with = |limit: f32| -> Vec<f32> {
        (all.clone())
            .map(|i| natural[i].min(limit).max(floor(i)))
            .collect()
    };
    let (mut low, mut high) = (0.0_f32, natural.iter().copied().fold(0.0, f32::max));
    for _ in 0..40 {
        let mid = (low + high) / 2.0;
        if with(mid).iter().sum::<f32>() <= room {
            low = mid;
        } else {
            high = mid;
        }
    }
    (with(low), false)
}

/// The number of columns that do not show in full in a table that scrolls: `avail` is the width that
/// shows, each column has `pad` at its two sides.
pub(super) fn hidden_columns(widths: &[f32], pad: f32, avail: f32) -> usize {
    let mut right = 0.0;
    let shown = widths
        .iter()
        .take_while(|w| {
            right += **w + 2.0 * pad;
            right <= avail + 0.5
        })
        .count();
    widths.len() - shown
}

/// The text of the tooltip of a row: the full text of each cut cell, with the title of its column.
pub(super) fn full_texts(header: &[String], cells: &[String], cut: &[usize]) -> String {
    let lines: Vec<String> = cut
        .iter()
        .filter_map(|i| {
            let text = cells.get(*i)?;
            Some(match header.get(*i).filter(|h| !h.is_empty()) {
                Some(h) => format!("{h}: {text}"),
                None => text.clone(),
            })
        })
        .collect();
    lines.join("\n")
}

/// What a drawn table tells.
struct Shown {
    /// The row of a click.
    clicked: Option<usize>,
    /// True when a text is cut or the table scrolls.
    cut: bool,
    /// The columns that show only after a scroll.
    hidden: usize,
}

/// A table or a list. A click on a row gives a `select` event with the number of the row.
pub(crate) fn table(ui: &mut egui::Ui, w: &Widget, f: &mut Frame) {
    let Some(t) = Cells::of(w) else { return };
    let natural = t.natural(ui);
    let key = f.id(t.id);
    let shown = draw(ui, &t, &natural, key.with("scroll"));
    let mut clicked = shown.clicked;
    // The window with the full table. It stays open until the user closes it.
    let open_key = key.with("wide");
    let mut open: bool = ui.data(|d| d.get_temp(open_key)).unwrap_or(false);
    // A table without rows has nothing more to show in a window.
    if (shown.cut && !t.rows.is_empty()) || open {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let label = if open {
                "Hide full table"
            } else {
                "Show full table"
            };
            let tip = "Show this table in a window with the full width of its columns";
            if ui.add(ui::secondary(label)).on_hover_text(tip).clicked() {
                open = !open;
            }
            if shown.hidden > 0 {
                let more = crate::app::plural_of(shown.hidden, "more column", "more columns");
                ui.label(ui::dim(more));
            }
        });
    }
    if open {
        let title = f.card.clone().unwrap_or_else(|| "Table".to_string());
        let (row, still) = wide_window(ui.ctx(), &t, &natural, key, &title);
        clicked = clicked.or(row);
        open = still;
    }
    ui.data_mut(|d| d.insert_temp(open_key, open));
    if let Some(row) = clicked {
        f.push(t.id, EventKind::Select { row });
    }
}

/// The window with the table in the full width of its columns. Gives the row of a click, and false when
/// the user closed the window.
fn wide_window(
    ctx: &egui::Context,
    t: &Cells,
    natural: &[f32],
    key: egui::Id,
    title: &str,
) -> (Option<usize>, bool) {
    // The size of the table, with the title bar and the margins of the window. The window opens at the
    // center.
    let screen = ctx.content_rect();
    let width: f32 = natural.iter().map(|w| w + 2.0 * PAD).sum::<f32>() + 80.0;
    let height = (t.rows.len() + 1) as f32 * ROW_H + 116.0;
    let size = vec2(
        width.clamp(280.0, (screen.width() - 120.0).max(280.0)),
        height.clamp(140.0, (screen.height() - 200.0).max(140.0)),
    );
    let mut open = true;
    let mut clicked = None;
    egui::Window::new(title)
        .id(key.with("window"))
        .open(&mut open)
        .collapsible(false)
        .default_pos(screen.center() - size / 2.0)
        .default_size(size)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    clicked = draw(ui, t, natural, key.with("wide-scroll")).clicked;
                });
        });
    (clicked, open)
}

/// Draws the table in the width that `ui` has.
fn draw(ui: &mut egui::Ui, t: &Cells, natural: &[f32], scroll: egui::Id) -> Shown {
    let n = natural.len();
    let avail = ui.available_width();
    let room = avail - 2.0 * PAD * n as f32;
    let text: Vec<bool> = (0..n).map(|i| text_column(t.align, i)).collect();
    let (mut widths, scrolls) = fit(natural, &text, room);
    let need: f32 = widths.iter().sum();
    // Room that is left goes to the first column.
    if need < room {
        widths[0] += room - need;
    }
    let total = (need + 2.0 * PAD * n as f32).max(avail);
    let hidden = if scrolls {
        hidden_columns(&widths, PAD, avail)
    } else {
        0
    };
    let mut clicked = None;
    let mut cut = scrolls;
    let mut body = |ui: &mut egui::Ui| {
        let line = egui::Stroke::new(1.0_f32, ui::c().line);
        if !t.header.is_empty() {
            let (rect, resp) = ui.allocate_exact_size(vec2(total, ROW_H - 4.0), Sense::hover());
            let short = cells(ui, rect, &widths, t.header, t.align, true);
            ui.painter().hline(rect.x_range(), rect.bottom(), line);
            if !short.is_empty() {
                cut = true;
                resp.on_hover_text(full_texts(&[], t.header, &short));
            }
        }
        for (r, cells_of) in t.rows.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(total, ROW_H), Sense::click());
            if t.selected == Some(r) {
                ui.painter().rect_filled(rect, 6.0, ui::c().selection);
            } else if resp.hovered() {
                ui.painter().rect_filled(rect, 6.0, ui::c().input_hover);
            }
            let short = cells(ui, rect, &widths, cells_of, t.align, false);
            let mut resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if !short.is_empty() {
                cut = true;
                resp = resp.on_hover_text(full_texts(t.header, cells_of, &short));
            }
            if resp.clicked() {
                clicked = Some(r);
            }
        }
        if t.rows.is_empty() {
            ui.label(ui::dim("Nothing to show."));
        }
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if scrolls {
            let out = egui::ScrollArea::horizontal()
                .id_salt(scroll)
                .show(ui, |ui| body(ui));
            // A shadow at an edge is the sign that the table has more columns at that side.
            let view = out.inner_rect;
            let view = Rect::from_min_size(view.min, vec2(view.width(), out.content_size.y));
            let left = out.state.clamped_offset().x;
            let right = out.content_size.x - view.width() - left;
            ui::side_shadow(ui, view, true, (left / 24.0).clamp(0.0, 1.0));
            ui::side_shadow(ui, view, false, (right / 24.0).clamp(0.0, 1.0));
        } else {
            body(ui);
        }
    });
    Shown {
        clicked,
        cut,
        hidden,
    }
}

/// Draws the cells of one row. A text that is wider than its column ends with "…". Gives the columns with
/// a cut text.
fn cells(
    ui: &egui::Ui,
    rect: Rect,
    widths: &[f32],
    texts: &[String],
    align: &[String],
    header: bool,
) -> Vec<usize> {
    let p = ui.painter();
    let color = if header { ui::c().dim } else { ui::c().text };
    let mut cut = Vec::new();
    let mut x = rect.left();
    for (i, w) in widths.iter().enumerate() {
        let cell = Rect::from_min_size(
            egui::pos2(x, rect.top()),
            vec2(w + 2.0 * PAD, rect.height()),
        );
        if let Some(t) = texts.get(i) {
            let (text, font) = if header {
                (t.to_uppercase(), head_font())
            } else {
                (t.clone(), cell_font())
            };
            // One pixel more than the column, so that the rounding does not cut a text that fits.
            let g = ui::one_line(ui, &text, font, w + 1.0);
            if g.elided {
                cut.push(i);
            }
            let size = g.size();
            let left = match align.get(i).map_or("l", String::as_str) {
                "r" => cell.right() - PAD - size.x,
                "c" => cell.center().x - size.x / 2.0,
                _ => cell.left() + PAD,
            };
            p.galley(egui::pos2(left, cell.center().y - size.y / 2.0), g, color);
        }
        x = cell.right();
    }
    cut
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

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/app/plugin_table.rs"]
mod tests;
