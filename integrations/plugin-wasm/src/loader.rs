//! The engine, the ticker thread, the compile with the disk cache and the compiled module.

use crate::boundary;
use crate::cache::{self, DiskCache};
use crate::imports;
use crate::instance::WasmPlugin;
use crate::state::State;
use cgeocad_plugin_api::manifest::Permissions;
use cgeocad_plugin_api::{CONTRACT_VERSION, Failure, Manifest, Plugin, Runtime, compatible};
use cgeocad_plugin_sdk::abi;
use cgeocad_plugin_sdk::hash::{hex, sha256};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use wasmtime::{Config, Engine, ExternType, InstancePre, Linker, Module};

/// The time between two ticks of the epoch. The time limit and a cancel act at most this late.
pub const TICK: Duration = Duration::from_millis(10);

/// The limits and the cache of a loader.
#[derive(Clone, Debug)]
pub struct Options {
    /// The largest linear memory of one instance, in bytes. Default 256 MB.
    pub memory: usize,
    /// The longest time of one call. Default 10 s.
    pub time: Duration,
    /// Fuel for each call, if the host wants a limit that does not depend on the speed of the computer. A call
    /// with no fuel left stops with the code `timeout`. Fuel makes the code slower. Default none.
    pub fuel: Option<u64>,
    /// The folder of the compiled-module cache. Default none: no cache.
    pub cache_dir: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            memory: 256 << 20,
            time: Duration::from_secs(10),
            fuel: None,
            cache_dir: None,
        }
    }
}

/// Makes a failure of the loader.
pub(crate) fn fail(code: &str, what: &str, e: impl std::fmt::Display) -> Failure {
    Failure::new(code, format!("{what}: {e}"))
}

pub(crate) struct Shared {
    pub(crate) engine: Engine,
    pub(crate) linker: Linker<State>,
    pub(crate) options: Options,
    cache: Option<DiskCache>,
    stop: Arc<AtomicBool>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The `wasm` loader: one engine with its settings, a ticker thread for the time limit and the compiled cache.
///
/// Make one loader for the app and keep it. The ticker thread stops when the loader and all its compiled
/// modules and plugins are dropped.
#[derive(Clone)]
pub struct Loader {
    shared: Arc<Shared>,
}

fn engine(options: &Options) -> Result<Engine, Failure> {
    let mut c = Config::new();
    c.epoch_interruption(true);
    c.consume_fuel(options.fuel.is_some());
    #[cfg(feature = "compile")]
    c.cranelift_opt_level(wasmtime::OptLevel::Speed);
    Engine::new(&c).map_err(|e| fail("engine", "The WASM engine does not start", e))
}

impl Loader {
    /// Makes a loader.
    pub fn new(options: Options) -> Result<Loader, Failure> {
        let engine = engine(&options)?;
        let linker = imports::linker(&engine).map_err(|e| fail("engine", "imports", e))?;
        let stop = Arc::new(AtomicBool::new(false));
        let (e, s) = (engine.clone(), stop.clone());
        std::thread::Builder::new()
            .name("cgeocad-wasm-ticker".into())
            .spawn(move || {
                while !s.load(Ordering::Relaxed) {
                    std::thread::sleep(TICK);
                    e.increment_epoch();
                }
            })
            .map_err(|e| fail("engine", "The ticker thread does not start", e))?;
        let cache = options.cache_dir.clone().map(|dir| DiskCache { dir });
        Ok(Loader {
            shared: Arc::new(Shared {
                engine,
                linker,
                options,
                cache,
                stop,
            }),
        })
    }

    /// The options of the loader.
    pub fn options(&self) -> &Options {
        &self.shared.options
    }

    /// Tells if this build can compile WASM (the cargo feature `compile`).
    pub fn can_compile() -> bool {
        cfg!(feature = "compile")
    }

    /// The file name of the cache entry of a module.
    pub fn cache_key(&self, wasm: &[u8]) -> String {
        cache::key(&sha256(wasm), self.shared.options.fuel.is_some())
    }

    /// Compiles a module, or loads it from the cache. A cache entry with a changed byte is removed and compiled
    /// again. Without the feature `compile`, a module that is not in the cache gives the failure `no-compiler`.
    pub fn compile(&self, wasm: &[u8]) -> Result<Compiled, Failure> {
        let start = Instant::now();
        let sha = sha256(wasm);
        let key = cache::key(&sha, self.shared.options.fuel.is_some());
        if let Some(c) = &self.shared.cache
            && let Some(bytes) = c.get(&key)
        {
            match self.deserialize_framed(&bytes, Some(&sha)) {
                Ok(m) => return self.compiled(m, sha, true, start),
                Err(_) => c.remove(&key),
            }
        }
        let module = self.compile_new(wasm, &sha, &key)?;
        self.compiled(module, sha, false, start)
    }

    /// Compiles a module and writes it to the cache.
    #[cfg(feature = "compile")]
    fn compile_new(&self, wasm: &[u8], sha: &[u8; 32], key: &str) -> Result<Module, Failure> {
        let module = Module::new(&self.shared.engine, wasm)
            .map_err(|e| fail("compile", "The module does not compile", e))?;
        if let Some(c) = &self.shared.cache {
            let code = module
                .serialize()
                .map_err(|e| fail("compile", "serialize", e))?;
            c.put(key, &cache::frame(sha, &code));
        }
        Ok(module)
    }

    #[cfg(not(feature = "compile"))]
    fn compile_new(&self, _wasm: &[u8], _sha: &[u8; 32], _key: &str) -> Result<Module, Failure> {
        Err(Failure::new(
            "no-compiler",
            "This build of CgeoCAD has no WASM compiler. It loads only plugins compiled before.",
        ))
    }

    /// Compiles a module into the compiled form that [`Loader::load_precompiled`] accepts. The result is for
    /// the `wasmtime` version, the system and the settings of this loader.
    #[cfg(feature = "compile")]
    pub fn precompile(&self, wasm: &[u8]) -> Result<Vec<u8>, Failure> {
        let code = self
            .shared
            .engine
            .precompile_module(wasm)
            .map_err(|e| fail("compile", "The module does not compile", e))?;
        Ok(cache::frame(&sha256(wasm), &code))
    }

    /// Loads a module that [`Loader::precompile`] made. A changed byte gives the failure `cache`.
    pub fn load_precompiled(&self, bytes: &[u8]) -> Result<Compiled, Failure> {
        let start = Instant::now();
        let (sha, _) = cache::unframe(bytes)
            .map_err(|b| fail("cache", "The compiled module is damaged", format!("{b:?}")))?;
        let module = self.deserialize_framed(bytes, None)?;
        self.compiled(module, sha, true, start)
    }

    fn deserialize_framed(&self, bytes: &[u8], want: Option<&[u8; 32]>) -> Result<Module, Failure> {
        let (sha, code) = cache::unframe(bytes)
            .map_err(|b| fail("cache", "The compiled module is damaged", format!("{b:?}")))?;
        if want.is_some_and(|w| *w != sha) {
            return Err(Failure::new(
                "cache",
                "The compiled module is of another WASM module.",
            ));
        }
        boundary::deserialize(&self.shared.engine, code)
            .map_err(|e| fail("cache", "The compiled module does not load", e))
    }

    fn compiled(
        &self,
        module: Module,
        sha: [u8; 32],
        from_cache: bool,
        start: Instant,
    ) -> Result<Compiled, Failure> {
        check_imports(&module)?;
        let pre = self
            .shared
            .linker
            .instantiate_pre(&module)
            .map_err(|e| fail("abi", "The module does not link", e))?;
        Ok(Compiled {
            shared: self.shared.clone(),
            pre,
            sha,
            permissions: Permissions::default(),
            id: String::new(),
            from_cache,
            time: start.elapsed(),
        })
    }

    /// Compiles (or loads from the cache) the module of a plugin and makes one instance.
    pub fn load(&self, wasm: &[u8], manifest: &Manifest) -> Result<WasmPlugin, Failure> {
        self.compile(wasm)?.with_manifest(manifest)?.instantiate()
    }

    /// The same as [`Loader::load`], as a `Box<dyn Plugin>` for the plugin host.
    pub fn load_boxed(&self, wasm: &[u8], manifest: &Manifest) -> Result<Box<dyn Plugin>, Failure> {
        Ok(Box::new(self.load(wasm, manifest)?))
    }
}

const IMPORTS: [&str; 7] = [
    abi::IMPORT_LOG,
    abi::IMPORT_PROGRESS,
    abi::IMPORT_STORE_GET,
    abi::IMPORT_STORE_SET,
    abi::IMPORT_SHAPE_MESH,
    abi::IMPORT_BUILD_SCAD,
    abi::IMPORT_FETCH,
];

/// Checks that the module imports only functions of the module `cgeocad` and exports the functions of the ABI.
fn check_imports(module: &Module) -> Result<(), Failure> {
    for i in module.imports() {
        if i.module() != abi::IMPORT_MODULE || !IMPORTS.contains(&i.name()) {
            return Err(Failure::new(
                "abi",
                format!(
                    "The module imports `{}.{}`, which the host does not give. A plugin can use only the host \
                     functions of the contract (no WASI).",
                    i.module(),
                    i.name()
                ),
            ));
        }
    }
    for name in [
        abi::EXPORT_ABI,
        abi::EXPORT_ALLOC,
        abi::EXPORT_FREE,
        abi::EXPORT_CALL,
    ] {
        if !matches!(module.get_export(name), Some(ExternType::Func(_))) {
            return Err(Failure::new(
                "abi",
                format!("The module has no export `{name}`. Use `export_plugin!` of the SDK."),
            ));
        }
    }
    if !matches!(
        module.get_export(abi::EXPORT_MEMORY),
        Some(ExternType::Memory(_))
    ) {
        return Err(Failure::new("abi", "The module exports no memory."));
    }
    Ok(())
}

/// A compiled module, ready for instances. Clones are cheap and share the machine code.
#[derive(Clone)]
pub struct Compiled {
    pub(crate) shared: Arc<Shared>,
    pub(crate) pre: InstancePre<State>,
    sha: [u8; 32],
    pub(crate) permissions: Permissions,
    pub(crate) id: String,
    from_cache: bool,
    time: Duration,
}

impl Compiled {
    /// Checks the manifest of the plugin and takes its id and permissions.
    ///
    /// The runtime must be `wasm`, and the contract version must be compatible with this host.
    pub fn with_manifest(mut self, manifest: &Manifest) -> Result<Compiled, Failure> {
        if manifest.runtime != Runtime::Wasm {
            return Err(Failure::new(
                "manifest",
                format!("The plugin `{}` is not a WASM plugin.", manifest.id),
            ));
        }
        if !compatible(CONTRACT_VERSION, &manifest.api) {
            return Err(Failure::new(
                "contract",
                format!(
                    "The plugin `{}` needs the contract {}. This CgeoCAD has the contract {CONTRACT_VERSION}.",
                    manifest.id, manifest.api
                ),
            ));
        }
        self.permissions = manifest.permissions.clone();
        self.id = manifest.id.clone();
        Ok(self)
    }

    /// The SHA-256 of the WASM module, as 64 hex digits.
    pub fn module_sha256(&self) -> String {
        hex(&self.sha)
    }

    /// `true` when the machine code came from the cache or from a precompiled file.
    pub fn from_cache(&self) -> bool {
        self.from_cache
    }

    /// The time of the compile or of the load from the cache.
    pub fn time(&self) -> Duration {
        self.time
    }

    /// Makes a new instance with its own memory and the limits of the loader.
    pub fn instantiate(&self) -> Result<WasmPlugin, Failure> {
        WasmPlugin::new(self.clone())
    }

    /// Makes `n` instances, for example one for each thread of the slicer. They share the machine code.
    pub fn instances(&self, n: usize) -> Result<Vec<WasmPlugin>, Failure> {
        (0..n).map(|_| self.instantiate()).collect()
    }
}
