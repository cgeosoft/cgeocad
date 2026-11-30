//! The guest side of `cgeocad_call`: reads the input of an op, calls the [`Plugin`] and makes the reply bytes.
//!
//! This module has no `unsafe` code and is the same on all targets, so that tests can run it on the host with any
//! [`Host`].

use crate::abi::{Op, reply_err, reply_ok};
use cgeocad_plugin_api::{Fact, Failure, Host, Mesh, Plugin};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct AnalyzeArgs {
    #[serde(default)]
    facts: Vec<Fact>,
    #[serde(default)]
    settings: Value,
}

#[derive(Deserialize)]
struct PanelArgs {
    id: String,
    #[serde(default)]
    state: Value,
}

#[derive(Deserialize)]
struct EventArgs {
    id: String,
    #[serde(default)]
    event: Value,
    #[serde(default)]
    state: Value,
}

#[derive(Deserialize)]
struct ActArgs {
    id: String,
    #[serde(default)]
    input: Value,
}

#[derive(Deserialize)]
struct ReshapeArgs {
    #[serde(default)]
    mesh: Mesh,
    #[serde(default)]
    input: Value,
}

fn args<'a, T: Deserialize<'a>>(op: Op, input: &'a [u8]) -> Result<T, Failure> {
    serde_json::from_slice(input).map_err(|e| {
        Failure::new(
            "abi",
            format!("The input of `{}` is not the right JSON: {e}", op.name()),
        )
    })
}

fn reply<T: serde::Serialize>(result: Result<T, Failure>) -> Vec<u8> {
    match result {
        Ok(v) => reply_ok(&v),
        Err(f) => reply_err(&f),
    }
}

/// Runs the op `op` with the JSON input `input` on `plugin` and gives the reply bytes (see [`crate::abi`]).
///
/// An unknown op or input that is not the right JSON gives a reply with a failure of the code `abi`.
pub fn handle<P: Plugin + ?Sized>(
    plugin: &mut P,
    host: &mut dyn Host,
    op: u32,
    input: &[u8],
) -> Vec<u8> {
    let Some(op) = Op::from_u32(op) else {
        return reply_err(&Failure::new("abi", format!("The op {op} is not known.")));
    };
    match op {
        Op::Describe => reply_ok(&plugin.describe()),
        Op::Analyze => reply(
            args::<AnalyzeArgs>(op, input)
                .and_then(|a| plugin.analyze(host, &a.facts, &a.settings)),
        ),
        Op::Panel => {
            reply(args::<PanelArgs>(op, input).and_then(|a| plugin.panel(host, &a.id, &a.state)))
        }
        Op::Event => reply(
            args::<EventArgs>(op, input)
                .and_then(|a| plugin.event(host, &a.id, &a.event, &a.state)),
        ),
        Op::Act => {
            reply(args::<ActArgs>(op, input).and_then(|a| plugin.act(host, &a.id, &a.input)))
        }
        Op::Document => {
            reply(args::<ActArgs>(op, input).and_then(|a| plugin.document(host, &a.id, &a.input)))
        }
        Op::Reshape => reply(
            args::<ReshapeArgs>(op, input).and_then(|a| plugin.reshape(host, &a.mesh, &a.input)),
        ),
    }
}
