//! The PDF writer: vector pages at their real size, with an embedded font.

use std::fmt::Write;

use crate::geom::{self, Segment};
use crate::model::{Align, Fill, HATCH_ANGLE, HATCH_SPACING, Item, Page, Shape, Style};
use crate::pdf_font::{GlyphSet, PdfFont, encode_win_ansi, to_unicode_cmap};

/// Points for each mm.
const PT: f64 = 72.0 / 25.4;

/// Writes pages as one PDF file. Each page has the paper size of its `Page`,
/// so it prints at the page scale when the printer does not scale it.
///
/// With a font, the PDF embeds it and shows each letter that the font has.
/// Without a font, the PDF uses Helvetica with WinAnsiEncoding: letters
/// outside this encoding become `?`. An empty list gives one empty A4 page.
pub fn write_pdf(pages: &[Page], font: Option<&PdfFont>) -> Vec<u8> {
    let blank = [Page::new(210.0, 297.0)];
    let pages = if pages.is_empty() { &blank[..] } else { pages };
    let mut glyphs = font.map(GlyphSet::new);
    let contents: Vec<String> = pages
        .iter()
        .map(|p| page_content(p, glyphs.as_mut()))
        .collect();
    let has_text = pages.iter().any(|p| {
        p.items
            .iter()
            .any(|i| matches!(i.shape, Shape::Text { .. }))
    });

    let mut w = PdfOut::new();
    let n = pages.len();
    let page_id = |i: usize| 4 + 2 * i;
    let font_id = 4 + 2 * n;

    w.obj(1, "<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", page_id(i))).collect();
    w.obj(
        2,
        &format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
    );
    w.obj(3, "<< /Producer (cgeocad-drawing) >>");
    for (i, (page, content)) in pages.iter().zip(&contents).enumerate() {
        let res = if has_text {
            format!("<< /Font << /F1 {font_id} 0 R >> >>")
        } else {
            "<< >>".into()
        };
        w.obj(
            page_id(i),
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {res} /Contents {} 0 R >>",
                num(page.size[0] * PT),
                num(page.size[1] * PT),
                page_id(i) + 1
            ),
        );
        w.stream(page_id(i) + 1, "", content.as_bytes(), true);
    }
    if has_text {
        match (font, glyphs.as_ref()) {
            (Some(font), Some(set)) => write_type0(&mut w, font_id, font, set),
            _ => w.obj(
                font_id,
                "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            ),
        }
    }
    w.finish()
}

fn write_type0(w: &mut PdfOut, id: usize, font: &PdfFont, set: &GlyphSet) {
    let k = 1000.0 / font.units_per_em;
    let name = &font.name;
    w.obj(
        id,
        &format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",
            id + 1,
            id + 4
        ),
    );
    let mut widths = String::new();
    for (gid, (wd, _)) in &set.used {
        let _ = write!(widths, "{gid} [{}] ", num(*wd));
    }
    w.obj(
        id + 1,
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {} 0 R /DW 0 /W [{}] /CIDToGIDMap /Identity >>",
            id + 2,
            widths.trim_end()
        ),
    );
    let b = font.bbox;
    w.obj(
        id + 2,
        &format!(
            "<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [{} {} {} {}] /ItalicAngle {} \
             /Ascent {} /Descent {} /CapHeight {} /StemV 80 /FontFile2 {} 0 R >>",
            num(b[0] * k),
            num(b[1] * k),
            num(b[2] * k),
            num(b[3] * k),
            num(font.italic_angle),
            num(font.ascender * k),
            num(font.descender * k),
            num(font.cap_height * k),
            id + 3
        ),
    );
    w.stream(
        id + 3,
        &format!("/Length1 {}", font.data().len()),
        font.data(),
        true,
    );
    w.stream(id + 4, "", to_unicode_cmap(&set.used).as_bytes(), true);
}

/// Makes the content stream of a page. Units are mm through the first `cm`.
fn page_content(page: &Page, mut glyphs: Option<&mut GlyphSet>) -> String {
    let mut c = format!("{} 0 0 {} 0 0 cm\n1 J 1 j\n", num(PT), num(PT));
    for item in &page.items {
        let style = page.style(item);
        if let Shape::Text {
            at,
            size,
            text,
            align,
        } = &item.shape
        {
            let (hex, em) = match glyphs.as_deref_mut() {
                Some(g) => g.encode(text),
                None => encode_win_ansi(text),
            };
            let p = page.to_paper(*at);
            let width = em * size;
            let x = match align {
                Align::Left => p[0],
                Align::Center => p[0] - width / 2.0,
                Align::Right => p[0] - width,
            };
            let _ = writeln!(
                c,
                "BT {} rg /F1 {} Tf {} {} Td <{hex}> Tj ET",
                rgb(style.rgb),
                num(*size),
                num(x),
                num(p[1])
            );
            continue;
        }
        set_style(&mut c, &style);
        let closed = path_ops(&mut c, page, item);
        let op = match (closed, style.fill) {
            (true, Fill::Solid) => "B",
            _ => "S",
        };
        c.push_str(op);
        c.push('\n');
        if style.fill == Fill::Hatch
            && let Some(poly) = geom::polygon(&item.shape)
        {
            let lines = geom::hatch(&poly, HATCH_SPACING / page.scale.max(1e-12), HATCH_ANGLE);
            if !lines.is_empty() {
                let _ = writeln!(c, "{} w [] 0 d", num(style.width / 2.0));
                for (a, b) in lines {
                    let (a, b) = (page.to_paper(a), page.to_paper(b));
                    let _ = writeln!(
                        c,
                        "{} {} m {} {} l",
                        num(a[0]),
                        num(a[1]),
                        num(b[0]),
                        num(b[1])
                    );
                }
                c.push_str("S\n");
            }
        }
    }
    c
}

fn set_style(c: &mut String, s: &Style) {
    let dash: Vec<String> = s.dash.iter().map(|v| num(*v)).collect();
    let _ = writeln!(
        c,
        "{} RG {} rg {} w [{}] 0 d",
        rgb(s.rgb),
        rgb(s.rgb),
        num(s.width),
        dash.join(" ")
    );
}

/// Writes the path operators of a shape on paper. Tells if the path is closed.
fn path_ops(c: &mut String, page: &Page, item: &Item) -> bool {
    let p = |q: [f64; 2]| {
        let r = page.to_paper(q);
        format!("{} {}", num(r[0]), num(r[1]))
    };
    let curve = |c: &mut String, arc: &geom::Arc| {
        for [c1, c2, e] in geom::arc_beziers(arc) {
            let _ = writeln!(c, "{} {} {} c", p(c1), p(c2), p(e));
        }
    };
    match &item.shape {
        Shape::Rect { at, size } => {
            let a = page.to_paper(*at);
            let _ = writeln!(
                c,
                "{} {} {} {} re",
                num(a[0]),
                num(a[1]),
                num(size[0] * page.scale),
                num(size[1] * page.scale)
            );
            true
        }
        Shape::Circle { at, r } => {
            let start = [at[0] + r, at[1]];
            let arc = geom::Arc {
                from: start,
                to: start,
                center: *at,
                r: *r,
                start: 0.0,
                sweep: 2.0 * std::f64::consts::PI,
            };
            let _ = writeln!(c, "{} m", p(start));
            curve(c, &arc);
            c.push_str("h\n");
            true
        }
        Shape::Line { from, to } => {
            let _ = writeln!(c, "{} m {} l", p(*from), p(*to));
            false
        }
        Shape::Path {
            points,
            bulges,
            closed,
        } => {
            let Some(first) = points.first() else {
                return false;
            };
            let _ = writeln!(c, "{} m", p(*first));
            for seg in geom::path_segments(points, bulges, *closed) {
                match seg {
                    Segment::Line(_, b) => {
                        let _ = writeln!(c, "{} l", p(b));
                    }
                    Segment::Arc(arc) => curve(c, &arc),
                }
            }
            if *closed {
                c.push_str("h\n");
            }
            *closed
        }
        Shape::Text { .. } => false,
    }
}

fn rgb(v: [u8; 3]) -> String {
    format!(
        "{} {} {}",
        num(f64::from(v[0]) / 255.0),
        num(f64::from(v[1]) / 255.0),
        num(f64::from(v[2]) / 255.0)
    )
}

fn num(v: f64) -> String {
    geom::fmt_num(v)
}

/// The bytes of a PDF file and the places of its objects.
struct PdfOut {
    buf: Vec<u8>,
    offsets: Vec<(usize, usize)>,
}

impl PdfOut {
    fn new() -> PdfOut {
        let mut buf = b"%PDF-1.7\n%".to_vec();
        buf.extend_from_slice(&[0xE2, 0xE3, 0xCF, 0xD3, b'\n']);
        PdfOut {
            buf,
            offsets: Vec::new(),
        }
    }

    fn obj(&mut self, id: usize, body: &str) {
        self.offsets.push((id, self.buf.len()));
        self.buf
            .extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
    }

    fn stream(&mut self, id: usize, extra: &str, data: &[u8], compress: bool) {
        self.offsets.push((id, self.buf.len()));
        let (bytes, filter) = if compress {
            (
                miniz_oxide::deflate::compress_to_vec_zlib(data, 6),
                " /Filter /FlateDecode",
            )
        } else {
            (data.to_vec(), "")
        };
        let sep = if extra.is_empty() { "" } else { " " };
        self.buf.extend_from_slice(
            format!(
                "{id} 0 obj\n<< /Length {}{filter}{sep}{extra} >>\nstream\n",
                bytes.len()
            )
            .as_bytes(),
        );
        self.buf.extend_from_slice(&bytes);
        self.buf.extend_from_slice(b"\nendstream\nendobj\n");
    }

    fn finish(mut self) -> Vec<u8> {
        self.offsets.sort();
        let size = self.offsets.last().map(|o| o.0 + 1).unwrap_or(1);
        let xref = self.buf.len();
        let mut t = format!("xref\n0 {size}\n0000000000 65535 f \n");
        let mut next = 1;
        for (id, off) in &self.offsets {
            while next < *id {
                t.push_str("0000000000 65535 f \n");
                next += 1;
            }
            let _ = writeln!(t, "{off:010} 00000 n ");
            next += 1;
        }
        let _ = write!(
            t,
            "trailer\n<< /Size {size} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        );
        self.buf.extend_from_slice(t.as_bytes());
        self.buf
    }
}
