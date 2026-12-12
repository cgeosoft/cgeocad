use super::*;

// ------------------------------------------------------------------ storage
//
// The Optimize values of a model go to `models.json` (see `app/state.rs`)
// under the key "optimize":
//
// { "area": [250, 220, 270], "gap": 10, "only": "Part 2", "plate": 0,
//   "fixes": { "teardrops": true, "bridges": false, "hole_above": "stepped",
//              "sacrificial_layers": 2, "chamfer": true, "chamfer_mm": 0.4,
//              "brim": false, "brim_w": 5, "brim_gap": 1,
//              "ears": false, "ear_d": 15, "ear_min": 100,
//              "hole_size": false, "hole_add": 0.2 },
//   "parts": { "Part 1": { "include": true,
//                          "orient": "face", "down": [0, 1, 0], "turns": 1,
//                          "split": { "joint": "dovetail", "cuts": [[0, 150]],
//                                     "clearance": 0.2, ... } } } }

use serde_json::{Map, Value as Json, json};

fn f32_of(v: Option<&Json>) -> Option<f32> {
    v.and_then(Json::as_f64).map(|x| x as f32)
}

fn vec3_of(v: Option<&Json>) -> Option<Vec3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some(Vec3::new(
        f32_of(a.first())?,
        f32_of(a.get(1))?,
        f32_of(a.get(2))?,
    ))
}

/// `x` as a JSON number with at most 4 decimals, so that 0.4 stays 0.4 and
/// does not become 0.4000000059604645.
fn r4(x: f32) -> f64 {
    (x as f64 * 1e4).round() / 1e4
}

fn fixes_json(f: &fixes::Settings) -> Json {
    json!({
        "teardrops": f.teardrops,
        "bridges": f.bridges,
        "hole_above": f.hole_above.name(),
        "sacrificial_layers": f.sacrificial_layers,
        "chamfer": f.chamfer,
        "chamfer_mm": r4(f.chamfer_mm),
        "brim": f.brim,
        "brim_w": r4(f.brim_w),
        "brim_gap": r4(f.brim_gap),
        "ears": f.ears,
        "ear_d": r4(f.ear_d),
        "ear_min": r4(f.ear_min),
        "hole_size": f.hole_size,
        "hole_add": r4(f.hole_add),
    })
}

fn fixes_of(v: &Json) -> fixes::Settings {
    let mut f = fixes::Settings::default();
    let b = |k: &str, d: bool| v.get(k).and_then(Json::as_bool).unwrap_or(d);
    f.teardrops = b("teardrops", f.teardrops);
    f.bridges = b("bridges", f.bridges);
    f.chamfer = b("chamfer", f.chamfer);
    f.brim = b("brim", f.brim);
    f.ears = b("ears", f.ears);
    f.hole_size = b("hole_size", f.hole_size);
    if let Some(h) = v
        .get("hole_above")
        .and_then(Json::as_str)
        .and_then(fixes::HoleAbove::from_name)
    {
        f.hole_above = h;
    }
    if let Some(n) = v.get("sacrificial_layers").and_then(Json::as_u64) {
        f.sacrificial_layers = (n as u32).clamp(1, 10);
    }
    let clamp = |k: &str, d: f32, lo: f32, hi: f32| {
        f32_of(v.get(k))
            .filter(|x| x.is_finite())
            .map_or(d, |x| x.clamp(lo, hi))
    };
    f.chamfer_mm = clamp("chamfer_mm", f.chamfer_mm, 0.0, 2.0);
    f.brim_w = clamp("brim_w", f.brim_w, 0.0, 20.0);
    f.brim_gap = clamp("brim_gap", f.brim_gap, 0.2, 5.0);
    f.ear_d = clamp("ear_d", f.ear_d, 5.0, 30.0);
    f.ear_min = clamp("ear_min", f.ear_min, 20.0, 300.0);
    f.hole_add = clamp("hole_add", f.hole_add, 0.0, 1.0);
    f
}

fn split_json(s: &split::Split) -> Json {
    let v = &s.values;
    json!({
        "joint": s.joint.name(),
        "cuts": s.cuts.iter().map(|c| json!([c.axis, r4(c.at)])).collect::<Vec<_>>(),
        "clearance": r4(v.clearance),
        "pin_d": r4(v.pin_d),
        "pin_depth": r4(v.pin_depth),
        "tab_root": r4(v.tab_root),
        "tab_tip": r4(v.tab_tip),
        "tab_depth": r4(v.tab_depth),
        "tab_pitch": r4(v.tab_pitch),
    })
}

fn split_of(v: &Json) -> Option<split::Split> {
    let joint = split::Joint::from_name(v.get("joint")?.as_str()?)?;
    let mut cuts = Vec::new();
    for c in v.get("cuts")?.as_array()? {
        let a = c.as_array()?;
        let axis = a.first()?.as_u64()? as usize;
        let at = f32_of(a.get(1))?;
        if axis > 2 || !at.is_finite() {
            return None;
        }
        cuts.push(split::Cut { axis, at });
    }
    if cuts.is_empty() {
        return None;
    }
    let mut values = split::JointValues::default();
    let set = |k: &str, x: &mut f32, lo: f32, hi: f32| {
        if let Some(n) = f32_of(v.get(k)).filter(|n| n.is_finite()) {
            *x = n.clamp(lo, hi);
        }
    };
    set("clearance", &mut values.clearance, 0.0, 2.0);
    set("pin_d", &mut values.pin_d, 1.0, 30.0);
    set("pin_depth", &mut values.pin_depth, 1.0, 50.0);
    set("tab_root", &mut values.tab_root, 1.0, 100.0);
    set("tab_tip", &mut values.tab_tip, 1.0, 100.0);
    set("tab_depth", &mut values.tab_depth, 1.0, 50.0);
    set("tab_pitch", &mut values.tab_pitch, 5.0, 500.0);
    Some(split::Split {
        cuts,
        joint,
        values,
    })
}

impl PartState {
    pub fn to_json(&self) -> Json {
        let mut m = Map::new();
        m.insert("include".into(), json!(self.include));
        let o = &self.orientation;
        match o.choice {
            orient::Choice::Model => {
                m.insert("orient".into(), json!("model"));
            }
            orient::Choice::Auto => {
                m.insert("orient".into(), json!("auto"));
            }
            orient::Choice::Face(d) => {
                m.insert("orient".into(), json!("face"));
                m.insert("down".into(), json!([r4(d.x), r4(d.y), r4(d.z)]));
            }
        }
        if !o.quarter_turns.is_multiple_of(4) {
            m.insert("turns".into(), json!(o.quarter_turns % 4));
        }
        if let Some(s) = &self.split {
            m.insert("split".into(), split_json(s));
        }
        Json::Object(m)
    }

    pub fn from_json(v: &Json) -> PartState {
        let mut p = PartState::default();
        if let Some(b) = v.get("include").and_then(Json::as_bool) {
            p.include = b;
        }
        p.orientation.choice = match v.get("orient").and_then(Json::as_str) {
            Some("model") => orient::Choice::Model,
            Some("face") => match vec3_of(v.get("down")) {
                Some(d) if d.length() > 0.5 => orient::Choice::Face(d.normalize()),
                _ => orient::Choice::Auto,
            },
            // Auto is the default. Version 0.7 stored no key for the model
            // rotation: these parts also get Auto.
            _ => orient::Choice::Auto,
        };
        p.orientation.quarter_turns = v.get("turns").and_then(Json::as_u64).unwrap_or(0) as u8 % 4;
        p.split = v.get("split").and_then(split_of);
        p
    }
}

impl State {
    pub fn to_json(&self) -> Json {
        let mut m = Map::new();
        m.insert(
            "area".into(),
            json!([r4(self.area.w), r4(self.area.d), r4(self.area.h)]),
        );
        m.insert("gap".into(), json!(r4(self.gap)));
        if let Some(o) = &self.only {
            m.insert("only".into(), json!(o));
        }
        m.insert("fixes".into(), fixes_json(&self.fixes));
        let parts: Map<String, Json> = self
            .parts
            .iter()
            .filter(|(_, p)| **p != PartState::default())
            .map(|(k, p)| (k.clone(), p.to_json()))
            .collect();
        if !parts.is_empty() {
            m.insert("parts".into(), Json::Object(parts));
        }
        if !self.not_printed.is_empty() {
            m.insert("not_printed".into(), json!(self.not_printed));
        }
        Json::Object(m)
    }

    /// The stored state, or a new state with `area` for values that are
    /// missing.
    pub fn from_json(v: &Json, area: Area) -> State {
        let mut s = State::new(area);
        if let Some(a) = v.get("area").and_then(Json::as_array)
            && let [w, d, h] = a.as_slice()
            && let (Some(w), Some(d), Some(h)) = (f32_of(Some(w)), f32_of(Some(d)), f32_of(Some(h)))
            && w > 0.0
            && d > 0.0
            && h > 0.0
        {
            s.area = Area { w, d, h };
        }
        if let Some(g) = f32_of(v.get("gap")).filter(|g| g.is_finite()) {
            s.gap = g.clamp(0.0, 100.0);
        }
        s.only = v.get("only").and_then(Json::as_str).map(str::to_string);
        if let Some(f) = v.get("fixes") {
            s.fixes = fixes_of(f);
        }
        if let Some(parts) = v.get("parts").and_then(Json::as_object) {
            for (k, p) in parts {
                s.parts.insert(k.clone(), PartState::from_json(p));
            }
        }
        if let Some(names) = v.get("not_printed").and_then(Json::as_array) {
            s.not_printed = (names.iter())
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect();
        }
        s
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../../suite/inline/src/optimize/pipeline/storage_tests.rs"]
mod storage_tests;
