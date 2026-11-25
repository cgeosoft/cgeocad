//! Documents: the drawing pages of `document`, written as PDF, SVG or DXF with `cgeocad-drawing`.

use cgeocad_drawing::{Page, PdfFont, write_dxf, write_pdf, write_svg};
use serde_json::Value;

/// A file format of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// One PDF file with all pages.
    Pdf,
    /// One SVG file for each page.
    Svg,
    /// One DXF file for each page.
    Dxf,
}

impl Format {
    /// Reads `pdf`, `svg` or `dxf`.
    pub fn parse(text: &str) -> Option<Format> {
        match text.trim().to_ascii_lowercase().as_str() {
            "pdf" => Some(Format::Pdf),
            "svg" => Some(Format::Svg),
            "dxf" => Some(Format::Dxf),
            _ => None,
        }
    }

    /// The file extension.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Svg => "svg",
            Format::Dxf => "dxf",
        }
    }
}

/// The pages of the answer of `document`: `{ "pages": [...] }`, a list of pages, or one page.
pub fn pages_of(answer: &Value) -> Result<Vec<Page>, String> {
    let v = answer.get("pages").unwrap_or(answer);
    Page::list_from_json(&v.to_string()).map_err(|e| e.to_string())
}

/// Writes the pages. PDF gives one file. SVG and DXF give one file for each page. `font` is the bytes of a
/// TrueType font for the PDF text; without it the PDF uses Helvetica, which has only Latin-1 letters.
pub fn write_pages(
    pages: &[Page],
    format: Format,
    font: Option<&[u8]>,
) -> Result<Vec<Vec<u8>>, String> {
    match format {
        Format::Pdf => {
            let font = match font {
                Some(b) => Some(PdfFont::from_ttf(b.to_vec()).map_err(|e| e.to_string())?),
                None => None,
            };
            Ok(vec![write_pdf(pages, font.as_ref())])
        }
        Format::Svg => Ok(pages.iter().map(|p| write_svg(p).into_bytes()).collect()),
        Format::Dxf => Ok(pages.iter().map(|p| write_dxf(p).into_bytes()).collect()),
    }
}
