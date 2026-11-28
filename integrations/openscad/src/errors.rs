//! The text of OpenSCAD for a model that does not build, in the words of
//! the user. The window shows the short text, and the full text of
//! OpenSCAD behind Show details.

/// A place in a model file that a message of OpenSCAD names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The name of the file, as OpenSCAD writes it.
    pub file: String,
    pub line: u32,
}

/// The place at the end of a message: `... in file NAME, line N`.
pub fn place_of(message: &str) -> Option<Place> {
    let (before, line) = message.trim_end().rsplit_once(", line ")?;
    let line = line.trim().parse().ok()?;
    let (_, file) = before.rsplit_once(" in file ")?;
    Some(Place {
        file: file.trim().to_string(),
        line,
    })
}

/// The text between the first pair of `quote` characters in `text`.
fn quoted(text: &str, quote: char) -> Option<&str> {
    let (_, rest) = text.split_once(quote)?;
    let (inner, _) = rest.split_once(quote)?;
    Some(inner)
}

/// The warnings after which a model has no shape.
const CAUSES: [&str; 4] = [
    "WARNING: Ignoring unknown module",
    "WARNING: Ignoring unknown function",
    "WARNING: Can't find include file",
    "WARNING: Can't open library",
];

/// The message of the output `log` that tells why the build has no
/// result: the first error, else the first warning that is a known cause,
/// else the first line with text. Other warnings do not stop a build.
fn main_line(log: &str) -> &str {
    let lines = || log.lines().map(str::trim).filter(|l| !l.is_empty());
    lines()
        .find(|l| l.starts_with("ERROR:"))
        .or_else(|| lines().find(|l| CAUSES.iter().any(|c| l.starts_with(c))))
        .or_else(|| lines().next())
        .unwrap_or("")
}

/// Why the model does not build, in one short sentence for the user, from
/// the output `log` of OpenSCAD. A text that is not a known message of
/// OpenSCAD comes back as it is, without the word `ERROR:`.
pub fn plain_error(log: &str) -> String {
    let line = main_line(log);
    let place = place_of(line);
    let at = |p: &Place| format!("line {} of {}", p.line, p.file);
    let message = (line.strip_prefix("ERROR:"))
        .or_else(|| line.strip_prefix("WARNING:"))
        .unwrap_or(line)
        .trim();
    if message.starts_with("Parser error") {
        return match &place {
            Some(p) => format!("The file {} has an error in line {}.", p.file, p.line),
            None => "The file has an error that OpenSCAD cannot read.".to_string(),
        };
    }
    if message.starts_with("Assertion") {
        // The text of the assert of the model, else its condition.
        let why = (message.split_once("failed: "))
            .and_then(|(_, rest)| quoted(rest, '"'))
            .or_else(|| quoted(message, '\''));
        let at = place.as_ref().map_or(String::new(), |p| format!(" in {}", at(p)));
        return match why {
            Some(w) => format!("A check of the model stopped the build{at}: {w}"),
            None => format!("A check of the model stopped the build{at}."),
        };
    }
    if message.starts_with("Recursion detected") {
        let name = quoted(message, '\'').unwrap_or("of the model");
        let at = place.as_ref().map_or(String::new(), |p| format!(" ({})", at(p)));
        return format!("The module {name} calls itself and does not stop{at}.");
    }
    for kind in ["module", "function"] {
        if message.starts_with(&format!("Ignoring unknown {kind}")) {
            let name = quoted(message, '\'').unwrap_or("?");
            let at = place.as_ref().map_or(String::new(), |p| format!(" in {}", at(p)));
            return format!("The model uses the unknown {kind} {name}{at}.");
        }
    }
    // The name comes after these words: "Can't" has a quote character too.
    let missing = (message.strip_prefix("Can't find include file"))
        .or_else(|| message.strip_prefix("Can't open library"));
    if let Some(rest) = missing {
        let name = quoted(rest, '\'').unwrap_or("?");
        let at = place.as_ref().map_or(String::new(), |p| format!(" ({})", at(p)));
        return format!("The model cannot find the file {name}{at}.");
    }
    if message.starts_with("Current top level object is empty") {
        return "The model makes no shape.".to_string();
    }
    if message.starts_with("OpenSCAD wrote no geometry")
        || message.starts_with("The model has no 3D geometry")
    {
        return "The model makes no 3D shape.".to_string();
    }
    if message.is_empty() {
        return "OpenSCAD gave no result and no message.".to_string();
    }
    message.to_string()
}

/// Why the model does not build, in a few words for a row of a list:
/// `Error in line 3`, `Unknown module` or `No shape`. `Not built` for a
/// text that is not a known message of OpenSCAD.
pub fn short_error(log: &str) -> String {
    let line = main_line(log);
    let message = (line.strip_prefix("ERROR:"))
        .or_else(|| line.strip_prefix("WARNING:"))
        .unwrap_or(line)
        .trim();
    let starts = |words: &[&str]| words.iter().any(|w| message.starts_with(w));
    if message.starts_with("Parser error") {
        return match place_of(line) {
            Some(p) => format!("Error in line {}", p.line),
            None => "Error in the file".to_string(),
        };
    }
    let text = if message.starts_with("Assertion") {
        "A check failed"
    } else if message.starts_with("Recursion detected") {
        "Endless module"
    } else if message.starts_with("Ignoring unknown module") {
        "Unknown module"
    } else if message.starts_with("Ignoring unknown function") {
        "Unknown function"
    } else if starts(&["Can't find include file", "Can't open library"]) {
        "Missing file"
    } else if starts(&[
        "Current top level object is empty",
        "OpenSCAD wrote no geometry",
        "The model has no 3D geometry",
    ]) {
        "No shape"
    } else {
        "Not built"
    };
    text.to_string()
}
