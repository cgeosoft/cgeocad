//! The OpenSCAD arguments `$cocad_values` and `$cocad_settings`.

use crate::emit::quote;

/// A value for OpenSCAD.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(f64),
    Bool(bool),
    Text(String),
}

impl Value {
    /// Writes the value as an OpenSCAD expression.
    fn write(&self, out: &mut String) {
        match self {
            Value::Number(n) if n.is_nan() => out.push_str("(0 / 0)"),
            Value::Number(n) if n.is_infinite() => {
                out.push_str(if *n > 0.0 { "(1 / 0)" } else { "(-1 / 0)" })
            }
            Value::Number(n) => out.push_str(&format!("{n}")),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Text(t) => quote(t, out),
        }
    }
}

fn define(name: &str, entries: &[(&str, &str, Value)]) -> String {
    let mut out = format!("{name}=[");
    for (i, (a, b, v)) in entries.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push('[');
        quote(a, &mut out);
        out.push_str(", ");
        quote(b, &mut out);
        out.push_str(", ");
        v.write(&mut out);
        out.push(']');
    }
    out.push(']');
    out
}

/// The argument for `-D` with the values of the units:
/// `$cocad_values=[[id, key, value], ...]`. Text is quoted and escaped.
/// Give it to OpenSCAD as one argument, without a shell.
pub fn values_define(entries: &[(&str, &str, Value)]) -> String {
    define("$cocad_values", entries)
}

/// The argument for `-D` with the plugin settings:
/// `$cocad_settings=[[plugin, key, value], ...]`.
pub fn settings_define(entries: &[(&str, &str, Value)]) -> String {
    define("$cocad_settings", entries)
}
