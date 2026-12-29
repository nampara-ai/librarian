mod boundary;
mod imports;
mod jobs;
mod launch;
mod parsing;
mod profiles;
mod reader;
mod setup;

use anyhow::{Context, Result, anyhow, bail, ensure};
use librarian_native::{
    assets,
    config::Config,
    ocr,
    pipeline::selected::Mode,
    profile::{self, Ai, Location, Verification},
    store::Library,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, hash_map::RandomState},
    fs,
    hash::BuildHasher,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub use launch::worker;

const SAFE: u64 = 9_007_199_254_740_991;
const PAGE_BYTES: usize = 7 * 1024 * 1024;

pub struct Desk {
    launch: Option<Location>,
    native: bool,
    initial: bool,
    open_on_pair: bool,
    detached_parse: Option<parsing::Task>,
    current: Option<Workspace>,
    plan: Option<imports::Plan>,
    parsing: Option<parsing::Task>,
    setup: Option<setup::Draft>,
}

struct Workspace {
    key: String,
    library: Library,
    location: Location,
    trusted: bool,
    identity: boundary::Identity,
    approved: HashMap<i64, librarian_native::pipeline::selected::Reference>,
    destinations: HashMap<i64, PathBuf>,
    parses: Arc<Mutex<HashSet<String>>>,
    unsaved: Arc<Mutex<Option<Arc<parsing::Unsaved>>>>,
    layout: parsing::Layouts,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    path: String,
    #[serde(default)]
    create: bool,
    #[serde(default)]
    new_profile: bool,
    profile: Option<String>,
    discard_setup: Option<u64>,
}

fn token() -> String {
    let rng = RandomState::new();
    format!("{:016x}{:016x}", rng.hash_one(0u8), rng.hash_one(1u8))
}

fn decode<T: DeserializeOwned>(params: Value) -> Result<T> {
    serde_json::from_value(params).map_err(|_| anyhow!("Invalid or missing fields for this action"))
}

fn empty(params: &Value) -> Result<()> {
    ensure!(
        params.as_object().is_some_and(|p| p.is_empty()),
        "This action takes no additional fields"
    );
    Ok(())
}

fn check_id(id: i64) -> Result<i64> {
    ensure!((1..=SAFE as i64).contains(&id), "Invalid job number");
    Ok(id)
}

fn clipped(text: &str, max: usize) -> String {
    if text.len() <= max {
        text.to_owned()
    } else {
        format!("{}…", &text[..text.floor_char_boundary(max)])
    }
}

fn path(value: &str) -> Result<PathBuf> {
    ensure!(
        (1..=4096).contains(&value.len()) && !value.contains('\0'),
        "Choose a valid path"
    );
    let candidate = if value == "~" || value.starts_with("~/") {
        crate::setup::expand_path(value)
    } else {
        PathBuf::from(value)
    };
    ensure!(
        candidate.is_absolute(),
        "Enter an absolute path or a path beginning with ~/"
    );
    Ok(candidate)
}

fn existing_parent(candidate: &Path) -> Result<PathBuf> {
    let mut parent = candidate;
    while !parent.try_exists()? {
        ensure!(
            parent.file_name().is_some() && !parent.is_symlink(),
            "Choose a folder with a valid parent"
        );
        parent = parent.parent().context("Invalid parent folder")?;
    }
    let resolved = parent
        .canonicalize()
        .context("Cannot access the selected folder")?;
    ensure!(resolved.is_dir(), "The selected path must be a folder");
    let tail = candidate.strip_prefix(parent)?;
    ensure!(
        tail.components()
            .all(|c| matches!(c, std::path::Component::Normal(_))),
        "Invalid path component"
    );
    Ok(if tail.as_os_str().is_empty() {
        resolved
    } else {
        resolved.join(tail)
    })
}

fn output_folder(destination: &Path, create: bool) -> Result<PathBuf> {
    if !destination.try_exists()? {
        ensure!(create, "Choose a folder or allow Librarian to create it");
        fs::create_dir_all(destination).context("Cannot create the output folder")?;
    }
    let folder = destination
        .canonicalize()
        .context("Cannot resolve the output folder")?;
    ensure!(
        folder == destination && folder.is_dir(),
        "The output folder changed. Choose it again."
    );
    tempfile::NamedTempFile::new_in(&folder).context("Cannot write in the output folder")?;
    Ok(folder)
}

fn settings(w: &Workspace, config: &Config) -> Value {
    let p = &config.processing;
    let provider = &config.provider;
    let permitted = boundary::provider_matches(&w.location, w.trusted, config);
    let status = if permitted {
        profile::ai_state(&w.location, config)
    } else if Mode::of(config) == Mode::Extract {
        Ai::NotNeeded
    } else {
        Ai::Unverified
    };
    let ai = match status {
        Ai::NotNeeded => "not_needed",
        Ai::NotConnected => "not_connected",
        Ai::KeyMissing => "key_missing",
        Ai::Unverified => "unverified",
        Ai::Ready => "ready",
    };
    let verified_at = permitted
        .then(|| {
            Verification::load(&w.location, config)
                .provider_for(config)
                .map(|c| c.verified_at)
        })
        .flatten();
    let provider_origin = if permitted {
        provider.endpoint_origin()
    } else {
        None
    };
    json!({
        "mode":Mode::of(config), "pipeline":p.pipeline, "edit":p.edit, "classify":p.classify,
        "vision":p.vision, "ocr":p.ocr, "ocr_language":p.ocr_language,
        "transcript":p.transcript, "prepare_only":p.prepare_only, "ai":ai,
        "provider":provider.catalog_id, "provider_origin":provider_origin,
        "model":provider.model, "vision_model":provider.vision_model,
        "verified_at":verified_at,
        "publishes_source_path":config.output.frontmatter && config.output.fields.contains_key("source"),
        "priced":provider.input_price_per_million.is_some() && provider.output_price_per_million.is_some(),
        "ceilings":{"max_requests":p.max_requests,"max_generated_tokens":p.max_generated_tokens,"max_cost":p.max_cost}
    })
}

struct Size(usize);
impl io::Write for Size {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn size(value: &impl Serialize) -> Result<usize> {
    let mut size = Size(0);
    serde_json::to_writer(&mut size, value)?;
    Ok(size.0)
}

fn bounds(offset: usize, limit: Option<usize>) -> Result<usize> {
    let limit = limit.unwrap_or(50);
    ensure!(
        (1..=100).contains(&limit) && offset as u64 <= SAFE,
        "Choose a valid page of up to 100 items"
    );
    Ok(limit)
}

fn page<T: Serialize>(
    items: impl IntoIterator<Item = Result<T>>,
    offset: usize,
    total: usize,
) -> Result<Value> {
    let mut used = 0;
    let mut rows = Vec::new();
    for item in items {
        let item = item?;
        used += size(&item)? + 1;
        if used > PAGE_BYTES {
            ensure!(
                !rows.is_empty(),
                "This item is too large for the reader. Open the output in a local editor."
            );
            break;
        }
        rows.push(item);
    }
    let end = offset.saturating_add(rows.len());
    Ok(json!({"items":rows, "total":total, "next":(end < total && end > offset).then_some(end)}))
}

impl Workspace {
    fn open(mut location: Location, create: bool, trusted: bool) -> Result<Self> {
        let original = location.root.clone();
        location.root = existing_parent(&location.root)?;
        if location.config == original.join("config.toml") {
            location.config = location.root.join("config.toml");
        }
        let database = location.root.join("library.sqlite3");
        ensure!(
            create || database.is_file() || location.config.is_file(),
            "No Librarian workspace here. Choose an existing workspace or create one."
        );
        boundary::inspect(&location)?;
        let config = Config::load(&location.config)
            .context("Cannot load workspace settings. Check the configuration in the CLI.")?;
        if !location.root.try_exists()? {
            ensure!(create, "This workspace does not exist");
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder
                .recursive(true)
                .create(&location.root)
                .context("Cannot create the workspace")?;
        }
        let library = Library::open_for_gui(&location.root, trusted)
            .map_err(|e| anyhow::anyhow!("Cannot open the workspace database. {e}"))?;
        ensure!(
            library.root == location.root,
            "The workspace folder changed while opening it"
        );
        if create && !location.config.try_exists()? {
            librarian_native::write_new_file(
                &location.config,
                toml::to_string_pretty(&config)?.as_bytes(),
            )?;
        }
        Ok(Self {
            key: token(),
            identity: boundary::Identity::capture(&location)?,
            trusted,
            approved: HashMap::new(),
            destinations: HashMap::new(),
            parses: Arc::default(),
            unsaved: Arc::default(),
            layout: parsing::Layouts::default(),
            location,
            library,
        })
    }

    fn config(&self) -> Result<Config> {
        Config::load(&self.location.config)
            .context("Cannot read workspace settings. Check the configuration in the CLI.")
    }

    fn state(&self) -> Result<Value> {
        self.identity.verify(&self.location)?;
        let config = self.config()?;
        let missing = assets::missing(&self.library.engine_root().join("engines"), assets::ALL);
        Ok(json!({
            "workspace":self.key, "root":self.library.root, "suggested_root":self.library.root,
            "config_path":self.location.config, "settings":settings(self, &config),
            "powershell":cfg!(windows),
            "trusted_profile":self.trusted,
            "engines":{
                "pdf":!missing.iter().any(|p| p == "pdfium"),
                "paddle":missing.iter().all(|p| p == "pdfium"),
                "tesseract_languages":if self.trusted {ocr::tesseract_languages().unwrap_or_default()} else {Vec::new()}
            },
            "worker_running":self.library.worker_running()?, "warning":null
        }))
    }
}

impl Desk {
    pub(super) fn pending_setup(&self) -> Option<u64> {
        self.setup.as_ref().and_then(setup::Draft::pending_revision)
    }

    pub(super) fn report_setup(&self, action: &str) -> bool {
        self.native && (action.starts_with("setup_") || matches!(action, "open" | "state"))
    }
    pub fn new(library: Option<PathBuf>, config: Option<PathBuf>, native: bool) -> Self {
        let initial = library.is_some();
        let mut launch = library
            .and_then(|root| std::path::absolute(root).ok())
            .map(Location::for_root)
            .or_else(|| (!initial).then(|| Location::active().ok()).flatten());
        if let (Some(location), Some(path)) = (&mut launch, config) {
            location.config = std::path::absolute(&path).unwrap_or(path);
        }
        Self {
            launch,
            native,
            initial: initial || native,
            open_on_pair: initial,
            detached_parse: None,
            current: None,
            plan: None,
            parsing: None,
            setup: None,
        }
    }

    fn admin(&self, mut state: Value) -> Value {
        let trusted = self.current.as_ref().is_some_and(|w| w.trusted);
        if let Some(object) = state.as_object_mut() {
            object.insert("setup_available".into(), json!(self.native && trusted));
        }
        state
    }

    pub(super) fn end_page(&mut self) {
        self.setup = None;
        self.current = None;
        self.initial = self.open_on_pair;
        self.plan = None;
        if let Some(task) = self.parsing.take().filter(parsing::Task::active) {
            self.detached_parse = Some(task);
        }
    }

    fn state(&mut self) -> Result<Value> {
        let mut warning = None;
        if self.initial {
            self.initial = false;
            if let Some(location) = &self.launch
                && (location.established() || location.root.join("library.sqlite3").is_file())
            {
                match Workspace::open(location.clone(), false, true) {
                    Ok(workspace) => {
                        self.setup = None;
                        self.current = Some(workspace);
                    }
                    Err(error) => warning = Some(error.to_string()),
                }
            }
        }
        if let Some(workspace) = &self.current {
            let state = workspace.state()?;
            return Ok(self.admin(state));
        }
        Ok(self.admin(
            json!({"workspace":null,"root":null,"config_path":null,"settings":null,
            "suggested_root":self.launch.as_ref().map(|l| &l.root),
            "engines":null,"trusted_profile":false,"worker_running":false,"warning":warning}),
        ))
    }

    fn open(&mut self, params: Value) -> Result<Value> {
        let args: Open = decode(params)?;
        if let Some(draft) = self.setup.as_mut() {
            draft.before_switch()?;
            ensure!(
                draft
                    .pending_revision()
                    .is_none_or(|revision| Some(revision) == args.discard_setup),
                "The current library has unsaved settings. Check them before opening another library."
            );
        }
        ensure!(
            !self.parsing.as_ref().is_some_and(parsing::Task::active),
            "Wait for parsing to finish before switching workspaces"
        );
        let root = existing_parent(&path(&args.path)?)?;
        let location = self
            .launch
            .as_ref()
            .filter(|l| existing_parent(&l.root).is_ok_and(|p| p == root))
            .cloned();
        ensure!(
            self.native || !args.new_profile && args.profile.is_none(),
            "Manage profiles in the Librarian app on this Mac."
        );
        let workspace = if args.new_profile {
            ensure!(
                args.create && args.profile.is_none(),
                "Choose an empty folder for a new profile."
            );
            profiles::prepare(&root)?
        } else if let Some(profile) = args.profile {
            ensure!(!args.create, "Select a remembered profile to open it.");
            profiles::open(&profile, &root)?
        } else {
            let trusted = location.is_some();
            Workspace::open(
                location.unwrap_or_else(|| Location::for_root(root)),
                args.create,
                trusted,
            )?
        };
        let mut state = workspace.state()?;
        if args.new_profile
            && let Err(error) = profiles::remember_current(&workspace)
        {
            state["warning"] = json!(format!(
                "The library was created but could not be remembered. {error}"
            ));
        }
        self.initial = false;
        self.plan = None;
        self.parsing = None;
        self.setup = None;
        self.current = Some(workspace);
        Ok(self.admin(state))
    }

    pub async fn request(&mut self, action: &str, params: Value) -> Result<Value> {
        let result = self
            .dispatch(action, params)
            .await
            .map_err(|e| anyhow!("{}", clipped(&e.to_string(), 4096)))?;
        ensure!(
            size(&result)? <= PAGE_BYTES + 512 * 1024,
            "This result is too large. Request a smaller selection."
        );
        Ok(result)
    }

    async fn dispatch(&mut self, action: &str, mut params: Value) -> Result<Value> {
        if action == "state" {
            empty(&params)?;
            return self.state();
        }
        if action == "open" {
            return self.open(params);
        }
        if action == "profiles" || action.starts_with("profile_") {
            ensure!(
                self.native,
                "Manage profiles in the Librarian app on this Mac."
            );
            let workspace = params
                .as_object_mut()
                .context("Expected an object")?
                .remove("workspace");
            ensure!(
                workspace.as_ref().and_then(Value::as_str)
                    == self.current.as_ref().map(|w| w.key.as_str()),
                "Workspace changed. Refresh to continue."
            );
            return profiles::request(self.current.as_ref(), action, params);
        }
        let administrative = action.starts_with("setup_");
        ensure!(
            !administrative || self.native,
            "Setup is available only in the Librarian app on this Mac."
        );
        let w = self.current.as_mut().context("Choose a workspace first")?;
        let key = params
            .as_object_mut()
            .context("Expected an object")?
            .remove("workspace");
        ensure!(
            key.as_ref().and_then(Value::as_str) == Some(&w.key),
            "Workspace changed. Refresh to continue."
        );
        w.identity.verify(&w.location)?;
        if administrative {
            ensure!(
                w.trusted,
                "To change settings, open a remembered profile or launch Librarian with that library. Selecting a folder alone does not grant setup access."
            );
            let mut response = setup::request(w, &mut self.setup, action, params)?;
            if action == "setup_commit"
                && let Err(error) = profiles::refresh(w)
            {
                response["state"]["warning"] = json!(format!(
                    "Settings saved. Remember this profile again before reopening it. {error}"
                ));
            }
            return Ok(response);
        }
        if action == "parse" {
            ensure!(
                !self
                    .detached_parse
                    .as_ref()
                    .is_some_and(parsing::Task::active),
                "A previous page is still parsing. Wait for it to finish before starting another batch."
            );
            self.detached_parse = None;
        }
        match action {
            "preview" => {
                self.plan = None;
                let (plan, result) = imports::preview(w, params)?;
                self.plan = Some(plan);
                Ok(result)
            }
            "queue" => imports::queue(w, &mut self.plan, params),
            "run" => launch::start(w, params).await,
            "jobs" | "catalog" | "job" | "review_source" | "pause" | "cancel" | "changes"
            | "budget" | "raise" => jobs::request(w, action, params),
            "parse" | "parse_status" | "parse_stop" | "parse_history" | "parse_result"
            | "parse_save_history" | "parse_text" | "parse_page" => {
                parsing::request(w, &mut self.plan, &mut self.parsing, action, params)
            }
            "search" | "reader" | "reader_link" | "print" | "passage" | "image" | "original"
            | "export" | "reviews" | "feedback" => reader::request(w, action, params),
            _ => bail!("Unknown library action"),
        }
    }
}
