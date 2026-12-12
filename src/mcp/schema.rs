//! JSON Schema helpers and core MCP tool definitions.

use serde_json::{Value as Json, json};

const VIEW: &str =
    "Camera direction: iso, top, front or right. Default: the direction of the window.";

pub(super) fn tool(
    name: &str,
    description: &str,
    read_only: bool,
    destructive: bool,
    input: Json,
) -> Json {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input,
        "annotations": { "readOnlyHint": read_only, "destructiveHint": destructive },
    })
}

pub(super) fn no_args() -> Json {
    json!({ "type": "object", "properties": {} })
}

pub(super) fn obj(props: Json, req: &[&str]) -> Json {
    if req.is_empty() {
        json!({ "type": "object", "properties": props })
    } else {
        json!({ "type": "object", "properties": props, "required": req })
    }
}

pub(super) fn prop(ty: &str, desc: &str) -> Json {
    if desc.is_empty() {
        json!({ "type": ty })
    } else {
        json!({ "type": ty, "description": desc })
    }
}

pub(super) fn prop_enum(vals: &[&str], desc: &str) -> Json {
    if desc.is_empty() {
        json!({ "type": "string", "enum": vals })
    } else {
        json!({ "type": "string", "enum": vals, "description": desc })
    }
}

pub(super) fn xyz(desc: &str) -> Json {
    json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": desc })
}

fn photo_props() -> Json {
    json!({
        "width": prop("integer", "Image width in pixels"),
        "height": prop("integer", "Image height in pixels"),
        "samples": prop("integer", "Samples per pixel. More is cleaner and slower."),
        "view": prop_enum(&["iso", "top", "front", "right"], VIEW),
    })
}

pub(crate) fn tools() -> Json {
    let mut photo = photo_props();
    let m = photo.as_object_mut().unwrap();
    m.insert(
        "path".into(),
        prop("string", "Absolute path of the .png file"),
    );
    m.insert(
        "overwrite".into(),
        prop("boolean", "Replace an existing file"),
    );
    m.insert("color".into(), prop("string", "Part color as RRGGBB"));
    m.insert("finish".into(), prop_enum(&["matte", "satin", "gloss"], ""));
    m.insert("studio".into(), prop_enum(&["dark", "light"], ""));
    m.insert(
        "layer_lines".into(),
        prop("boolean", "Show print layer lines"),
    );

    let wait = prop("boolean", "Wait for the build. Default: true.");
    let mut list = core_tools(photo, wait.clone());
    list.extend(super::model_tools::marks_tools(wait.clone()));
    list.extend(super::model_tools::object_tools(wait.clone()));
    list.extend(super::steps::tools(wait));
    list.extend(super::plugins::tools());
    Json::Array(list)
}

fn core_tools(photo: Json, wait: Json) -> Vec<Json> {
    let sec_axis = json!({
        "type": ["object", "null"],
        "properties": {
            "at": prop("number", "Position on the axis in mm. Default: the model center."),
            "keep": prop_enum(&["+", "-"], "+ keeps the side above the position, - the side below. Default +."),
        },
    });
    vec![
        tool(
            "list_windows",
            "List the open CgeoCAD windows and their models. Use this when more than one window is open.",
            true,
            false,
            no_args(),
        ),
        tool(
            "select_window",
            "Send the next tool calls to this window. Without a selection, the newest window gets them.",
            false,
            false,
            obj(
                json!({ "id": prop("integer", "Window id from list_windows") }),
                &["id"],
            ),
        ),
        tool(
            "get_state",
            "Get the loaded model and the app state: file, build status, last error, mesh size, volume and open edges, changed parameters, parameter sets, view mode, parts, part colors, explode, section cut, the copies on the plate of the Optimize tab and the end of the OpenSCAD log.",
            true,
            false,
            no_args(),
        ),
        tool(
            "get_params",
            "List all Customizer parameters of the loaded model: name, group, description, type, current value, default, and the limits or options.",
            true,
            false,
            no_args(),
        ),
        tool(
            "get_source",
            "Read the OpenSCAD source of the loaded model. Files it includes are not part of the result.",
            true,
            false,
            no_args(),
        ),
        tool(
            "view_model",
            "Render the model to an image and return it, so that you can see it. The whole model is in frame, with the part colors, the explode and the section cut of the window. The window does not change. Default 640 x 480, at most 1024 per side.",
            true,
            false,
            obj(photo_props(), &[]),
        ),
        tool(
            "open_model",
            "Open a .scad file or a .cgeocad project in the window. Starts CgeoCAD when it is not running. A .scad file opens into its unsaved project. The window keeps the values of the previous model in its project.",
            false,
            false,
            obj(
                json!({
                    "path": prop("string", "Absolute path of the .scad or .cgeocad file"),
                    "object": prop("string", "The id of the object of the project to show. Default: the first OpenSCAD object of the active scene"),
                    "wait": wait.clone(),
                }),
                &["path"],
            ),
        ),
        tool(
            "new_model",
            "Write a new .scad file and open it in the window. Starts CgeoCAD when it is not running. The file must not exist. Without source, the file gets a small model with four parameters. Edit the file later and call build to see the change.",
            false,
            false,
            obj(
                json!({
                    "path": prop("string", "Absolute path of the new .scad file"),
                    "source": prop("string", "OpenSCAD source of the new model"),
                    "wait": wait.clone(),
                }),
                &["path"],
            ),
        ),
        tool(
            "set_params",
            "Change Customizer parameters in the window. The change is all or nothing: one bad value rejects the call. Returns the state after the build.",
            false,
            false,
            obj(
                json!({
                    "values": {
                        "type": "object",
                        "description": "Parameter names and new values. Vectors are arrays of numbers.",
                        "additionalProperties": true,
                    },
                    "build": prop("boolean", "Build now. Default: true. With false, the app follows its Auto build switch. The old name render also works."),
                    "wait": wait.clone(),
                }),
                &["values"],
            ),
        ),
        tool(
            "reset_params",
            "Set parameters back to the defaults of the model. Without names, resets all of them.",
            false,
            false,
            obj(
                json!({
                    "names": { "type": "array", "items": { "type": "string" } },
                    "wait": wait.clone(),
                }),
                &[],
            ),
        ),
        tool(
            "build",
            "Build the model: run OpenSCAD again with the current values. Reads the file again when it changed on disk. The old name render also works.",
            false,
            false,
            obj(json!({ "wait": wait.clone() }), &[]),
        ),
        tool(
            "load_parameter_set",
            "Load a saved parameter set. Without a name, loads the model defaults.",
            false,
            false,
            obj(json!({ "name": prop("string", ""), "wait": wait }), &[]),
        ),
        tool(
            "save_parameter_set",
            "Save the current values as a named set in the data of the model. The data is in the project file. A model that is open alone has its data in an unsaved project in the settings folder.",
            false,
            true,
            obj(
                json!({
                    "name": prop("string", ""),
                    "overwrite": prop("boolean", "Replace a set with this name"),
                }),
                &["name"],
            ),
        ),
        tool(
            "export_model",
            "Save the model. The file extension sets the format. .stl and .3mf write the plate of the Optimize tab, as the window does: all print parts in print orientation, with the print fixes that are on, in the plate layout. There is one plate: when the parts need more room than the bed, the slicer arranges them on its plates. A .3mf has one object for each print part and one build item for each copy. .step writes the model as built (with only set in the Optimize state: that part). With slicer, builds each part of the multicolor part list and writes a multicolor .3mf for that slicer. Prepares the plate when it is not ready. Waits for a running build. Fails when the last build failed.",
            false,
            true,
            obj(
                json!({
                    "path": prop("string", "Absolute path of the output file"),
                    "overwrite": prop("boolean", "Replace an existing file"),
                    "slicer": prop_enum(&["prusa", "orca"], "Write a multicolor 3MF for this slicer"),
                }),
                &["path"],
            ),
        ),
        tool(
            "get_optimize",
            "Get the print preparation of the Optimize tab: the state (print area, gap, the part on the plate, the fixes and the values of each print part) and the result: the print parts with count, copies, size, fit, orientation, fix counts, problems and split proposal; the copies on the plate and whether they need more room than the bed; errors. The print area sets the fit and the splits. All print parts are on the one plate. Prepares the plate when it is not ready.",
            true,
            false,
            no_args(),
        ),
        tool(
            "set_optimize",
            "Change the print preparation of the Optimize tab. The keys are those of the state of get_optimize. Objects merge key by key, null removes a key (for example \"only\": null prints all parts, \"parts\": {\"Lid\": null} resets the part Lid). All fixes are off until you turn them on. Returns the result as get_optimize does.",
            false,
            false,
            obj(
                json!({
                    "area": { "type": "array", "items": { "type": "number" }, "description": "Print area [width, depth, height] in mm" },
                    "gap": prop("number", "Gap between the parts on the plate, in mm"),
                    "only": { "type": ["string", "null"], "description": "Put only this print part on the plate. null: all parts." },
                    "fixes": {
                        "type": "object",
                        "description": "The print fixes",
                        "properties": {
                            "teardrops": prop("boolean", "Teardrop holes: round holes with a horizontal axis get a 45 degree point"),
                            "bridges": prop("boolean", "Bridged ceilings start on straight edges"),
                            "hole_above": prop_enum(&["sacrificial", "stepped"], "A hole above a bridge: sacrificial layers or a stepped bridge"),
                            "sacrificial_layers": prop("integer", "1 to 10"),
                            "chamfer": prop("boolean", "45 degree chamfer of the bed edges"),
                            "chamfer_mm": prop("number", "Bed chamfer size in mm"),
                            "brim": prop("boolean", "A one-layer brim on small bed islands"),
                            "brim_w": prop("number", "Brim width in mm"),
                            "brim_gap": prop("number", "Gap between the brim and the rest of the part in mm"),
                            "hole_size": prop("boolean", "Hole size: round holes with a vertical axis get the diameter of the model plus hole_add"),
                            "hole_add": prop("number", "The hole size fix adds this to the diameter in mm, 0 to 1"),
                            "ears": prop("boolean", "Mouse ears: a one-layer disk on each sharp bed corner of a large part"),
                            "ear_d": prop("number", "Mouse ear diameter in mm, 5 to 30"),
                            "ear_min": prop("number", "A part gets mouse ears when its long side on the bed is this or more, in mm, 20 to 300"),
                        },
                    },
                    "parts": {
                        "type": "object",
                        "description": "Values of each print part, by name: {\"include\": bool, \"orient\": \"model\" | \"auto\" | \"face\", \"down\": [x, y, z] (with face: the model direction that goes down), \"turns\": quarter turns about z, \"split\": {\"joint\": \"flat\" | \"pins\" | \"dovetail\", \"cuts\": [[axis 0 to 2, position mm]], \"clearance\": mm}}. A split_proposal of get_optimize is a valid split.",
                        "additionalProperties": { "type": ["object", "null"] },
                    },
                    "not_printed": {
                        "type": ["array", "null"],
                        "items": { "type": "string" },
                        "description": "The parts of the model that do not go to the plate, by part name, as the Printable switch of the Model tab. They are not print parts and are not exported. [] or null: all parts are printed.",
                    },
                    "wait": prop("boolean", "Wait for the plate. Default: true."),
                }),
                &[],
            ),
        ),
        tool(
            "save_photo",
            "Render a path traced photo of the model and save it as PNG. The whole model is in frame, with the part colors, the explode and the section cut of the window. The call stops after 40 seconds and saves the samples it has.",
            false,
            true,
            obj(photo, &["path"]),
        ),
        tool(
            "slice",
            "Slice the plate of the Optimize tab and return layers, filament, weight and a rough print time. Given values also change the print settings of the Optimize tab.",
            false,
            false,
            obj(
                json!({
                    "layer_height": prop("number", "mm"),
                    "first_layer": prop("number", "mm"),
                    "line_width": prop("number", "mm"),
                    "walls": prop("integer", ""),
                    "infill": prop("number", "Percent, 0 to 100"),
                    "solid_layers": prop("integer", "Solid layers at the top and at the bottom"),
                    "speed": prop("number", "mm/s"),
                }),
                &[],
            ),
        ),
        tool(
            "set_view",
            "Change what the window shows. All fields are optional.",
            false,
            false,
            obj(
                json!({
                    "mode": prop_enum(&["model", "optimize", "render"], "The tab of the right panel. The old names slice and photo also work."),
                    "view": prop_enum(&["iso", "top", "front", "right"], ""),
                    "fit": prop("boolean", "Fit the model in the view"),
                    "all_objects": prop("boolean", "The Model tab of a project: true shows all objects of the active scene at their places and fits them when they are built, as Show all in the Objects card. false shows only the selected object. get_state gives it as project.all_objects."),
                    "wireframe": prop("boolean", ""),
                    "grid": prop("boolean", ""),
                    "projection": prop_enum(&["parallel", "persp", "iso"], "parallel: parallel projection, persp: perspective. iso is the old name of parallel. The Render tab and the photo use perspective."),
                    "layers": prop("boolean", "The 3D view of the Optimize tab: true shows the Layers view (the slice of the plate), false the Plate view. The Layers card has the same switch."),
                    "layer": prop("integer", "Slice layer of the Optimize tab, from 1"),
                    "render": prop("boolean", "true starts the path-traced render of the Render tab, as the Render button does. The tab does not start it by itself. false stops it. It needs the Render tab. The render stops when the view or a render setting changes. To save an image, use save_photo."),
                    "part_colors": prop("boolean", "Show each part in a different color. The 3D view, the photo and the images use the part colors."),
                    "explode": prop("number", "Move the parts apart by this distance in mm. The part farthest from the model center moves this far. 0 turns the explode off. The Optimize tab shows no explode."),
                    "explode_axis": prop_enum(&["all", "x", "y", "z"], "Explode direction: all moves each part away from the model center, x, y or z moves the parts along that axis only. Turns the explode on."),
                    "section": {
                        "type": "object",
                        "description": "Section cut: cut the model across x, y or z and keep one side, for example {\"x\": {\"at\": 12.5, \"keep\": \"+\"}}. The object replaces all cuts: a missing or null axis has no cut, and {} turns all cuts off. Two or three cuts together keep only the space that all of them keep. The cut moves with each part in the explode. The cuts and the sides to keep stay in all tabs. In the Optimize tab, the cuts go across the plate: at is a position on the bed (default: the center of the plate), and the plate has its own positions. get_state shows the positions of the current tab. The 3D view, the layers, the photo and the images show the cut. The photo and the images show the cut of the model. The export does not use the cut.",
                        "properties": { "x": sec_axis.clone(), "y": sec_axis.clone(), "z": sec_axis },
                    },
                }),
                &[],
            ),
        ),
    ]
}
