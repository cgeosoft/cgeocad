//! Discovering, launching, and calling running CgeoCAD window instances over local TCP.

use super::{CALL_TIMEOUT, endpoint_dir};
use serde_json::{Value as Json, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

pub(super) struct Instance {
    pub pid: u64,
    addr: SocketAddr,
    token: String,
    started: u64,
}

impl Instance {
    pub fn call(&self, tool: &str, args: &Json) -> Result<Json, String> {
        let closed = |e: std::io::Error| format!("CgeoCAD connection failed: {e}");
        let stream = TcpStream::connect_timeout(&self.addr, Duration::from_secs(2))
            .map_err(|e| format!("CgeoCAD window is gone: {e}"))?;
        stream
            .set_read_timeout(Some(CALL_TIMEOUT))
            .map_err(closed)?;
        let msg = json!({ "token": self.token, "tool": tool, "args": args });
        writeln!(&stream, "{msg}").map_err(closed)?;
        let mut line = String::new();
        BufReader::new(&stream)
            .read_line(&mut line)
            .map_err(closed)?;
        if line.is_empty() {
            return Err("The window closed the connection.".into());
        }
        let reply: Json = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        match reply.get("error") {
            Some(e) => Err(e.as_str().unwrap_or("unknown error").to_string()),
            None => Ok(reply["ok"].clone()),
        }
    }
}

/// The windows that answer, newest first. Files of dead windows are removed.
pub(super) fn instances() -> Vec<Instance> {
    let Some(entries) = endpoint_dir().and_then(|d| std::fs::read_dir(d).ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let Some(j) = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Json>(&t).ok())
        else {
            continue;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], j["port"].as_u64().unwrap_or(0) as u16));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        out.push(Instance {
            pid: j["pid"].as_u64().unwrap_or(0),
            addr,
            token: j["token"].as_str().unwrap_or("").to_string(),
            started: j["started"].as_u64().unwrap_or(0),
        });
    }
    out.sort_by_key(|i| std::cmp::Reverse(i.started));
    out
}

/// Starts a window and waits until it listens.
pub(super) fn launch() -> Result<Instance, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Cannot start CgeoCAD: {e}"))?;
    let until = Instant::now() + Duration::from_secs(15);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
        if let Some(i) = instances().into_iter().next() {
            return Ok(i);
        }
    }
    Err("CgeoCAD started, but its window does not answer. \
         Check that the MCP option is on in File > Settings."
        .into())
}
