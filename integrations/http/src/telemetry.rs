//! Optional usage analytics and error reports, sent to PostHog (EU cloud).
//!
//! The plan for this code is in `docs/telemetry-consent.md`. Do not add a field
//! here without a change to that plan, the consent text in `src/app.rs`,
//! `README.md` and the Privacy Notice. Raise `NOTICE_VERSION` when the data, the
//! purpose or the recipient changes.
//!
//! - Each option stays off until the user turns it on for the current notice.
//! - A debug build or a build with no `POSTHOG_API_KEY` sends nothing and does
//!   not ask. Only the window sends data: the CLI never turns this on.
//! - Analytics use a random ID in the settings folder. It stays there until the
//!   user resets it, because a deletion request needs it.
//! - An error report has a new random ID and no error text. See `report`.
//! - There is no vendor SDK, so no vendor autocapture. `filter` is the final
//!   allowlist before each send.

mod consent;
mod report;

pub use consent::{Loaded, NOTICE_VERSION, Source};

use report::{Capture, Limit, WINDOW_PANIC};
use serde_json::{Map, Value, json};
use std::panic::PanicHookInfo;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

const KEY: Option<&str> = option_env!("POSTHOG_API_KEY");
/// Only for tests against a local server.
const HOST: Option<&str> = option_env!("POSTHOG_HOST");
const EU_HOST: &str = "https://eu.i.posthog.com";
/// The version of the app. The app sets it at the start (`set_app_version`).
static APP_VERSION: OnceLock<&'static str> = OnceLock::new();
const TIMEOUT: Duration = Duration::from_secs(5);
/// A panic waits this long for its report. The process can end after that.
const HOOK_WAIT: Duration = Duration::from_secs(2);
/// All sends run on threads with this name. A panic there is not reported.
const THREAD: &str = "telemetry";
pub const PRIVACY_URL: &str = "https://cad.cgeosoft.com/privacy/";

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::new(
        usable_key(KEY, cfg!(debug_assertions)).map(str::to_string),
        cgeocad_store::config_dir(),
        Arc::new(Http),
    )
});

/// A view of the window, for the events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Model,
    Optimize,
    Render,
}

impl Screen {
    fn as_str(self) -> &'static str {
        match self {
            Screen::Model => "model",
            Screen::Optimize => "optimize",
            Screen::Render => "render",
        }
    }
}

/// All analytics events. A property is a count, a boolean or a fixed value.
#[derive(Clone, Copy, Debug)]
pub enum Event {
    AppStarted { view: Screen, first_run: bool },
    ModelOpened { parameters: usize },
    ModelExported { format: cgeocad_export::Format },
    ViewChanged { view: Screen },
    PhotoSaved { samples: u32 },
}

impl Event {
    fn name(&self) -> &'static str {
        match self {
            Event::AppStarted { .. } => "app_started",
            Event::ModelOpened { .. } => "model_opened",
            Event::ModelExported { .. } => "model_exported",
            Event::ViewChanged { .. } => "view_changed",
            Event::PhotoSaved { .. } => "photo_saved",
        }
    }

    fn props(&self) -> Value {
        match *self {
            Event::AppStarted { view, first_run } => {
                json!({ "view": view.as_str(), "first_run": first_run })
            }
            Event::ModelOpened { parameters } => json!({ "parameters": parameters }),
            Event::ModelExported { format } => json!({ "format": format.ext() }),
            Event::ViewChanged { view } => json!({ "view": view.as_str() }),
            Event::PhotoSaved { samples } => json!({ "samples": samples }),
        }
    }
}

/// True when this build can send data, so the app must ask the user.
pub fn available() -> bool {
    CLIENT.key.is_some()
}

/// Reads the consent record and applies it.
pub fn load_consent() -> Loaded {
    CLIENT.load()
}

/// The only way to change consent. It records and applies the choice.
pub fn set_consent(analytics: bool, errors: bool, source: Source) -> Result<(), String> {
    CLIENT.set_consent(analytics, errors, source)
}

/// Picks up a choice that another window made.
pub fn reload_consent() {
    CLIENT.reload();
}

/// Queues an analytics event. Does nothing without consent.
pub fn event(event: Event) {
    CLIENT.event(event);
}

/// The install ID, for Settings. This does not make one.
pub fn install_id() -> Option<String> {
    CLIENT.install_id()
}

/// Removes the install ID. The next event makes a new one.
pub fn reset_install_id() {
    CLIENT.reset_install_id();
}

/// Reports panics, then runs the default hook.
/// Sets the version of the app that the events and reports send. The app
/// calls it once, before all other calls.
pub fn set_app_version(version: &'static str) {
    let _ = APP_VERSION.set(version);
}

fn app_version() -> &'static str {
    APP_VERSION.get().copied().unwrap_or_default()
}

pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        CLIENT.on_panic(info);
        default(info);
    }));
}

fn usable_key(key: Option<&'static str>, debug: bool) -> Option<&'static str> {
    key.filter(|k| !debug && k.starts_with("phc_"))
}

/// The way out of the process. Tests use a fake one, so they reach no vendor.
trait Sink: Send + Sync {
    fn send(&self, body: &Value);
}

struct Http;

impl Sink for Http {
    /// Sends one event. It does not retry: a lost event is not important.
    fn send(&self, body: &Value) {
        let url = format!("{}/i/v0/e/", HOST.unwrap_or(EU_HOST));
        let agent = crate::net::agent(TIMEOUT);
        let _ = agent
            .post(&url)
            .content_type("application/json")
            .send(body.to_string());
    }
}

struct Client {
    key: Option<String>,
    dir: Option<PathBuf>,
    sink: Arc<dyn Sink>,
    analytics: AtomicBool,
    errors: AtomicBool,
    /// The time of the consent file when this process last read it.
    stamp: Mutex<Option<SystemTime>>,
    queue: OnceLock<Sender<Value>>,
    limit: Mutex<Limit>,
}

impl Client {
    fn new(key: Option<String>, dir: Option<PathBuf>, sink: Arc<dyn Sink>) -> Client {
        Client {
            key,
            dir,
            sink,
            analytics: AtomicBool::new(false),
            errors: AtomicBool::new(false),
            stamp: Mutex::new(None),
            queue: OnceLock::new(),
            limit: Mutex::new(Limit::default()),
        }
    }

    fn switch(&self, analytics: bool, errors: bool) {
        let usable = self.key.is_some();
        self.analytics.store(analytics && usable, Ordering::Relaxed);
        self.errors.store(errors && usable, Ordering::Relaxed);
    }

    fn set_stamp(&self, stamp: Option<SystemTime>) {
        *self.stamp.lock().unwrap_or_else(|e| e.into_inner()) = stamp;
    }

    fn load(&self) -> Loaded {
        let Some(dir) = &self.dir else {
            self.switch(false, false);
            return Loaded::default();
        };
        self.set_stamp(consent::mtime(dir));
        let loaded = consent::load(dir);
        self.switch(
            loaded.record.allows_analytics(),
            loaded.record.allows_errors(),
        );
        loaded
    }

    fn reload(&self) {
        let Some(dir) = &self.dir else { return };
        let now = consent::mtime(dir);
        if *self.stamp.lock().unwrap_or_else(|e| e.into_inner()) != now {
            self.load();
        }
    }

    /// Reads the file first, so that this keeps a change from another window.
    /// If the write fails, an "off" still applies, and an "on" does not: the app
    /// cannot show that consent without a record.
    fn set_consent(&self, analytics: bool, errors: bool, source: Source) -> Result<(), String> {
        let Some(dir) = &self.dir else {
            self.switch(false, false);
            return Err("no config folder".into());
        };
        let before = consent::load(dir).record;
        let mut record = before.clone();
        record.choose(analytics, errors, source, &consent::now());
        match consent::write(dir, &record) {
            Ok(()) => {
                self.set_stamp(consent::mtime(dir));
                self.switch(record.allows_analytics(), record.allows_errors());
                Ok(())
            }
            Err(e) => {
                self.switch(
                    before.allows_analytics() && analytics,
                    before.allows_errors() && errors,
                );
                if !analytics || !errors {
                    consent::remove(dir);
                }
                Err(e.to_string())
            }
        }
    }

    fn event(&self, event: Event) {
        if !self.analytics.load(Ordering::Relaxed) {
            return;
        }
        let Some(id) = self.install_id().or_else(|| self.new_install_id()) else {
            return;
        };
        let mut props = common();
        props.insert("source".into(), "desktop".into());
        if let Value::Object(own) = event.props() {
            props.extend(own);
        }
        self.queue(self.body(event.name(), &id, props));
    }

    /// Reads only the place of each frame. The panic message stays here.
    fn on_panic(&self, info: &PanicHookInfo<'_>) {
        if !self.errors.load(Ordering::Relaxed) || std::thread::current().name() == Some(THREAD) {
            return;
        }
        let place = info.location().map(|l| (l.file(), l.line(), l.column()));
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        self.report(WINDOW_PANIC, &report::frames(&trace, place));
    }

    fn report(&self, capture: Capture, frames: &[report::Frame]) {
        if !self.errors.load(Ordering::Relaxed) {
            return;
        }
        let Ok(mut limit) = self.limit.try_lock() else {
            return;
        };
        if !limit.allow(report::fingerprint(capture, frames)) {
            return;
        }
        drop(limit);
        let Some(id) = random_id() else { return };
        let mut props = common();
        props.extend(report::properties(capture, frames));
        let Some(body) = filter(self.body("$exception", &id, props)) else {
            return;
        };
        // On its own thread: a panic inside a panic hook ends the process.
        let (done, wait) = channel();
        let sink = self.sink.clone();
        let thread = std::thread::Builder::new().name(THREAD.into());
        let spawned = thread.spawn(move || {
            sink.send(&body);
            let _ = done.send(());
        });
        if spawned.is_ok() {
            let _ = wait.recv_timeout(HOOK_WAIT);
        }
    }

    fn body(&self, event: &str, distinct_id: &str, properties: Map<String, Value>) -> Value {
        json!({
            "api_key": self.key.as_deref().unwrap_or_default(),
            "event": event,
            "distinct_id": distinct_id,
            "properties": properties,
        })
    }

    fn queue(&self, body: Value) {
        let Some(body) = filter(body) else { return };
        let tx = self.queue.get_or_init(|| {
            let (tx, rx) = channel::<Value>();
            let sink = self.sink.clone();
            let thread = std::thread::Builder::new().name(THREAD.into());
            let _ = thread.spawn(move || {
                for body in rx {
                    sink.send(&body);
                }
            });
            tx
        });
        let _ = tx.send(body);
    }

    fn id_file(&self) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join("analytics_id"))
    }

    fn install_id(&self) -> Option<String> {
        let id = std::fs::read_to_string(self.id_file()?).ok()?;
        let id = id.trim();
        (!id.is_empty()).then(|| id.to_string())
    }

    fn new_install_id(&self) -> Option<String> {
        let file = self.id_file()?;
        let id = random_id()?;
        std::fs::create_dir_all(file.parent()?).ok()?;
        std::fs::write(&file, &id).ok()?;
        Some(id)
    }

    fn reset_install_id(&self) {
        if let Some(f) = self.id_file() {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// The fields of all events and reports.
fn common() -> Map<String, Value> {
    let props = json!({
        "$lib": "cgeocad",
        "$lib_version": app_version(),
        "$app_version": app_version(),
        "$os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "consent_version": NOTICE_VERSION,
        // PostHog also has a project setting that discards the address.
        "$ip": "0.0.0.0",
        // That setting does not remove location data, so this stays on.
        "$geoip_disable": true,
    });
    match props {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

const ROOT_KEYS: [&str; 4] = ["api_key", "event", "distinct_id", "properties"];
const COMMON_KEYS: [&str; 8] = [
    "$lib",
    "$lib_version",
    "$app_version",
    "$os",
    "arch",
    "consent_version",
    "$ip",
    "$geoip_disable",
];
const REPORT_KEYS: [&str; 6] = [
    "$exception_list",
    "$exception_level",
    "capture_code",
    "channel",
    "process",
    "$process_person_profile",
];
const ITEM_KEYS: [&str; 4] = ["type", "value", "mechanism", "stacktrace"];
const MECHANISM_KEYS: [&str; 2] = ["handled", "synthetic"];
const STACK_KEYS: [&str; 2] = ["type", "frames"];
const FRAME_KEYS: [&str; 8] = [
    "platform", "lang", "function", "filename", "lineno", "colno", "in_app", "resolved",
];

/// The own keys of an event, or `None` for a name that is not on the list.
fn event_keys(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "app_started" => Some(&["source", "view", "first_run"]),
        "model_opened" => Some(&["source", "parameters"]),
        "model_exported" => Some(&["source", "format"]),
        "view_changed" => Some(&["source", "view"]),
        "photo_saved" => Some(&["source", "samples"]),
        "$exception" => Some(&REPORT_KEYS),
        _ => None,
    }
}

fn keep(map: &mut Map<String, Value>, keys: &[&str]) {
    map.retain(|k, _| keys.contains(&k.as_str()));
}

/// The last step before a send. Everything that is not on the lists goes.
fn filter(mut body: Value) -> Option<Value> {
    let keys = event_keys(body["event"].as_str()?)?;
    let root = body.as_object_mut()?;
    keep(root, &ROOT_KEYS);
    let props = root.get_mut("properties")?.as_object_mut()?;
    props.retain(|k, _| COMMON_KEYS.contains(&k.as_str()) || keys.contains(&k.as_str()));
    let Some(Value::Array(items)) = props.get_mut("$exception_list") else {
        return Some(body);
    };
    for item in items.iter_mut().filter_map(Value::as_object_mut) {
        keep(item, &ITEM_KEYS);
        if let Some(m) = item.get_mut("mechanism").and_then(Value::as_object_mut) {
            keep(m, &MECHANISM_KEYS);
        }
        let Some(stack) = item.get_mut("stacktrace").and_then(Value::as_object_mut) else {
            continue;
        };
        keep(stack, &STACK_KEYS);
        if let Some(Value::Array(frames)) = stack.get_mut("frames") {
            for f in frames.iter_mut().filter_map(Value::as_object_mut) {
                keep(f, &FRAME_KEYS);
            }
        }
    }
    Some(body)
}

fn random_id() -> Option<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(all(test, feature = "suite"))]
#[path = "../../../suite/inline/integrations/http/src/telemetry.rs"]
pub(crate) mod tests;
