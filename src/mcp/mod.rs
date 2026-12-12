//! MCP server, so that Claude Desktop and other MCP clients can drive the app.
//!
//! The client starts `cgeocad mcp` and speaks JSON-RPC on stdin and stdout.
//! That process holds no model. It passes each tool call to a running window.
//! Each window listens on a free loopback TCP port and writes `<config>/mcp/<pid>.json`.

pub mod instance;
mod model_tools;
pub mod plugins;
pub mod schema;
pub mod steps;

use self::instance::{Instance, instances, launch};
pub(crate) use self::schema::tools;
use anyhow::{Context, Result};
use serde_json::{Value as Json, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PROTOCOL_VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];
const MAX_LINE: u64 = 1 << 20;
pub(super) const CALL_TIMEOUT: Duration = Duration::from_secs(70);

const INSTRUCTIONS: &str = "CgeoCAD shows a project of OpenSCAD models in a desktop window. \
The window shows the objects of the active scene. The parameter tools work on the selected object. \
list_objects lists the objects. add_object, set_object, place_object, remove_object and set_scene change the project. \
Start with get_state, then get_params to see the Customizer parameters and their limits. \
Use get_source to read the model code. Use view_model to see the model as an image. \
set_params changes values in the window and waits for the build (the OpenSCAD run). \
The mesh data in the reply shows the result. If the status is failed, read the error and the log. \
get_optimize shows the print preparation: the print parts, the plate, the fixes and the problems. \
set_optimize changes it. export_model writes the plate as STL or 3MF, and the model as STEP.";

pub(super) fn endpoint_dir() -> Option<PathBuf> {
    Some(crate::openscad::config_dir()?.join("mcp"))
}

/// One tool call inside a window.
pub struct Request {
    pub tool: String,
    pub args: Json,
    pub reply: Sender<Result<Json, String>>,
}

/// The listener of a window. The endpoint file goes away with it.
pub struct Server {
    pub requests: Receiver<Request>,
    endpoint: PathBuf,
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.endpoint);
        self.stop.store(true, Ordering::Relaxed);
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(200));
    }
}

fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(text.as_bytes())
}

fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// Starts the listener of this window. `wake` runs after each request.
pub fn serve(wake: impl Fn() + Send + Clone + 'static) -> Result<Server> {
    let mut raw = [0u8; 32];
    getrandom::fill(&mut raw).map_err(|e| anyhow::anyhow!("no random source: {e}"))?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();

    let listener = TcpListener::bind(("127.0.0.1", 0)).context("cannot open a local port")?;
    let port = listener.local_addr()?.port();
    let dir = endpoint_dir().context("no config folder")?;
    std::fs::create_dir_all(&dir)?;
    let pid = std::process::id();
    let endpoint = dir.join(format!("{pid}.json"));
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    write_private(
        &endpoint,
        &json!({ "pid": pid, "port": port, "token": token, "started": started }).to_string(),
    )?;

    let (tx, requests) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(stream) = stream else { continue };
            let (tx, token, wake) = (tx.clone(), token.clone(), wake.clone());
            std::thread::spawn(move || {
                let _ = connection(stream, &tx, &token, wake);
            });
        }
    });
    Ok(Server {
        requests,
        endpoint,
        port,
        stop,
    })
}

fn connection(
    stream: TcpStream,
    tx: &Sender<Request>,
    token: &str,
    wake: impl Fn(),
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(MAX_LINE)).read_line(&mut line)?;
    let msg: Json = serde_json::from_str(&line).unwrap_or_default();
    if !same_token(msg["token"].as_str().unwrap_or(""), token) {
        return Ok(());
    }
    let (reply, rx) = channel();
    let req = Request {
        tool: msg["tool"].as_str().unwrap_or("").to_string(),
        args: msg["args"].clone(),
        reply,
    };
    let result = if tx.send(req).is_ok() {
        wake();
        rx.recv_timeout(CALL_TIMEOUT - Duration::from_secs(2))
            .unwrap_or_else(|_| {
                Err("The window does not respond. It may be minimized or hidden.".into())
            })
    } else {
        Err("The window is closing.".into())
    };
    let out = match result {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": e }),
    };
    writeln!(&stream, "{out}")
}

/// Text or image content for a tool result.
fn content(v: &Json) -> Json {
    if let Some(data) = v.get("image") {
        json!([
            { "type": "image", "data": data, "mimeType": "image/png" },
            { "type": "text", "text": v["info"].to_string() },
        ])
    } else {
        json!([{ "type": "text", "text": serde_json::to_string_pretty(v).unwrap_or_default() }])
    }
}

/// The current name of a tool. `render` is the name of `build` before 0.7.
fn new_name(name: &str) -> &str {
    match name {
        "render" => "build",
        other => other,
    }
}

#[derive(Default)]
struct Bridge {
    selected: Option<u64>,
}

impl Bridge {
    fn window(&self) -> Result<Instance, String> {
        let mut all = instances();
        if all.is_empty() {
            return Err("CgeoCAD is not running, or its MCP option is off. \
                 Call open_model with a path to start it."
                .into());
        }
        let at = self
            .selected
            .and_then(|s| all.iter().position(|i| i.pid == s));
        Ok(all.remove(at.unwrap_or(0)))
    }

    fn list_windows(&self) -> Result<Json, String> {
        let all = instances();
        let current = self.window().ok().map(|i| i.pid);
        let list: Vec<Json> = all
            .iter()
            .map(|i| {
                let st = i.call("get_state", &json!({})).unwrap_or_default();
                json!({
                    "id": i.pid,
                    "file": st["file"],
                    "status": st["status"],
                    "selected": Some(i.pid) == current,
                })
            })
            .collect();
        Ok(json!({ "windows": list }))
    }

    fn call(&mut self, name: &str, args: &Json) -> Result<Json, String> {
        let name = new_name(name);
        match name {
            "list_windows" => self.list_windows(),
            "list_library" => {
                use cgeocad_session::library::{library_json, list_library};
                let st = self
                    .window()
                    .ok()
                    .and_then(|w| w.call("get_state", &json!({})).ok());
                plugins::library_for(st.as_ref().and_then(|s| s["file"].as_str()));
                Ok(library_json(&list_library()))
            }
            "select_window" => {
                let id = args["id"].as_u64().ok_or("id must be a number")?;
                if !instances().iter().any(|i| i.pid == id) {
                    return Err(format!("No window with id {id}."));
                }
                self.selected = Some(id);
                self.list_windows()
            }
            "open_model" | "new_model" => {
                let window = match self.window() {
                    Ok(w) => w,
                    Err(_) => launch()?,
                };
                window.call(name, args)
            }
            _ if tools()
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["name"] == name) =>
            {
                self.window()?.call(name, args)
            }
            _ => Err(format!("Unknown tool {name}.")),
        }
    }

    fn handle(&mut self, msg: &Json) -> Option<Json> {
        let id = msg.get("id")?.clone();
        let method = msg["method"].as_str().unwrap_or("");
        let result = match method {
            "initialize" => {
                let asked = msg["params"]["protocolVersion"].as_str().unwrap_or("");
                let latest = *PROTOCOL_VERSIONS.last().unwrap();
                let version = PROTOCOL_VERSIONS
                    .into_iter()
                    .find(|v| *v == asked)
                    .unwrap_or(latest);
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {}, "prompts": {} },
                    "serverInfo": { "name": "cgeocad", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools() }),
            "prompts/list" => plugins::prompts_list(),
            "prompts/get" => match plugins::prompts_get(&msg["params"]) {
                Ok(v) => v,
                Err(e) => {
                    return Some(
                        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": e } }),
                    );
                }
            },
            "tools/call" => {
                let name = msg["params"]["name"].as_str().unwrap_or("");
                let empty = json!({});
                let args = msg["params"].get("arguments").unwrap_or(&empty);
                match self.call(name, args) {
                    Ok(v) => json!({ "content": content(&v), "isError": false }),
                    Err(e) => {
                        json!({ "content": [{ "type": "text", "text": e }], "isError": true })
                    }
                }
            }
            _ => {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("Unknown method {method}") },
                }));
            }
        };
        Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }
}

/// `cgeocad mcp`: serves MCP on stdin and stdout until the client closes them.
pub fn run() -> Result<()> {
    let mut bridge = Bridge::default();
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let out = match serde_json::from_str::<Json>(&line) {
            Ok(msg) => bridge.handle(&msg),
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": e.to_string() },
            })),
        };
        if let Some(out) = out {
            writeln!(stdout, "{out}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

/// Standard base64 for image results.
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../suite/inline/src/mcp.rs"]
mod tests;
