//! MCP tool definitions for CgeoCAD library marks and project objects.

use super::schema::{no_args, obj, prop, tool, xyz};
use serde_json::{Value as Json, json};

pub(super) fn marks_tools(wait: Json) -> Vec<Json> {
    vec![
        tool(
            "list_library",
            "List the modules of the CgeoCAD SCAD library: name, signature, what it does, its values and an example. A model that calls them needs the use line of the library. Write the .scad file with your own file tools, then call build, get_parts_list and get_checks.",
            true,
            false,
            no_args(),
        ),
        tool(
            "get_parts_list",
            "Get the parts list of the loaded model from the marks of the CgeoCAD library: equal parts on one row, with label, size, quantity, make (buy, cut, print or own) and the fact ids of the parts.",
            true,
            false,
            no_args(),
        ),
        tool(
            "get_checks",
            "Get the checks of the loaded model: the warnings and notes of cgeocad_warn and cgeocad_note, and the notes of CgeoCAD, each with its level, code, text and fact ids.",
            true,
            false,
            no_args(),
        ),
        tool(
            "get_units",
            "Get the units of the loaded model (cgeocad_unit): for each unit its id and its fields, with key, type, default and the value that the model used.",
            true,
            false,
            no_args(),
        ),
        tool(
            "set_unit",
            "Set one value of one unit. The value goes to units in the data of the model in its project file, and the model builds again. The .scad file does not change. null removes the value, so that the model uses its default. Returns the units after the build.",
            false,
            false,
            obj(
                json!({
                    "unit": prop("string", "The unit id"),
                    "key": prop("string", "The key of the field"),
                    "value": { "description": "A number, a bool, a text or null" },
                    "wait": wait,
                }),
                &["unit", "key", "value"],
            ),
        ),
    ]
}

pub(super) fn object_tools(wait: Json) -> Vec<Json> {
    let at = xyz("The move in mm: x, y, z");
    let turn = xyz("The turn in degrees about x, then y, then z");
    let id = prop("string", "The object id");
    let values = prop(
        "object",
        "Parameter names and values. null removes a value, so that the set or the default wins",
    );
    let text_or_null = |d: &str| json!({ "type": ["string", "null"], "description": d });
    let select = prop(
        "boolean",
        "Show the object in the window with its parameters",
    );
    vec![
        tool(
            "list_objects",
            "List the objects of the project in the window: id, name, type (scad, mesh or box), file or size, set, values, material, place and whether the active scene shows it. Also the scenes with their objects and values, the active scene, the selected object and the objects that did not build. A .scad file that is open alone is a project with one object.",
            true,
            false,
            no_args(),
        ),
        tool(
            "add_object",
            "Add an object to the project in the window: a .scad, .stl or .3mf file, or a box. It goes into the active scene, at the origin or at its place. The change goes to the working copy of the project; File > Save project in the window writes the project file. Returns the objects after the build.",
            false,
            false,
            obj(
                json!({
                    "file": prop("string", "Absolute path of a .scad, .stl or .3mf file"),
                    "box": xyz("A box instead of a file: width, depth and height in mm"),
                    "id": prop("string", "The id. Default: from the name or the file name"),
                    "name": prop("string", "The name that the window shows"),
                    "at": at.clone(),
                    "turn": turn.clone(),
                    "set": prop("string", "A parameter set of the model"),
                    "values": values.clone(),
                    "material": prop("string", "A material of the project"),
                    "select": select.clone(),
                    "wait": wait.clone(),
                }),
                &[],
            ),
        ),
        tool(
            "set_object",
            "Change the name, the parameter set, the values or the material of an object, or select it so that the window shows its parameters. The object builds again. Returns the objects after the build.",
            false,
            false,
            obj(
                json!({
                    "id": id.clone(),
                    "name": text_or_null("The name. null: the id"),
                    "set": text_or_null("A parameter set of the model. null: the defaults"),
                    "values": values,
                    "material": text_or_null("A material of the project. null: none"),
                    "select": select,
                    "wait": wait.clone(),
                }),
                &["id"],
            ),
        ),
        tool(
            "place_object",
            "Move or turn an object. A missing field stays. A new place needs no build. Returns the objects.",
            false,
            false,
            obj(json!({ "id": id.clone(), "at": at, "turn": turn }), &["id"]),
        ),
        tool(
            "remove_object",
            "Remove an object from the project and from its scenes. No file changes. Until File > Save project, Discard changes in the window brings it back. Returns the objects.",
            false,
            true,
            obj(json!({ "id": id }), &["id"]),
        ),
        tool(
            "set_scene",
            "Show a scene of the project: its objects and the values that it gives them. The selected object stays when the scene shows it. Returns the objects after the build.",
            false,
            false,
            obj(
                json!({ "id": prop("string", "The scene id"), "wait": wait }),
                &["id"],
            ),
        ),
    ]
}
