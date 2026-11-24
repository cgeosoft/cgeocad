//! The neutral drawing model: pages, layers and items.

use serde::{Deserialize, Serialize};

use crate::geom;

/// The default stroke width on paper, in mm.
pub const DEFAULT_WIDTH: f64 = 0.25;
/// The default color of strokes, fills and text.
pub const DEFAULT_COLOR: &str = "#000000";
/// The distance between hatch lines on paper, in mm.
pub const HATCH_SPACING: f64 = 2.0;
/// The angle of hatch lines, in degrees from the x axis.
pub const HATCH_ANGLE: f64 = 45.0;
/// The name of the layer that `Page::add_check_line` uses.
pub const CHECK_LAYER: &str = "check";

/// An error of this crate.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawingError {
    /// The JSON text is not a valid page or list of pages.
    Json(String),
    /// The font bytes are not a TrueType font that the PDF writer can embed.
    Font(String),
}

impl std::fmt::Display for DrawingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DrawingError::Json(t) => write!(f, "drawing JSON: {t}"),
            DrawingError::Font(t) => write!(f, "font: {t}"),
        }
    }
}

impl std::error::Error for DrawingError {}

/// One page of a drawing.
///
/// Drawing units are mm. The y axis points up. A point `p` of an item is at
/// `origin + p * scale` on the paper, in mm from the bottom left corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// Width and height of the paper in mm.
    pub size: [f64; 2],
    /// The unit of the drawing. Only `"mm"` is used.
    #[serde(default = "default_unit")]
    pub unit: String,
    /// Paper mm for each drawing mm. 1 is 1:1, 0.1 is 1:10.
    #[serde(default = "one")]
    pub scale: f64,
    /// The paper position of the drawing point (0, 0), in mm. Extension.
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub origin: [f64; 2],
    /// The layers, in drawing order.
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// The items, in drawing order.
    #[serde(default)]
    pub items: Vec<Item>,
}

/// A layer. In JSON a layer is a name, or an object with a name and a style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "LayerJson", into = "LayerJson")]
pub struct Layer {
    /// The name of the layer.
    pub name: String,
    /// The color of the layer, as `#rrggbb`.
    pub color: Option<String>,
    /// The stroke width on paper, in mm.
    pub width: Option<f64>,
    /// The dash pattern on paper, in mm: on, off, on, off.
    pub dash: Option<Vec<f64>>,
}

impl Layer {
    /// Makes a layer with a name and no style.
    pub fn new(name: &str) -> Layer {
        Layer {
            name: name.to_string(),
            color: None,
            width: None,
            dash: None,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum LayerJson {
    Name(String),
    Full {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<Vec<f64>>,
    },
}

impl From<LayerJson> for Layer {
    fn from(j: LayerJson) -> Layer {
        match j {
            LayerJson::Name(name) => Layer::new(&name),
            LayerJson::Full {
                name,
                color,
                width,
                dash,
            } => Layer {
                name,
                color,
                width,
                dash,
            },
        }
    }
}

impl From<Layer> for LayerJson {
    fn from(l: Layer) -> LayerJson {
        if l.color.is_none() && l.width.is_none() && l.dash.is_none() {
            LayerJson::Name(l.name)
        } else {
            LayerJson::Full {
                name: l.name,
                color: l.color,
                width: l.width,
                dash: l.dash,
            }
        }
    }
}

/// How a closed item is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fill {
    /// No fill.
    #[default]
    None,
    /// A solid fill in the item color.
    Solid,
    /// Parallel lines at `HATCH_ANGLE`, `HATCH_SPACING` apart on paper.
    Hatch,
}

/// The horizontal alignment of a text at its point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Align {
    /// The point is at the left end of the text.
    #[default]
    #[serde(rename = "l")]
    Left,
    /// The point is at the center of the text.
    #[serde(rename = "c")]
    Center,
    /// The point is at the right end of the text.
    #[serde(rename = "r")]
    Right,
}

/// The geometry of an item. In JSON the key `d` gives the kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "d", rename_all = "lowercase")]
pub enum Shape {
    /// A rectangle from its lower left corner `at`, with `size` (width, height).
    Rect { at: [f64; 2], size: [f64; 2] },
    /// A circle with its center `at` and radius `r`.
    Circle { at: [f64; 2], r: f64 },
    /// A straight line. Extension.
    Line { from: [f64; 2], to: [f64; 2] },
    /// A polyline. `bulges[i]` makes the segment from point `i` to the next
    /// point an arc: the bulge is the tangent of a quarter of the arc angle,
    /// positive for counterclockwise. Missing bulges are 0.
    Path {
        points: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bulges: Vec<f64>,
        #[serde(default)]
        closed: bool,
    },
    /// A text line. `at` is on the base line. `size` is the font size on
    /// paper, in mm.
    Text {
        at: [f64; 2],
        size: f64,
        text: String,
        #[serde(default)]
        align: Align,
    },
}

/// One item of a page: a shape with a layer and an optional style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// The geometry.
    #[serde(flatten)]
    pub shape: Shape,
    /// The layer name. An empty name is the layer `0`.
    #[serde(default)]
    pub layer: String,
    /// The color as `#rrggbb`. It replaces the layer color. Extension.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The stroke width on paper, in mm. It replaces the layer width. Extension.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// The dash pattern on paper, in mm. It replaces the layer dash. Extension.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<Vec<f64>>,
    /// The fill of a closed shape. Extension.
    #[serde(default, skip_serializing_if = "is_no_fill")]
    pub fill: Fill,
}

impl Item {
    /// Makes an item with a shape on a layer, with no own style.
    pub fn new(layer: &str, shape: Shape) -> Item {
        Item {
            shape,
            layer: layer.to_string(),
            color: None,
            width: None,
            dash: None,
            fill: Fill::None,
        }
    }
}

/// The style of an item after the layer values are applied.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// Red, green and blue, 0 to 255.
    pub rgb: [u8; 3],
    /// The stroke width on paper, in mm.
    pub width: f64,
    /// The dash pattern on paper, in mm. Empty: a solid line.
    pub dash: Vec<f64>,
    /// The fill.
    pub fill: Fill,
}

impl Page {
    /// Makes an empty page with a paper size in mm, at 1:1.
    pub fn new(width: f64, height: f64) -> Page {
        Page {
            size: [width, height],
            unit: default_unit(),
            scale: 1.0,
            origin: [0.0, 0.0],
            layers: Vec::new(),
            items: Vec::new(),
        }
    }

    /// Reads one page from JSON text.
    pub fn from_json(text: &str) -> Result<Page, DrawingError> {
        serde_json::from_str(text).map_err(|e| DrawingError::Json(e.to_string()))
    }

    /// Writes the page as JSON text.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Reads a list of pages from JSON text. One page object also gives a list.
    pub fn list_from_json(text: &str) -> Result<Vec<Page>, DrawingError> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum OneOrMore {
            More(Vec<Page>),
            One(Box<Page>),
        }
        match serde_json::from_str(text).map_err(|e| DrawingError::Json(e.to_string()))? {
            OneOrMore::More(v) => Ok(v),
            OneOrMore::One(p) => Ok(vec![*p]),
        }
    }

    /// Finds a layer by its name.
    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.layers.iter().find(|l| l.name == name)
    }

    /// Adds a layer when no layer has this name.
    pub fn ensure_layer(&mut self, name: &str) {
        if self.layer(name).is_none() {
            self.layers.push(Layer::new(name));
        }
    }

    /// Adds an item.
    pub fn push(&mut self, item: Item) {
        self.items.push(item);
    }

    /// Gives the style of an item: its own values, else the layer values,
    /// else the defaults.
    pub fn style(&self, item: &Item) -> Style {
        let layer = self.layer(&item.layer);
        let color = item
            .color
            .as_deref()
            .or(layer.and_then(|l| l.color.as_deref()))
            .unwrap_or(DEFAULT_COLOR);
        let width = item
            .width
            .or(layer.and_then(|l| l.width))
            .unwrap_or(DEFAULT_WIDTH);
        let dash = item
            .dash
            .clone()
            .or_else(|| layer.and_then(|l| l.dash.clone()))
            .unwrap_or_default();
        Style {
            rgb: parse_color(color).unwrap_or([0, 0, 0]),
            width,
            dash,
            fill: item.fill,
        }
    }

    /// Changes a drawing point to a paper point in mm, y up.
    pub fn to_paper(&self, p: [f64; 2]) -> [f64; 2] {
        [
            self.origin[0] + p[0] * self.scale,
            self.origin[1] + p[1] * self.scale,
        ]
    }

    /// Changes a paper point in mm to a drawing point.
    pub fn from_paper(&self, p: [f64; 2]) -> [f64; 2] {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        [(p[0] - self.origin[0]) / s, (p[1] - self.origin[1]) / s]
    }

    /// Gives the bounds of all items in drawing units as `[min x, min y, max x, max y]`.
    /// The width of a text is an estimate (0.6 of the size for each letter).
    /// Gives `None` for a page with no items.
    pub fn bounds(&self) -> Option<[f64; 4]> {
        let mut b: Option<[f64; 4]> = None;
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        for item in &self.items {
            for p in geom::outline_points(&item.shape, s) {
                b = Some(match b {
                    None => [p[0], p[1], p[0], p[1]],
                    Some(b) => [
                        b[0].min(p[0]),
                        b[1].min(p[1]),
                        b[2].max(p[0]),
                        b[3].max(p[1]),
                    ],
                });
            }
        }
        b
    }

    /// Sets the scale and the origin so that all items fit in the paper
    /// inside `margin` mm. The scale is 1:1 when the items fit, else the
    /// first scale of `STANDARD_SCALES` that fits. The items start at the
    /// lower left corner of the free area. Gives the scale.
    pub fn fit(&mut self, margin: f64) -> f64 {
        let Some(b) = self.bounds_at_scale(1.0) else {
            self.scale = 1.0;
            self.origin = [margin, margin];
            return 1.0;
        };
        let area = [self.size[0] - 2.0 * margin, self.size[1] - 2.0 * margin];
        let mut scale = fit_scale([b[2] - b[0], b[3] - b[1]], area);
        // Text keeps its paper size, so check again with the chosen scale.
        for _ in 0..STANDARD_SCALES.len() {
            let Some(bs) = self.bounds_at_scale(scale) else {
                break;
            };
            if (bs[2] - bs[0]) * scale <= area[0] + 1e-9
                && (bs[3] - bs[1]) * scale <= area[1] + 1e-9
            {
                break;
            }
            match next_scale(scale) {
                Some(n) => scale = n,
                None => break,
            }
        }
        let bs = self.bounds_at_scale(scale).unwrap_or(b);
        self.scale = scale;
        self.origin = [margin - bs[0] * scale, margin - bs[1] * scale];
        scale
    }

    fn bounds_at_scale(&self, scale: f64) -> Option<[f64; 4]> {
        let mut copy = self.clone();
        copy.scale = scale;
        copy.bounds()
    }

    /// Adds a check line of 100 mm on paper and the scale text, on the layer
    /// `CHECK_LAYER`. `at` is the left end of the line on paper, in mm. The
    /// texts are "100 mm" above the line and, for example, "Scale 1:10" below it.
    pub fn add_check_line(&mut self, at: [f64; 2]) {
        self.ensure_layer(CHECK_LAYER);
        let from = self.from_paper(at);
        let to = self.from_paper([at[0] + 100.0, at[1]]);
        self.push(Item::new(CHECK_LAYER, Shape::Line { from, to }));
        for x in [at[0], at[0] + 100.0] {
            let a = self.from_paper([x, at[1] - 1.5]);
            let b = self.from_paper([x, at[1] + 1.5]);
            self.push(Item::new(CHECK_LAYER, Shape::Line { from: a, to: b }));
        }
        let mid = at[0] + 50.0;
        self.push(Item::new(
            CHECK_LAYER,
            Shape::Text {
                at: self.from_paper([mid, at[1] + 2.5]),
                size: 3.0,
                text: "100 mm".into(),
                align: Align::Center,
            },
        ));
        self.push(Item::new(
            CHECK_LAYER,
            Shape::Text {
                at: self.from_paper([mid, at[1] - 5.5]),
                size: 3.0,
                text: scale_text(self.scale),
                align: Align::Center,
            },
        ));
    }
}

/// The scales that `fit_scale` tries, largest first, as paper mm for each drawing mm.
pub const STANDARD_SCALES: [f64; 16] = [
    1.0, 0.5, 0.4, 0.25, 0.2, 0.1, 0.05, 0.04, 0.025, 0.02, 0.01, 0.005, 0.004, 0.0025, 0.002,
    0.001,
];

fn next_scale(scale: f64) -> Option<f64> {
    STANDARD_SCALES.iter().copied().find(|s| *s < scale - 1e-12)
}

/// Gives the largest scale of `STANDARD_SCALES` at which a drawing of
/// `extent` (drawing mm) fits in `area` (paper mm). Gives the smallest
/// standard scale when none fits.
pub fn fit_scale(extent: [f64; 2], area: [f64; 2]) -> f64 {
    for s in STANDARD_SCALES {
        if extent[0] * s <= area[0] + 1e-9 && extent[1] * s <= area[1] + 1e-9 {
            return s;
        }
    }
    STANDARD_SCALES[STANDARD_SCALES.len() - 1]
}

/// Gives the scale as text: "Scale 1:1", "Scale 1:10" or "Scale 2:1".
pub fn scale_text(scale: f64) -> String {
    if scale <= 0.0 {
        return "Scale 1:1".into();
    }
    if scale >= 1.0 {
        format!("Scale {}:1", geom::fmt_num(scale))
    } else {
        format!("Scale 1:{}", geom::fmt_num(1.0 / scale))
    }
}

/// Reads a color `#rrggbb` or `#rgb`. Gives `None` for other text.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let h = text.strip_prefix('#')?;
    let v: Vec<u8> = match h.len() {
        6 => (0..3)
            .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).ok())
            .collect::<Option<_>>()?,
        3 => h
            .chars()
            .map(|c| c.to_digit(16).map(|d| (d * 17) as u8))
            .collect::<Option<_>>()?,
        _ => return None,
    };
    Some([v[0], v[1], v[2]])
}

fn default_unit() -> String {
    "mm".into()
}

fn one() -> f64 {
    1.0
}

fn is_zero2(v: &[f64; 2]) -> bool {
    v[0] == 0.0 && v[1] == 0.0
}

fn is_no_fill(f: &Fill) -> bool {
    *f == Fill::None
}
