//! The unit of a parameter, from its description. The description is the
//! comment line above the parameter in the `.scad` file. A unit is in round
//! brackets at the end of the description, or after the word `in`:
//!
//! ```text
//! // Wall thickness (mm)
//! // Twist in degrees
//! // Bay width (steps of 76.2 mm)
//! // Bay width (steps of 76.2 mm + 45.5 mm)
//! ```
//!
//! The window then shows the label without the unit, and the unit after
//! the value: `2 mm`, `240°`, and `7` with `533.4 mm` for a value in steps.
//! A length after `+` is added one time: `7` then shows `578.9 mm`.

/// The unit of a parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum Unit {
    /// A unit that shows after the value, for example `mm`.
    Plain(&'static str),
    /// The value counts steps of a length: one step is `step` of `unit`,
    /// and `offset` of `unit` is added one time.
    Steps {
        step: f64,
        offset: f64,
        unit: &'static str,
    },
}

/// The units that a description can name, with the text that shows.
const UNITS: [(&str, &str); 14] = [
    ("mm", "mm"),
    ("cm", "cm"),
    ("m", "m"),
    ("in", "in"),
    ("inch", "in"),
    ("inches", "in"),
    ("°", "°"),
    ("deg", "°"),
    ("degrees", "°"),
    ("%", "%"),
    ("percent", "%"),
    ("g", "g"),
    ("kg", "kg"),
    ("s", "s"),
];

fn known(text: &str) -> Option<&'static str> {
    let text = text.trim();
    UNITS.iter().find(|(name, _)| *name == text).map(|u| u.1)
}

/// The unit of the text in the brackets: `mm`, or `steps of 76.2 mm`.
/// The words `steps of`, `units of`, `x` and `×` start a length of one
/// step.
fn in_brackets(text: &str) -> Option<Unit> {
    if let Some(u) = known(text) {
        return Some(Unit::Plain(u));
    }
    let rest = ["steps of ", "units of ", "x ", "× "]
        .iter()
        .find_map(|start| text.trim().strip_prefix(start))?;
    // `76.2 mm`, or `76.2 mm + 45.5 mm` with the same unit two times.
    let length = |text: &str| -> Option<(f64, &'static str)> {
        let (number, unit) = text.trim().split_once(' ')?;
        let n: f64 = number.replace(',', ".").parse().ok()?;
        Some((n, known(unit)?)).filter(|(n, _)| n.is_finite())
    };
    let (step, unit, offset) = match rest.split_once('+') {
        Some((a, b)) => {
            let ((step, unit), (offset, other)) = (length(a)?, length(b)?);
            if unit != other {
                return None;
            }
            (step, unit, offset)
        }
        None => {
            let (step, unit) = length(rest)?;
            (step, unit, 0.0)
        }
    };
    (step > 0.0 && offset >= 0.0).then_some(Unit::Steps { step, offset, unit })
}

/// The label and the unit of a parameter with this description. A
/// description without a unit comes back as it is.
pub fn label_and_unit(description: &str) -> (&str, Option<Unit>) {
    let text = description.trim();
    // `Label (unit)`.
    if let Some(body) = text.strip_suffix(')')
        && let Some((label, inner)) = body.rsplit_once('(')
        && let Some(unit) = in_brackets(inner)
        && !label.trim().is_empty()
    {
        return (label.trim(), Some(unit));
    }
    // `Label in unit`.
    if let Some((label, unit)) = text.rsplit_once(" in ")
        && let Some(unit) = known(unit)
        && !label.trim().is_empty()
    {
        return (label.trim(), Some(Unit::Plain(unit)));
    }
    (text, None)
}

/// The text of a unit after a value: a space before it, but none before
/// the degree sign.
pub fn suffix(unit: &str) -> String {
    if unit == "°" {
        unit.to_string()
    } else {
        format!(" {unit}")
    }
}

/// A length for the user, with at most one decimal: `533.4 mm`.
pub fn length_text(length: f64, unit: &str) -> String {
    let text = format!("{:.1}", (length * 10.0).round() / 10.0);
    let text = text.strip_suffix(".0").unwrap_or(&text);
    format!("{text}{}", suffix(unit))
}

impl Unit {
    /// The length of `value` steps, for a unit in steps: `578.9 mm`.
    pub fn length_of(&self, value: f64) -> Option<String> {
        match self {
            Unit::Steps { step, offset, unit } => Some(length_text(value * step + offset, unit)),
            Unit::Plain(_) => None,
        }
    }

    /// How the length comes from the value, for a unit in steps:
    /// `7 × 76.2 mm + 45.5 mm`.
    pub fn formula(&self, value: f64) -> Option<String> {
        let Unit::Steps { step, offset, unit } = self else {
            return None;
        };
        let count = length_text(value, "");
        let mut text = format!("{} × {}", count.trim_end(), length_text(*step, unit));
        if *offset > 0.0 {
            text.push_str(&format!(" + {}", length_text(*offset, unit)));
        }
        Some(text)
    }
}
