//! The SVG writer.

use std::fmt::Write;

use crate::geom::{self, Segment, fmt_num};
use crate::model::{Align, Fill, HATCH_ANGLE, HATCH_SPACING, Item, Page, Shape, Style};

/// Writes one page as SVG text. The SVG size is the paper size in mm. Each
/// layer is one group `<g>` with the attribute `data-layer`. Groups are in
/// the order of the layer list. Items on a layer that is not in the list come
/// last, in groups of their own.
pub fn write_svg(page: &Page) -> String {
    let mut out = String::new();
    let (w, h) = (fmt_num(page.size[0]), fmt_num(page.size[1]));
    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#
    );
    let mut names: Vec<String> = page.layers.iter().map(|l| l.name.clone()).collect();
    for item in &page.items {
        if !names.contains(&item.layer) {
            names.push(item.layer.clone());
        }
    }
    for name in &names {
        let items: Vec<&Item> = page.items.iter().filter(|i| &i.layer == name).collect();
        let _ = writeln!(out, r#"<g data-layer="{}">"#, escape(name));
        for item in items {
            write_item(&mut out, page, item);
        }
        let _ = writeln!(out, "</g>");
    }
    out.push_str("</svg>\n");
    out
}

fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn stroke_attrs(style: &Style) -> String {
    let mut a = format!(
        r#" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round""#,
        hex(style.rgb),
        fmt_num(style.width)
    );
    if !style.dash.is_empty() {
        let d: Vec<String> = style.dash.iter().map(|v| fmt_num(*v)).collect();
        let _ = write!(a, r#" stroke-dasharray="{}""#, d.join(" "));
    }
    let fill = if style.fill == Fill::Solid {
        hex(style.rgb)
    } else {
        "none".into()
    };
    let _ = write!(a, r#" fill="{fill}""#);
    a
}

fn pt(page: &Page, p: [f64; 2]) -> String {
    let q = page.to_paper(p);
    format!("{} {}", fmt_num(q[0]), fmt_num(page.size[1] - q[1]))
}

fn write_item(out: &mut String, page: &Page, item: &Item) {
    let style = page.style(item);
    let s = page.scale;
    match &item.shape {
        Shape::Rect { at, size } => {
            let a = page.to_paper(*at);
            let b = page.to_paper([at[0] + size[0], at[1] + size[1]]);
            let (x, y) = (a[0].min(b[0]), page.size[1] - a[1].max(b[1]));
            let _ = writeln!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}"{}/>"#,
                fmt_num(x),
                fmt_num(y),
                fmt_num((b[0] - a[0]).abs()),
                fmt_num((b[1] - a[1]).abs()),
                stroke_attrs(&style)
            );
        }
        Shape::Circle { at, r } => {
            let c = page.to_paper(*at);
            let _ = writeln!(
                out,
                r#"<circle cx="{}" cy="{}" r="{}"{}/>"#,
                fmt_num(c[0]),
                fmt_num(page.size[1] - c[1]),
                fmt_num(r * s),
                stroke_attrs(&style)
            );
        }
        Shape::Line { from, to } => {
            let _ = writeln!(
                out,
                r#"<path d="M {} L {}"{}/>"#,
                pt(page, *from),
                pt(page, *to),
                stroke_attrs(&style)
            );
        }
        Shape::Path {
            points,
            bulges,
            closed,
        } => {
            if points.is_empty() {
                return;
            }
            let mut d = format!("M {}", pt(page, points[0]));
            for seg in geom::path_segments(points, bulges, *closed) {
                match seg {
                    Segment::Line(_, b) => {
                        let _ = write!(d, " L {}", pt(page, b));
                    }
                    Segment::Arc(arc) => {
                        let large = u8::from(arc.sweep.abs() > std::f64::consts::PI + 1e-9);
                        // The y axis turns over in SVG, so counterclockwise is sweep 0.
                        let sweep = u8::from(arc.sweep < 0.0);
                        let r = fmt_num(arc.r * s);
                        let _ = write!(d, " A {r} {r} 0 {large} {sweep} {}", pt(page, arc.to));
                    }
                }
            }
            if *closed {
                d.push_str(" Z");
            }
            let _ = writeln!(out, r#"<path d="{d}"{}/>"#, stroke_attrs(&style));
        }
        Shape::Text {
            at,
            size,
            text,
            align,
        } => {
            let c = page.to_paper(*at);
            let anchor = match align {
                Align::Left => "start",
                Align::Center => "middle",
                Align::Right => "end",
            };
            let _ = writeln!(
                out,
                r#"<text x="{}" y="{}" font-size="{}" font-family="sans-serif" text-anchor="{anchor}" fill="{}">{}</text>"#,
                fmt_num(c[0]),
                fmt_num(page.size[1] - c[1]),
                fmt_num(*size),
                hex(style.rgb),
                escape(text)
            );
        }
    }
    if style.fill == Fill::Hatch
        && let Some(poly) = geom::polygon(&item.shape)
    {
        let lines = geom::hatch(&poly, HATCH_SPACING / s.max(1e-12), HATCH_ANGLE);
        if !lines.is_empty() {
            let mut d = String::new();
            for (a, b) in lines {
                let _ = write!(d, "M {} L {} ", pt(page, a), pt(page, b));
            }
            let mut hs = style.clone();
            hs.fill = Fill::None;
            hs.dash.clear();
            hs.width = style.width / 2.0;
            let _ = writeln!(out, r#"<path d="{}"{}/>"#, d.trim_end(), stroke_attrs(&hs));
        }
    }
}

/// Escapes the XML special characters `& < > " '`. Drops control
/// characters that XML 1.0 does not allow.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r' => {}
            c => out.push(c),
        }
    }
    out
}
