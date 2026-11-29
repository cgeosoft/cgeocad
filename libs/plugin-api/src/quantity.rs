//! Numbers with their units for the user. The window and the plugins use
//! these functions, so that a count, a length, a size, an area and a
//! volume have one form in all places.
//!
//! The texts are for a display. A file (a CSV file, a project file, the
//! key of a row) keeps its own form.

/// The mark between groups of three digits: a space that does not break
/// the line.
pub const GROUP: char = '\u{a0}';

/// The sign between sizes.
pub const TIMES: char = '×';

/// The length in mm from which `length` gives metres.
pub const METRES_FROM: f64 = 10_000.0;

/// A number with at most `decimals` decimals and no zeros at the end. A
/// number with five digits or more before the point has a group mark
/// between each three digits: `11 583.4`. A number that is not finite
/// gives `0`.
pub fn number(x: f64, decimals: usize) -> String {
    if !x.is_finite() {
        return "0".into();
    }
    let text = format!("{:.*}", decimals, x.abs());
    let (whole, part) = match text.split_once('.') {
        Some((w, p)) => (w, p.trim_end_matches('0')),
        None => (text.as_str(), ""),
    };
    let mut out = String::new();
    // A value that rounds to zero has no sign.
    if x < 0.0 && (whole.bytes().any(|b| b != b'0') || !part.is_empty()) {
        out.push('-');
    }
    let digits = whole.len();
    for (i, c) in whole.chars().enumerate() {
        if digits >= 5 && i > 0 && (digits - i) % 3 == 0 {
            out.push(GROUP);
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    out
}

/// A count: `141 258`.
pub fn count(n: u64) -> String {
    number(n as f64, 0)
}

/// A length in mm: `533.4 mm` with at most one decimal, and `14.63 m`
/// with at most two decimals from `METRES_FROM`.
pub fn length(mm: f64) -> String {
    if mm.abs() >= METRES_FROM {
        format!("{} m", number(mm / 1000.0, 2))
    } else {
        format!("{} mm", number(mm, 1))
    }
}

/// Sizes in mm, with at most one decimal each, the sign `TIMES` between
/// them and the unit one time: `578.9 × 368.3 × 1264.7 mm`.
pub fn size(mm: &[f64]) -> String {
    format!("{} mm", sizes(mm))
}

/// `size` without the unit: `100 × 40 × 2.5`.
pub fn sizes(mm: &[f64]) -> String {
    let parts: Vec<String> = mm.iter().map(|v| number(*v, 1)).collect();
    parts.join(&format!(" {TIMES} "))
}

/// An area in square metres, with at most two decimals: `1.31 m²`.
pub fn area(m2: f64) -> String {
    format!("{} m²", number(m2, 2))
}

/// A volume in mm³ as cm³: two decimals below 100 cm³, one below
/// 1000 cm³, none above. `8.21 cm³`, `115.8 cm³`, `11 583 cm³`.
pub fn volume(mm3: f64) -> String {
    let cm3 = mm3 / 1000.0;
    let decimals = match cm3.abs() {
        v if v < 100.0 => 2,
        v if v < 1000.0 => 1,
        _ => 0,
    };
    format!("{} cm³", number(cm3, decimals))
}

/// The text of a unit: `m2` gives `m²`, `cm3` gives `cm³`. Another unit
/// stays.
pub fn unit(name: &str) -> &str {
    match name {
        "mm2" => "mm²",
        "cm2" => "cm²",
        "m2" => "m²",
        "mm3" => "mm³",
        "cm3" => "cm³",
        "m3" => "m³",
        other => other,
    }
}

/// An amount with its unit. A length in `mm` is as `length` gives it.
/// Another amount has at most three decimals and the text of its unit:
/// `6.1 m²`, `180 pcs`.
pub fn amount(x: f64, unit_name: &str) -> String {
    if unit_name == "mm" {
        return length(x);
    }
    let n = number(x, 3);
    match unit(unit_name) {
        "" => n,
        u => format!("{n} {u}"),
    }
}

/// A text of data for the user: ` x ` after a digit becomes the sign
/// `TIMES`, so that `570.9 x 342.3` gives `570.9 × 342.3` and
/// `2 x Bolt M8` gives `2 × Bolt M8`. Another text stays.
pub fn times(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(" x ") {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        if head.ends_with(|c: char| c.is_ascii_digit()) {
            out.push(' ');
            out.push(TIMES);
            out.push(' ');
        } else {
            out.push_str(" x ");
        }
        rest = &tail[3..];
    }
    out.push_str(rest);
    out
}
