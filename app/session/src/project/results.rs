//! Results over the whole project: the facts of all visible objects for
//! the plugins, the parts list (rows joined, each row keeps its objects),
//! the checks, one beam plan for the project or for one object, and
//! the compare of the parts of two scenes of one object.

use crate::project::{Note, ProjectSession};
use anyhow::{Context, Result, bail};
use cgeocad_model_tree::{Finding, Level};
use cgeocad_openscad::Config;
use cgeocad_parts_list::JoinedRow;
use cgeocad_plugin_host::api::Fact;
use cgeocad_plugin_host::{ModelInput, PluginHost, core_rows, facts_from_model, join_objects};
use cgeocad_scene::compare::{compare_parts, warning};
use cgeocad_scene::resolve::Visible;
use serde_json::{Value as Json, json};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The facts of the visible objects in one list.
#[derive(Clone, Debug, Default)]
pub struct ProjectFacts {
    /// The facts. The ids of each object after the first move up (see
    /// `cgeocad_plugin_host::join_objects`). The matrices are in world
    /// coordinates.
    pub facts: Vec<Fact>,
    /// For each object with facts: its id and the first id of its facts.
    pub offsets: Vec<(String, u32)>,
}

impl ProjectFacts {
    /// The object and the fact id in its model of a joined fact id.
    pub fn owner(&self, fact: u32) -> Option<(&str, u32)> {
        (self.offsets.iter().rev())
            .find(|(_, start)| *start <= fact)
            .map(|(id, start)| (id.as_str(), fact - start))
    }
}

/// A check of the project with its object.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectCheck {
    /// The object, or `None` for the project.
    pub object: Option<String>,
    /// `core` for the checks of the model, a plugin id, or `project`.
    pub source: String,
    pub finding: Finding,
}

/// The parts list of the project.
#[derive(Clone, Debug, Default)]
pub struct ProjectList {
    /// The joined rows in the groups buy, cut, print and own.
    pub rows: Vec<JoinedRow>,
    /// Problems of marks with bad data and notes of the plugin host.
    pub notes: Vec<String>,
}

impl ProjectList {
    /// The total quantity of each row key.
    pub fn quantities(&self) -> Vec<(String, f64)> {
        self.rows.iter().map(|r| (r.key.clone(), r.qty)).collect()
    }
}

/// Multiplies two matrices of 16 values in column order: `a * b`.
fn mul(a: &[f64; 16], b: &[f32]) -> Vec<f32> {
    let mut out = vec![0f32; 16];
    if b.len() != 16 {
        return b.to_vec();
    }
    for c in 0..4 {
        for r in 0..4 {
            out[c * 4 + r] = (0..4)
                .map(|k| a[k * 4 + r] * b[c * 4 + k] as f64)
                .sum::<f64>() as f32;
        }
    }
    out
}

impl ProjectSession {
    fn facts_of(
        &mut self,
        cfg: &Config,
        list: &[Visible],
        cancel: &Arc<AtomicBool>,
    ) -> Result<ProjectFacts> {
        let mut per = Vec::new();
        let mut ids = Vec::new();
        for v in list {
            let b = self
                .build_visible(cfg, v, cancel)
                .with_context(|| format!("the object `{}`", v.id))?;
            let Some(model) = &b.model else { continue };
            let mut facts = facts_from_model(model, Some(&b.sizes), &v.id);
            for f in &mut facts {
                f.matrix = mul(&v.matrix, &f.matrix);
            }
            ids.push((
                v.id.clone(),
                facts.iter().map(|f| f.id + 1).max().unwrap_or(0),
            ));
            per.push(facts);
        }
        let mut offsets = Vec::new();
        let mut at = 0;
        for (id, n) in ids {
            offsets.push((id, at));
            at += n;
        }
        Ok(ProjectFacts {
            facts: join_objects(per),
            offsets,
        })
    }

    /// The facts of the visible objects of the active scene, or of one
    /// object.
    pub fn facts(
        &mut self,
        cfg: &Config,
        object: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<ProjectFacts> {
        let list = self.visible(object)?;
        self.facts_of(cfg, &list, cancel)
    }

    fn visible(&self, object: Option<&str>) -> Result<Vec<Visible>> {
        let all = self.objects();
        match object {
            None => Ok(all),
            Some(id) => match all.into_iter().find(|v| v.id == id) {
                Some(v) => Ok(vec![v]),
                None => bail!("the scene has no visible object `{id}`"),
            },
        }
    }

    /// A plugin host with the included plugins, updated with the facts.
    pub fn analyzed_host(
        &mut self,
        cfg: &Config,
        object: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(PluginHost, ProjectFacts)> {
        let facts = self.facts(cfg, object, cancel)?;
        let mut host = self.plugin_host(object);
        host.update(ModelInput {
            core_rows: core_rows(&facts.facts).rows,
            facts: facts.facts.clone(),
            core_findings: Vec::new(),
            today: None,
        });
        Ok((host, facts))
    }

    /// The parts list of the visible objects (`object`: of one object):
    /// the rows of the core and of the included plugins, joined.
    pub fn parts_list(
        &mut self,
        cfg: &Config,
        object: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<ProjectList> {
        let (host, facts) = self.analyzed_host(cfg, object, cancel)?;
        let merged = host.merged();
        let rows = cgeocad_parts_list::groups(&cgeocad_parts_list::join(&merged.rows))
            .into_iter()
            .flat_map(|g| g.rows)
            .collect();
        let mut notes: Vec<String> = core_rows(&facts.facts).notes;
        notes.extend(merged.notes.iter().cloned());
        notes.extend(host.errors().iter().map(|(id, e)| format!("{id}: {e}")));
        Ok(ProjectList { rows, notes })
    }

    /// The checks of the project: the notes of the session, the build
    /// errors, the checks of each visible object and the findings of the
    /// included plugins. Warnings come first.
    pub fn checks(&mut self, cfg: &Config, cancel: &Arc<AtomicBool>) -> Vec<ProjectCheck> {
        let mut out: Vec<ProjectCheck> = Vec::new();
        let note = |n: &Note| ProjectCheck {
            object: n.object.clone(),
            source: "project".into(),
            finding: n.finding(),
        };
        out.extend(self.notes().iter().map(note));
        let mut ok = Vec::new();
        for v in self.objects() {
            match self.build_visible(cfg, &v, cancel) {
                Ok(b) => {
                    if let Some(r) = &b.report {
                        out.extend(r.checks.iter().map(|f| ProjectCheck {
                            object: Some(v.id.clone()),
                            source: "core".into(),
                            finding: f.clone(),
                        }));
                    }
                    ok.push(v);
                }
                Err(e) => out.push(note(&Note::warning(
                    Some(&v.id),
                    format!("the object does not build: {e:#}"),
                ))),
            }
        }
        if let Ok(facts) = self.facts_of(cfg, &ok, cancel) {
            let mut host = self.plugin_host(None);
            host.update(ModelInput {
                core_rows: core_rows(&facts.facts).rows,
                facts: facts.facts.clone(),
                core_findings: Vec::new(),
                today: None,
            });
            for (source, f) in &host.merged().findings {
                if source == "core" {
                    continue;
                }
                let joined: Vec<u32> = f.facts.clone();
                let object = joined
                    .first()
                    .and_then(|x| facts.owner(*x))
                    .map(|(o, _)| o.to_string());
                let facts_local = joined
                    .iter()
                    .filter_map(|x| facts.owner(*x))
                    .map(|(_, l)| l)
                    .collect();
                out.push(ProjectCheck {
                    object,
                    source: source.clone(),
                    finding: Finding {
                        level: match f.level {
                            cgeocad_plugin_host::api::Level::Warning => Level::Warning,
                            _ => Level::Note,
                        },
                        code: f.code.clone(),
                        text: f.text.clone(),
                        facts: facts_local,
                    },
                });
            }
            for (id, e) in host.errors() {
                out.push(note(&Note::warning(None, format!("the plugin {id}: {e}"))));
            }
        }
        out.sort_by_key(|c| c.finding.level != Level::Warning);
        out
    }

    /// The beam plan of the slotted angle plugin over the visible objects
    /// (`object`: of one object). The JSON of the action `cut_plan`.
    pub fn beam_plan(
        &mut self,
        cfg: &Config,
        object: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Json> {
        const PLUGIN: &str = "slotted-angle";
        let (mut host, _) = self.analyzed_host(cfg, object, cancel)?;
        let mut settings = host
            .settings(PLUGIN)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .values;
        match object {
            None => settings.insert("scope".into(), json!("project")),
            Some(id) => {
                settings.insert("object".into(), json!(id));
                settings.insert("scope".into(), json!("model"))
            }
        };
        host.run_action(PLUGIN, "cut_plan", &json!({ "settings": settings }))
            .map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// The parts of the object `object` in the scene `scene`: row key and
    /// quantity.
    pub fn parts_in_scene(
        &mut self,
        cfg: &Config,
        object: &str,
        scene: &str,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Vec<(String, f64)>> {
        let v = (self.objects_of(scene).into_iter())
            .find(|v| v.id == object)
            .with_context(|| format!("the scene `{scene}` does not show `{object}`"))?;
        let facts = self.facts_of(cfg, &[v], cancel)?;
        let mut host = self.plugin_host(Some(object));
        host.update(ModelInput {
            core_rows: core_rows(&facts.facts).rows,
            facts: facts.facts,
            core_findings: Vec::new(),
            today: None,
        });
        Ok(host
            .merged()
            .rows
            .iter()
            .map(|r| (r.key.clone(), r.qty))
            .collect())
    }

    /// Compares the parts of one object in two scenes. The warning
    /// text when the parts differ, else `None`.
    pub fn compare_scenes(
        &mut self,
        cfg: &Config,
        object: &str,
        a: &str,
        b: &str,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Option<String>> {
        let pa = self.parts_in_scene(cfg, object, a, cancel)?;
        let pb = self.parts_in_scene(cfg, object, b, cancel)?;
        let diffs = compare_parts(&pa, &pb);
        Ok(warning(a, b, &diffs).map(|w| format!("object `{object}`: {w}")))
    }

    /// The compare warnings of all objects that two scenes show with
    /// different values.
    pub fn scene_warnings(&mut self, cfg: &Config, cancel: &Arc<AtomicBool>) -> Vec<Note> {
        let mut out = Vec::new();
        let scenes: Vec<String> = self.project.scenes.iter().map(|s| s.id.clone()).collect();
        for o in self.project.objects.clone() {
            let shown: Vec<(&String, Visible)> = (scenes.iter())
                .filter_map(|s| Some((s, self.objects_of(s).into_iter().find(|v| v.id == o.id)?)))
                .collect();
            for i in 0..shown.len() {
                for j in i + 1..shown.len() {
                    if shown[i].1.values == shown[j].1.values {
                        continue;
                    }
                    let (a, b) = (shown[i].0.clone(), shown[j].0.clone());
                    match self.compare_scenes(cfg, &o.id, &a, &b, cancel) {
                        Ok(Some(w)) => out.push(Note::warning(Some(&o.id), w)),
                        Ok(None) => {}
                        Err(e) => out.push(Note::warning(Some(&o.id), format!("{e:#}"))),
                    }
                }
            }
        }
        out
    }
}
