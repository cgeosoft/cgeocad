//! The save state of the project of the window, as text: next to the name
//! of the project in the menu bar, and in one line of the project card.
//!
//! The window has three places for changes: the working copy that it
//! writes by itself, the project file that Save project writes, and the
//! settings folder for a project without a file.

/// Where the changes of the project are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveState {
    /// A model that is open alone. CgeoCAD keeps its values and its sets.
    Alone,
    /// A project that has no file.
    NoFile,
    /// A project with changes that are not in its file.
    Changed,
    /// A project that is the same as its file.
    Saved,
}

impl SaveState {
    /// The state of a project. `single`: a model that is open alone.
    /// `temp`: the project has no file. `dirty`: it has changes since the
    /// last save.
    pub(crate) fn of(single: bool, temp: bool, dirty: bool) -> SaveState {
        match (single, temp, dirty) {
            (true, _, _) => SaveState::Alone,
            (false, true, _) => SaveState::NoFile,
            (false, false, true) => SaveState::Changed,
            (false, false, false) => SaveState::Saved,
        }
    }

    /// The short text next to the name of the project in the menu bar. A
    /// project without a file shows no text there: its name tells it.
    pub(crate) fn short(self) -> &'static str {
        match self {
            SaveState::Alone => "Model alone",
            SaveState::NoFile => "No project file",
            SaveState::Changed => "Changes not in the file",
            SaveState::Saved => "Saved",
        }
    }

    /// One line for the project card. `file` is the name of the project
    /// file.
    pub(crate) fn line(self, file: &str) -> String {
        match self {
            SaveState::Alone => "Model alone. Its values and sets are kept.".to_string(),
            SaveState::NoFile => "No project file".to_string(),
            SaveState::Changed => format!("Changes not in {file}"),
            SaveState::Saved => format!("Saved in {file}"),
        }
    }

    /// What the state means and what the user can do, for the tooltip.
    pub(crate) fn tip(self) -> &'static str {
        match self {
            SaveState::Alone => {
                "The model is open alone, without a project file. CgeoCAD keeps its values and \
                 its sets in the settings folder. Save as project… writes a project file, to \
                 add objects and scenes."
            }
            SaveState::NoFile => {
                "CgeoCAD keeps the project in the settings folder. File > Save project (Ctrl+S) \
                 writes a project file."
            }
            SaveState::Changed => {
                "CgeoCAD keeps the changes in a working copy. File > Save project (Ctrl+S) \
                 writes them to the project file. File > Discard changes… goes back to the file."
            }
            SaveState::Saved => "The project file has all changes.",
        }
    }

    /// True when the project file does not have the changes: the state
    /// then has a dot.
    pub(crate) fn marked(self) -> bool {
        self == SaveState::Changed
    }
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/src/app/save_state.rs"]
mod tests;
