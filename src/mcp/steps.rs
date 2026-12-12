//! The MCP tools of the mesh steps of an object (`cgeocad_session::steps`): `sculpt_guide`, `list_steps`,
//! `add_step`, `set_step` and `remove_step`.

use super::schema::{no_args, obj, prop, tool};
use serde_json::{Value as Json, json};

/// The names of the tools of this file.
pub const NAMES: [&str; 5] = [
    "sculpt_guide",
    "list_steps",
    "add_step",
    "set_step",
    "remove_step",
];

/// The tool definitions.
pub fn tools(wait: Json) -> Vec<Json> {
    let object = prop(
        "string",
        "The object id. Default: the selected object. Another object becomes the selected object",
    );
    let index = json!({
        "type": "integer",
        "minimum": 0,
        "description": "The place of the step in the list of list_steps, from 0",
    });
    let step = prop(
        "object",
        "A step: name, on (part, box, soft), detail and ops. See sculpt_guide. plugin: default sculpt",
    );
    let at_prop = |desc: &str| json!({ "type": "integer", "minimum": 0, "description": desc });
    vec![
        tool(
            "sculpt_guide",
            "Get the guide of the sculpt steps: the regions, the operations (dome, flare, lift, twist, bend, smooth, inflate, noise, move, scale), the expressions, the ready steps and examples. Read it before add_step.",
            true,
            false,
            no_args(),
        ),
        tool(
            "list_steps",
            "List the mesh steps of an object, with the part names of the object (for on.part), the findings and the result of each step of the last build, and the plugins that the model must include.",
            true,
            false,
            obj(
                json!({ "object": object.clone(), "wait": wait.clone() }),
                &[],
            ),
        ),
        tool(
            "add_step",
            "Add a sculpt step to an object: a change of its shape after the OpenSCAD build, for example a dome roof. The step is data of the object, so it runs again after each change of the parameters. The object builds again. Returns the steps and the findings after the build.",
            false,
            false,
            obj(
                json!({
                    "object": object.clone(),
                    "step": step.clone(),
                    "at": at_prop("The place in the list. Default: at the end"),
                    "wait": wait.clone(),
                }),
                &["step"],
            ),
        ),
        tool(
            "set_step",
            "Change a step of an object. The keys of step replace the keys of the old step; a key with null removes it. off: true switches the step off. at moves the step. The object builds again. Returns the steps and the findings after the build.",
            false,
            false,
            obj(
                json!({
                    "object": object.clone(),
                    "index": index.clone(),
                    "step": step,
                    "at": at_prop("The new place in the list"),
                    "wait": wait.clone(),
                }),
                &["index"],
            ),
        ),
        tool(
            "remove_step",
            "Remove a step of an object. The window can undo it. The object builds again. Returns the steps after the build.",
            false,
            true,
            obj(
                json!({ "object": object, "index": index, "wait": wait }),
                &["index"],
            ),
        ),
    ]
}
