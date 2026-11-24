//! The DXF writer: ASCII DXF R12 (AC1009), in drawing mm at 1:1.

use std::fmt::Write;

use crate::geom;
use crate::model::{Align, Fill, HATCH_ANGLE, HATCH_SPACING, Item, Page, Shape, parse_color};

/// Writes one page as ASCII DXF R12 (`AC1009`) text.
///
/// - Coordinates are drawing mm at 1:1. The page scale and origin are not used.
/// - Each page layer is a DXF layer. Layer `0` is always there. Letters other
///   than `A-Z a-z 0-9 _ - $` in a layer name become `_`.
/// - A rect, a path and a circle become POLYLINE (with bulges) and CIRCLE.
///   A line becomes LINE. A text becomes TEXT with the height `size / scale`,
///   so that it has its paper size when the drawing prints at the page scale.
/// - A color becomes the nearest AutoCAD color index. A dash pattern becomes
///   a line type. Stroke widths are not written.
/// - A hatch fill becomes LINE entities. A solid fill is not written.
/// - Letters outside ASCII are written as `\U+XXXX`.
///
/// Lines end with CR LF.
pub fn write_dxf(page: &Page) -> String {
    let scale = if page.scale > 0.0 { page.scale } else { 1.0 };
    let mut d = Dxf::default();
    let mut dashes: Vec<Vec<f64>> = Vec::new();
    let mut dash_name = |dash: &[f64]| -> String {
        if dash.is_empty() {
            return "CONTINUOUS".into();
        }
        let model: Vec<f64> = dash.iter().map(|v| v / scale).collect();
        let i = match dashes.iter().position(|x| *x == model) {
            Some(i) => i,
            None => {
                dashes.push(model);
                dashes.len() - 1
            }
        };
        format!("DASH{}", i + 1)
    };

    // Layers first, so that the line types are known.
    let mut layers: Vec<(String, i32, String)> = vec![("0".into(), 7, "CONTINUOUS".into())];
    let add_layer =
        |name: String, aci: i32, lt: String, layers: &mut Vec<(String, i32, String)>| {
            if !layers.iter().any(|l| l.0 == name) {
                layers.push((name, aci, lt));
            }
        };
    for l in &page.layers {
        let aci = l
            .color
            .as_deref()
            .and_then(parse_color)
            .map(aci)
            .unwrap_or(7);
        let lt = dash_name(l.dash.as_deref().unwrap_or(&[]));
        add_layer(layer_name(&l.name), aci, lt, &mut layers);
    }
    for item in &page.items {
        add_layer(layer_name(&item.layer), 7, "CONTINUOUS".into(), &mut layers);
    }

    let mut ents = Dxf::default();
    for item in &page.items {
        let mut common = format!("  8\r\n{}\r\n", layer_name(&item.layer));
        if let Some(rgb) = item.color.as_deref().and_then(parse_color) {
            let _ = write!(common, " 62\r\n{}\r\n", aci(rgb));
        }
        if let Some(dash) = &item.dash {
            let _ = write!(common, "  6\r\n{}\r\n", dash_name(dash));
        }
        write_entity(&mut ents, item, &common, scale);
        if item.fill == Fill::Hatch
            && let Some(poly) = geom::polygon(&item.shape)
        {
            for (a, b) in geom::hatch(&poly, HATCH_SPACING / scale, HATCH_ANGLE) {
                ents.line(&common, a, b);
            }
        }
    }

    let ext = page.bounds().unwrap_or([0.0, 0.0, 0.0, 0.0]);
    d.pair(0, "SECTION");
    d.pair(2, "HEADER");
    d.pair(9, "$ACADVER");
    d.pair(1, "AC1009");
    d.pair(9, "$INSUNITS");
    d.pair(70, "4");
    d.pair(9, "$EXTMIN");
    d.pt(10, [ext[0], ext[1]]);
    d.pair(9, "$EXTMAX");
    d.pt(10, [ext[2], ext[3]]);
    d.pair(0, "ENDSEC");

    d.pair(0, "SECTION");
    d.pair(2, "TABLES");
    d.pair(0, "TABLE");
    d.pair(2, "LTYPE");
    d.pair(70, &(1 + dashes.len()).to_string());
    d.pair(0, "LTYPE");
    d.pair(2, "CONTINUOUS");
    d.pair(70, "0");
    d.pair(3, "Solid line");
    d.pair(72, "65");
    d.pair(73, "0");
    d.pair(40, "0.0");
    for (i, pattern) in dashes.iter().enumerate() {
        let total: f64 = pattern.iter().sum();
        d.pair(0, "LTYPE");
        d.pair(2, &format!("DASH{}", i + 1));
        d.pair(70, "0");
        d.pair(3, "Dashed");
        d.pair(72, "65");
        d.pair(73, &pattern.len().to_string());
        d.pair(40, &f6(total));
        for (k, v) in pattern.iter().enumerate() {
            let v = if k % 2 == 0 { *v } else { -v };
            d.pair(49, &f6(v));
        }
    }
    d.pair(0, "ENDTAB");
    d.pair(0, "TABLE");
    d.pair(2, "LAYER");
    d.pair(70, &layers.len().to_string());
    for (name, color, lt) in &layers {
        d.pair(0, "LAYER");
        d.pair(2, name);
        d.pair(70, "0");
        d.pair(62, &color.to_string());
        d.pair(6, lt);
    }
    d.pair(0, "ENDTAB");
    d.pair(0, "TABLE");
    d.pair(2, "STYLE");
    d.pair(70, "1");
    d.pair(0, "STYLE");
    d.pair(2, "STANDARD");
    d.pair(70, "0");
    d.pair(40, "0.0");
    d.pair(41, "1.0");
    d.pair(50, "0.0");
    d.pair(71, "0");
    d.pair(42, "2.5");
    d.pair(3, "txt");
    d.pair(4, "");
    d.pair(0, "ENDTAB");
    d.pair(0, "ENDSEC");

    d.pair(0, "SECTION");
    d.pair(2, "BLOCKS");
    d.pair(0, "ENDSEC");
    d.pair(0, "SECTION");
    d.pair(2, "ENTITIES");
    d.out.push_str(&ents.out);
    d.pair(0, "ENDSEC");
    d.pair(0, "EOF");
    d.out
}

fn write_entity(d: &mut Dxf, item: &Item, common: &str, scale: f64) {
    match &item.shape {
        Shape::Line { from, to } => d.line(common, *from, *to),
        Shape::Circle { at, r } => {
            d.pair(0, "CIRCLE");
            d.out.push_str(common);
            d.pt(10, *at);
            d.pair(40, &f6(*r));
        }
        Shape::Rect { at, size } => {
            let pts = [
                *at,
                [at[0] + size[0], at[1]],
                [at[0] + size[0], at[1] + size[1]],
                [at[0], at[1] + size[1]],
            ];
            d.polyline(common, &pts, &[], true);
        }
        Shape::Path {
            points,
            bulges,
            closed,
        } => d.polyline(common, points, bulges, *closed),
        Shape::Text {
            at,
            size,
            text,
            align,
        } => {
            d.pair(0, "TEXT");
            d.out.push_str(common);
            d.pt(10, *at);
            d.pair(40, &f6(size / scale));
            d.pair(1, &dxf_text(text));
            let h = match align {
                Align::Left => 0,
                Align::Center => 1,
                Align::Right => 2,
            };
            if h != 0 {
                d.pair(72, &h.to_string());
                d.pt(11, *at);
            }
        }
    }
}

#[derive(Default)]
struct Dxf {
    out: String,
}

impl Dxf {
    fn pair(&mut self, code: i32, value: &str) {
        let _ = write!(self.out, "{code:>3}\r\n{value}\r\n");
    }

    fn pt(&mut self, code: i32, p: [f64; 2]) {
        self.pair(code, &f6(p[0]));
        self.pair(code + 10, &f6(p[1]));
        self.pair(code + 20, "0.0");
    }

    fn line(&mut self, common: &str, a: [f64; 2], b: [f64; 2]) {
        self.pair(0, "LINE");
        self.out.push_str(common);
        self.pt(10, a);
        self.pt(11, b);
    }

    fn polyline(&mut self, common: &str, pts: &[[f64; 2]], bulges: &[f64], closed: bool) {
        if pts.is_empty() {
            return;
        }
        self.pair(0, "POLYLINE");
        self.out.push_str(common);
        self.pair(66, "1");
        self.pt(10, [0.0, 0.0]);
        self.pair(70, if closed { "1" } else { "0" });
        for (i, p) in pts.iter().enumerate() {
            self.pair(0, "VERTEX");
            self.out.push_str(common);
            self.pt(10, *p);
            let b = bulges.get(i).copied().unwrap_or(0.0);
            if b != 0.0 && b.is_finite() {
                self.pair(42, &f6(b));
            }
        }
        self.pair(0, "SEQEND");
        self.out.push_str(common);
    }
}

/// Writes a number with at most 6 decimals.
fn f6(v: f64) -> String {
    if !v.is_finite() {
        return "0.0".into();
    }
    let mut t = format!("{v:.6}");
    while t.ends_with('0') {
        t.pop();
    }
    if t.ends_with('.') {
        t.push('0');
    }
    if t == "-0.0" { "0.0".into() } else { t }
}

fn layer_name(name: &str) -> String {
    if name.is_empty() {
        return "0".into();
    }
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_-$".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn dxf_text(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch as u32 {
            0x20..=0x7E => out.push(ch),
            c if c < 0x20 => {}
            c if c <= 0xFFFF => {
                let _ = write!(out, "\\U+{c:04X}");
            }
            _ => out.push('?'),
        }
    }
    out
}

/// Gives the nearest AutoCAD color index (1 to 9) for a color. Black and
/// white are 7.
fn aci(rgb: [u8; 3]) -> i32 {
    const TABLE: [(i32, [i32; 3]); 11] = [
        (1, [255, 0, 0]),
        (2, [255, 255, 0]),
        (3, [0, 255, 0]),
        (4, [0, 255, 255]),
        (5, [0, 0, 255]),
        (6, [255, 0, 255]),
        (7, [0, 0, 0]),
        (7, [255, 255, 255]),
        (8, [128, 128, 128]),
        (9, [192, 192, 192]),
        (1, [128, 0, 0]),
    ];
    let c = [i32::from(rgb[0]), i32::from(rgb[1]), i32::from(rgb[2])];
    TABLE
        .iter()
        .min_by_key(|(_, t)| (0..3).map(|i| (t[i] - c[i]).pow(2)).sum::<i32>())
        .map(|(i, _)| *i)
        .unwrap_or(7)
}
