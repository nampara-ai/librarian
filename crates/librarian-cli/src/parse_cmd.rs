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
    pub server: Option<&'a Path>,
    pub careful: Careful,
    pub structure: Option<parse::Scope>,
    pub attachments: bool,
    pub redlines: bool,
    pub json: bool,
    pub jobs: Option<usize>,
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

macro_rules! say {
    ($($text:tt)*) => {
        let _ = writeln!(io::stdout(), $($text)*);
    };
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Careful {
    pub lines: bool,
    pub tables: bool,
}

pub const PATIENCE: u64 = 300;
const DEEPEST: usize = 6;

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

impl Parsed {
    fn line(&self) -> serde_json::Value {
        let mut line = self.summary();
        if let Some(line) = line.as_object_mut() {
            line.insert("format".into(), self.format.clone().into());
            line.insert("attempts".into(), self.attempts.into());
            line.insert("already_parsed".into(), self.kept.into());
            line.insert("note".into(), self.note.clone().into());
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
            "source": self.source.display().to_string(),
            "pages": self.pages,
            "ocr_pages": self.ocr_pages,
            "structure_pages": self.structure_pages,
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

struct Coordinates;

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

fn same_result(existing: &Path, made: &Path) -> Result<bool> {
    let (existing, made) = (std::fs::read(existing)?, std::fs::read(made)?);
    if existing == made {
        return Ok(true);
    }
    let without_timing = |bytes: &[u8]| -> Option<serde_json::Value> {
        let mut body: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        body.get_mut("summary")?
            .as_object_mut()?
            .remove("timing_ms");
        Some(body)
    };
    let comparable = without_timing(&existing);
    Ok(comparable.is_some() && comparable == without_timing(&made))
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

fn work(
    request: &Request<'_>,
    sources: Vec<PathBuf>,
    base: Option<&Path>,
    enclosed: bool,
    progress: &mut impl FnMut(&str),
    each: &mut impl FnMut(&Result<Parsed, (PathBuf, String)>),
) -> Result<(Outcome, Option<String>)> {
    let started = Instant::now();
    let mut settings = vec![
        serde_json::to_value(request.options)?,
        serde_json::to_value(request.words)?,
        serde_json::to_value(request.ocr)?,
        serde_json::to_value(request.structure)?,
    ];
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
    let settings = serde_json::Value::Array(settings);
    let settings = blake3::hash(settings.to_string().as_bytes()).to_hex()[..16].to_owned();
    let ledger = ledger::Ledger::open(request.output, settings)?;
    let items = plan::named(sources, base, enclosed, &ledger);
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
    let mut room = memory::available().map_or(u64::MAX / 2, |room| room / 10 * 9);
    let service = (request.careful.lines || request.careful.tables)
        && items.iter().any(|item| parse::drawn(&item.source));
    let service = service
        .then(|| {
            progress("Starting the careful reader");
            room = room.saturating_sub(VISION_ROOM);
            let cores = std::thread::available_parallelism().map_or(2, usize::from);
            Service::start(&request.root.join("engines"), request.server, cores)
        })
        .transpose()?;
    let workers = crew::workers(request, &items, room);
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
    let text = scratch
        .map(|folder| std::fs::read_to_string(folder.path().join("0.md")))
        .transpose()
        .unwrap_or_default();
    Ok((outcome, text))
}

fn interruptible() -> &'static AtomicBool {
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
        io::stdout()
            .lock()
            .write_all(markdown.unwrap_or_default().as_bytes())?;
        if let Some(note) = &parsed.note {
            eprintln!("Note: {note}");
        }
        eprintln!("{}", serde_json::to_string(&parsed.summary())?);
        return Ok(0);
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
            Ok(parsed) if json => {
                say!("{}", parsed.line());
            }
            Err((source, error)) if json => {
                say!(
                    "{}",
                    serde_json::json!({"source": source.display().to_string(), "error": error})
                );
            }
            Err((source, error)) => aside(format!("Failed {}: {error}", source.display())),
            Ok(parsed) => {
                if let Some(note) = &parsed.note {
                    aside(format!("Note on {}: {note}", parsed.source.display()));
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
            say!(
                "Parsed {} pages ({} words) in {:.0} ms on this computer",
                file.pages,
                file.words,
                file.total_ms
            );
            say!("Elements: {}", counts(&file.roles));
            say!("Pages: {}", routing_words(&file.routing));
            if file.ocr_pages > 0 {
                say!("Pages read by local OCR: {}", file.ocr_pages);
            }
            for path in [&file.markdown, &file.json].into_iter().flatten() {
                say!("Wrote {}", path.display());
            }
            if !file.images.is_empty() {
                say!("Pictures saved: {}", file.images.len());
            }
            if !file.attachments.is_empty() {
                say!("Attachments saved: {}", file.attachments.len());
            }
        }
    }
    Ok(u8::from(
        !outcome.failures.is_empty() || outcome.skipped > 0,
    ))
}

fn tell(outcome: &Outcome) {
    say!(
        "Parsed {} of {} files ({} pages) in {:.1} s on this computer",
        outcome.files.len(),
        outcome.files.len() + outcome.failures.len() + outcome.skipped,
        outcome.pages(),
        outcome.seconds
    );
    let kept = outcome.files.iter().filter(|file| file.kept).count();
    if kept > 0 {
        say!("{kept} file(s) had been parsed before and were left as they are");
    }
    say!("Pages: {}", routing_words(&outcome.routing()));
    if let Some(folder) = &outcome.destination {
        say!("Wrote results to {}", folder.display());
    }
    let images: usize = outcome.files.iter().map(|file| file.images.len()).sum();
    if images > 0 {
        say!("Pictures saved: {images}");
    }
    let attachments = outcome.files.iter().map(|file| file.attachments.len());
    let attachments: usize = attachments.sum();
    if attachments > 0 {
        say!("Attachments saved: {attachments}");
    }
    let noted = outcome.files.iter().filter(|f| f.note.is_some()).count();
    if noted > 0 {
        say!("{noted} file(s) were parsed with a limitation; see the notes above");
    }
    if !outcome.failures.is_empty() {
        say!(
            "{} file(s) could not be parsed; see messages above",
            outcome.failures.len()
        );
    }
    if outcome.skipped > 0 {
        say!(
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
        say!(
            "Not read, because this program does not parse these kinds: {}",
            kinds.join(", ")
        );
    }
}
