//! The ready steps of the tab and of the guide: a name and a list of operations. The values are relative to the
//! size of the region, so a preset fits a small knob and a large roof.

use serde_json::{Value, json};

/// The id and the title of each preset.
pub const PRESETS: [(&str, &str); 10] = [
    ("mushroom", "Mushroom cap"),
    ("dome", "Dome"),
    ("onion", "Onion dome"),
    ("round", "Round"),
    ("smooth", "Smooth"),
    ("inflate", "Inflate"),
    ("twist", "Twist"),
    ("bend", "Bend"),
    ("taper", "Taper"),
    ("rough", "Rough surface"),
];

/// The operations of a preset.
pub fn ops(id: &str) -> Option<Value> {
    Some(match id {
        "mushroom" => json!([
            { "op": "cast", "shape": "dome", "fit": "outside" },
            { "op": "flare", "profile": [[0, 1], [0.2, 1.2], [0.55, 1.1], [1, 1]] },
            { "op": "smooth", "times": 2 },
        ]),
        "dome" => json!([{ "op": "cast", "shape": "dome" }]),
        "onion" => json!([
            { "op": "cast", "shape": "dome" },
            { "op": "flare", "profile": [[0, 1], [0.3, 1.25], [0.75, 0.5], [1, 0.05]] },
            { "op": "smooth", "times": 2 },
        ]),
        "round" => json!([
            { "op": "cast", "shape": "sphere", "amount": 0.6 },
            { "op": "smooth", "times": 3 },
        ]),
        "smooth" => json!([{ "op": "smooth", "times": 8 }]),
        "inflate" => json!([
            { "op": "inflate", "amount": "rsize / 15" },
            { "op": "smooth", "times": 2 },
        ]),
        "twist" => json!([{ "op": "twist", "angle": 90 }]),
        "bend" => json!([{ "op": "bend", "angle": 30 }]),
        "taper" => json!([{ "op": "flare", "profile": [[0, 1], [1, 0.6]] }]),
        "rough" => json!([{ "op": "noise", "amount": "rsize / 80", "size": "rsize / 12" }]),
        _ => return None,
    })
}

/// A new step of a preset on a part (or on the whole object for `None`).
pub fn step(id: &str, part: Option<&str>) -> Option<Value> {
    let title = PRESETS.iter().find(|p| p.0 == id)?.1;
    let mut s = json!({ "name": title, "ops": ops(id)? });
    if let Some(p) = part.filter(|p| !p.is_empty()) {
        s["on"] = json!({ "part": p });
        s["name"] = json!(format!("{title} on {p}"));
    }
    Some(s)
}
