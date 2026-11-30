//! [`PluginHost`]: the packages, the loaded code, the settings, the facts of the open model and the merged
//! results. The GUI, the CLI and the MCP tools call it.

use crate::cache::{AnalysisCache, key_text};
use crate::documents::pages_of;
use crate::facts::{Kinds, route};
use crate::fault::{Fault, guard};
use crate::include::{Included, active_plugins};
use crate::loader::{BuiltinLoader, Loader, NoCode, PluginBox};
use crate::merge::{Merged, merge, row_to_api};
use crate::registry::{Package, Registry};
use crate::services::{Callbacks, MemoryStore, Progress, Services, Store};
use crate::settings::{Layers, Resolved, all_settings, resolve, scad_define, scad_entries};
use crate::setup::{PackageSource, Shared, registered};
use crate::types::{
    ActionInfo, CallError, Changes, ModelInput, PluginInfo, SettingChange, StepState, StepsChange,
    TemplateFile, unit_changes,
};
use cgeocad_drawing::Page;
use cgeocad_plugin_api::{
    Analysis, Describe, Event, Fact, Failure, Host, Mesh, Panel, Plugin, Reshaped, Runtime,
    Setting,
};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::Arc;

/// The code state of one plugin.
enum Code {
    /// Not loaded yet, or dropped by a restart.
    Unloaded,
    /// Loaded.
    Loaded(PluginBox),
    /// Stopped by a fault.
    Faulted(Fault),
}

#[derive(Default)]
struct Slot {
    code: Option<Code>,
    describe: Option<Describe>,
    log: Vec<String>,
    loads: u32,
}

/// The plugin host.
pub struct PluginHost {
    registry: Registry,
    loaders: Vec<Box<dyn Loader>>,
    sources: Vec<PackageSource>,
    slots: HashMap<String, Slot>,
    included: Included,
    layers: HashMap<String, Layers>,
    store: Box<dyn Store>,
    callbacks: Callbacks,
    progress: Arc<Progress>,
    cache: AnalysisCache,
    input: ModelInput,
    analyses: Vec<(String, Analysis)>,
    merged: Merged,
    errors: Vec<(String, CallError)>,
    steps: StepState,
}

impl PluginHost {
    /// A host with the packages of a registry and no loader.
    pub fn new(registry: Registry) -> PluginHost {
        PluginHost {
            registry,
            loaders: Vec::new(),
            sources: Vec::new(),
            slots: HashMap::new(),
            included: Included::new(),
            layers: HashMap::new(),
            store: Box::new(MemoryStore::default()),
            callbacks: Callbacks::default(),
            progress: Arc::new(Progress::default()),
            cache: AnalysisCache::default(),
            input: ModelInput::default(),
            analyses: Vec::new(),
            merged: Merged::default(),
            errors: Vec::new(),
            steps: StepState::default(),
        }
    }

    /// A host with the builtin plugins, the builtin loader, and the loaders and package sources that the app
    /// registered (see [`crate::register_loader`]).
    pub fn builtin() -> PluginHost {
        let mut h = PluginHost::new(Registry::builtin());
        h.add_loader(Box::new(BuiltinLoader::new()));
        let (loaders, sources) = registered();
        for l in loaders {
            h.add_loader(Box::new(Shared(l)));
        }
        h.sources = sources;
        h
    }

    /// Adds a package source to this host. It is asked before the other sources.
    pub fn add_package_source(&mut self, source: PackageSource) {
        self.sources.insert(0, source);
    }

    /// Makes the registry hold the named version of each included plugin: the builtin package when it has that
    /// version, else the package of the first source that has it. A plugin with no such version stays as it is.
    fn resolve_versions(&mut self) {
        let wanted: Vec<(String, String)> = (self.included.iter())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        for (id, version) in wanted {
            if self.registry.get(&id).map(|p| &p.manifest.version) == Some(&version) {
                continue;
            }
            let builtin = Registry::builtin_package(&id).filter(|p| p.manifest.version == version);
            let found = builtin.or_else(|| self.sources.iter().find_map(|s| s(&id, &version)));
            if let Some(p) = found.filter(|p| p.id() == id && p.manifest.version == version) {
                self.add_package(p);
            }
        }
    }

    /// Adds a loader. A later loader of the same runtime wins.
    pub fn add_loader(&mut self, loader: Box<dyn Loader>) {
        self.loaders.insert(0, loader);
    }

    /// The registry.
    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Adds a package, for example from `cgeocad plugin dev <folder>`. Its code loads again on the next need.
    pub fn add_package(&mut self, package: Package) {
        self.slots.remove(package.id());
        self.cache.clear(package.id());
        self.registry.add(package);
    }

    /// Sets the store of the open project or model.
    pub fn set_store(&mut self, store: Box<dyn Store>) {
        self.store = store;
    }

    /// Sets the callbacks of the app.
    pub fn set_callbacks(&mut self, callbacks: Callbacks) {
        self.callbacks = callbacks;
    }

    /// The progress of the running call. The app can cancel it from another thread.
    pub fn progress(&self) -> Arc<Progress> {
        self.progress.clone()
    }

    /// Sets the `plugins:` of the open model. Calls go only to these plugins.
    pub fn set_included(&mut self, included: Included) {
        self.included = included;
        self.resolve_versions();
        self.recompute();
    }

    /// The `plugins:` of the open model.
    pub fn included(&self) -> &Included {
        &self.included
    }

    /// The ids of the included plugins that the host has in the right version, in the order of the registry.
    pub fn active(&self) -> Vec<String> {
        active_plugins(&self.included, &self.registry)
    }

    /// Sets the settings layers of a plugin.
    pub fn set_layers(&mut self, plugin: &str, layers: Layers) {
        self.layers.insert(plugin.to_string(), layers);
        self.recompute();
    }

    /// The settings layers of a plugin.
    pub fn layers(&self, plugin: &str) -> Layers {
        self.layers.get(plugin).cloned().unwrap_or_default()
    }

    /// Sets the facts of the open model and analyzes them with the included plugins.
    pub fn update(&mut self, input: ModelInput) -> &Merged {
        self.input = input;
        self.recompute();
        &self.merged
    }

    /// The facts and core results of the open model.
    pub fn input(&self) -> &ModelInput {
        &self.input
    }

    /// Sets the steps of the selected object and the results of the last `reshape` calls. The findings go into
    /// the merged findings, and the panels of the plugins with `reshape` get the steps.
    pub fn set_steps(&mut self, state: StepState) {
        self.steps = state;
        self.recompute();
    }

    /// The steps of the selected object and the results of the last `reshape` calls.
    pub fn step_state(&self) -> &StepState {
        &self.steps
    }

    /// Tells if an included plugin changes meshes (`reshape = true` in its manifest).
    pub fn reshapes(&self, id: &str) -> bool {
        self.need_included(id).is_ok_and(|p| p.manifest.reshape)
    }

    /// The merged rows, findings and overlays of the last analysis.
    pub fn merged(&self) -> &Merged {
        &self.merged
    }

    /// The analysis of each plugin of the last analysis.
    pub fn analyses(&self) -> &[(String, Analysis)] {
        &self.analyses
    }

    /// The errors of the last analysis: failures and faults, by plugin.
    pub fn errors(&self) -> &[(String, CallError)] {
        &self.errors
    }

    /// The answers from the analysis cache, and the calls of `analyze`.
    pub fn cache_stats(&self) -> (u64, u64) {
        self.cache.stats()
    }

    /// The log lines of a plugin.
    pub fn log(&self, plugin: &str) -> &[String] {
        self.slots.get(plugin).map_or(&[], |s| s.log.as_slice())
    }

    /// How many times the code of a plugin loaded.
    pub fn loads(&self, plugin: &str) -> u32 {
        self.slots.get(plugin).map_or(0, |s| s.loads)
    }

    /// The fault of a plugin, when it stopped.
    pub fn fault(&self, plugin: &str) -> Option<&Fault> {
        match self.slots.get(plugin)?.code.as_ref()? {
            Code::Faulted(f) => Some(f),
            _ => None,
        }
    }

    /// Drops the code and the cached results of a plugin. The next need loads it again.
    pub fn restart(&mut self, plugin: &str) {
        if let Some(s) = self.slots.get_mut(plugin) {
            s.code = Some(Code::Unloaded);
            s.describe = None;
        }
        self.cache.clear(plugin);
        self.recompute();
    }

    fn package(&self, id: &str) -> Result<&Package, CallError> {
        self.registry
            .get(id)
            .ok_or_else(|| CallError::Unknown(id.to_string()))
    }

    fn need_included(&self, id: &str) -> Result<&Package, CallError> {
        let p = self.package(id)?;
        if self.included.get(id) != Some(&p.manifest.version) {
            return Err(CallError::NotIncluded(id.to_string()));
        }
        Ok(p)
    }

    /// Runs one call of plugin code: loads the code on first need, catches panics.
    fn call<R>(
        &mut self,
        id: &str,
        what: &str,
        f: impl FnOnce(&mut dyn Plugin, &mut dyn Host) -> Result<R, Failure>,
    ) -> Result<R, CallError> {
        let PluginHost {
            registry,
            loaders,
            slots,
            store,
            callbacks,
            progress,
            ..
        } = self;
        let package = registry
            .get(id)
            .ok_or_else(|| CallError::Unknown(id.to_string()))?;
        let slot = slots.entry(id.to_string()).or_default();
        if !matches!(slot.code, Some(Code::Loaded(_))) {
            if let Some(Code::Faulted(f)) = &slot.code {
                return Err(CallError::Fault(f.clone()));
            }
            let runtime = package.manifest.runtime;
            let loaded = guard(|| -> Result<PluginBox, Failure> {
                if runtime == Runtime::None {
                    return Ok(Box::new(NoCode::new(package)));
                }
                match loaders.iter().find(|l| l.runtime() == runtime) {
                    Some(l) => l.load(package),
                    None => Err(Failure::new(
                        "no-loader",
                        format!("This app cannot load plugins of the runtime {runtime:?}."),
                    )),
                }
            });
            let fault = |text: String| Fault {
                plugin: id.to_string(),
                call: "load".into(),
                text,
            };
            slot.code = Some(match loaded {
                Ok(Ok(p)) => {
                    slot.loads += 1;
                    Code::Loaded(p)
                }
                Ok(Err(e)) => Code::Faulted(fault(e.to_string())),
                Err(text) => Code::Faulted(fault(text)),
            });
            if let Some(Code::Faulted(f)) = &slot.code {
                return Err(CallError::Fault(f.clone()));
            }
        }
        let Some(Code::Loaded(plugin)) = slot.code.as_mut() else {
            return Err(CallError::Unknown(id.to_string()));
        };
        progress.reset();
        let mut services = Services {
            plugin: id,
            permissions: &package.manifest.permissions,
            store: store.as_mut(),
            callbacks: &*callbacks,
            log: &mut slot.log,
            progress,
        };
        let plugin: &mut dyn Plugin = plugin.as_mut();
        match guard(|| f(plugin, &mut services)) {
            Ok(r) => r.map_err(CallError::Failure),
            Err(text) => {
                let fault = Fault {
                    plugin: id.to_string(),
                    call: what.to_string(),
                    text,
                };
                slot.code = Some(Code::Faulted(fault.clone()));
                slot.describe = None;
                Err(CallError::Fault(fault))
            }
        }
    }

    /// The answer of `describe`, read one time for each load.
    pub fn describe(&mut self, id: &str) -> Result<Describe, CallError> {
        if let Some(d) = self.slots.get(id).and_then(|s| s.describe.clone()) {
            return Ok(d);
        }
        let v = self.call(id, "describe", |p, _| Ok(p.describe()))?;
        let d = serde_json::from_value::<Describe>(v).map_err(|e| {
            CallError::Failure(Failure::new("bad-describe", format!("describe: {e}")))
        })?;
        if let Some(s) = self.slots.get_mut(id) {
            s.describe = Some(d.clone());
        }
        Ok(d)
    }

    /// The kinds of a plugin.
    pub fn kinds(&mut self, id: &str) -> Result<Kinds, CallError> {
        let d = self.describe(id)?;
        Ok(Kinds::of(&self.package(id)?.manifest, &d))
    }

    /// The settings of a plugin: those of `describe`, then those of the manifest that `describe` lacks.
    pub fn setting_list(&mut self, id: &str) -> Result<Vec<Setting>, CallError> {
        let d = self.describe(id)?;
        Ok(all_settings(
            &d.settings,
            &self.package(id)?.manifest.settings,
        ))
    }

    /// The settings of a plugin after the layers, with notes for values that are not used.
    pub fn settings(&mut self, id: &str) -> Result<Resolved, CallError> {
        let list = self.setting_list(id)?;
        let name = self.package(id)?.manifest.name.clone();
        Ok(resolve(&name, &list, &self.layers(id)))
    }

    /// The entries of `$cgeocad_settings` of all included plugins.
    pub fn scad_settings(&mut self) -> Vec<(String, String, cgeocad_model_tree::Value)> {
        let mut out = Vec::new();
        for id in self.active() {
            if let (Ok(list), Ok(r)) = (self.setting_list(&id), self.settings(&id)) {
                out.extend(scad_entries(&id, &list, &r.values));
            }
        }
        out
    }

    /// The `-D` argument `$cgeocad_settings=[...]` of all included plugins.
    pub fn scad_settings_define(&mut self) -> String {
        scad_define(&self.scad_settings())
    }

    fn analyze_cached(
        &mut self,
        id: &str,
        facts: &[Fact],
        settings: &Value,
    ) -> Result<Analysis, CallError> {
        let version = self.package(id)?.manifest.version.clone();
        let key = key_text(&version, facts, settings);
        if let Some(a) = self.cache.get(id, &key) {
            return Ok(a);
        }
        let a = self.call(id, "analyze", |p, h| p.analyze(h, facts, settings))?;
        self.cache.put(id, key, a.clone());
        Ok(a)
    }

    /// The merged rows in the form of the contract.
    fn rows_json(&self) -> Value {
        json!(self.merged.rows.iter().map(row_to_api).collect::<Vec<_>>())
    }

    fn recompute(&mut self) {
        self.analyses.clear();
        self.errors.clear();
        let mut notes = Vec::new();
        let mut row_plugins = Vec::new();
        // Without facts and rows there is nothing to analyze, so no code loads.
        let active = if self.input.facts.is_empty() && self.input.core_rows.is_empty() {
            Vec::new()
        } else {
            self.active()
        };
        let facts = std::mem::take(&mut self.input.facts);
        for id in active {
            let kinds = match self.kinds(&id) {
                Ok(k) => k,
                Err(e) => {
                    self.errors.push((id, e));
                    continue;
                }
            };
            if kinds.is_empty() {
                if !self.package(&id).is_ok_and(|p| p.manifest.reshape) {
                    row_plugins.push(id);
                }
                continue;
            }
            let own = route(&kinds, &facts);
            if own.is_empty() {
                continue;
            }
            let settings = match self.settings(&id) {
                Ok(r) => {
                    notes.extend(r.notes);
                    Value::Object(r.values)
                }
                Err(e) => {
                    self.errors.push((id, e));
                    continue;
                }
            };
            match self.analyze_cached(&id, &own, &settings) {
                Ok(a) => self.analyses.push((id, a)),
                Err(e) => self.errors.push((id, e)),
            }
        }
        self.input.facts = facts;
        self.add_step_findings();
        self.merged = merge(
            self.input.core_rows.clone(),
            &self.input.core_findings,
            &self.analyses,
            &self.input.facts,
        );
        if !row_plugins.is_empty() {
            let rows = self.rows_json();
            for id in row_plugins {
                let mut settings = match self.settings(&id) {
                    Ok(r) => {
                        notes.extend(r.notes);
                        r.values
                    }
                    Err(e) => {
                        self.errors.push((id, e));
                        continue;
                    }
                };
                settings.insert("rows".into(), rows.clone());
                if let Some(t) = &self.input.today {
                    settings.insert("today".into(), json!(t));
                }
                match self.analyze_cached(&id, &[], &Value::Object(settings)) {
                    Ok(a) => self.analyses.push((id, a)),
                    Err(e) => self.errors.push((id, e)),
                }
            }
            self.merged = merge(
                self.input.core_rows.clone(),
                &self.input.core_findings,
                &self.analyses,
                &self.input.facts,
            );
        }
        self.merged.notes.extend(notes);
    }

    /// The findings of the last `reshape` calls of the included plugins, as analyses.
    fn add_step_findings(&mut self) {
        let active = self.active();
        for (id, findings, _) in &self.steps.results {
            if active.contains(id) && !findings.is_empty() {
                let a = Analysis {
                    findings: findings.clone(),
                    ..Analysis::default()
                };
                self.analyses.push((id.clone(), a));
            }
        }
    }

    /// The state keys of a plugin with `reshape`: `steps` (its steps of the selected object, each with `index`,
    /// the place in the list of all steps), `parts` (the part names of the facts) and `report`.
    fn step_keys(&self, id: &str, m: &mut Map<String, Value>) {
        let steps: Vec<Value> = (self.steps.steps.iter().enumerate())
            .filter(|(_, s)| s.get("plugin").and_then(Value::as_str) == Some(id))
            .map(|(i, s)| {
                let mut o = s.as_object().cloned().unwrap_or_default();
                o.insert("index".into(), json!(i));
                Value::Object(o)
            })
            .collect();
        let mut parts: Vec<String> = Vec::new();
        for f in &self.input.facts {
            if let Some(n) = f.data.get("name").and_then(Value::as_str)
                && !n.is_empty()
                && !parts.iter().any(|p| p == n)
            {
                parts.push(n.to_string());
            }
        }
        let report = (self.steps.results.iter())
            .find(|(p, _, _)| p == id)
            .map_or(Value::Null, |(_, _, r)| r.clone());
        m.insert("steps".into(), json!(steps));
        m.insert("parts".into(), json!(parts));
        m.insert("report".into(), report);
    }

    /// The input of a panel, action or document of a plugin: `facts` (its routed facts) and `settings`, or for
    /// a plugin without kinds `rows` and `today`. A plugin with `reshape` also gets the keys of its steps.
    pub fn input_of(&mut self, id: &str) -> Result<Map<String, Value>, CallError> {
        let kinds = self.kinds(id)?;
        let mut m = Map::new();
        m.insert("settings".into(), Value::Object(self.settings(id)?.values));
        if self.package(id)?.manifest.reshape {
            self.step_keys(id, &mut m);
            m.insert("facts".into(), json!(route(&kinds, &self.input.facts)));
        } else if kinds.is_empty() {
            m.insert("rows".into(), self.rows_json());
            if let Some(t) = &self.input.today {
                m.insert("today".into(), json!(t));
            }
        } else {
            m.insert("facts".into(), json!(route(&kinds, &self.input.facts)));
        }
        Ok(m)
    }

    /// The state with the keys of [`PluginHost::input_of`] set by the host.
    fn state_of(&mut self, id: &str, state: &Value) -> Result<Value, CallError> {
        let mut s = state.as_object().cloned().unwrap_or_default();
        for (k, v) in self.input_of(id)? {
            s.insert(k, v);
        }
        Ok(Value::Object(s))
    }

    fn panel_answer(v: Value) -> Result<Panel, CallError> {
        Panel::from_value(&v).map_err(|e| {
            CallError::Failure(Failure::new(
                "bad-panel",
                format!("The panel does not read: {e}"),
            ))
        })
    }

    fn need_panel(&self, id: &str, panel: &str) -> Result<(), CallError> {
        let p = self.need_included(id)?;
        if !p.manifest.panel_ids().contains(&panel) {
            return Err(CallError::NotInManifest(format!(
                "The plugin {id} has no panel `{panel}`."
            )));
        }
        Ok(())
    }

    /// The widget tree of a tab, window or card. `state` is the state of the last answer, or `{}`.
    pub fn panel(&mut self, id: &str, panel: &str, state: &Value) -> Result<Panel, CallError> {
        self.need_panel(id, panel)?;
        let s = self.state_of(id, state)?;
        let what = format!("panel {panel}");
        let v = self.call(id, &what, |p, h| p.panel(h, panel, &s))?;
        Self::panel_answer(v)
    }

    /// Sends an event of a widget. Gives the new widget tree.
    pub fn event(
        &mut self,
        id: &str,
        panel: &str,
        event: &Event,
        state: &Value,
    ) -> Result<Panel, CallError> {
        self.need_panel(id, panel)?;
        let s = self.state_of(id, state)?;
        let e = event.to_value();
        let what = format!("event {panel}");
        let v = self.call(id, &what, |p, h| p.event(h, panel, &e, &s))?;
        Self::panel_answer(v)
    }

    /// Takes the changes out of a panel answer: the settings that differ from the settings of the host (they
    /// go into the model layer now) and `set_unit` (it goes out of the state). The app writes both into the
    /// data of the model.
    pub fn absorb(&mut self, id: &str, panel: &mut Panel) -> Result<Changes, CallError> {
        let mut out = Changes::default();
        let list = self.setting_list(id)?;
        let before = self.settings(id)?.values;
        if let Some(after) = panel.state.get("settings") {
            for (key, value) in crate::settings::changes(&before, after) {
                if list.iter().any(|s| s.key == key) {
                    out.settings.push(SettingChange {
                        plugin: id.to_string(),
                        key,
                        value,
                    });
                }
            }
        }
        out.units = unit_changes(&panel.state);
        if let Some(list) = panel.state.get("set_steps").and_then(Value::as_array) {
            out.steps = Some(StepsChange {
                plugin: id.to_string(),
                steps: list.iter().filter(|s| s.is_object()).cloned().collect(),
            });
        }
        if let Some(o) = panel.state.as_object_mut() {
            o.remove("set_unit");
            o.remove("set_steps");
        }
        if !out.settings.is_empty() {
            let layer = self.layers.entry(id.to_string()).or_default();
            for c in &out.settings {
                layer.model.insert(c.key.clone(), c.value.clone());
            }
            self.recompute();
        }
        Ok(out)
    }

    /// The actions of the included plugins.
    pub fn list_actions(&self) -> Vec<ActionInfo> {
        self.active()
            .iter()
            .filter_map(|id| self.registry.get(id))
            .flat_map(|p| {
                p.manifest.actions.iter().map(|a| ActionInfo {
                    plugin: p.id().to_string(),
                    id: a.id.clone(),
                    title: a.title.clone(),
                    read_only: a.read_only,
                })
            })
            .collect()
    }

    /// All plugins of the registry, with their state.
    pub fn list_plugins(&self) -> Vec<PluginInfo> {
        let active = self.active();
        self.registry
            .packages()
            .iter()
            .map(|p| PluginInfo {
                manifest: p.manifest.clone(),
                included: active.iter().any(|a| a == p.id()),
                loaded: matches!(
                    self.slots.get(p.id()).and_then(|s| s.code.as_ref()),
                    Some(Code::Loaded(_))
                ),
                fault: self.fault(p.id()).cloned(),
            })
            .collect()
    }

    /// Runs an action of an included plugin. The keys of [`PluginHost::input_of`] that `input` does not have
    /// come from the host. [`unit_changes`] reads the unit changes of the answer.
    pub fn run_action(
        &mut self,
        id: &str,
        action: &str,
        input: &Value,
    ) -> Result<Value, CallError> {
        let p = self.need_included(id)?;
        if !p.manifest.actions.iter().any(|a| a.id == action) {
            return Err(CallError::NotInManifest(format!(
                "The plugin {id} has no action `{action}`."
            )));
        }
        let i = self.fill(id, input)?;
        self.call(id, &format!("act {action}"), |p, h| p.act(h, action, &i))
    }

    fn fill(&mut self, id: &str, input: &Value) -> Result<Value, CallError> {
        let mut m = input.as_object().cloned().unwrap_or_default();
        for (k, v) in self.input_of(id)? {
            m.entry(k).or_insert(v);
        }
        Ok(Value::Object(m))
    }

    /// The drawing pages of a document of an included plugin. `input` as for [`PluginHost::run_action`].
    pub fn document(
        &mut self,
        id: &str,
        document: &str,
        input: &Value,
    ) -> Result<Vec<Page>, CallError> {
        let p = self.need_included(id)?;
        if !p.manifest.documents.iter().any(|d| d.id == document) {
            return Err(CallError::NotInManifest(format!(
                "The plugin {id} has no document `{document}`."
            )));
        }
        let i = self.fill(id, input)?;
        let v = self.call(id, &format!("document {document}"), |p, h| {
            p.document(h, document, &i)
        })?;
        pages_of(&v).map_err(|e| CallError::Failure(Failure::new("bad-document", e)))
    }

    /// Changes the mesh of an object with steps of an included plugin with `reshape = true`. `input` has the keys
    /// `steps`, `facts` and `values`. The host adds `settings`.
    pub fn reshape(&mut self, id: &str, mesh: &Mesh, input: &Value) -> Result<Reshaped, CallError> {
        let p = self.need_included(id)?;
        if !p.manifest.reshape {
            return Err(CallError::NotInManifest(format!(
                "The plugin {id} does not change meshes."
            )));
        }
        let mut i = input.as_object().cloned().unwrap_or_default();
        i.entry("settings")
            .or_insert(Value::Object(self.settings(id)?.values));
        let i = Value::Object(i);
        self.call(id, "reshape", |p, h| p.reshape(h, mesh, &i))
    }

    /// The templates and examples for the start page: of the included plugins, or of all plugins.
    pub fn templates(&self, included_only: bool) -> Vec<TemplateFile> {
        let active = self.active();
        let mut out = Vec::new();
        for p in self.registry.packages() {
            if included_only && !active.iter().any(|a| a == p.id()) {
                continue;
            }
            let m = &p.manifest;
            let list = (m.templates.iter().map(|t| (t, false)))
                .chain(m.examples.iter().map(|t| (t, true)));
            for (t, example) in list {
                if let Some(text) = p.files.text(&t.file) {
                    out.push(TemplateFile {
                        plugin: m.id.clone(),
                        plugin_name: m.name.clone(),
                        title: t.title.clone(),
                        file: t.file.clone(),
                        text,
                        example,
                    });
                }
            }
        }
        out
    }
}
