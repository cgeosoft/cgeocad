//! The analysis of the angle facts: beam plan, checks, rows and findings.

use crate::check::{self, Bolt, BoltState, Collision};
use crate::marks::{self, Angle};
use crate::plan::{Plan, plan_beams};
use crate::settings::Settings;
use cgeocad_plugin_api::{Analysis, Fact, Finding, Level, Make, MaterialUse, Overlay, PartRow};

/// All results of one analysis.
#[derive(Clone, Debug)]
pub struct Report {
    /// The settings that the analysis used.
    pub settings: Settings,
    /// The angles in the scope.
    pub angles: Vec<Angle>,
    /// The angles by units, longest first, with their fact ids.
    pub pieces: Vec<(u32, Vec<u32>)>,
    /// The beam plan.
    pub plan: Plan,
    /// The frame bolts.
    pub bolts: Vec<Bolt>,
    /// The angles that pass through each other.
    pub collisions: Vec<Collision>,
    /// All findings.
    pub findings: Vec<Finding>,
}

/// Text of a length in mm, without zeros at the end.
pub fn mm(x: f64) -> String {
    let s = format!("{x:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} mm")
}

fn note(code: &str, text: String, facts: Vec<u32>) -> Finding {
    Finding {
        level: Level::Note,
        code: code.into(),
        text,
        facts,
    }
}

fn warning(code: &str, text: String, facts: Vec<u32>) -> Finding {
    Finding {
        level: Level::Warning,
        code: code.into(),
        text,
        facts,
    }
}

/// Analyses the angle facts in the scope of the settings.
pub fn run(facts: &[Fact], settings: &Settings) -> Report {
    let selected: Vec<Fact> = settings.select(facts).into_iter().cloned().collect();
    let (angles, no_units) = marks::angles(&selected);
    let pieces = marks::demand(&angles);
    let demand: Vec<(u32, u32)> = pieces
        .iter()
        .map(|(n, ids)| (*n, ids.len() as u32))
        .collect();
    let profile = &settings.profile;
    let plan = plan_beams(&demand, &settings.raw, profile.step);
    let bolts = check::bolts(profile, &angles, settings.bolt);
    let collisions = check::collisions(profile, &angles);

    let mut findings = Vec::new();
    if !no_units.is_empty() {
        findings.push(warning(
            "angle-no-units",
            "These angles have no length in units. They are not in the plan.".into(),
            no_units,
        ));
    }
    for &(n, q) in &plan.too_long {
        let ids = pieces
            .iter()
            .find(|(m, _)| *m == n)
            .map(|(_, ids)| ids.clone())
            .unwrap_or_default();
        findings.push(warning(
            "angle-too-long",
            format!(
                "{q} angles of {n}u ({}) are longer than the raw beam of {}. They are not in the plan.",
                mm(profile.piece_length(n)),
                mm(settings.raw.length)
            ),
            ids,
        ));
    }
    let cut: Vec<u32> = angles.iter().filter(|a| a.cut).map(|a| a.id).collect();
    if !cut.is_empty() {
        findings.push(note(
            "angle-cut",
            "The model cuts these angles. Saw it after the plan: the plan has the full length of each angle.".into(),
            cut,
        ));
    }
    if !plan.exact && !plan.beams.is_empty() {
        findings.push(note(
            "plan-not-exact",
            format!(
                "The plan has {} raw beams. It is possible that {} are sufficient.",
                plan.count, plan.lower
            ),
            Vec::new(),
        ));
    }
    findings.extend(check::findings(profile, &bolts, &collisions, settings.bolt));
    let missing = profile.not_measured();
    if !angles.is_empty() && !missing.is_empty() {
        findings.push(note(
            "profile-not-measured",
            format!(
                "The profile {} has {} values that are not measured on real stock. \
                 Measure your stock before you cut. The file of the profiles lists the values.",
                profile.name,
                missing.len()
            ),
            Vec::new(),
        ));
    }
    Report {
        settings: settings.clone(),
        angles,
        pieces,
        plan,
        bolts,
        collisions,
        findings,
    }
}

impl Report {
    /// The fact ids of the pieces in the plan.
    pub fn planned_facts(&self) -> Vec<u32> {
        let too_long: Vec<u32> = self.plan.too_long.iter().map(|t| t.0).collect();
        self.pieces
            .iter()
            .filter(|(n, _)| !too_long.contains(n))
            .flat_map(|(_, ids)| ids.iter().copied())
            .collect()
    }

    /// The rows of the parts list: the raw beams to buy, then the pieces to cut.
    pub fn rows(&self) -> Vec<PartRow> {
        let mut rows = Vec::new();
        let profile = &self.settings.profile;
        let material = format!("steel/{}", profile.name);
        if self.plan.count > 0 {
            rows.push(PartRow {
                key: format!(
                    "slotted-angle/raw/{}/{}",
                    profile.name, self.settings.raw.length
                ),
                // The flange names the profile for the user, not its key.
                label: format!("Raw slotted angle {}", mm(profile.flange)),
                size: mm(self.settings.raw.length),
                qty: self.plan.count as f64,
                make: Make::Buy,
                uses: vec![MaterialUse {
                    key: material,
                    amount: self.plan.totals.steel,
                    unit: "mm".into(),
                }],
                facts: self.planned_facts(),
            });
        }
        for (n, ids) in &self.pieces {
            rows.push(PartRow {
                key: format!("slotted-angle/piece/{}/{n}", profile.name),
                label: format!("Slotted angle {n}u"),
                size: mm(profile.piece_length(*n)),
                qty: ids.len() as f64,
                make: Make::Cut,
                uses: Vec::new(),
                facts: ids.clone(),
            });
        }
        rows
    }

    /// The result of `analyze`. Each bolt that does not pass gets a label in the 3D view.
    pub fn analysis(&self) -> Analysis {
        let overlays = self
            .bolts
            .iter()
            .filter(|b| b.state != BoltState::Pass)
            .map(|b| {
                Overlay::Label {
                    at: b.at,
                    text: "Bolt".into(),
                }
                .to_value()
            })
            .collect();
        Analysis {
            rows: self.rows(),
            findings: self.findings.clone(),
            overlays,
        }
    }
}
