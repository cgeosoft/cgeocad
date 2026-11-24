//! Overlays: what a plugin adds to the 3D view.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A point in the frame of the model, in mm.
pub type Point = [f64; 3];

/// One overlay. The key `kind` tells the type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Overlay {
    /// A line through the points.
    Lines {
        /// The color as `#rrggbb`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// The width in screen pixels.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        width: Option<f64>,
        /// The points of the line.
        points: Vec<Point>,
    },
    /// A text at a point.
    Label {
        /// The point.
        at: Point,
        /// The text.
        text: String,
    },
    /// A dimension line between two points, moved by `offset`.
    Dimension {
        /// The start point.
        from: Point,
        /// The end point.
        to: Point,
        /// The move of the dimension line from the points.
        #[serde(default)]
        offset: Point,
    },
    /// Tubes along paths, for example the tool paths of the slicer.
    Tubes {
        /// The color as `#rrggbb`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// The radius of the tubes in mm.
        radius: f64,
        /// Each path is a list of points.
        paths: Vec<Vec<Point>>,
    },
    /// Triangles, for example the plate of the print preparation.
    Faces {
        /// The color as `#rrggbb` or `#rrggbbaa`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<String>,
        /// The vertices.
        positions: Vec<Point>,
        /// 3 vertex numbers for each triangle.
        triangles: Vec<[u32; 3]>,
    },
}

impl Overlay {
    /// Reads an overlay from JSON.
    pub fn from_value(value: &Value) -> Result<Overlay, serde_json::Error> {
        Overlay::deserialize(value)
    }

    /// Gives the overlay as JSON.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
