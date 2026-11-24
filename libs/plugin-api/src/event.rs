//! Events of widgets.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An event of one widget: `{ "id": "scope", "type": "change", "value": "project" }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// The id of the widget.
    pub id: String,
    /// What occurred.
    #[serde(flatten)]
    pub kind: EventKind,
}

/// What occurred to a widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum EventKind {
    /// The user changed the value of a number, choice, toggle, text or color.
    Change {
        /// The new value.
        value: Value,
    },
    /// The user clicked a button.
    Click,
    /// The user selected a row of a table or a list.
    Select {
        /// The number of the row, from 0.
        row: usize,
    },
    /// The user clicked a part in the 3D view.
    Pick {
        /// The fact of the part.
        fact: u32,
    },
}

impl Event {
    /// Reads an event from JSON.
    pub fn from_value(value: &Value) -> Result<Event, serde_json::Error> {
        Event::deserialize(value)
    }

    /// Gives the event as JSON.
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}
