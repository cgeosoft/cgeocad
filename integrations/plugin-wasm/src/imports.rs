//! The host imports of the module `cgeocad` (see the ABI in `cgeocad-plugin-sdk`).
//!
//! Each import reads its input from the memory of the guest, calls the [`Host`] of the call that runs now and
//! writes its result into a buffer that the export `cgeocad_alloc` of the guest gives.
//!
//! [`Host`]: cgeocad_plugin_api::Host

use crate::state::State;
use cgeocad_plugin_api::{Failure, Mesh};
use cgeocad_plugin_sdk::abi::{self, pack};
use serde::Deserialize;
use wasmtime::{Caller, Engine, Extern, Linker, Memory};

fn memory(caller: &mut Caller<'_, State>) -> wasmtime::Result<Memory> {
    match caller.get_export(abi::EXPORT_MEMORY) {
        Some(Extern::Memory(m)) => Ok(m),
        _ => Err(wasmtime::format_err!("the module has no memory export")),
    }
}

/// Copies `len` bytes at `ptr` out of the memory of the guest.
fn read(caller: &mut Caller<'_, State>, ptr: u32, len: u32) -> wasmtime::Result<Vec<u8>> {
    let mem = memory(caller)?;
    let mut out = vec![0u8; len as usize];
    mem.read(&*caller, ptr as usize, &mut out)?;
    Ok(out)
}

fn read_text(caller: &mut Caller<'_, State>, ptr: u32, len: u32) -> wasmtime::Result<String> {
    Ok(String::from_utf8_lossy(&read(caller, ptr, len)?).into_owned())
}

/// Copies bytes into a new buffer of the guest. Gives the packed pointer and length, or 0 when the guest has no
/// memory for them.
fn write(caller: &mut Caller<'_, State>, bytes: &[u8]) -> wasmtime::Result<u64> {
    let alloc = match caller.get_export(abi::EXPORT_ALLOC) {
        Some(Extern::Func(f)) => f.typed::<u32, u32>(&*caller)?,
        _ => return Err(wasmtime::format_err!("the module has no alloc export")),
    };
    let len = u32::try_from(bytes.len())?;
    let ptr = alloc.call(&mut *caller, len)?;
    if ptr == 0 {
        return Ok(0);
    }
    memory(caller)?.write(&mut *caller, ptr as usize, bytes)?;
    Ok(pack(ptr, len))
}

fn no_host() -> Failure {
    Failure::new("no-host", "No host is set for this call.")
}

fn mesh_reply(result: Result<Mesh, Failure>) -> Vec<u8> {
    match result {
        Ok(m) => abi::reply_ok(&m),
        Err(f) => abi::reply_err(&f),
    }
}

#[derive(Deserialize)]
struct BuildIn {
    source: String,
    #[serde(default)]
    meshes: Vec<Mesh>,
}

/// The host name of an `https` URL, in lower case. `None` for other URLs.
pub(crate) fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = host.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn fetch_allowed(state: &State, url: &str) -> Result<(), Failure> {
    let Some(host) = https_host(url) else {
        return Err(Failure::new(
            "permission",
            format!("A plugin can fetch only https URLs, not `{url}`."),
        ));
    };
    if state
        .permissions
        .net
        .iter()
        .any(|n| n.eq_ignore_ascii_case(&host))
    {
        Ok(())
    } else {
        Err(Failure::new(
            "permission",
            format!("The plugin has no permission for the host `{host}`."),
        ))
    }
}

/// A linker with the imports of the module `cgeocad` and nothing else: no WASI, no files, no clock.
pub(crate) fn linker(engine: &Engine) -> wasmtime::Result<Linker<State>> {
    let mut l = Linker::new(engine);
    let m = abi::IMPORT_MODULE;
    l.func_wrap(
        m,
        abi::IMPORT_LOG,
        |mut c: Caller<'_, State>, ptr: u32, len: u32| -> wasmtime::Result<()> {
            let text = read_text(&mut c, ptr, len)?;
            if let Some(h) = c.data_mut().host.get() {
                h.log(&text);
            }
            Ok(())
        },
    )?;
    l.func_wrap(
        m,
        abi::IMPORT_PROGRESS,
        |mut c: Caller<'_, State>, done: f32| -> u32 {
            let d = c.data_mut();
            let go_on = d.host.get().is_none_or(|h| h.progress(done));
            if !go_on {
                d.cancel_now();
            }
            u32::from(go_on && !d.cancel.load(std::sync::atomic::Ordering::Relaxed))
        },
    )?;
    l.func_wrap(
        m,
        abi::IMPORT_STORE_GET,
        |mut c: Caller<'_, State>, ptr: u32, len: u32| -> wasmtime::Result<u64> {
            let key = read_text(&mut c, ptr, len)?;
            let value = c.data_mut().host.get().and_then(|h| h.store_get(&key));
            match value {
                Some(v) => write(&mut c, v.to_string().as_bytes()),
                None => Ok(0),
            }
        },
    )?;
    l.func_wrap(
        m,
        abi::IMPORT_STORE_SET,
        |mut c: Caller<'_, State>, kp: u32, kl: u32, vp: u32, vl: u32| -> wasmtime::Result<()> {
            let key = read_text(&mut c, kp, kl)?;
            let value = read(&mut c, vp, vl)?;
            let value = serde_json::from_slice(&value).unwrap_or(serde_json::Value::Null);
            if let Some(h) = c.data_mut().host.get() {
                h.store_set(&key, value);
            }
            Ok(())
        },
    )?;
    l.func_wrap(
        m,
        abi::IMPORT_SHAPE_MESH,
        |mut c: Caller<'_, State>, ptr: u32, len: u32| -> wasmtime::Result<u64> {
            let shape = read_text(&mut c, ptr, len)?;
            let r = match c.data_mut().host.get() {
                Some(h) => h.shape_mesh(&shape),
                None => Err(no_host()),
            };
            write(&mut c, &mesh_reply(r))
        },
    )?;
    l.func_wrap(
        m,
        abi::IMPORT_BUILD_SCAD,
        |mut c: Caller<'_, State>, ptr: u32, len: u32| -> wasmtime::Result<u64> {
            let input = read(&mut c, ptr, len)?;
            let r = match serde_json::from_slice::<BuildIn>(&input) {
                Err(e) => Err(Failure::new("abi", format!("build_scad: {e}"))),
                Ok(_) if !c.data().permissions.engine => Err(Failure::new(
                    "permission",
                    "The plugin has no permission to run OpenSCAD.",
                )),
                Ok(b) => match c.data_mut().host.get() {
                    Some(h) => h.build_scad(&b.source, &b.meshes),
                    None => Err(no_host()),
                },
            };
            write(&mut c, &mesh_reply(r))
        },
    )?;
    l.func_wrap(
        m,
        abi::IMPORT_FETCH,
        |mut c: Caller<'_, State>, ptr: u32, len: u32| -> wasmtime::Result<u64> {
            let url = read_text(&mut c, ptr, len)?;
            let r = fetch_allowed(c.data(), &url).and_then(|()| match c.data_mut().host.get() {
                Some(h) => h.fetch(&url),
                None => Err(no_host()),
            });
            let reply = match r {
                Ok(bytes) => abi::reply_bytes(&bytes),
                Err(f) => abi::reply_err(&f),
            };
            write(&mut c, &reply)
        },
    )?;
    Ok(l)
}
