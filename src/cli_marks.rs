//! The commands `cocad parts-list FILE [--csv]` and `cocad checks FILE`
//! (PLAN.md, section 13). Both read the marks of the CoCAD library in the
//! tree of the model (`cocad_session::report`).

use crate::{definition, openscad, params};
use anyhow::{Result, bail};
use cocad_model_tree::Level;
use cocad_session::marked::{level_name, warnings};
use cocad_session::report::{Report, report};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The report of the model of the batch arguments.
fn model_report(args: &[String]) -> Result<Report> {
    let b = crate::parse_batch(args)?;
    let def = definition::load(&definition::path_for(&b.file)).unwrap_or_default();
    let cancel = Arc::new(AtomicBool::new(false));
    report(
        &openscad::Config::load(),
        &b.file,
        &params::defines(&b.params),
        &def,
        &cancel,
    )
}

/// `cocad parts-list FILE [--csv]`: the amounts of the parts, in the groups
/// buy, cut, print and own. Markdown, or CSV with `--csv`.
pub fn cmd_parts_list(args: &[String]) -> Result<()> {
    let csv = args.iter().any(|a| a == "--csv");
    let rest: Vec<String> = args.iter().filter(|a| *a != "--csv").cloned().collect();
    let r = model_report(&rest)?;
    if !r.marked {
        eprintln!("The model has no marks of the CoCAD library. The parts list is empty.");
    }
    for n in &r.list.notes {
        eprintln!("note: {n}");
    }
    if csv {
        print!("{}", cocad_parts_list::to_csv(&r.list.rows));
    } else {
        print!("{}", cocad_parts_list::to_markdown(&r.list.rows, None, ""));
    }
    Ok(())
}

/// `cocad checks FILE`: one line for each check. The exit code is not 0
/// when a check is a warning.
pub fn cmd_checks(args: &[String]) -> Result<()> {
    let r = model_report(args)?;
    if !r.marked {
        eprintln!("The model has no marks of the CoCAD library.");
    }
    for f in &r.checks {
        let facts = if f.facts.is_empty() {
            String::new()
        } else {
            let ids: Vec<String> = f.facts.iter().map(|x| x.to_string()).collect();
            format!(" (facts {})", ids.join(", "))
        };
        println!("{} {}: {}{facts}", level_name(f.level), f.code, f.text);
    }
    let n = warnings(&r.checks);
    let notes = r.checks.iter().filter(|f| f.level == Level::Note).count();
    eprintln!("{n} warnings, {notes} notes");
    if n > 0 {
        bail!("the model has {n} warnings");
    }
    Ok(())
}
