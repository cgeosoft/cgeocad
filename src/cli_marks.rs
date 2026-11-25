//! The commands `cgeocad parts-list FILE [--csv] [--mode net|buy]` and
//! `cgeocad checks FILE`. Both read the marks of the
//! CgeoCAD library in the tree of the model. With plugins, the rows and the
//! checks of the plugins come in (`cgeocad_session::plugin_report`).

use anyhow::{Result, bail};
use cgeocad_model_tree::Level;
use cgeocad_session::marked::{level_name, warnings};
use cgeocad_session::plugin_report::list_and_checks;

/// `cgeocad parts-list FILE [--csv]`: the amounts of the parts, in the groups
/// buy, cut, print and own. Markdown, or CSV with `--csv`.
pub fn cmd_parts_list(args: &[String]) -> Result<()> {
    let csv = args.iter().any(|a| a == "--csv");
    let mut rest: Vec<String> = args.iter().filter(|a| *a != "--csv").cloned().collect();
    let mode = match rest.iter().position(|a| a == "--mode") {
        Some(i) if i + 1 < rest.len() => {
            let m = rest.remove(i + 1);
            rest.remove(i);
            Some(m)
        }
        Some(_) => bail!("--mode needs net or buy"),
        None => None,
    };
    let mut r = crate::cli_plugins::model(&rest)?;
    if !r.report.marked {
        eprintln!("The model has no marks of the CgeoCAD library. The parts list is empty.");
    }
    let (list, _) = list_and_checks(&r);
    for n in &list.notes {
        eprintln!("note: {n}");
    }
    if let Some(m) = mode {
        print!("{}", crate::cli_plugins::priced_list(&mut r, &m)?);
    } else if csv {
        print!("{}", cgeocad_parts_list::to_csv(&list.rows));
    } else {
        print!("{}", cgeocad_parts_list::to_markdown(&list.rows, None, ""));
    }
    Ok(())
}

/// `cgeocad checks FILE`: one line for each check. The exit code is not 0
/// when a check is a warning.
pub fn cmd_checks(args: &[String]) -> Result<()> {
    let r = crate::cli_plugins::model(args)?;
    if !r.report.marked {
        eprintln!("The model has no marks of the CgeoCAD library.");
    }
    let (_, checks) = list_and_checks(&r);
    for f in &checks {
        let facts = if f.facts.is_empty() {
            String::new()
        } else {
            let ids: Vec<String> = f.facts.iter().map(|x| x.to_string()).collect();
            format!(" (facts {})", ids.join(", "))
        };
        println!("{} {}: {}{facts}", level_name(f.level), f.code, f.text);
    }
    let n = warnings(&checks);
    let notes = checks.iter().filter(|f| f.level == Level::Note).count();
    eprintln!("{n} warnings, {notes} notes");
    if n > 0 {
        bail!("the model has {n} warnings");
    }
    Ok(())
}
