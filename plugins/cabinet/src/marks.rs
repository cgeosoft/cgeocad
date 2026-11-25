//! How the plugin reads its marks. All mark kinds and data keys of `<cgeocad/cabinet.scad>` and of the core marks
//! that it reads are here, in one place.
//!
//! | Kind | Data keys |
//! |---|---|
//! | `cabinet/carcass` | `size` ([w, d, h]), `t`, `joint`, `style` |
//! | `cabinet/drawers`, `cabinet/trays` | `count`, `mount`, `slide`, `length`, `travel`, `inside`, `side` |
//! | `cabinet/cases` | `count`, `mount`, `case` ([length, height, thickness]) |
//! | `cabinet/drawer` | `index`, `width`, `depth`, `height`, `inside`, `side`, `slide`, `travel`, `pull` |
//! | `cabinet/tray` | `index`, `width`, `length`, `height`, `content`, `side`, `slide`, `travel` |
//! | `cabinet/door` | `index`, `size` ([w, t, h]), `hinges`, `side`, `style` |
//! | `hardware` (core) | `key`, `name`, `qty` |
//! | `part` (core) | `name`, `make`, `slide`, `length` (a slide part) |
//! | `unit`, `field` (core) | `id`; `id`, `key`, `type`, `default`, `value` |
//!
//! A value can be a JSON number, list or text: the host can give the text of the mark (`"550"`, `"[600, 500,
//! 700]"`). A drawer or a tray belongs to the nearest fill mark before it in the order of the facts, and a fill to
//! the nearest carcass before it. A fill belongs to the unit of the last `unit` or `field` mark before it (the
//! core writes them before the children of the unit) when the unit has the fields `count`, `pull` and `front`.

use cgeocad_plugin_api::Fact;
use serde_json::Value;

/// The kind of a carcass.
pub const CARCASS: &str = "cabinet/carcass";
/// The kind of a fill of drawers.
pub const DRAWERS: &str = "cabinet/drawers";
/// The kind of a fill of trays.
pub const TRAYS: &str = "cabinet/trays";
/// The kind of a fill of cases.
pub const CASES: &str = "cabinet/cases";
/// The kind of one drawer.
pub const DRAWER: &str = "cabinet/drawer";
/// The kind of one tray.
pub const TRAY: &str = "cabinet/tray";
/// The kind of one door.
pub const DOOR: &str = "cabinet/door";
/// The core kind of a hardware row.
pub const HARDWARE: &str = "hardware";
/// The core kind of a part.
pub const PART: &str = "part";
/// The core kind of a unit.
pub const UNIT: &str = "unit";
/// The core kind of a field of a unit.
pub const FIELD: &str = "field";

/// The fields of a cabinet unit.
pub const UNIT_FIELDS: [&str; 3] = ["count", "pull", "front"];

/// The hardware keys of the joints and of the fittings that the analysis counts. A `*` at the end matches all.
pub const FASTENERS: [&str; 5] = [
    "screw-*",
    "confirmat-*",
    "dowel-*",
    "shelf-pin-*",
    "hinge-*",
];

/// The key of the cup hinge in the hardware marks.
pub const HINGE_KEY: &str = "hinge-cup-35";

/// A number from a JSON number or a text.
pub fn num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
    .filter(|x| x.is_finite())
}

/// A list of numbers from a JSON list or a text `[a, b, c]`.
pub fn nums(v: Option<&Value>) -> Vec<f64> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| num(Some(x))).collect(),
        Some(Value::String(s)) => s
            .trim_matches(|c| c == '[' || c == ']' || c == ' ')
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect(),
        _ => Vec::new(),
    }
}

/// A text from a JSON text or number.
pub fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn get(f: &Fact, k: &str) -> f64 {
    num(f.data.get(k)).unwrap_or(0.0)
}

fn txt(f: &Fact, k: &str) -> String {
    text(f.data.get(k))
}

/// A carcass.
#[derive(Clone, Debug, PartialEq)]
pub struct Carcass {
    /// The fact.
    pub fact: u32,
    /// Outside width, depth and height in mm.
    pub size: [f64; 3],
    /// The joint: `screws`, `confirmat` or `dowels`.
    pub joint: String,
}

/// One drawer or tray: a box on slides, or a plate on slides.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawer {
    /// The fact.
    pub fact: u32,
    /// The number from 1, the lowest first.
    pub index: u32,
    /// The width of the box or the plate in mm.
    pub width: f64,
    /// The length of the box (the slide length) or of the plate in mm.
    pub depth: f64,
    /// The height in mm.
    pub height: f64,
    /// The pull type of a drawer. Empty for a tray.
    pub pull: String,
}

/// A fill of drawers, trays or cases.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    /// The fact.
    pub fact: u32,
    /// The kind of the mark.
    pub kind: String,
    /// The number of rows that fit.
    pub count: u32,
    /// The mount: `hole`, `wood` or `none`.
    pub mount: String,
    /// The slide type. Empty for cases.
    pub slide: String,
    /// The slide length in mm.
    pub length: f64,
    /// The travel of the slide in mm.
    pub travel: f64,
    /// The inside width between the faces that hold the slides, in mm.
    pub inside: f64,
    /// The gap of the slide on each side of the box, in mm.
    pub side: f64,
    /// The carcass before the fill, if one.
    pub carcass: Option<usize>,
    /// The unit of the fill, if one.
    pub unit: Option<String>,
    /// The drawers or trays of the fill.
    pub boxes: Vec<Drawer>,
}

/// A door.
#[derive(Clone, Debug, PartialEq)]
pub struct Door {
    /// The fact.
    pub fact: u32,
    /// Width, thickness and height in mm.
    pub size: [f64; 3],
    /// The number of hinges of the mark.
    pub hinges: u32,
}

/// A hardware row of a mark.
#[derive(Clone, Debug, PartialEq)]
pub struct Hardware {
    /// The fact.
    pub fact: u32,
    /// The key.
    pub key: String,
    /// The name.
    pub name: String,
    /// The quantity.
    pub qty: f64,
}

/// A field of a unit.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The key.
    pub key: String,
    /// The type text: `"1:1:8"`, `"a,b"`, `"bool"` or `"text"`.
    pub kind: String,
    /// The value now.
    pub value: Value,
}

/// A unit with its fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// The id.
    pub id: String,
    /// The fields.
    pub fields: Vec<Field>,
}

impl Unit {
    /// The value of a field.
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.fields.iter().find(|f| f.key == key).map(|f| &f.value)
    }

    /// `true` when the unit has the fields of a cabinet fill.
    pub fn is_cabinet(&self) -> bool {
        UNIT_FIELDS
            .iter()
            .all(|k| self.fields.iter().any(|f| f.key == *k))
    }
}

/// A slide part (core `part` mark with the key `slide`).
#[derive(Clone, Debug, PartialEq)]
pub struct SlidePart {
    /// The fact.
    pub fact: u32,
    /// The slide type.
    pub slide: String,
    /// The length in mm.
    pub length: f64,
}

/// All marks that the plugin reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// The carcasses.
    pub carcasses: Vec<Carcass>,
    /// The fills.
    pub fills: Vec<Fill>,
    /// The doors.
    pub doors: Vec<Door>,
    /// The hardware rows.
    pub hardware: Vec<Hardware>,
    /// The cabinet units.
    pub units: Vec<Unit>,
    /// The slide parts.
    pub slides: Vec<SlidePart>,
}

fn three(v: Vec<f64>) -> [f64; 3] {
    [
        v.first().copied().unwrap_or(0.0),
        v.get(1).copied().unwrap_or(0.0),
        v.get(2).copied().unwrap_or(0.0),
    ]
}

/// Reads the marks of the facts, in the order of the facts.
pub fn read(facts: &[Fact]) -> Marks {
    let mut m = Marks::default();
    let mut order: Vec<&Fact> = facts.iter().collect();
    order.sort_by_key(|f| f.id);
    let mut last_unit: Option<String> = None;
    for f in order {
        match f.kind.as_str() {
            CARCASS => m.carcasses.push(Carcass {
                fact: f.id,
                size: three(nums(f.data.get("size"))),
                joint: txt(f, "joint"),
            }),
            DRAWERS | TRAYS | CASES => {
                let unit = last_unit.take();
                m.fills.push(Fill {
                    fact: f.id,
                    kind: f.kind.clone(),
                    count: get(f, "count").max(0.0) as u32,
                    mount: txt(f, "mount"),
                    slide: txt(f, "slide"),
                    length: get(f, "length"),
                    travel: get(f, "travel"),
                    inside: get(f, "inside"),
                    side: get(f, "side"),
                    carcass: m.carcasses.len().checked_sub(1),
                    unit,
                    boxes: Vec::new(),
                })
            }
            DRAWER | TRAY => {
                let depth = if f.kind == DRAWER { "depth" } else { "length" };
                if let Some(fill) = m.fills.last_mut() {
                    fill.boxes.push(Drawer {
                        fact: f.id,
                        index: get(f, "index") as u32,
                        width: get(f, "width"),
                        depth: get(f, depth),
                        height: get(f, "height"),
                        pull: txt(f, "pull"),
                    });
                }
            }
            DOOR => m.doors.push(Door {
                fact: f.id,
                size: three(nums(f.data.get("size"))),
                hinges: get(f, "hinges") as u32,
            }),
            HARDWARE => m.hardware.push(Hardware {
                fact: f.id,
                key: txt(f, "key"),
                name: txt(f, "name"),
                qty: num(f.data.get("qty")).unwrap_or(1.0),
            }),
            PART if f.data.get("slide").is_some() => m.slides.push(SlidePart {
                fact: f.id,
                slide: txt(f, "slide"),
                length: get(f, "length"),
            }),
            UNIT | FIELD => {
                let id = txt(f, "id");
                let at = match m.units.iter().position(|u| u.id == id) {
                    Some(i) => i,
                    None => {
                        m.units.push(Unit {
                            id: id.clone(),
                            fields: Vec::new(),
                        });
                        m.units.len() - 1
                    }
                };
                if f.kind == FIELD {
                    m.units[at].fields.push(Field {
                        key: txt(f, "key"),
                        kind: txt(f, "type"),
                        value: f
                            .data
                            .get("value")
                            .or(f.data.get("default"))
                            .cloned()
                            .unwrap_or(Value::Null),
                    });
                }
                last_unit = Some(id);
            }
            _ => {}
        }
    }
    m.units.retain(Unit::is_cabinet);
    let ids: Vec<String> = m.units.iter().map(|u| u.id.clone()).collect();
    for fill in &mut m.fills {
        if fill.unit.as_ref().is_some_and(|u| !ids.contains(u)) {
            fill.unit = None;
        }
    }
    m
}

/// `true` when a hardware key matches one of `FASTENERS`.
pub fn counted(key: &str) -> bool {
    FASTENERS.iter().any(|p| match p.strip_suffix('*') {
        Some(start) => key.starts_with(start),
        None => key == *p,
    })
}

/// How far a pull stands out of the front, in mm (`cgeocad_cabinet_pull_depth`).
pub fn pull_depth(kind: &str) -> f64 {
    match kind {
        "bar" => 30.0,
        "edge" => 20.0,
        _ => 0.0,
    }
}

/// The hinges of a door of height `h` mm, as the library places them: 2 up to 900 mm, 3 up to 1600, 4 up to 2000,
/// else 5.
pub fn hinges_for(h: f64) -> u32 {
    if h <= 900.0 {
        2
    } else if h <= 1600.0 {
        3
    } else if h <= 2000.0 {
        4
    } else {
        5
    }
}

/// The open drawers of a `pull` value: whole numbers in a text such as `"1, 3"`, a list or a number.
pub fn open_list(v: Option<&Value>) -> Vec<u32> {
    let mut out: Vec<u32> = match v {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| num(Some(x)))
            .map(|x| x as u32)
            .collect(),
        Some(Value::Number(n)) => n.as_f64().map(|x| vec![x as u32]).unwrap_or_default(),
        Some(Value::String(s)) => s
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|x| x.parse().ok())
            .collect(),
        _ => Vec::new(),
    };
    out.sort_unstable();
    out.dedup();
    out
}

/// The text of a list of open drawers, as the library reads it: `"1,3"`.
pub fn open_text(list: &[u32]) -> String {
    list.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}
