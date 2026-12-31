use super::{SAFE, Workspace, boundary, clipped, decode, empty, token};
use crate::onboarding;
use anyhow::{Context, Result, anyhow, bail, ensure};
use librarian_native::{
    assets, catalog,
    config::Config,
    credentials::{self, SystemVault, Vault},
    ocr,
    profile::{self, Ai, Location, ProviderCheck, SavedIncomplete, Verification},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};
use zeroize::Zeroizing;

const MODEL_ROWS: usize = 2000;
const BUSY: &str = "Wait for the current setup task to finish, or stop it.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderChoice {
    revision: u64,
    provider: String,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    kind: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    revision: u64,
    source: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelChoice {
    revision: u64,
    model: String,
    #[serde(default)]
    vision_model: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    revision: u64,
    max_requests: u64,
    max_generated_tokens: u64,
    max_cost: Value,
    requests_per_minute: Option<u32>,
    tokens_per_minute: Option<u64>,
    concurrency: Option<usize>,
    timeout_seconds: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Processing {
    revision: u64,
    pipeline: String,
    ocr: String,
    ocr_language: Option<String>,
    page_concurrency: Option<usize>,
    section_words: Option<usize>,
    edit_rounds: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageReading {
    revision: u64,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    revision: u64,
    billed: bool,
    #[serde(default)]
    billed_requests: Option<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commit {
    revision: u64,
    store_key: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Poll {
    task: String,
    #[serde(default)]
    stop: bool,
}

enum Kind {
    Discover(String),
    Verify(String),
    Engines,
}

enum Found {
    Models(Vec<catalog::Model>),
    Check(ProviderCheck),
    Installed,
}

struct Shared {
    message: String,
    result: Option<Result<Found, String>>,
}

struct Task {
    id: String,
    kind: Kind,
    status: &'static str,
    message: String,
    error: Option<String>,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|p| p.into_inner())
}

impl Task {
    fn start(
        kind: Kind,
        message: &str,
        work: impl FnOnce(&AtomicBool, &dyn Fn(String)) -> Result<Found> + Send + 'static,
    ) -> Result<Self> {
        let shared = Arc::new(Mutex::new(Shared {
            message: message.into(),
            result: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let state = shared.clone();
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("librarian-gui-setup".into())
            .spawn(move || {
                let report: &dyn Fn(String) = &|text: String| {
                    lock(&state).message = clipped(&text, 4096);
                };
                let outcome = work(&flag, report).map_err(|e| clipped(&format!("{e:#}"), 4096));
                lock(&state).result = Some(outcome);
            })
            .context("Cannot start the setup task")?;
        Ok(Self {
            id: token(),
            kind,
            status: "running",
            message: message.into(),
            error: None,
            shared,
            stop,
            thread: Some(thread),
        })
    }

    fn active(&self) -> bool {
        matches!(self.status, "running" | "stopping")
    }

    fn view(&self) -> Value {
        json!({
            "task":self.id,
            "kind":match self.kind {Kind::Discover(_) => "discover", Kind::Verify(_) => "verify", Kind::Engines => "engines"},
            "status":self.status, "message":self.message, "error":self.error
        })
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if matches!(self.kind, Kind::Verify(_))
            && let Some(worker) = self.thread.take()
        {
            let _ = worker.join();
        }
    }
}

async fn stopped(stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[derive(PartialEq)]
struct Digest {
    config: Option<blake3::Hash>,
    verification: Option<blake3::Hash>,
}

fn file_hash(path: &Path) -> Result<Option<blake3::Hash>> {
    let metadata = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    ensure!(
        metadata.is_file() && metadata.len() <= 16 * 1024 * 1024,
        "Setup requires a regular settings file of 16 MiB or less."
    );
    Ok(Some(blake3::hash(&fs::read(path)?)))
}

impl Digest {
    fn read(location: &Location) -> Result<Self> {
        Ok(Self {
            config: file_hash(&location.config)?,
            verification: file_hash(&location.root.join("verification.json"))?,
        })
    }
}

fn access(state: Ai) -> &'static str {
    match state {
        Ai::NotNeeded => "not_needed",
        Ai::NotConnected => "not_connected",
        Ai::KeyMissing => "key_missing",
        Ai::Unverified => "unverified",
        Ai::Ready => "ready",
    }
}

fn local_url(url: &str) -> bool {
    let mut probe = Config::default();
    probe.provider.base_url = url.into();
    catalog::local(&probe)
}

fn providers() -> Value {
    catalog::providers()
        .into_iter()
        .map(|p| {
            json!({
                "id":p.id, "name":p.name, "base_url":p.base_url, "kind":p.kind,
                "key_url":(!p.key_url.is_empty()).then_some(&p.key_url),
                "local":local_url(&p.base_url),
                "recommended":p.id == catalog::RECOMMENDED_PROVIDER,
                "recommended_model":catalog::recommended_model(&p.id),
                "vision_score":p.vision_score,
                "ranked_model":(!p.ranked_model.is_empty()).then_some(&p.ranked_model)
            })
        })
        .collect()
}

fn too_small(model: &catalog::Model) -> bool {
    model.context.is_some_and(|v| v < 16384) || model.max_output.is_some_and(|v| v < 1024)
}

pub(super) struct Draft {
    workspace: String,
    revision: u64,
    discard_revision: u64,
    digest: Digest,
    location: Location,
    engine_root: PathBuf,
    baseline: Config,
    config: Config,
    stored: Verification,
    secret: Zeroizing<String>,
    pending_key: profile::PendingKey,
    models: Option<(String, Vec<catalog::Model>)>,
    checked: Option<ProviderCheck>,
    task: Option<Task>,
}

impl Draft {
    fn open(w: &Workspace) -> Result<(Self, Value)> {
        let location = w.location.clone();
        let recovered = profile::recover(&SystemVault, &location);
        let initial = file_hash(&location.config)?;
        let mut baseline = Config::load(&location.config)
            .context("Cannot load workspace settings. Run setup_diagnose for details.")?;
        Verification::carry_forward(&location, &baseline);
        onboarding::recognize_preset(&mut baseline);
        let recovery = json!({
            "removed_unreferenced_key":recovered.as_ref().is_ok_and(|removed| *removed),
            "pending":location.root.join("pending-credential.json").is_file(),
            "error":recovered.err().map(|e| clipped(&e.to_string(), 1024)),
            "terminal_draft":location.root.join("setup-draft.json").is_file()
        });
        let digest = Digest::read(&location)?;
        let stored = Verification::load(&location, &baseline);
        ensure!(
            initial == digest.config && digest == Digest::read(&location)?,
            "Settings changed while opening setup. Try again."
        );
        let revision = u64::from_str_radix(&token()[..12], 16)?;
        let draft = Self {
            workspace: w.key.clone(),
            revision,
            discard_revision: revision,
            digest,
            stored,
            engine_root: w.library.engine_root().to_owned(),
            config: baseline.clone(),
            baseline,
            location,
            secret: Zeroizing::new(String::new()),
            pending_key: profile::PendingKey::default(),
            models: None,
            checked: None,
            task: None,
        };
        Ok((draft, recovery))
    }

    fn current(&self, revision: u64) -> Result<()> {
        ensure!(
            revision == self.revision,
            "Setup changed since this view was shown. Refresh and try again."
        );
        Ok(())
    }

    fn edits(&self) -> bool {
        self.holding_new_key()
            || self.checked.is_some()
            || serde_json::to_value(&self.config).ok() != serde_json::to_value(&self.baseline).ok()
    }

    pub(super) fn pending_revision(&self) -> Option<u64> {
        (self.edits() || self.task.as_ref().is_some_and(Task::active))
            .then_some(self.discard_revision)
    }

    pub(super) fn before_switch(&mut self) -> Result<()> {
        self.absorb();
        self.idle()
    }

    fn idle(&self) -> Result<()> {
        ensure!(!self.task.as_ref().is_some_and(Task::active), BUSY);
        Ok(())
    }

    fn edited(&mut self) {
        self.revision += 1;
        self.discard_revision = self.revision;
    }

    fn changed(&mut self, config: Config) {
        if !self.pending_key.held(&config) {
            self.pending_key = profile::PendingKey::default();
        }
        self.config = config;
        self.edited();
    }

    fn holding_new_key(&self) -> bool {
        self.pending_key.held(&self.config)
    }

    fn environment_permitted(&self) -> bool {
        boundary::environment_permitted(&self.location, true, &self.config.provider)
    }

    fn environment_set(&self) -> bool {
        let name = &self.config.provider.key_env;
        !name.is_empty() && std::env::var_os(name).is_some_and(|v| !v.is_empty())
    }

    fn reachable(&self) -> bool {
        let p = &self.config.provider;
        p.credential.is_some()
            || catalog::local(&self.config)
            || self.environment_permitted() && self.environment_set()
    }

    fn connected(&self) -> bool {
        !self.config.provider.model.is_empty() && self.reachable()
    }

    fn guard_environment(&self) -> Result<()> {
        let p = &self.config.provider;
        ensure!(
            p.credential.is_some() || p.key_env.is_empty() || self.environment_permitted(),
            "This provider would read a key from an environment variable that the installed configuration does not use. Enter the key in the secure sheet instead."
        );
        Ok(())
    }

    fn covering(&self) -> Option<&ProviderCheck> {
        onboarding::covering(
            self.checked.as_ref(),
            &self.stored,
            &self.config,
            self.holding_new_key(),
            true,
        )
    }

    fn listed(&self) -> Option<&Vec<catalog::Model>> {
        self.models
            .as_ref()
            .filter(|(key, _)| *key == onboarding::discovery_key(&self.config))
            .map(|(_, models)| models)
    }

    fn blocker(&self) -> Option<String> {
        if self.task.as_ref().is_some_and(Task::active) {
            return Some(BUSY.into());
        }
        if let Err(error) = self.config.validate() {
            return Some(error.to_string());
        }
        if self.holding_new_key() && self.config.provider.model.is_empty() {
            return Some("Choose a model and check the new key before saving.".into());
        }
        if self.connected() && self.covering().is_none() {
            return Some("The connection must be checked before this setup can be saved.".into());
        }
        None
    }

    fn scrub(&self, text: String) -> String {
        if self.secret.len() >= 8 && text.contains(self.secret.as_str()) {
            text.replace(self.secret.as_str(), "[key]")
        } else {
            text
        }
    }

    fn source(&self) -> &'static str {
        let p = &self.config.provider;
        match &p.credential {
            Some(_) if self.holding_new_key() => "held",
            Some(c) if c.session_only => {
                if credentials::resolve(p).is_ok() {
                    "session"
                } else {
                    "session_missing"
                }
            }
            Some(_) => "saved",
            None if self.environment_permitted() && self.environment_set() => "environment",
            None => "none",
        }
    }

    fn options(&self) -> Vec<&'static str> {
        let p = &self.config.provider;
        let current = p.credential.as_ref().map(|c| c.account.as_str());
        let saved = self.baseline.provider.credential.as_ref().filter(|c| {
            c.check_endpoint(&p.base_url).is_ok() && current != Some(c.account.as_str())
        });
        let mut options = Vec::new();
        if saved.is_some() {
            options.push("saved");
        }
        if self.environment_permitted() && self.environment_set() {
            options.push("environment");
        }
        if p.credential.is_some() || !p.key_env.is_empty() {
            options.push("none");
        }
        if self.holding_new_key() && saved.is_some_and(|c| c.session_only) {
            options.push(if self.pending_key.reconnecting() {
                "new_session"
            } else {
                "reconnect"
            });
        }
        options
    }

    fn view(&self) -> Value {
        let config = &self.config;
        let p = &config.provider;
        let preset = catalog::providers()
            .into_iter()
            .find(|v| v.id == p.catalog_id);
        let installed = Config::load(&self.location.config).ok().map(|c| {
            let verified_at = Verification::load(&self.location, &c)
                .provider_for(&c)
                .map(|check| check.verified_at);
            json!({"access":access(profile::ai_state(&self.location, &c)),
                "provider":c.provider.catalog_id, "model":c.provider.model, "verified_at":verified_at})
        });
        let check = self.covering();
        let origin = match (check, &self.checked) {
            (Some(found), Some(own)) if std::ptr::eq(found, own) => Some("this_setup"),
            (Some(_), _) => Some("record"),
            _ => None,
        };
        let (state, list) = match (&self.models, self.listed()) {
            (_, Some(list)) => ("current", list.as_slice()),
            (Some(_), None) => ("stale", &[][..]),
            (None, None) => ("none", &[][..]),
        };
        let recommended = catalog::recommended_model(&p.catalog_id);
        let items = list
            .iter()
            .take(MODEL_ROWS)
            .map(|m| {
                json!({"id":m.id, "name":m.name, "vision":m.vision, "context":m.context,
                    "max_output":m.max_output, "input_price":m.input_price,
                    "output_price":m.output_price, "recommended":Some(m.id.as_str()) == recommended})
            })
            .collect::<Vec<_>>();
        let need = onboarding::engines_for(config);
        let blocker = self.blocker();
        let provider = json!({
            "id":p.catalog_id,
            "name":preset.as_ref().map_or(p.catalog_id.as_str(), |v| v.name.as_str()),
            "base_url":p.base_url, "kind":p.kind, "local":catalog::local(config),
            "key_url":preset.as_ref().map(|v| v.key_url.as_str()).filter(|u| !u.is_empty())
        });
        let credential = json!({
            "source":self.source(), "options":self.options(), "reconnecting":self.pending_key.reconnecting(),
            "environment_variable":self.environment_permitted().then_some(&p.key_env),
            "store_available":SystemVault.available().is_ok()
        });
        let discovery = json!({"state":state, "count":list.len(), "items":items,
            "truncated":list.len() > MODEL_ROWS});
        let processing = json!({"pipeline":config.processing.pipeline,
            "vision":config.processing.vision, "text_only":profile::text_only(config),
            "ocr":config.processing.ocr, "ocr_language":config.processing.ocr_language,
            "page_concurrency":config.processing.page_concurrency,
            "section_words":config.processing.section_words, "edit_rounds":config.processing.edit_rounds});
        let limits = json!({"max_requests":config.processing.max_requests,
            "max_generated_tokens":config.processing.max_generated_tokens,
            "max_cost":config.processing.max_cost,
            "requests_per_minute":p.requests_per_minute,"tokens_per_minute":p.tokens_per_minute,
            "concurrency":p.concurrency,"timeout_seconds":p.timeout_seconds,
            "priced":p.input_price_per_million.is_some() && p.output_price_per_million.is_some()
                && (!config.processing.vision || p.vision_model.is_empty() || p.vision_model == p.model
                    || (p.vision_input_price_per_million.is_some() && p.vision_output_price_per_million.is_some()))});
        let verification = json!({
            "required":self.connected(), "covered":check.is_some(), "source":origin,
            "verified_at":check.map(|c| c.verified_at), "image":check.map(|c| c.image),
            "input_tokens":check.map(|c| c.input_tokens),
            "output_tokens":check.map(|c| c.output_tokens),
            "estimated_cost":check.and_then(|c| c.estimated_cost),
            "requests":profile::check_requests(config), "disclosure":onboarding::billing(config)
        });
        let engines = json!({"needed":need,"bundled":librarian_native::config::preview_runtime().is_some(),
            "missing":assets::missing(&self.engine_root.join("engines"), need)});
        let save = json!({"allowed":blocker.is_none(), "reason":blocker,
            "holding_new_key":self.holding_new_key()});
        json!({
            "revision":self.revision,
            "root":self.location.root,
            "changed":self.edits(),
            "installed":installed,
            "provider":provider,
            "credential":credential,
            "discovery":discovery,
            "model":p.model, "vision_model":p.vision_model,
            "processing":processing,
            "limits":limits,
            "connected":self.connected(),
            "check":verification,
            "engines":engines,
            "task":self.task.as_ref().map(Task::view),
            "save":save
        })
    }

    fn absorb(&mut self) {
        let Some(mut task) = self.task.take() else {
            return;
        };
        if task.active() {
            let finished = task.thread.as_ref().is_none_or(JoinHandle::is_finished);
            let (message, result) = {
                let mut shared = lock(&task.shared);
                (shared.message.clone(), shared.result.take())
            };
            if task.status == "running" {
                task.message = message;
            }
            let result = match result {
                Some(result) => Some(result),
                None if finished => Some(Err("The setup task ended unexpectedly".into())),
                None => None,
            };
            if let Some(result) = result {
                if let Some(thread) = task.thread.take() {
                    let _ = thread.join();
                }
                self.settle(&mut task, result);
            }
        }
        self.task = Some(task);
    }

    fn settle(&mut self, task: &mut Task, result: Result<Found, String>) {
        let stopped = task.stop.load(Ordering::Relaxed);
        if stopped && !matches!(task.kind, Kind::Engines) {
            task.status = "stopped";
            task.message = "Stopped. No result from this task was applied.".into();
            return;
        }
        let result = result.map_err(|e| self.scrub(e));
        match (&task.kind, result) {
            (Kind::Discover(key), Ok(Found::Models(models))) => {
                if *key == onboarding::discovery_key(&self.config) {
                    task.status = "finished";
                    task.message = format!("The provider listed {} models", models.len());
                    self.models = Some((key.clone(), models));
                    self.revision += 1;
                } else {
                    task.status = "discarded";
                    task.message = "The provider or key changed while the models were being listed. List them again.".into();
                }
            }
            (Kind::Verify(_), Ok(Found::Check(check))) => {
                task.status = "finished";
                task.message = onboarding::check_summary(&check);
                self.checked = Some(check);
                self.revision += 1;
            }
            (Kind::Verify(fingerprint), Err(error)) => {
                task.status = "failed";
                task.error = Some(error);
                task.message =
                    "The connection check failed. No check covers this configuration.".into();
                if self
                    .checked
                    .as_ref()
                    .is_some_and(|c| c.fingerprint == *fingerprint)
                {
                    self.checked = None;
                }
                if self
                    .stored
                    .provider
                    .as_ref()
                    .is_some_and(|c| c.fingerprint == *fingerprint)
                {
                    self.stored.provider = None;
                    if *fingerprint == profile::provider_fingerprint(&self.baseline) {
                        let withdraw = (|| -> Result<()> {
                            let _lock = profile::settings_lock(&self.location)?;
                            ensure!(
                                Digest::read(&self.location)? == self.digest,
                                "Settings changed"
                            );
                            self.stored.save(&self.location.root)?;
                            self.digest.verification =
                                file_hash(&self.location.root.join("verification.json"))?;
                            Ok(())
                        })();
                        match withdraw {
                            Ok(()) => {
                                task.message.push_str(
                                    " The saved provider is now recorded as not verified.",
                                );
                            }
                            Err(_) => task
                                .message
                                .push_str(" The earlier check record could not be withdrawn."),
                        }
                    }
                }
                self.revision += 1;
            }
            (Kind::Engines, Ok(Found::Installed)) => {
                task.status = "finished";
                task.message = "The required local engines loaded successfully.".into();
            }
            (Kind::Engines, Err(error)) => {
                task.status = "failed";
                task.message = if stopped {
                    "Engine installation stopped. Engines installed before this point are kept."
                } else {
                    "The local engine check failed. Existing files were kept."
                }
                .into();
                task.error = Some(error);
            }
            (_, Err(error)) => {
                task.status = "failed";
                task.message = if stopped {
                    "Stopped"
                } else {
                    "The setup task failed"
                }
                .into();
                task.error = Some(error);
            }
            (_, Ok(_)) => {
                task.status = "failed";
                task.error = Some("The setup task returned an unexpected result".into());
            }
        }
    }

    fn adopt_key(&mut self, secret: Zeroizing<String>) -> Result<()> {
        self.pending_key.stage(&mut self.config, &secret)?;
        self.checked = None;
        self.secret = Zeroizing::new(secret.trim().to_owned());
        self.edited();
        Ok(())
    }

    fn key(&mut self, mut params: Value) -> Result<Value> {
        let object = params.as_object_mut().context("Expected an object")?;
        let secret = match object.remove("key") {
            Some(Value::String(text)) => Zeroizing::new(text),
            _ => bail!("Enter the API key in the secure sheet"),
        };
        let revision = object
            .remove("revision")
            .and_then(|v| v.as_u64())
            .context("Reopen the key dialog")?;
        self.current(revision)?;
        self.idle()?;
        ensure!(
            object.remove("endpoint").as_ref().and_then(Value::as_str)
                == Some(&self.config.provider.base_url)
                && object.is_empty(),
            "The provider changed. Reopen the key dialog."
        );
        ensure!(
            !secret.trim().is_empty()
                && secret.len() <= 8192
                && !secret.chars().any(char::is_control),
            "Enter a key on one line, up to 8,192 bytes."
        );
        self.adopt_key(secret)?;
        Ok(self.view())
    }

    fn provider(&mut self, args: ProviderChoice) -> Result<Value> {
        self.current(args.revision)?;
        let preset = catalog::providers()
            .into_iter()
            .find(|p| p.id == args.provider)
            .context("Choose a listed provider")?;
        let custom = preset.id == "custom";
        ensure!(
            custom == args.base_url.is_some() && custom == args.kind.is_some(),
            "A custom endpoint needs its URL and protocol. Other providers take neither."
        );
        self.idle()?;
        let mut next = self.config.clone();
        let mut moved = onboarding::select_preset(&mut next, &self.baseline, &preset);
        if let (Some(url), Some(kind)) = (args.base_url, args.kind) {
            let url = url.trim();
            ensure!(
                (1..=2048).contains(&url.len()) && !url.chars().any(char::is_control),
                "Enter the endpoint's base URL"
            );
            ensure!(
                matches!(kind.as_str(), "chat" | "responses" | "anthropic"),
                "Choose chat, responses or anthropic as the protocol"
            );
            moved |= onboarding::set_custom_url(&mut next, url);
            onboarding::set_protocol(&mut next, &kind);
        }
        next.validate()?;
        if moved {
            self.secret = Zeroizing::new(String::new());
        }
        self.changed(next);
        Ok(self.view())
    }

    fn credential(&mut self, args: Source) -> Result<Value> {
        self.current(args.revision)?;
        self.idle()?;
        let base_url = self.config.provider.base_url.clone();
        match args.source.as_str() {
            "saved" => {
                let reference = self
                    .baseline
                    .provider
                    .credential
                    .clone()
                    .filter(|c| c.check_endpoint(&base_url).is_ok())
                    .context("No saved key belongs to this endpoint")?;
                let mut next = self.config.clone();
                next.provider.credential = Some(reference);
                next.provider.namespace = self.baseline.provider.namespace.clone();
                self.secret = Zeroizing::new(String::new());
                self.changed(next);
            }
            "environment" => {
                ensure!(
                    self.environment_permitted(),
                    "Only the environment variable of the installed configuration can be used"
                );
                let value = Zeroizing::new(
                    std::env::var(&self.config.provider.key_env)
                        .ok()
                        .filter(|v| !v.trim().is_empty())
                        .context("The environment variable is not set for Librarian")?,
                );
                self.adopt_key(value)?;
            }
            "none" => {
                let mut next = self.config.clone();
                next.provider.credential = None;
                next.provider.key_env.clear();
                self.secret = Zeroizing::new(String::new());
                self.changed(next);
            }
            "reconnect" => {
                ensure!(
                    self.holding_new_key(),
                    "Enter the key in the secure sheet first"
                );
                let previous = self
                    .baseline
                    .provider
                    .credential
                    .clone()
                    .filter(|c| c.session_only)
                    .context("No previous session key to reconnect")?;
                self.pending_key.reconnect(&self.config, Some(previous))?;
                self.edited();
            }
            "new_session" => {
                self.pending_key.reconnect(&self.config, None)?;
                self.edited();
            }
            _ => bail!("Choose saved, environment, none or reconnect"),
        }
        Ok(self.view())
    }

    fn discover(&mut self) -> Result<Value> {
        self.idle()?;
        self.guard_environment()?;
        ensure!(
            self.reachable(),
            "Enter a key or choose how to connect before listing models"
        );
        self.config.validate()?;
        let key = onboarding::discovery_key(&self.config);
        let config = self.config.clone();
        let task = Task::start(
            Kind::Discover(key),
            "Requesting the model list. No document or generation prompt was sent.",
            move |stop, _| {
                let runtime = tokio::runtime::Runtime::new()?;
                let result = runtime.block_on(async {
                    tokio::select! {
                        found = catalog::discover(&config) => found,
                        _ = stopped(stop) => Err(anyhow!("Model listing stopped")),
                    }
                });
                runtime.shutdown_background();
                result.map(Found::Models)
            },
        )?;
        self.discard_revision = self.revision;
        self.task = Some(task);
        self.started()
    }

    fn model(&mut self, args: ModelChoice) -> Result<Value> {
        self.current(args.revision)?;
        self.idle()?;
        let list = self.listed().context("List the provider's models first")?;
        let find = |id: &str| {
            list.iter()
                .find(|m| m.id == id)
                .cloned()
                .context("Choose a model from the provider's current list")
        };
        let text = find(args.model.as_str())?;
        let vision = args
            .vision_model
            .filter(|id| *id != text.id)
            .map(|id| find(id.as_str()))
            .transpose()?;
        let mut next = self.config.clone();
        let mut notices = Vec::new();
        if vision.is_some() {
            catalog::select(&mut next, &text)?;
        } else if onboarding::choose_model(&mut next, &text)? {
            notices.push(format!(
                "{} reports that it does not accept images. The fast pipeline is selected and image reading is off.",
                text.name
            ));
        }
        if let Some(vision) = vision {
            ensure!(
                vision.vision != Some(false),
                "{} reports that it does not accept images. Choose another vision model.",
                vision.name
            );
            ensure!(
                !too_small(&vision),
                "This vision model reports limits too small for the document pipeline. Choose a model with at least 16,384 context tokens and 1,024 output tokens."
            );
            next.provider.vision_model = vision.id.clone();
            next.provider.vision_input_price_per_million = vision.input_price;
            next.provider.vision_output_price_per_million = vision.output_price;
            next.provider.vision_cached_input_price_per_million = vision.cached_price;
            if next.processing.vision
                && (vision.input_price.is_none() || vision.output_price.is_none())
            {
                next.processing.max_cost = None;
            }
        }
        if self.config.processing.max_cost.is_some() && next.processing.max_cost.is_none() {
            notices.push("The dollar ceiling was removed because the provider lists no rates for the chosen model. The request and token ceilings still apply.".into());
        }
        next.validate()?;
        self.changed(next);
        Ok(json!({"draft":self.view(), "notices":notices}))
    }

    fn limits(&mut self, args: Limits) -> Result<Value> {
        self.current(args.revision)?;
        ensure!(
            [args.max_requests, args.max_generated_tokens]
                .iter()
                .all(|n| (1..=SAFE).contains(n)),
            "Request and token ceilings must be positive safe integers"
        );
        let max_cost = match args.max_cost {
            Value::Null => None,
            Value::Number(n) => Some(n.as_f64().context("Enter a valid dollar ceiling")?),
            _ => bail!("The dollar ceiling must be a number or null"),
        };
        ensure!(
            max_cost.is_none_or(|c| c.is_finite() && c > 0.0),
            "The dollar ceiling must be a positive amount"
        );
        let mut next = self.config.clone();
        next.processing.max_requests = args.max_requests;
        next.processing.max_generated_tokens = args.max_generated_tokens;
        next.processing.max_cost = max_cost;
        if let Some(n) = args.requests_per_minute {
            next.provider.requests_per_minute = n;
        }
        if let Some(n) = args.tokens_per_minute {
            ensure!(n <= SAFE, "Enter a smaller token rate");
            next.provider.tokens_per_minute = n;
        }
        if let Some(n) = args.concurrency {
            next.provider.concurrency = n;
        }
        if let Some(n) = args.timeout_seconds {
            next.provider.timeout_seconds = n;
        }
        next.validate()?;
        self.changed(next);
        Ok(self.view())
    }

    fn processing(&mut self, args: Processing) -> Result<Value> {
        self.current(args.revision)?;
        self.idle()?;
        let mut next = self.config.clone();
        let p = &mut next.processing;
        ensure!(
            args.pipeline == "fast" || p.vision,
            "Turn on image reading before selecting this pipeline."
        );
        ensure!(
            args.ocr != "vision" || p.vision,
            "Turn on image reading before selecting a vision model for OCR."
        );
        p.pipeline = args.pipeline;
        p.ocr = args.ocr;
        if p.ocr == "tesseract" {
            let selected = args
                .ocr_language
                .context("Select an installed Tesseract language")?;
            p.ocr_language = ocr::tesseract_language(&selected, &ocr::tesseract_languages()?)?;
        }
        if p.pipeline == "editorial"
            && let Some(n) = args.page_concurrency
        {
            p.page_concurrency = n;
        }
        if p.pipeline == "fast" {
            if let Some(n) = args.section_words {
                p.section_words = n;
            }
            if let Some(n) = args.edit_rounds {
                p.edit_rounds = n;
            }
        }
        next.validate()?;
        self.changed(next);
        Ok(self.view())
    }

    fn image_reading(&mut self, args: ImageReading) -> Result<Value> {
        self.current(args.revision)?;
        let mut next = self.config.clone();
        self.idle()?;
        if args.enabled {
            let p = &next.provider;
            let reader = if p.vision_model.is_empty() {
                &p.model
            } else {
                &p.vision_model
            };
            let refuses = self
                .listed()
                .and_then(|list| list.iter().find(|m| m.id == *reader))
                .is_some_and(|m| m.vision == Some(false));
            ensure!(
                !refuses,
                "The chosen model reports that it does not accept images. Choose a vision model first."
            );
            next.processing.vision = true;
        } else {
            next.processing.pipeline = "fast".into();
            next.processing.vision = false;
            if next.processing.ocr == "vision" {
                next.processing.ocr = "off".into();
            }
        }
        next.validate()?;
        self.changed(next);
        Ok(self.view())
    }

    fn verify(&mut self, args: Check) -> Result<Value> {
        self.current(args.revision)?;
        ensure!(
            args.billed
                && args.billed_requests.unwrap_or(1) == profile::check_requests(&self.config),
            "Confirm the number of billed requests shown before checking the connection."
        );
        self.idle()?;
        ensure!(
            !self.config.provider.model.is_empty(),
            "Choose a model first"
        );
        self.guard_environment()?;
        ensure!(
            self.reachable(),
            "Enter a key or choose how to connect before the connection check"
        );
        self.config.validate()?;
        let location = self.location.clone();
        let config = self.config.clone();
        let task = Task::start(
            Kind::Verify(profile::provider_fingerprint(&config)),
            "Running the billed connection check in a separate worker process. Stopping ends the wait; a request already sent may still be billed.",
            move |stop, _| onboarding::verify_worker(&location, &config, stop).map(Found::Check),
        )?;
        self.discard_revision = self.revision;
        self.task = Some(task);
        self.started()
    }

    fn engines(&mut self, install: bool) -> Result<Value> {
        self.idle()?;
        ensure!(
            !install || librarian_native::config::preview_runtime().is_none(),
            "This preview uses the engines inside the app."
        );
        let need = onboarding::engines_for(&self.config);
        let tesseract = (self.config.processing.ocr == "tesseract")
            .then(|| self.config.processing.ocr_language.clone());
        let root = self.engine_root.clone();
        let approved = if install {
            assets::missing(&root.join("engines"), need)
        } else {
            Vec::new()
        };
        let task = Task::start(
            Kind::Engines,
            if install {
                "Installing and checking local engines."
            } else {
                "Checking local files and loading engines without downloading."
            },
            move |stop, report| {
                if !install {
                    onboarding::verify_engines(&root.join("engines"), need, tesseract.as_deref())?;
                    return Ok(Found::Installed);
                }
                onboarding::install_engines(
                    &root,
                    need,
                    &approved,
                    tesseract.as_deref(),
                    stop,
                    report,
                )
                .map(|()| Found::Installed)
                .map_err(|e| anyhow!("{}", onboarding::download_failure(&e)))
            },
        )?;
        self.discard_revision = self.revision;
        self.task = Some(task);
        self.started()
    }

    fn started(&self) -> Result<Value> {
        let task = self.task.as_ref().context("No setup task is running")?;
        Ok(json!({"task":task.view(), "draft":self.view()}))
    }

    fn poll(&mut self, args: Poll) -> Result<Value> {
        let task = self.task.as_mut().context("No setup task is running")?;
        ensure!(task.id == args.task, "A different setup task is selected");
        if args.stop && task.status == "running" {
            task.stop.store(true, Ordering::Relaxed);
            task.status = "stopping";
            task.message = match task.kind {
                Kind::Verify(_) => {
                    "Stopping the check. A request already sent may still be billed."
                }
                _ => "Stopping",
            }
            .into();
        }
        self.started()
    }

    fn commit(&mut self, args: Commit) -> Result<bool> {
        self.current(args.revision)?;
        if let Some(reason) = self.blocker() {
            bail!("{reason}");
        }
        let holding = self.holding_new_key();
        ensure!(
            !args.store_key || holding,
            "There is no newly entered key to store"
        );
        let mut record = self.stored.clone();
        if self.connected() {
            record.provider = self.covering().cloned();
        }
        let store = args.store_key && holding;
        match self
            .pending_key
            .save_checked(&self.location, &self.config, store, &record, || {
        ensure!(
            Digest::read(&self.location)? == self.digest,
            "Settings were changed elsewhere since this setup began. Nothing was saved. Discard and open setup again."
        );
Ok(())
})
        {
            Ok(_) => Ok(store),
            Err(error) if error.is::<SavedIncomplete>() => {
                if let Ok(mut saved) = Config::load(&self.location.config) {
                    onboarding::recognize_preset(&mut saved);
                    self.config = saved.clone();
                    self.baseline = saved;
                }
                self.secret = Zeroizing::new(String::new());
                self.digest = Digest::read(&self.location)?;
                self.edited();
                bail!(
                    "The setup was saved, with one record missing: {error}. Save again to write it."
                )
            }
            Err(error) => bail!(
                "The setup was not saved. {error:#} Nothing was changed: the earlier configuration and its key are still in force."
            ),
        }
    }
}

fn diagnose(w: &Workspace) -> Result<Value> {
    let location = &w.location;
    let (config, config_error) = match Config::load(&location.config) {
        Ok(config) => (Some(config), None),
        Err(error) => (None, Some(clipped(&error.to_string(), 1024))),
    };
    let need = config.as_ref().map_or(assets::ALL, onboarding::engines_for);
    let active = Location::active().ok().is_some_and(|a| {
        a.config == location.config
            || a.root
                .canonicalize()
                .is_ok_and(|root| root == location.root)
    });
    let detail = config.as_ref().map(|c| {
        let p = &c.provider;
        let record = Verification::load(location, c);
        let environment = p.credential.is_none() && !p.key_env.is_empty();
        json!({
            "access":access(profile::ai_state(location, c)),
            "provider":{"id":p.catalog_id, "kind":p.kind, "origin":p.endpoint_origin(),
                "model":p.model, "vision_model":p.vision_model},
            "credential_storage":p.credential.as_ref().map(|r| if r.session_only {"session"} else {"system"}),
            "session_key_present":p.credential.as_ref().filter(|r| r.session_only).map(|_| credentials::resolve(p).is_ok()),
            "environment_variable":environment.then_some(&p.key_env),
            "environment_present":environment && std::env::var_os(&p.key_env).is_some_and(|v| !v.is_empty()),
            "verification":record.provider.as_ref().map(|check| json!({
                "verified_at":check.verified_at, "image":check.image,
                "covers_installed":record.provider_for(c).is_some()})),
            "tesseract_languages":if c.processing.ocr == "tesseract" {ocr::tesseract_languages().unwrap_or_default()} else {Vec::new()}
        })
    });
    let mut report = json!({
        "platform":format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "root":location.root, "config":location.config, "config_error":config_error,
        "active_profile":active,
        "engines":{"needed":need, "missing":assets::missing(&w.library.engine_root().join("engines"), need)},
        "pending_activation":location.root.join("pending-credential.json").is_file(),
        "terminal_draft":location.root.join("setup-draft.json").is_file(),
        "worker_running":w.library.worker_running()?,
        "store_available":SystemVault.available().is_ok()
    });
    if let (Some(object), Some(Value::Object(extra))) = (report.as_object_mut(), detail) {
        object.extend(extra);
    }
    Ok(report)
}

pub(super) fn request(
    w: &Workspace,
    slot: &mut Option<Draft>,
    action: &str,
    params: Value,
) -> Result<Value> {
    if slot.as_ref().is_some_and(|d| d.workspace != w.key) {
        *slot = None;
        bail!("Setup was reset because the workspace changed. Open setup again.");
    }
    match action {
        "setup_open" => {
            empty(&params)?;
            let recovery = if let Some(draft) = slot.as_mut() {
                draft.absorb();
                Value::Null
            } else {
                let (draft, recovery) = Draft::open(w)?;
                *slot = Some(draft);
                recovery
            };
            let view = slot.as_ref().context("Reopen setup")?.view();
            Ok(json!({
                "draft":view, "providers":providers(),
                "rank_date":catalog::RANK_DATE, "rank_source":catalog::RANK_SOURCE,
                "recovery":recovery
            }))
        }
        "setup_discard" => {
            empty(&params)?;
            if let Some(draft) = slot.as_mut() {
                draft.before_switch()?;
            }
            Ok(json!({"discarded":slot.take().is_some()}))
        }
        "setup_diagnose" => {
            empty(&params)?;
            diagnose(w)
        }
        _ => {
            let draft = slot.as_mut().context("Open setup first")?;
            draft.absorb();
            match action {
                "setup_state" => {
                    empty(&params)?;
                    Ok(draft.view())
                }
                "setup_key" => draft.key(params),
                "setup_provider" => draft.provider(decode(params)?),
                "setup_credential" => draft.credential(decode(params)?),
                "setup_discover" => {
                    empty(&params)?;
                    draft.discover()
                }
                "setup_model" => draft.model(decode(params)?),
                "setup_limits" => draft.limits(decode(params)?),
                "setup_processing" => draft.processing(decode(params)?),
                "setup_image_reading" => draft.image_reading(decode(params)?),
                "setup_verify" => draft.verify(decode(params)?),
                "setup_engines" | "setup_verify_engines" => {
                    empty(&params)?;
                    draft.engines(action == "setup_engines")
                }
                "setup_task" => draft.poll(decode(params)?),
                "setup_commit" => {
                    let stored_key = draft.commit(decode(params)?)?;
                    *slot = None;
                    let mut state = w.state()?;
                    if let Some(object) = state.as_object_mut() {
                        object.insert("setup_available".into(), json!(true));
                    }
                    Ok(json!({"saved":true, "stored_key":stored_key, "state":state}))
                }
                _ => bail!("Unknown setup action"),
            }
        }
    }
}
