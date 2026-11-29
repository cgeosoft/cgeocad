//! The closed widget tree that `panel` and `event` give. The host draws each widget.
//!
//! A new widget is a new contract version. The key `w` tells the type of a widget.

use crate::types::Level;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The answer of `panel` and `event`: the state of the plugin and the root widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    /// A value that the host keeps and gives back with the next `event`.
    #[serde(default)]
    pub state: Value,
    /// The root widget.
    pub root: Widget,
}

impl Panel {
    /// Reads a panel from JSON.
    pub fn from_value(value: &Value) -> Result<Panel, serde_json::Error> {
        Panel::deserialize(value)
    }

    /// Gives the panel as JSON.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// How the host shows a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NumberStyle {
    /// A slider between `min` and `max`.
    Slider,
    /// A field that the user drags or types into.
    Drag,
}

/// One page of a `tabs` widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    /// The title of the page.
    pub title: String,
    /// The widgets of the page.
    #[serde(default)]
    pub items: Vec<Widget>,
}

/// One widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "w", rename_all = "lowercase")]
pub enum Widget {
    /// Widgets one below the other.
    Column {
        /// The widgets.
        #[serde(default)]
        items: Vec<Widget>,
    },
    /// A card with a title, an optional note at the right and widgets.
    Card {
        /// The title.
        title: String,
        /// A short text at the right of the title, for example a count.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
        /// The widgets.
        #[serde(default)]
        items: Vec<Widget>,
    },
    /// A label at the left and one widget at the right.
    Row {
        /// The label.
        label: String,
        /// The widget.
        item: Box<Widget>,
    },
    /// A number that the user can change.
    Number {
        /// The id for events.
        id: String,
        /// The value.
        value: f64,
        /// The smallest value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min: Option<f64>,
        /// The largest value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max: Option<f64>,
        /// The step.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<f64>,
        /// The unit, for example `mm`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
        /// Slider or drag field. The host selects when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<NumberStyle>,
    },
    /// One value from a list of options.
    Choice {
        /// The id for events.
        id: String,
        /// The value of the selected option.
        value: String,
        /// Pairs of value and text.
        options: Vec<(String, String)>,
    },
    /// A value that is on or off.
    Toggle {
        /// The id for events.
        id: String,
        /// The value.
        value: bool,
        /// The text at the toggle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    /// A text. With an id, the user can change it. Without an id, it is only shown.
    Text {
        /// The id for events.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// The text.
        value: String,
        /// `true` for a field with more than one line.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        multiline: bool,
    },
    /// A color that the user can change.
    Color {
        /// The id for events.
        id: String,
        /// The color as `#rrggbb` or `#rrggbbaa`.
        value: String,
    },
    /// A button.
    Button {
        /// The id for events.
        id: String,
        /// The text on the button.
        label: String,
        /// The action of the manifest that the button runs, if there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<String>,
        /// Why the button has nothing to do now, for example `No item has a proposal`. With a text, the
        /// button is off and the pointer shows the text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        off: Option<String>,
    },
    /// A table of text cells. The window shows all columns in the width of the panel when it can: a
    /// column of text (`l`) gets narrower and its long texts end with "…", a column of numbers (`r` or
    /// `c`) keeps its width. A table with cut text has a button that shows it in a window.
    Table {
        /// The id for events.
        id: String,
        /// The column titles.
        columns: Vec<String>,
        /// The alignment of each column: `l`, `c` or `r`. Use `r` for numbers.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        align: Vec<String>,
        /// The rows of cells.
        #[serde(default)]
        rows: Vec<Vec<String>>,
        /// For each row, the facts that a click selects.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        facts: Vec<Vec<u32>>,
        /// The selected row.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<usize>,
    },
    /// A list of lines that the user can select.
    List {
        /// The id for events.
        id: String,
        /// The lines.
        #[serde(default)]
        items: Vec<String>,
        /// For each line, the facts that a click selects.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        facts: Vec<Vec<u32>>,
        /// The selected line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selected: Option<usize>,
    },
    /// Inner tabs.
    Tabs {
        /// The id for events. A `select` event gives the number of the page.
        id: String,
        /// The pages.
        tabs: Vec<Tab>,
        /// The page that shows.
        #[serde(default)]
        selected: usize,
    },
    /// A notice with a level.
    Notice {
        /// The level.
        level: Level,
        /// The text.
        text: String,
    },
    /// A PNG image.
    Image {
        /// The id for events.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        /// The PNG bytes in base64.
        png: String,
        /// The size to show, in points. The host uses the size of the image when there is none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<[f64; 2]>,
    },
    /// A drawing page of `libs/drawing`, as JSON.
    Drawing {
        /// The id for events.
        id: String,
        /// The drawing page.
        page: Value,
    },
}

impl Widget {
    /// Reads a widget from JSON.
    pub fn from_value(value: &Value) -> Result<Widget, serde_json::Error> {
        Widget::deserialize(value)
    }

    /// Gives the widget as JSON.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
