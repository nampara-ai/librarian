mod crew;
mod ledger;
mod memory;
mod plan;
mod worker;

use anyhow::{Context, Result, bail};
use librarian_core::layout::{self, RenderOptions};
use librarian_native::{
    ocr::{Service, VISION_ROOM},
    parse,
    parse_outputs::Outputs,
    used::Used,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
pub use worker::serve_if_requested;

pub struct Request<'a> {
    pub root: &'a Path,
    pub source: &'a Path,
    pub output: Option<&'a Path>,
    pub create_output: bool,
    pub recursive: bool,
    pub options: RenderOptions,
    pub words: bool,
    pub pdfium: Option<&'a Path>,
    pub ocr: Option<&'a str>,
    pub selective: bool,
    /// Read scans when an engine is installed. The choice of regions is the selective one.
    pub automatic: bool,
    pub multilingual: bool,
    pub server: Option<&'a Path>,
    pub careful: Careful,
    pub structure: Option<parse::Scope>,
    pub attachments: bool,
    pub redlines: bool,
    pub json: bool,
    pub jobs: Option<usize>,
    pub worker_memory: Option<u64>,
    pub patience: u64,
    pub replace: bool,
    pub stop: Option<&'a AtomicBool>,
}

impl Request<'_> {
    fn reads(&self, path: &Path) -> bool {
        parse::readable(path) || (self.attachments && parse::collection(path))
    }

    fn check(&self) -> Result<()> {
        let shown = self.source.display();
        anyhow::ensure!(
            self.attachments || !parse::collection(self.source),
            "{shown} holds other files; add --attachments and an output folder to read them"
        );
        anyhow::ensure!(
            self.reads(self.source),
            "{shown} is not of a kind that can be parsed"
        );
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Careful {
    pub lines: bool,
    pub tables: bool,
}

pub const PATIENCE: u64 = 300;
const DEEPEST: usize = 6;

impl Request<'_> {
    fn ceiling(&self, automatic: u64) -> u64 {
        self.worker_memory
            .map_or(automatic, |bytes| bytes.min(automatic))
    }

    fn stopping(&self) -> bool {
        self.stop.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
}

fn shown<S: serde::Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(&path.display())
}

fn shown_if<S: serde::Serializer>(
    path: &Option<PathBuf>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    path.as_ref()
        .map(|path| path.display().to_string())
        .serialize(serializer)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Parsed {
    #[serde(serialize_with = "shown")]
    pub source: PathBuf,
    #[serde(serialize_with = "shown_if")]
    pub markdown: Option<PathBuf>,
    #[serde(serialize_with = "shown_if")]
    pub json: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_blake3: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markdown_blake3: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_blake3: Option<String>,
    pub pages: u32,
    #[serde(default)]
    pub ocr_pages: u32,
    #[serde(default)]
    pub structure_pages: u32,
    /// The readers and models that worked on this file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub engines: Vec<Used>,
    /// Pages laid out from their words alone, because the first layout failed
    /// or its accounting did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub simplified_pages: Vec<u32>,
    /// Amounts in tables, and how many of them a sum of their table proves.
    #[serde(default)]
    pub amounts: u32,
    #[serde(default)]
    pub proved_amounts: u32,
    /// Pages with a sum that comes out in other columns and not in one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub broken_sum_pages: Vec<u32>,
    pub words: u32,
    pub elements: u32,
    pub roles: BTreeMap<String, u32>,
    pub routing: BTreeMap<String, u32>,
    pub hyphens_joined: u32,
    pub hyphens_kept: u32,
    pub open_ms: f64,
    pub extract_ms: f64,
    pub layout_ms: f64,
    pub total_ms: f64,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Why text of this file was not read. The note says it in words.
    #[serde(default, alias = "degraded", skip_serializing_if = "Option::is_none")]
    pub degradation: Option<Degradation>,
    /// Pages with text that a requested reader did not read, from 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_pages: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

/// The aliases are the names in the records of earlier versions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Degradation {
    /// Pages need OCR and no local engine is installed.
    #[serde(alias = "no_engine")]
    OcrUnavailable,
    /// Pages could not be opened or drawn for OCR.
    OcrIncomplete,
    /// The reader was stopped while it drew a page to look for more text.
    ReducedInspection,
    /// The reader was stopped with OCR, models or saved pictures.
    #[serde(alias = "stopped")]
    ReducedRetry,
}

/// Page numbers as ranges: 1-3, 7. The note stays short even on long runs of
/// alternating pages; `unread_pages` is always complete.
fn ranges(pages: &[u32]) -> String {
    let runs: Vec<&[u32]> = pages
        .chunk_by(|a, b| a.checked_add(1) == Some(*b))
        .collect();
    let mut shown: Vec<String> = runs
        .iter()
        .take(8)
        .map(|run| match run {
            [first, .., last] => format!("{first}-{last}"),
            _ => run[0].to_string(),
        })
        .collect();
    let rest: usize = runs.iter().skip(8).map(|run| run.len()).sum();
    if rest > 0 {
        shown.push(format!("and {rest} more"));
    }
    shown.join(", ")
}

impl Parsed {
    pub fn status(&self) -> &'static str {
        self.degradation.map_or("parsed", |_| "degraded")
    }

    /// The degradation in words. `loss` is the reason why the reader was stopped.
    fn limitation(&self, loss: Option<&str>) -> Option<String> {
        let pages = ranges(&self.unread_pages);
        let loss = loss.map_or(String::new(), |loss| format!(": {loss}"));
        Some(match self.degradation? {
            Degradation::OcrUnavailable => format!(
                "page(s) {pages} need OCR and were not read, because no local OCR engine is installed. Run `librarian engines install`"
            ),
            Degradation::OcrIncomplete => {
                format!("page(s) {pages} could not be opened or drawn for OCR")
            }
            Degradation::ReducedInspection => format!(
                "read without the search for more text in drawn pages, because the reader was stopped while it drew one{loss}"
            ),
            Degradation::ReducedRetry => {
                let unread = match pages.as_str() {
                    "" => String::new(),
                    pages => format!(". Page(s) {pages} need OCR and were not read"),
                };
                format!(
                    "read without OCR, models or saved pictures, because the reader was stopped with them{loss}{unread}"
                )
            }
        })
    }

    /// What the reader of the results has to know, for the error stream.
    pub fn warning(&self) -> Option<String> {
        let kind = self.degradation.map_or("Note on", |_| "Degraded");
        let note = self.note.as_ref()?;
        Some(format!("{kind} {}: {note}", self.source.display()))
    }

    fn line(&self) -> serde_json::Value {
        let mut line = self.summary();
        if let Some(line) = line.as_object_mut() {
            line.insert("format".into(), self.format.clone().into());
            line.insert("attempts".into(), self.attempts.into());
            line.insert("reader".into(), self.reader.clone().into());
            line.insert("already_parsed".into(), self.kept.into());
            line.insert("images".into(), self.images.len().into());
            line.insert("attachments".into(), self.attachments.len().into());
            for (key, path) in [("markdown", &self.markdown), ("layout", &self.json)] {
                let path = path.as_ref().map(|path| path.display().to_string());
                line.insert(key.into(), path.into());
            }
        }
        line
    }

    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "status": self.status(),
            "degradation": self.degradation,
            "unread_pages": self.unread_pages,
            "note": self.note,
            "source": self.source.display().to_string(),
            "pages": self.pages,
            "ocr_pages": self.ocr_pages,
            "structure_pages": self.structure_pages,
            "engines": self.engines,
            "simplified_pages": self.simplified_pages,
            "amounts": {"in_tables": self.amounts, "proved": self.proved_amounts},
            "broken_sum_pages": self.broken_sum_pages,
            "words": self.words,
            "elements": self.elements,
            "roles": self.roles,
            "routing": self.routing,
            "hyphens": {"joined": self.hyphens_joined, "kept": self.hyphens_kept},
            "model_calls": 0,
            "timing_ms": {
                "open": self.open_ms,
                "extract": self.extract_ms,
                "layout": self.layout_ms,
                "total": self.total_ms,
            },
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Outcome {
    pub files: Vec<Parsed>,
    #[serde(serialize_with = "listed")]
    pub failures: Vec<(PathBuf, String)>,
    pub seconds: f64,
    pub destination: Option<PathBuf>,
    #[serde(default)]
    pub skipped: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub others: BTreeMap<String, usize>,
}

fn listed<S: serde::Serializer>(
    failures: &[(PathBuf, String)],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
        failures
            .iter()
            .map(|(source, error)| (source.display().to_string(), error)),
    )
}

impl Outcome {
    fn enclosed(&mut self, request: &Request<'_>, known: usize) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for file in &self.files[known..] {
            let Some(markdown) = &file.markdown else {
                continue;
            };
            let folder = markdown.with_extension("attachments");
            for (name, _) in &file.attachments {
                let path = folder.join(name);
                if request.reads(&path) {
                    found.push(path);
                } else {
                    *self.others.entry(plan::kind(&path)).or_default() += 1;
                }
            }
        }
        found
    }

    pub fn degraded(&self) -> usize {
        let degraded = self.files.iter().filter(|file| file.degradation.is_some());
        degraded.count()
    }

    /// Did everything take place that was asked for? An automatic run asks for
    /// OCR only where an engine is installed.
    fn whole(&self, automatic: bool) -> bool {
        let asked = |cause| cause != Degradation::OcrUnavailable || !automatic;
        self.failures.is_empty()
            && self.skipped == 0
            && !self.files.iter().any(|f| f.degradation.is_some_and(asked))
    }

    pub fn pages(&self) -> u64 {
        self.files.iter().map(|f| f.pages as u64).sum()
    }
    fn totals(&self, pick: impl Fn(&Parsed) -> &BTreeMap<String, u32>) -> BTreeMap<String, u32> {
        let mut totals = BTreeMap::new();
        for file in &self.files {
            for (key, count) in pick(file) {
                *totals.entry(key.clone()).or_insert(0) += count;
            }
        }
        totals
    }
    pub fn roles(&self) -> BTreeMap<String, u32> {
        self.totals(|f| &f.roles)
    }
    pub fn routing(&self) -> BTreeMap<String, u32> {
        self.totals(|f| &f.routing)
    }
}

pub fn counts(values: &BTreeMap<String, u32>) -> String {
    values
        .iter()
        .map(|(k, v)| {
            let name = match (k.as_str(), *v) {
                ("code", 1) => "code block".to_owned(),
                ("code", _) => "code blocks".to_owned(),
                (_, 1) => k.replace('_', " "),
                _ => format!("{}s", k.replace('_', " ")),
            };
            format!("{v} {name}")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Plain words for what each page still needs after parsing.
pub fn routing_words(routing: &BTreeMap<String, u32>) -> String {
    let get = |key: &str| routing.get(key).copied().unwrap_or(0);
    let mut parts = vec![format!("{} ready as parsed", get("deterministic"))];
    for (key, label) in [
        ("vision", "with figures worth describing"),
        ("review", "with text or structure to review"),
        ("ocr", "with text or image regions needing OCR"),
    ] {
        if get(key) > 0 {
            parts.push(format!("{} {label}", get(key)));
        }
    }
    parts.join(" · ")
}

#[derive(Serialize)]
struct Report<'a> {
    summary: serde_json::Value,
    source_blake3: String,
    markdown_blake3: String,
    document: layout::Document,
    #[serde(skip_serializing_if = "Option::is_none")]
    pages: Option<&'a [layout::PageInput]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fonts: Option<&'a [layout::Font]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outline: Option<&'a [layout::OutlineItem]>,
}

pub(crate) struct Coordinates;

impl serde_json::ser::Formatter for Coordinates {
    fn write_f32<W: ?Sized + Write>(&mut self, writer: &mut W, value: f32) -> io::Result<()> {
        self.write_f64(writer, f64::from(value))
    }
}

impl Report<'_> {
    fn bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.serialize(&mut serde_json::Serializer::with_formatter(
            &mut bytes,
            Coordinates,
        ))?;
        Ok(bytes)
    }
}

pub fn execute(
    request: &Request<'_>,
    progress: impl FnMut(&str),
    each: impl FnMut(&Result<Parsed, (PathBuf, String)>),
) -> Result<Outcome> {
    execute_selected(request, None, progress, each)
}

pub(crate) fn execute_selected(
    request: &Request<'_>,
    selected: Option<Vec<PathBuf>>,
    mut progress: impl FnMut(&str),
    mut each: impl FnMut(&Result<Parsed, (PathBuf, String)>),
) -> Result<Outcome> {
    if let Some(folder) = request.output
        && !folder.is_dir()
    {
        if request.create_output {
            std::fs::create_dir_all(folder)?;
        } else {
            bail!(
                "Output folder {} does not exist; choose to create it",
                folder.display()
            );
        }
    }
    let mut others = BTreeMap::new();
    let mut base = None;
    let sources = if let Some(files) = selected {
        anyhow::ensure!(
            !files.is_empty() && files.iter().all(|path| request.reads(path)),
            "Select files of a kind that can be parsed"
        );
        files
    } else if request.source.is_dir() {
        if request.output.is_none() {
            bail!("Parsing a folder needs an output folder");
        }
        base = Some(request.source);
        let found = plan::collect(request.source, request.recursive, request.output, |path| {
            request.reads(path)
        })?;
        others = found.others;
        if found.files.is_empty() {
            bail!(
                "No files that can be parsed were found in {}",
                request.source.display()
            );
        }
        found.files
    } else {
        request.check()?;
        vec![request.source.to_owned()]
    };
    let mut outcome = work(request, sources, base, false, &mut progress, &mut each)?.0;
    outcome.others = others;
    let mut fresh = outcome.enclosed(request, 0);
    for depth in 1.. {
        if fresh.is_empty() || outcome.skipped > 0 {
            break;
        }
        if depth > DEEPEST {
            for path in fresh {
                let reason = format!("saved, not read: more than {DEEPEST} files deep");
                let missed = Err((path, reason));
                each(&missed);
                outcome.failures.extend(missed.err());
            }
            break;
        }
        let inner = work(
            request,
            fresh,
            request.output,
            true,
            &mut progress,
            &mut each,
        )?
        .0;
        let known = outcome.files.len();
        outcome.files.extend(inner.files);
        fresh = outcome.enclosed(request, known);
        outcome.failures.extend(inner.failures);
        outcome.skipped += inner.skipped;
        outcome.seconds += inner.seconds;
    }
    Ok(outcome)
}

// Changes in output semantics can precede a package or schema version bump.
const PARSE_REVISION: u32 = 22;

// Stamp the files the parser can actually select. Include optional readers and
// missing assets. Do this once per resumable batch, never per document.
fn runtime_digest(path: &Path) -> Result<String> {
    anyhow::ensure!(
        path.is_file(),
        "Expected a runtime file at {}",
        path.display()
    );
    librarian_native::export::file_digest(path)
}

fn visual_runtimes(request: &Request<'_>) -> Result<BTreeMap<String, Option<String>>> {
    use librarian_native::assets;
    let mut values = BTreeMap::new();
    let library = request
        .pdfium
        .map(Path::to_owned)
        .or_else(|| parse::pdfium_engine(request.root).ok());
    values.insert(
        "pdfium".into(),
        library.as_deref().map(runtime_digest).transpose()?,
    );
    let root = request.root.join("engines");
    if request.automatic {
        let scans = ["onnxruntime", "det", "rec"].iter();
        for folder in scans.chain(assets::LANGUAGES).chain(assets::STRUCTURE) {
            values.insert((*folder).into(), assets::pinned(&root, folder).ok());
        }
    }
    let mut add = |folder: &str, name: &str| -> Result<()> {
        let path = assets::locate(&root, folder, name).ok();
        let digest = path.as_deref().map(runtime_digest).transpose()?;
        values.insert(format!("{folder}/{name}"), digest);
        Ok(())
    };
    let read = request.ocr.is_some() && !request.automatic;
    if request.structure.is_some() || read {
        add("onnxruntime", assets::runtime_name())?;
    }
    if read {
        for folder in ["det", "rec"].iter().chain(assets::LANGUAGES) {
            add(folder, "inference.onnx")?;
            add(folder, "inference.yml")?;
        }
    }
    if request.structure.is_some() {
        for folder in assets::STRUCTURE {
            if *folder != "onnxruntime" {
                add(folder, "model.onnx")?;
            }
        }
    }
    Ok(values)
}

fn work(
    request: &Request<'_>,
    sources: Vec<PathBuf>,
    base: Option<&Path>,
    enclosed: bool,
    progress: &mut impl FnMut(&str),
    each: &mut impl FnMut(&Result<Parsed, (PathBuf, String)>),
) -> Result<(Outcome, Option<String>)> {
    if request.worker_memory.is_some()
        && !cfg!(any(windows, target_os = "linux", target_os = "macos"))
    {
        bail!("This platform cannot sample reader memory");
    }
    let started = Instant::now();
    let mut settings = vec![
        serde_json::json!({
            "parser": PARSE_REVISION,
            "layout": layout::SCHEMA,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        }),
        serde_json::to_value(request.options)?,
        serde_json::to_value(request.words)?,
        serde_json::to_value(request.ocr)?,
        serde_json::to_value(request.structure)?,
    ];
    if request.selective {
        settings.push("selective".into());
    }
    if request.automatic {
        settings.push("automatic".into());
    }
    if request.multilingual {
        settings.push("multilingual".into());
    }
    if request.careful.lines {
        settings.push("careful".into());
    }
    if request.careful.tables {
        settings.push("careful tables".into());
    }
    if request.attachments {
        settings.push("attachments".into());
    }
    if request.redlines {
        settings.push("redlines".into());
    }
    let resumable = request.output.is_some() && sources.iter().any(|path| parse::drawn(path));
    if resumable {
        settings.push(serde_json::to_value(visual_runtimes(request)?)?);
    }
    let mut selected_server = None;
    if request.careful.lines || request.careful.tables {
        use librarian_native::assets;
        if resumable {
            selected_server = request
                .server
                .map(Path::to_path_buf)
                .or_else(librarian_native::studio::standalone_binary);
            if let Some(binary) = selected_server.as_deref() {
                settings.push(serde_json::json!({"server":runtime_digest(binary)?}));
            }
        }
        settings.push("vision source checks v8".into());
        for asset in assets::defaults()? {
            if assets::CAREFUL.contains(&asset.folder.as_str()) {
                settings.push(asset.sha256.into());
                settings.extend(
                    asset
                        .parts
                        .into_iter()
                        .map(|p| serde_json::Value::String(p.sha256)),
                );
            }
        }
    }
    let settings = serde_json::Value::Array(settings);
    let settings = blake3::hash(settings.to_string().as_bytes())
        .to_hex()
        .to_string();
    let ledger = ledger::Ledger::open(request.output, settings)?;
    let items = plan::named(sources, base, enclosed, &ledger);
    if let Some(folder) = request.output {
        for item in &items {
            plan::check_output(folder, &item.name)?;
        }
    }
    let outputs = request.output.map(Outputs::open).transpose()?;
    let scratch = match outputs {
        Some(_) => None,
        None => Some(tempfile::tempdir()?),
    };
    let staging = match (&outputs, &scratch) {
        (Some(outputs), _) => outputs.staging().to_owned(),
        (None, Some(folder)) => folder.path().to_owned(),
        (None, None) => bail!("No place to write results"),
    };
    let mut room = memory::available().map(|room| room / 10 * 9);
    let service = (request.careful.lines || request.careful.tables)
        && items.iter().any(|item| parse::drawn(&item.source));
    let service = service
        .then(|| {
            progress("Starting the careful reader");
            room = room.map(|bytes| bytes.saturating_sub(VISION_ROOM));
            let cores = std::thread::available_parallelism().map_or(2, usize::from);
            Service::start(
                &request.root.join("engines"),
                selected_server.as_deref().or(request.server),
                cores,
            )
        })
        .transpose()?;
    // If we cannot measure headroom, grant one worker its baseline
    // allowance. This cannot admit a second worker or extra page models.
    let room = room.unwrap_or_else(|| crew::need(request, &items));
    let workers = crew::workers(request, &items, room);
    if let Some(asked) = request.jobs
        && workers < asked.min(items.len())
    {
        progress(&format!(
            "Using {workers} of {asked} requested file slots within the memory and reader limits"
        ));
    }
    let mut outcome = crew::Crew::new(
        request,
        &items,
        ledger,
        outputs,
        staging.clone(),
        workers,
        room,
    )
    .consulting(
        service
            .as_ref()
            .map(|service| service.endpoint().to_owned()),
    )
    .run(progress, each)?;
    outcome.destination = request.output.map(Path::to_owned);
    outcome.seconds = started.elapsed().as_secs_f64();
    // Read only the successful attempt, never an interrupted predecessor.
    let text = if let (Some(folder), Some(file)) = (scratch, outcome.files.first()) {
        let path = folder.path().join(format!("0.{}.md", file.attempts));
        let text = std::fs::read_to_string(path).context("Cannot retrieve parsed Markdown")?;
        anyhow::ensure!(
            file.markdown_blake3.as_deref()
                == Some(blake3::hash(text.as_bytes()).to_hex().as_str()),
            "Staged Markdown changed before delivery"
        );
        Some(text)
    } else {
        None
    };
    Ok((outcome, text))
}

pub fn interruptible() -> &'static AtomicBool {
    static STOP: AtomicBool = AtomicBool::new(false);
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
        runtime.spawn(async {
            while tokio::signal::ctrl_c().await.is_ok() {
                if STOP.swap(true, Ordering::Relaxed) {
                    std::process::exit(130);
                }
                eprintln!("Stopping after the files in hand. Press Ctrl+C again to stop at once.");
            }
        });
    }
    &STOP
}

pub fn run(request: Request<'_>) -> Result<u8> {
    let mut request = request;
    if request.stop.is_none() {
        request.stop = Some(interruptible());
    }
    if !request.source.is_dir() && request.output.is_none() {
        request.check()?;
        let mut say = |line: &str| {
            if !line.starts_with("Parsing ") {
                eprintln!("{line}");
            }
        };
        let (outcome, markdown) = work(
            &request,
            vec![request.source.to_owned()],
            None,
            false,
            &mut say,
            &mut |_| {},
        )?;
        if let Some((_, error)) = outcome.failures.first() {
            bail!("{error}");
        }
        let parsed = outcome
            .files
            .first()
            .context("Stopped before the file was parsed")?;
        let incomplete = request.stopping() || !outcome.whole(request.automatic);
        if let Err(error) = io::stdout()
            .lock()
            .write_all(markdown.unwrap_or_default().as_bytes())
            && !(incomplete && error.kind() == io::ErrorKind::BrokenPipe)
        {
            return Err(error.into());
        }
        if let Some(warning) = parsed.warning() {
            eprintln!("{warning}");
        }
        eprintln!("{}", parsed.summary());
        return Ok(u8::from(incomplete));
    }
    let json = request.json;
    let folder_input = request.source.is_dir();
    let live = (!json && folder_input && io::stderr().is_terminal()).then(|| {
        let bar = indicatif::ProgressBar::new_spinner();
        bar.enable_steady_tick(std::time::Duration::from_millis(120));
        bar
    });
    let aside = |text: String| match &live {
        Some(bar) => bar.println(text),
        None => eprintln!("{text}"),
    };
    let outcome = execute(
        &request,
        |line| match &live {
            Some(bar) if line.starts_with("Parsing ") => bar.set_message(line.to_owned()),
            _ if line.starts_with("Parsing ") => {}
            _ => aside(line.to_owned()),
        },
        |result| match result {
            Err((source, error)) if json => {
                println!(
                    "{}",
                    serde_json::json!({"source": source.display().to_string(), "status": "failed", "error": error})
                );
            }
            Err((source, error)) => aside(format!("Failed {}: {error}", source.display())),
            Ok(parsed) => {
                if json {
                    println!("{}", parsed.line());
                }
                if let Some(warning) = parsed.warning() {
                    aside(warning);
                }
            }
        },
    )?;
    if let Some(bar) = &live {
        bar.finish_and_clear();
    }
    if outcome.files.is_empty()
        && !folder_input
        && let Some((_, error)) = outcome.failures.first()
    {
        bail!("{error}");
    }
    if !json {
        if folder_input || outcome.files.len() + outcome.failures.len() > 1 {
            tell(&outcome);
        } else if let Some(file) = outcome.files.first() {
            println!(
                "Parsed {} pages ({} words) in {:.0} ms on this computer",
                file.pages, file.words, file.total_ms
            );
            println!("Elements: {}", counts(&file.roles));
            println!("Pages: {}", routing_words(&file.routing));
            if file.ocr_pages > 0 {
                println!("Pages read by local OCR: {}", file.ocr_pages);
            }
            let list = |pages: &[u32]| {
                let pages = pages.iter().map(u32::to_string);
                pages.collect::<Vec<_>>().join(", ")
            };
            if !file.simplified_pages.is_empty() {
                println!(
                    "Pages laid out from their words alone, to be checked: {}",
                    list(&file.simplified_pages)
                );
            }
            if file.proved_amounts > 0 {
                println!(
                    "Amounts in tables proved by their sums: {} of {}",
                    file.proved_amounts, file.amounts
                );
            }
            if !file.broken_sum_pages.is_empty() {
                println!(
                    "Pages with a sum that does not come out, to be checked: {}",
                    list(&file.broken_sum_pages)
                );
            }
            for path in [&file.markdown, &file.json].into_iter().flatten() {
                println!("Wrote {}", path.display());
            }
            if !file.images.is_empty() {
                println!("Pictures saved: {}", file.images.len());
            }
            if !file.attachments.is_empty() {
                println!("Attachments saved: {}", file.attachments.len());
            }
        }
    }
    Ok(u8::from(
        request.stopping() || !outcome.whole(request.automatic),
    ))
}

fn tell(outcome: &Outcome) {
    println!(
        "Parsed {} of {} files ({} pages) in {:.1} s on this computer",
        outcome.files.len(),
        outcome.files.len() + outcome.failures.len() + outcome.skipped,
        outcome.pages(),
        outcome.seconds
    );
    let kept = outcome.files.iter().filter(|file| file.kept).count();
    if kept > 0 {
        println!("{kept} file(s) had been parsed before and were left as they are");
    }
    println!("Pages: {}", routing_words(&outcome.routing()));
    if let Some(folder) = &outcome.destination {
        println!("Wrote results to {}", folder.display());
    }
    let images: usize = outcome.files.iter().map(|file| file.images.len()).sum();
    if images > 0 {
        println!("Pictures saved: {images}");
    }
    let attachments = outcome.files.iter().map(|file| file.attachments.len());
    let attachments: usize = attachments.sum();
    if attachments > 0 {
        println!("Attachments saved: {attachments}");
    }
    let degraded = outcome.degraded();
    if degraded > 0 {
        println!(
            "{degraded} file(s) are degraded, with text that was not read; see the lines with \"Degraded\" above"
        );
    }
    let noted = outcome.files.iter().filter(|f| f.note.is_some()).count() - degraded;
    if noted > 0 {
        println!("{noted} file(s) were parsed with a limitation; see the notes above");
    }
    if !outcome.failures.is_empty() {
        println!(
            "{} file(s) could not be parsed; see messages above",
            outcome.failures.len()
        );
    }
    if outcome.skipped > 0 {
        println!(
            "Stopped before {} file(s) were parsed. Run the same command to continue.",
            outcome.skipped
        );
    }
    if !outcome.others.is_empty() {
        let kinds: Vec<String> = outcome
            .others
            .iter()
            .map(|(kind, count)| format!("{count} {kind}"))
            .collect();
        println!(
            "Not read, because this program does not parse these kinds: {}",
            kinds.join(", ")
        );
    }
}

#[cfg(test)]
mod careful_checkpoint_tests {
    use super::*;

    #[test]
    fn changed_runtime_bytes_invalidate_the_checkpoint_input() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let runtime = directory.path().join("reader");
        std::fs::write(&runtime, b"build-A")?;
        let first = runtime_digest(&runtime)?;
        assert_eq!(first, runtime_digest(&runtime)?);
        std::fs::write(&runtime, b"build-B")?;
        assert_ne!(first, runtime_digest(&runtime)?);
        assert!(runtime_digest(directory.path()).is_err());
        Ok(())
    }
}
