//! The plugin commands (PLAN.md, section 13):
//!
//! - `cocad plugin list`: the plugins of CoCAD.
//! - `cocad run PLUGIN ACTION FILE [--input JSON] [--json]`: an action of a
//!   plugin that the model includes.
//! - `cocad documents FILE -o DIR`: all documents of the included plugins.
//! - `cocad parts-list FILE --mode net|buy`: the parts list with prices
//!   (see `cli_marks`).

use crate::{definition, openscad, params};
use anyhow::{Context, Result, bail};
use cocad_plugin_host::PluginHost;
use cocad_session::plugin_report::{PluginReport, plugin_report};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The model of the batch arguments, built with its plugins.
pub fn model(args: &[String]) -> Result<PluginReport> {
    let b = crate::parse_batch(args)?;
    let def = definition::load(&definition::path_for(&b.file)).unwrap_or_default();
    let cancel = Arc::new(AtomicBool::new(false));
    plugin_report(
        &openscad::Config::load(),
        &b.file,
        &params::defines(&b.params),
        &def,
        &cancel,
    )
}

/// `cocad plugin list`.
pub fn cmd_plugin(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("list") => {
            let host = PluginHost::builtin();
            for p in host.list_plugins() {
                let m = &p.manifest;
                let lib = m
                    .scad
                    .as_ref()
                    .map(|_| format!("  <cocad/{}.scad>", m.id))
                    .unwrap_or_default();
                println!("{} {} ({}){lib}", m.id, m.version, m.name);
                println!("    {}", m.description);
            }
            eprintln!(
                "A model includes a plugin in plugins: of its .yml file. \
                 The window asks before it includes one."
            );
            Ok(())
        }
        Some(other) => bail!("unknown plugin command {other}. Use: cocad plugin list"),
        None => bail!("usage: cocad plugin list"),
    }
}

/// Takes `--name VALUE` out of `args`.
fn take_value(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let Some(i) = args.iter().position(|a| a == name) else {
        return Ok(None);
    };
    if i + 1 >= args.len() {
        bail!("{name} needs a value");
    }
    let v = args.remove(i + 1);
    args.remove(i);
    Ok(Some(v))
}

/// `cocad run PLUGIN ACTION FILE [--input JSON] [--json]`.
pub fn cmd_run(args: &[String]) -> Result<()> {
    let mut rest: Vec<String> = args.to_vec();
    let compact = rest.iter().any(|a| a == "--json");
    rest.retain(|a| a != "--json");
    let input = match take_value(&mut rest, "--input")? {
        Some(t) => serde_json::from_str::<Value>(&t).context("--input is not JSON")?,
        None => json!({}),
    };
    if rest.len() < 3 {
        bail!("usage: cocad run PLUGIN ACTION FILE.scad [--input JSON] [--json]");
    }
    let plugin = rest.remove(0);
    let action = rest.remove(0);
    let mut r = model(&rest)?;
    let v = r
        .host
        .run_action(&plugin, &action, &input)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    if compact {
        println!("{v}");
    } else {
        println!("{}", serde_json::to_string_pretty(&v)?);
    }
    Ok(())
}

/// `cocad documents FILE -o DIR`: each document of the included plugins in
/// each of its formats, as `DIR/<model>-<document>.<format>`.
pub fn cmd_documents(args: &[String]) -> Result<()> {
    let mut rest: Vec<String> = args.to_vec();
    let dir = PathBuf::from(take_value(&mut rest, "-o")?.context("documents needs -o DIR")?);
    let mut r = model(&rest)?;
    let stem = rest
        .iter()
        .find(|a| a.ends_with(".scad"))
        .map(|a| {
            std::path::Path::new(a)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_else(|| "model".into());
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot make {}", dir.display()))?;
    let mut docs = Vec::new();
    for id in r.host.active() {
        if let Some(p) = r.host.registry().get(&id) {
            for d in &p.manifest.documents {
                docs.push((id.clone(), d.id.clone(), d.formats.clone()));
            }
        }
    }
    if docs.is_empty() {
        bail!("The model includes no plugin with documents.");
    }
    let mut failed = 0;
    for (plugin, id, formats) in docs {
        for f in formats {
            let path = dir.join(format!("{stem}-{id}.{f}"));
            match crate::app::write_document(&mut r.host, &plugin, &id, &path) {
                Ok(files) => files.iter().for_each(|f| println!("{f}")),
                Err(e) => {
                    failed += 1;
                    eprintln!("{plugin} {id} ({f}): {e}");
                }
            }
        }
    }
    if failed > 0 {
        bail!("{failed} documents failed");
    }
    Ok(())
}

/// One line of CSV with `,` and quotes.
fn csv_cells(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// The parts list with prices: `net` (amount times unit price) or `buy`
/// (whole packs). The price list plugin gives the prices of the price
/// books, also when the model does not include it. Markdown.
pub fn priced_list(r: &mut PluginReport, mode: &str) -> Result<String> {
    if mode != "net" && mode != "buy" {
        bail!("--mode must be net or buy");
    }
    let mut inc = r.host.included().clone();
    if !inc.contains_key("price-list")
        && let Some(p) = r.host.registry().get("price-list")
    {
        inc.insert("price-list".into(), p.manifest.version.clone());
        r.host.set_included(inc);
    }
    let err = |e: cocad_plugin_host::CallError| anyhow::anyhow!("{e}");
    let items = r
        .host
        .run_action("price-list", "get_price_items", &json!({ "filter": "all" }))
        .map_err(err)?;
    let currency = items
        .get("currency")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let state_of = |key: &str| -> String {
        (items
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten())
        .find(|i| i.get("key").and_then(Value::as_str) == Some(key))
        .and_then(|i| i.get("state").and_then(Value::as_str))
        .unwrap_or("")
        .to_string()
    };
    let csv = r
        .host
        .run_action("price-list", "export_csv", &json!({ "separator": "," }))
        .map_err(err)?;
    let text = csv.get("text").and_then(Value::as_str).unwrap_or("");
    let mut lines = text.lines();
    let head = csv_cells(lines.next().unwrap_or(""));
    let col = |name: &str| head.iter().position(|h| h == name);
    let (k, n, need, unit, price, val) = (
        col("key"),
        col("name"),
        col("needed"),
        col("unit"),
        col("price"),
        col(mode),
    );
    let get = |cells: &[String], i: Option<usize>| -> String {
        i.and_then(|i| cells.get(i)).cloned().unwrap_or_default()
    };
    let mut out = format!(
        "| Item | Needed | Unit | State | Price | {} |\n|---|---:|---|---|---:|---:|\n",
        if mode == "net" { "Net" } else { "Buy" }
    );
    let (mut total, mut missing) = (0.0, 0);
    for l in lines.filter(|l| !l.trim().is_empty()) {
        let c = csv_cells(l);
        let key = get(&c, k);
        let v = get(&c, val);
        match v.parse::<f64>() {
            Ok(x) => total += x,
            Err(_) => missing += 1,
        }
        out += &format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            get(&c, n),
            get(&c, need),
            get(&c, unit),
            state_of(&key),
            get(&c, price),
            v
        );
    }
    out += &format!("\nTotal ({mode}): {total:.2} {currency}\n");
    if missing > 0 {
        out += &format!("{missing} rows have no price. The total does not include them.\n");
    }
    Ok(out)
}

/// Checks the unit values of the `.yml` against the units of the model, as
/// the window does, for `export` and `slice`. A value that the model cannot
/// use is left out of each later run, with a note on stderr. A model
/// without unit values runs as before, without an extra OpenSCAD run.
pub fn check_unit_values(file: &std::path::Path, params: &[crate::params::Param]) {
    let def = definition::load(&definition::path_for(file)).unwrap_or_default();
    if def.units.is_empty() || !crate::marks::may_have_marks(file) {
        return;
    }
    let def = cocad_session::plugin_report::settings_of(&def);
    let cancel = Arc::new(AtomicBool::new(false));
    let cfg = openscad::Config::load();
    match cocad_session::report::valued_tree(&cfg, file, &params::defines(params), &def, &cancel) {
        Ok(v) => {
            for n in &v.notes {
                eprintln!("note: {}", n.text);
            }
        }
        Err(e) => eprintln!("warning: the unit values are not checked: {e:#}"),
    }
}
