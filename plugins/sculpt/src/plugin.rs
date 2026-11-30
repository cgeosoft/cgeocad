//! The [`Plugin`] of the sculpt plugin.
//!
//! `reshape` gets `{ steps, facts, values, settings }`:
//!
//! - `steps`: the steps of this plugin in their order, each with `index` (its place in all steps of the object).
//!   A step with `off: true` does nothing.
//! - `facts`: the facts of the object. A part region uses the facts with that `name`, and their meshes from
//!   `shape_mesh`.
//! - `values`: the parameters of the object for the expressions.
//! - `settings`: `max_triangles`.
//!
//! The answer has the mesh, a finding for each step that did not work, and the report
//! `{ steps: [{ index, name, ok, short, text, points, triangles }] }` for the tab.

use crate::events;
use crate::expr::Vars;
use crate::mesh::Work;
use crate::region::Part;
use crate::step::{Outcome, run};
use cgeocad_plugin_api::{
    Analysis, Describe, Fact, Failure, Finding, Host, Level, Mesh, Plugin, Reshaped, Setting,
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The id of the plugin.
pub const ID: &str = "sculpt";

/// The sculpt plugin. It has no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sculpt;

/// The settings of the plugin. It reads no marks.
pub fn describe() -> Describe {
    Describe {
        settings: vec![Setting {
            key: "max_triangles".into(),
            label: "Most triangles of a step".into(),
            kind: "100000:100000:3000000".into(),
            unit: None,
            default: json!(1_000_000),
            option_texts: Vec::new(),
        }],
        kinds: Default::default(),
    }
}

/// The names for the expressions from the values of the parameters: numbers, and 1 or 0 for `true` or `false`.
pub fn vars_of(values: &Value) -> Vars {
    let mut out = Vars::new();
    for (k, v) in values.as_object().into_iter().flatten() {
        let x = match v {
            Value::Number(n) => n.as_f64(),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        };
        if let Some(x) = x.filter(|x| x.is_finite()) {
            out.insert(k.clone(), x);
        }
    }
    out
}

/// Moves a mesh by a matrix of 16 values in column order.
fn transformed(mut w: Work, m: &[f32]) -> Work {
    if m.len() != 16 {
        return w;
    }
    let m: Vec<f64> = m.iter().map(|&x| f64::from(x)).collect();
    for q in &mut w.p {
        let [x, y, z] = *q;
        *q = [
            m[0] * x + m[4] * y + m[8] * z + m[12],
            m[1] * x + m[5] * y + m[9] * z + m[13],
            m[2] * x + m[6] * y + m[10] * z + m[14],
        ];
    }
    // A mirror turns the triangles inside out.
    let det = m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2])
        + m[8] * (m[1] * m[6] - m[5] * m[2]);
    if det < 0.0 {
        for t in &mut w.t {
            t.swap(1, 2);
        }
    }
    w
}

fn fact_name(f: &Fact) -> Option<&str> {
    f.data.get("name").and_then(Value::as_str).map(str::trim)
}

/// The parts with one of the names, in the frame of the object.
fn parts_of(
    host: &mut dyn Host,
    facts: &[Fact],
    cache: &mut HashMap<String, Work>,
    names: &[String],
) -> Result<Vec<Part>, String> {
    let mut out = Vec::new();
    for name in names {
        let mine: Vec<&Fact> = (facts.iter())
            .filter(|f| fact_name(f).is_some_and(|n| n.eq_ignore_ascii_case(name)))
            .filter(|f| !f.shape.is_empty())
            .collect();
        if mine.is_empty() {
            let mut known: Vec<&str> = facts.iter().filter_map(fact_name).filter(|n| !n.is_empty()).collect();
            known.sort_unstable();
            known.dedup();
            let list = if known.is_empty() {
                "The object has no named parts: name a part in the .scad file with cgeocad_part(\"Name\")".to_string()
            } else {
                format!("Its parts: {}", known.join(", "))
            };
            return Err(format!("the object has no part `{name}`. {list}"));
        }
        for f in mine {
            if !cache.contains_key(&f.shape) {
                let m = host.shape_mesh(&f.shape).map_err(|e| {
                    format!(
                        "the part `{name}` has no mesh ({}). A part inside a boolean of the model, for example \
                         an intersection around cgeocad_part, has no mesh of its own: put the boolean inside the part",
                        e.text.trim_end_matches('.')
                    )
                })?;
                cache.insert(f.shape.clone(), Work::from_api(&m));
            }
            let mesh = cache.get(&f.shape).cloned().unwrap_or_default();
            if let Some(p) = Part::new(transformed(mesh, &f.matrix)) {
                out.push(p);
            }
        }
    }
    Ok(out)
}

fn count(n: usize) -> String {
    let t = n.to_string();
    let mut out = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn warning(code: &str, text: String) -> Finding {
    Finding {
        level: Level::Warning,
        code: code.into(),
        text,
        facts: Vec::new(),
    }
}

/// Runs the steps on a mesh. See the module docs for the input and the answer.
pub fn reshape(host: &mut dyn Host, mesh: &Mesh, input: &Value) -> Result<Reshaped, Failure> {
    let steps = input.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    let facts: Vec<Fact> = (input.get("facts").and_then(Value::as_array).into_iter().flatten())
        .filter_map(|f| serde_json::from_value(f.clone()).ok())
        .collect();
    let vars = vars_of(input.get("values").unwrap_or(&Value::Null));
    let max = (input.get("settings").and_then(|s| s.get("max_triangles")))
        .and_then(Value::as_f64)
        .unwrap_or(1_000_000.0)
        .clamp(1000.0, 10_000_000.0) as usize;
    let mut work = Work::from_api(mesh);
    let mut cache = HashMap::new();
    let mut findings = Vec::new();
    let mut report = Vec::new();
    for (k, step) in steps.iter().enumerate() {
        if !host.progress(k as f32 / steps.len().max(1) as f32) {
            return Err(Failure::new("cancelled", "The build was cancelled."));
        }
        let index = step.get("index").and_then(Value::as_u64).unwrap_or(k as u64);
        let name = step.get("name").and_then(Value::as_str).unwrap_or("Step").to_string();
        let label = format!("Step {} ({name})", index + 1);
        if step.get("off").and_then(Value::as_bool) == Some(true) {
            report.push(json!({ "index": index, "name": name, "ok": true, "short": "Off", "text": "" }));
            continue;
        }
        let mut parts = |names: &[String]| parts_of(host, &facts, &mut cache, names);
        let (ok, short, text, outcome) = match run(step, &mut work, &mut parts, &vars, max) {
            Ok(o) if o.triangles == 0 => {
                let t = format!("{label}: the region has no triangles. The step does not change the mesh.");
                findings.push(warning("sculpt-empty", t.clone()));
                (false, "Empty region".to_string(), t, o)
            }
            Ok(o) => {
                if o.refined.limited {
                    findings.push(Finding {
                        level: Level::Note,
                        code: "sculpt-detail".into(),
                        text: format!(
                            "{label}: the detail stopped at {} triangles. Make the detail larger.",
                            count(max)
                        ),
                        facts: Vec::new(),
                    });
                }
                let t = format!("{label}: {} points moved, {} triangles.", count(o.points), count(o.triangles));
                (true, format!("{} points", count(o.points)), t, o)
            }
            Err(e) => {
                let t = format!("{label}: {e}. The step does not change the mesh.");
                findings.push(warning("sculpt-step", t.clone()));
                (false, "Error".to_string(), t, Outcome::default())
            }
        };
        report.push(json!({
            "index": index, "name": name, "ok": ok, "short": short, "text": text,
            "points": outcome.points, "triangles": outcome.triangles,
        }));
    }
    Ok(Reshaped {
        mesh: work.to_api(),
        findings,
        report: json!({ "steps": report }),
    })
}

impl Plugin for Sculpt {
    fn describe(&mut self) -> Value {
        describe().to_value()
    }

    fn analyze(&mut self, _: &mut dyn Host, _: &[Fact], _: &Value) -> Result<Analysis, Failure> {
        Ok(Analysis::default())
    }

    fn panel(&mut self, _: &mut dyn Host, id: &str, state: &Value) -> Result<Value, Failure> {
        events::panel(id, state)
    }

    fn event(
        &mut self,
        _: &mut dyn Host,
        id: &str,
        event: &Value,
        state: &Value,
    ) -> Result<Value, Failure> {
        events::event(id, event, state)
    }

    fn act(&mut self, _: &mut dyn Host, id: &str, _: &Value) -> Result<Value, Failure> {
        Err(Failure::new("unknown-action", format!("This plugin has no action `{id}`.")))
    }

    fn document(&mut self, _: &mut dyn Host, id: &str, _: &Value) -> Result<Value, Failure> {
        Err(Failure::new("unknown-document", format!("This plugin has no document `{id}`.")))
    }

    fn reshape(&mut self, host: &mut dyn Host, mesh: &Mesh, input: &Value) -> Result<Reshaped, Failure> {
        reshape(host, mesh, input)
    }
}
