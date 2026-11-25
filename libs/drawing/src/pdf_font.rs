//! Fonts for the PDF writer: an embedded TrueType font, or the base-14 font Helvetica.

use std::collections::BTreeMap;

use crate::model::DrawingError;

/// A TrueType font that the PDF writer embeds. The PDF then shows text of
/// each language that the font covers, and a reader can copy the text.
///
/// The writer embeds the full font file (no subset). It maps each letter to
/// one glyph: there is no shaping, so scripts that need shaping (for example
/// Arabic) do not show correctly.
#[derive(Debug, Clone)]
pub struct PdfFont {
    data: Vec<u8>,
    pub(crate) name: String,
    pub(crate) units_per_em: f64,
    pub(crate) ascender: f64,
    pub(crate) descender: f64,
    pub(crate) cap_height: f64,
    pub(crate) bbox: [f64; 4],
    pub(crate) italic_angle: f64,
}

impl PdfFont {
    /// Reads a TrueType font (`.ttf`, or face 0 of a `.ttc`). Gives an error
    /// for bytes that are not a font, or for a font with CFF outlines.
    pub fn from_ttf(data: Vec<u8>) -> Result<PdfFont, DrawingError> {
        let face =
            ttf_parser::Face::parse(&data, 0).map_err(|e| DrawingError::Font(e.to_string()))?;
        if face.tables().glyf.is_none() {
            return Err(DrawingError::Font(
                "the font has no TrueType outlines (glyf table)".into(),
            ));
        }
        let name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME)
            .and_then(|n| n.to_string())
            .map(|s| {
                s.chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "CgeoCADFont".into());
        let b = face.global_bounding_box();
        let units_per_em = f64::from(face.units_per_em());
        let font = PdfFont {
            name,
            units_per_em,
            ascender: f64::from(face.ascender()),
            descender: f64::from(face.descender()),
            cap_height: face
                .capital_height()
                .map(f64::from)
                .unwrap_or(0.7 * units_per_em),
            bbox: [
                f64::from(b.x_min),
                f64::from(b.y_min),
                f64::from(b.x_max),
                f64::from(b.y_max),
            ],
            italic_angle: f64::from(face.italic_angle()),
            data: Vec::new(),
        };
        Ok(PdfFont { data, ..font })
    }

    /// Gives the font bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Gives the PostScript name of the font, with only letters, digits and `-`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Tells if the font has a glyph for a letter.
    pub fn has_char(&self, ch: char) -> bool {
        ttf_parser::Face::parse(&self.data, 0)
            .ok()
            .and_then(|f| f.glyph_index(ch))
            .is_some()
    }
}

/// The glyphs that the text of a PDF uses, with their widths and letters.
pub(crate) struct GlyphSet<'a> {
    face: Option<ttf_parser::Face<'a>>,
    upem: f64,
    /// Glyph id to (width in 1/1000 em, letters).
    pub used: BTreeMap<u16, (f64, String)>,
}

impl<'a> GlyphSet<'a> {
    pub fn new(font: &'a PdfFont) -> GlyphSet<'a> {
        GlyphSet {
            face: ttf_parser::Face::parse(&font.data, 0).ok(),
            upem: font.units_per_em,
            used: BTreeMap::new(),
        }
    }

    /// Encodes a text as glyph ids (hex, two bytes each) and gives its width in em.
    pub fn encode(&mut self, text: &str) -> (String, f64) {
        let mut hex = String::new();
        let mut width = 0.0;
        for ch in text.chars().filter(|c| !c.is_control()) {
            let (gid, adv) = match &self.face {
                Some(f) => {
                    let g = f.glyph_index(ch).unwrap_or(ttf_parser::GlyphId(0));
                    (g.0, f.glyph_hor_advance(g).map(f64::from).unwrap_or(0.0))
                }
                None => (0, 0.0),
            };
            let w = adv / self.upem * 1000.0;
            let e = self.used.entry(gid).or_insert((w, String::new()));
            if gid != 0 && e.1.is_empty() {
                e.1.push(ch);
            }
            width += w / 1000.0;
            hex.push_str(&format!("{gid:04X}"));
        }
        (hex, width)
    }
}

/// Gives the ToUnicode CMap for a set of glyphs.
pub(crate) fn to_unicode_cmap(used: &BTreeMap<u16, (f64, String)>) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<(u16, &String)> = used
        .iter()
        .filter(|(g, (_, s))| **g != 0 && !s.is_empty())
        .map(|(g, (_, s))| (*g, s))
        .collect();
    for chunk in entries.chunks(100) {
        out.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (gid, text) in chunk {
            let units: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
            out.push_str(&format!("<{gid:04X}> <{units}>\n"));
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

/// Widths of Helvetica for the codes 32 to 126, in 1/1000 em.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278,
    278, // space to /
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // 0 to 9
    278, 278, 584, 584, 584, 556, 1015, // : to @
    667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667,
    611, 722, 667, 944, 667, 667, 611, // A to Z
    278, 278, 278, 469, 556, 333, // [ to `
    556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500,
    278, 556, 500, 722, 500, 500, 500, // a to z
    334, 260, 334, 584, // { to ~
];

/// Encodes a text in WinAnsiEncoding for Helvetica. A letter that the
/// encoding does not have becomes `?`. Gives the hex string and the width in em.
pub(crate) fn encode_win_ansi(text: &str) -> (String, f64) {
    let mut hex = String::new();
    let mut width = 0.0;
    for ch in text.chars().filter(|c| !c.is_control()) {
        let code = win_ansi(ch).unwrap_or(b'?');
        let w = match code {
            32..=126 => f64::from(HELVETICA[usize::from(code - 32)]),
            _ => 556.0,
        };
        width += w / 1000.0;
        hex.push_str(&format!("{code:02X}"));
    }
    (hex, width)
}

fn win_ansi(ch: char) -> Option<u8> {
    let c = ch as u32;
    if (0x20..=0x7E).contains(&c) || (0xA0..=0xFF).contains(&c) {
        return Some(c as u8);
    }
    Some(match ch {
        '\u{20AC}' => 0x80,
        '\u{201A}' => 0x82,
        '\u{0192}' => 0x83,
        '\u{201E}' => 0x84,
        '\u{2026}' => 0x85,
        '\u{2020}' => 0x86,
        '\u{2021}' => 0x87,
        '\u{02C6}' => 0x88,
        '\u{2030}' => 0x89,
        '\u{0160}' => 0x8A,
        '\u{2039}' => 0x8B,
        '\u{0152}' => 0x8C,
        '\u{017D}' => 0x8E,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201C}' => 0x93,
        '\u{201D}' => 0x94,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        '\u{02DC}' => 0x98,
        '\u{2122}' => 0x99,
        '\u{0161}' => 0x9A,
        '\u{203A}' => 0x9B,
        '\u{0153}' => 0x9C,
        '\u{017E}' => 0x9E,
        '\u{0178}' => 0x9F,
        _ => return None,
    })
}
