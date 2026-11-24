//! Multicolor models. The model definition lists the parts with
//! `multicolor: true`, and gives each part its color:
//!
//! ```yaml
//! multicolor: true
//! parts:
//!   - id: plate
//!     color: white
//!   - id: star
//!     color: red
//! ```
//!
//! Each part renders on its own with `-D part="plate"` (see `part_param.rs`
//! for the part parameter). The order of the list sets the filament number.
//! A part without a color in the definition can set it with
//! `echo(cocad_color = "red")`: CoCAD reads it from the OpenSCAD log. Models
//! before CoCAD 0.8 list the parts in a `cocad_part` dropdown.

use crate::params::{Param, Value};
use crate::part_param::{self, PartList};

/// Used for a part that does not set a color. Neighbors stay easy to tell apart.
const PALETTE: [[u8; 3]; 6] = [
    [0xff, 0xff, 0xff],
    [0xe0, 0x20, 0x20],
    [0x20, 0x20, 0x20],
    [0x20, 0x60, 0xd0],
    [0xf0, 0xc0, 0x20],
    [0x20, 0xa0, 0x50],
];

/// The part parameter of a multicolor list.
pub fn list(params: &[Param]) -> Option<(&Param, &PartList)> {
    part_param::selector(params).filter(|(_, l)| l.multicolor)
}

/// The part values in filament order. Empty for a model without a
/// multicolor list.
pub fn names(params: &[Param]) -> Vec<String> {
    list(params)
        .map(|(_, l)| l.choices.iter().map(|c| c.value.clone()).collect())
        .unwrap_or_default()
}

/// The selected value, or `None` for a model without a multicolor list.
pub fn selected(params: &[Param]) -> Option<String> {
    match &list(params)?.0.value {
        Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}

/// True when the 3D view must render each part to color the model:
/// the model has parts and shows all of them.
pub fn needs_render(params: &[Param]) -> bool {
    selected(params).is_some_and(|s| s == part_param::ALL)
}

/// The color of the one part that the model shows. For a multicolor part,
/// it can come from the log of the main render (see `color`). For a part of
/// a part list, it is the color of the definition. `None` when the model
/// shows all parts, has no parts, or shows a part of a part list without a
/// color.
pub fn shown_color(params: &[Param], log: &str) -> Option<[u8; 3]> {
    let Some((_, l)) = list(params) else {
        return part_param::shown_color(params);
    };
    let value = selected(params).filter(|s| s != part_param::ALL)?;
    let i = l.choices.iter().position(|c| c.value == value)?;
    Some(color(l.choices[i].color, log, i))
}

/// The color of part `i`: from the definition, else from the log, else
/// from the palette.
pub fn color(defined: Option<[u8; 3]>, log: &str, i: usize) -> [u8; 3] {
    defined
        .or_else(|| echoed_color(log))
        .unwrap_or(PALETTE[i % PALETTE.len()])
}

/// Finds `ECHO: cocad_color = "red"` in the OpenSCAD log.
fn echoed_color(log: &str) -> Option<[u8; 3]> {
    let (_, rest) = log.split_once("cocad_color = \"")?;
    let (text, _) = rest.split_once('"')?;
    parse_color(text)
}

/// A `#RRGGBB` value or a common OpenSCAD color name.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    if let Some(hex) = text.strip_prefix('#') {
        if hex.len() != 6 {
            return None;
        }
        let n = u32::from_str_radix(hex, 16).ok()?;
        return Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    }
    Some(match text.to_ascii_lowercase().as_str() {
        "white" => [0xff, 0xff, 0xff],
        "black" => [0x00, 0x00, 0x00],
        "red" => [0xff, 0x00, 0x00],
        "green" => [0x00, 0x80, 0x00],
        "blue" => [0x00, 0x00, 0xff],
        "yellow" => [0xff, 0xff, 0x00],
        "orange" => [0xff, 0xa5, 0x00],
        "purple" => [0x80, 0x00, 0x80],
        "pink" => [0xff, 0xc0, 0xcb],
        "brown" => [0xa5, 0x2a, 0x2a],
        "cyan" => [0x00, 0xff, 0xff],
        "magenta" => [0xff, 0x00, 0xff],
        "gold" => [0xff, 0xd7, 0x00],
        "silver" => [0xc0, 0xc0, 0xc0],
        "gray" | "grey" => [0x80, 0x80, 0x80],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params;

    #[test]
    fn names_skip_all_and_keep_order() {
        let p = params::parse("cocad_part = \"all\"; // [all, plate, star, ring]\n");
        assert_eq!(names(&p), ["plate", "star", "ring"]);
    }

    #[test]
    fn no_names_without_the_parameter() {
        assert!(names(&params::parse("size = 10; // [1:20]\n")).is_empty());
    }

    #[test]
    fn color_comes_from_the_log() {
        let log = "ECHO: other = 1\nECHO: cocad_color = \"red\"\n";
        assert_eq!(echoed_color(log), Some([0xff, 0, 0]));
        assert_eq!(parse_color("#102030"), Some([0x10, 0x20, 0x30]));
        assert_eq!(echoed_color("no color"), None);
        assert_eq!(parse_color("#12"), None);
    }

    #[test]
    fn one_selected_part_takes_its_color() {
        let p = params::parse("cocad_part = \"star\"; // [all, plate, star]\n");
        assert_eq!(shown_color(&p, ""), Some(PALETTE[1]));
        assert_eq!(
            shown_color(&p, "ECHO: cocad_color = \"blue\""),
            Some([0, 0, 0xff])
        );
        assert!(!needs_render(&p));
        let all = params::parse("cocad_part = \"all\"; // [all, plate, star]\n");
        assert_eq!(shown_color(&all, ""), None);
        assert!(needs_render(&all));
    }

    #[test]
    fn one_selected_part_of_a_part_list_takes_its_defined_color() {
        let def = crate::definition::parse(
            "cocad: 1\nparts:\n  - {id: box, color: red}\n  - lid\n",
            false,
        )
        .unwrap();
        let with = |value: &str| {
            let mut p = params::parse(&format!("part = \"{value}\"; // [all, box, lid]\n"));
            assert!(def.apply_parts(&mut p).is_empty());
            p
        };
        // The log has no effect on a part list.
        assert_eq!(
            shown_color(&with("box"), "ECHO: cocad_color = \"blue\""),
            Some([0xff, 0, 0])
        );
        assert_eq!(shown_color(&with("lid"), ""), None);
        assert_eq!(shown_color(&with("all"), ""), None);
        assert!(!needs_render(&with("all")));
    }
}
