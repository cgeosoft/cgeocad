//! The analysis of the cabinet marks: clearance, travel, hardware rows and findings.

use crate::marks::{self, Fill, HINGE_KEY, Marks, counted, hinges_for, pull_depth};
use cgeocad_plugin_api::{Analysis, Fact, Finding, Level, Make, PartRow};
use serde_json::Value;

/// The free length that a slide needs behind it in the carcass, in mm (`extra` of the slide data).
pub const SLIDE_EXTRA: f64 = 3.0;

/// The settings of the plugin: `{ "front_room": mm, "side_tolerance": mm }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// The free room in front of the cabinet in mm. 0: not known, no check.
    pub front_room: f64,
    /// How far the gap of a drawer side can be from the side value of its slide, in mm.
    pub side_tolerance: f64,
}

impl Settings {
    /// Reads the settings object. Missing or bad values get the default.
    pub fn from_value(v: &Value) -> Settings {
        let n = |k: &str| {
            v.get(k)
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x >= 0.0)
        };
        Settings {
            front_room: n("front_room").unwrap_or(0.0),
            side_tolerance: n("side_tolerance").unwrap_or(1.0),
        }
    }
}

/// Text of a length in mm, without zeros at the end.
pub fn mm(x: f64) -> String {
    let s = format!("{x:.1}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn warn(code: &str, text: String, facts: Vec<u32>) -> Finding {
    Finding {
        level: Level::Warning,
        code: code.into(),
        text,
        facts,
    }
}

fn note(code: &str, text: String, facts: Vec<u32>) -> Finding {
    Finding {
        level: Level::Note,
        code: code.into(),
        text,
        facts,
    }
}

fn what(fill: &Fill) -> &'static str {
    if fill.kind == marks::TRAYS {
        "Tray"
    } else {
        "Drawer"
    }
}

/// Clearance: each box against the inside width less two side values, and the slide against the carcass depth.
fn clearance(m: &Marks, s: &Settings, out: &mut Vec<Finding>) {
    for fill in m.fills.iter().filter(|f| f.kind != marks::CASES) {
        let want = fill.inside - 2.0 * fill.side;
        for b in &fill.boxes {
            let label = format!("{} {}", what(fill), b.index);
            if b.width > want + s.side_tolerance {
                out.push(warn(
                    "box-wide",
                    format!(
                        "{label} is {} mm wide. The inside of {} mm less 2 x {} mm for the slides leaves {} mm.",
                        mm(b.width),
                        mm(fill.inside),
                        mm(fill.side),
                        mm(want)
                    ),
                    vec![b.fact, fill.fact],
                ));
            } else if fill.kind == marks::DRAWERS && b.width < want - s.side_tolerance {
                out.push(warn(
                    "box-narrow",
                    format!(
                        "{label} is {} mm wide. The slides need {} mm: the gap on each side is too large.",
                        mm(b.width),
                        mm(want)
                    ),
                    vec![b.fact, fill.fact],
                ));
            }
        }
        if let Some(c) = fill.carcass.and_then(|i| m.carcasses.get(i))
            && fill.length > 0.0
            && fill.length + SLIDE_EXTRA > c.size[1] + 0.01
        {
            out.push(warn(
                "slide-depth",
                format!(
                    "A slide of {} mm needs a depth of {} mm. The carcass is {} mm deep.",
                    mm(fill.length),
                    mm(fill.length + SLIDE_EXTRA),
                    mm(c.size[1])
                ),
                vec![fill.fact, c.fact],
            ));
        }
    }
}

/// Travel: the travel against the slide length and the box, and the room in front of the cabinet.
fn travel(m: &Marks, s: &Settings, out: &mut Vec<Finding>) {
    for fill in m
        .fills
        .iter()
        .filter(|f| f.kind != marks::CASES && f.length > 0.0)
    {
        let ids: Vec<u32> = std::iter::once(fill.fact)
            .chain(fill.boxes.iter().map(|b| b.fact))
            .collect();
        if fill.travel > fill.length + 0.5 {
            out.push(warn(
                "travel-long",
                format!(
                    "The travel of {} mm is more than the slide length of {} mm.",
                    mm(fill.travel),
                    mm(fill.length)
                ),
                ids.clone(),
            ));
        } else if fill.travel < 0.7 * fill.length {
            out.push(note(
                "travel-part",
                format!(
                    "The slides open {} of {} mm. The back of each {} stays in the cabinet.",
                    mm(fill.travel),
                    mm(fill.length),
                    what(fill).to_lowercase()
                ),
                ids.clone(),
            ));
        }
        if s.front_room > 0.0 {
            for b in &fill.boxes {
                let need = fill.travel + pull_depth(&b.pull);
                if need > s.front_room {
                    out.push(warn(
                        "travel-room",
                        format!(
                            "{} {} needs {} mm in front of the cabinet when it is open. The room is {} mm.",
                            what(fill),
                            b.index,
                            mm(need),
                            mm(s.front_room)
                        ),
                        vec![b.fact, fill.fact],
                    ));
                }
            }
        }
    }
    if s.front_room > 0.0 {
        for d in m.doors.iter().filter(|d| d.size[0] > s.front_room) {
            out.push(warn(
                "door-room",
                format!(
                    "A door of {} mm needs {} mm in front of the cabinet to open. The room is {} mm.",
                    mm(d.size[0]),
                    mm(d.size[0]),
                    mm(s.front_room)
                ),
                vec![d.fact],
            ));
        }
    }
}

/// Hinges: each door has the hinges of its height, and the hinge rows agree with the doors.
fn hinges(m: &Marks, out: &mut Vec<Finding>) {
    for d in &m.doors {
        let want = hinges_for(d.size[2]);
        if d.hinges != want {
            out.push(warn(
                "hinge-count",
                format!(
                    "A door of {} mm height needs {want} hinges. It has {}.",
                    mm(d.size[2]),
                    d.hinges
                ),
                vec![d.fact],
            ));
        }
    }
    let rows: Vec<_> = m.hardware.iter().filter(|h| h.key == HINGE_KEY).collect();
    let marked: f64 = rows.iter().map(|h| h.qty).sum();
    let want: u32 = m.doors.iter().map(|d| hinges_for(d.size[2])).sum();
    if !rows.is_empty() && (marked - want as f64).abs() > 0.01 {
        out.push(warn(
            "hinge-rows",
            format!(
                "The hardware rows have {} hinges. The doors need {want}.",
                mm(marked)
            ),
            rows.iter().map(|h| h.fact).collect(),
        ));
    }
}

/// The rows of the hardware: slides in pairs, hinges by door height, and the fasteners of the marks.
pub fn rows(m: &Marks) -> Vec<PartRow> {
    let mut out: Vec<PartRow> = Vec::new();
    for fill in m
        .fills
        .iter()
        .filter(|f| !f.slide.is_empty() && f.count > 0)
    {
        let key = format!("cabinet/slide-pair/{}/{}", fill.slide, mm(fill.length));
        let parts = m
            .slides
            .iter()
            .filter(|p| p.slide == fill.slide && (p.length - fill.length).abs() < 0.01)
            .map(|p| p.fact);
        match out.iter_mut().find(|r| r.key == key) {
            Some(r) => {
                r.qty += fill.count as f64;
                r.facts.push(fill.fact);
            }
            None => out.push(PartRow {
                key,
                label: format!("Drawer slides, {}, pair", fill.slide),
                size: format!("{} mm", mm(fill.length)),
                qty: fill.count as f64,
                make: Make::Buy,
                uses: Vec::new(),
                facts: std::iter::once(fill.fact).chain(parts).collect(),
            }),
        }
    }
    if !m.doors.is_empty() {
        let facts = m
            .doors
            .iter()
            .map(|d| d.fact)
            .chain(
                m.hardware
                    .iter()
                    .filter(|h| h.key == HINGE_KEY)
                    .map(|h| h.fact),
            )
            .collect();
        out.push(PartRow {
            key: HINGE_KEY.into(),
            label: "Hinge, cup 35 mm".into(),
            size: String::new(),
            qty: m.doors.iter().map(|d| hinges_for(d.size[2]) as f64).sum(),
            make: Make::Buy,
            uses: Vec::new(),
            facts,
        });
    }
    for h in m
        .hardware
        .iter()
        .filter(|h| counted(&h.key) && h.key != HINGE_KEY)
    {
        match out.iter_mut().find(|r| r.key == h.key) {
            Some(r) => {
                r.qty += h.qty;
                r.facts.push(h.fact);
            }
            None => out.push(PartRow {
                key: h.key.clone(),
                label: h.name.clone(),
                size: String::new(),
                qty: h.qty,
                make: Make::Buy,
                uses: Vec::new(),
                facts: vec![h.fact],
            }),
        }
    }
    out
}

/// The result of `analyze`.
pub fn analyze(facts: &[Fact], settings: &Settings) -> Analysis {
    let m = marks::read(facts);
    let mut findings = Vec::new();
    clearance(&m, settings, &mut findings);
    travel(&m, settings, &mut findings);
    hinges(&m, &mut findings);
    Analysis {
        rows: rows(&m),
        findings,
        overlays: Vec::new(),
    }
}
