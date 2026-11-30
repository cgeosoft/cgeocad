//! What differs between two versions of a project, in numbers for the
//! user: the window tells what a working copy has that the project file
//! does not have.

use crate::model::Project;

/// The differences between two versions of a project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Objects that only the new version has.
    pub added: usize,
    /// Objects that only the old version has.
    pub removed: usize,
    /// Objects of the two versions with different data: the name, the
    /// place, the values, the set, the material or the steps.
    pub changed: usize,
    /// Models with different data: sets, units, plugins or texts.
    pub models: usize,
    /// The scenes are different.
    pub scenes: bool,
    /// Other data is different: the title, the materials, the plugins,
    /// the settings or the views.
    pub other: bool,
}

/// The differences from `old` to `new`.
pub fn changes(old: &Project, new: &Project) -> Changes {
    let in_old = |id: &str| old.objects.iter().find(|o| o.id == id);
    let in_new = |id: &str| new.objects.iter().any(|o| o.id == id);
    let model_keys: Vec<&String> = (old.models.keys())
        .chain(new.models.keys().filter(|k| !old.models.contains_key(*k)))
        .collect();
    Changes {
        added: new.objects.iter().filter(|o| in_old(&o.id).is_none()).count(),
        removed: old.objects.iter().filter(|o| !in_new(&o.id)).count(),
        changed: (new.objects.iter())
            .filter(|o| in_old(&o.id).is_some_and(|before| before != *o))
            .count(),
        models: (model_keys.iter())
            .filter(|k| old.models.get(**k) != new.models.get(**k))
            .count(),
        scenes: old.scenes != new.scenes,
        other: old.title != new.title
            || old.length_unit != new.length_unit
            || old.plugins != new.plugins
            || old.settings != new.settings
            || old.materials != new.materials
            || old.views != new.views,
    }
}

impl Changes {
    /// True when the two versions are the same in all that `changes`
    /// compares.
    pub fn is_empty(&self) -> bool {
        *self == Changes::default()
    }

    /// The differences as one line for the user: `1 new object, 2 changed
    /// objects, the data of 1 model`. Empty when nothing differs.
    pub fn text(&self) -> String {
        let count = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
        };
        let parts: Vec<String> = [
            count(self.added, "new object", "new objects"),
            count(self.removed, "removed object", "removed objects"),
            count(self.changed, "changed object", "changed objects"),
            (self.models > 0).then(|| {
                let word = if self.models == 1 { "model" } else { "models" };
                format!("the data of {} {word}", self.models)
            }),
            self.scenes.then(|| "the scenes".to_string()),
            self.other.then(|| "other data of the project".to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        parts.join(", ")
    }
}
