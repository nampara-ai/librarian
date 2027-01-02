mod crew;
pub(crate) mod history;
mod ledger;
mod memory;
mod plan;
mod runtime;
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

pub(super) fn configured_language(path: &Path) -> Result<String> {
    let config = librarian_native::config::Config::load(path)
        .with_context(|| format!("Cannot read OCR settings from {}", path.display()))?;
    Ok(config.processing.ocr_language)
}

pub(super) fn installed_packs(names: &str) -> Result<String> {
    use librarian_native::ocr;
    let installed = ocr::tesseract_languages()?;
    ocr::tesseract_language(names, &installed)
}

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
    pub tesseract: bool,
    pub selective: bool,
    pub multilingual: bool,
    pub scan_layers: bool,
    pub server: Option<&'a Path>,
    pub careful: Careful,
    pub structure: Option<parse::Scope>,
    pub json: bool,
    pub jobs: Option<usize>,
    pub worker_memory: Option<u64>,
    pub patience: u64,
    pub replace: bool,
    pub stop: Option<&'a AtomicBool>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Careful {
    pub lines: bool,
    pub tables: bool,
}

pub const PATIENCE: u64 = 300;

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
    /// Installed packs requested on a Tesseract-only run. See engines for actual use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocr_language: Option<String>,
    /// Number of distinct pages passed to each engine on this attempt.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub engines: BTreeMap<String, u32>,
    /// Runtime inputs already stamped by the coordinator for resumable work.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub engine_files_blake3: BTreeMap<String, String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub degradation: Option<Degradation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread_pages: Vec<u32>,
    /// Source pages missing before any optional reader, numbered from one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable_source_pages: Vec<u32>,
    /// Source review separate from operational OCR failures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blank_text_previews: Vec<u32>,
    /// One-based image pages read from the composite instead of an invisible transcript.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scanned_layers: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered_text_pages: Vec<u32>,
    /// One-based page numbers and zero-based word positions, without source text.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numeric_word_checks: BTreeMap<u32, Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_checks: Option<Vec<layout::PrintCheck>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Degradation {
    SourceIncomplete,
    OcrUnavailable,
    OcrIncomplete,
    ReducedInspection,
    ReducedRetry,
}

impl Parsed {
    fn status(&self) -> &'static str {
        if self.degradation.is_some() {
            "degraded"
        } else {
            "parsed"
        }
    }

    // Keep the human notice short even on long runs of alternating pages.
    // The machine-readable page list is always complete.
    fn limitation(&self, limit: Option<worker::RetryLimit>) -> Option<String> {
        let reason = self.degradation?;
        let stopped = match limit {
            Some(worker::RetryLimit::MemoryMib(mib)) => {
                format!("The reader exceeded the sampled memory threshold of {mib} MiB")
            }
            Some(worker::RetryLimit::NoProgressSeconds(seconds)) => {
                format!("The reader made no progress for {seconds} seconds")
            }
            None => "The reader was stopped".to_owned(),
        };
        let mut message = match reason {
            Degradation::SourceIncomplete => "The source could only be read in part.".to_owned(),
            Degradation::OcrUnavailable => "The requested OCR reader was unavailable.".to_owned(),
            Degradation::OcrIncomplete => {
                "Some requested pages could not be opened or drawn for OCR.".to_owned()
            }
            Degradation::ReducedInspection => format!(
                "{stopped} while drawing. The retry skipped visual checks for additional text and ink."
            ),
            Degradation::ReducedRetry => {
                format!("{stopped}. The file was read again without OCR or structure models.")
            }
        };
        for (pages, label) in [
            (
                self.unavailable_source_pages.as_slice(),
                "Source content missing on",
            ),
            (self.unread_pages.as_slice(), "OCR skipped on"),
        ] {
            if pages.is_empty() {
                continue;
            }
            let mut ranges = Vec::new();
            let mut rest = pages;
            while let Some((&first, tail)) = rest.split_first() {
                if ranges.len() == 8 {
                    ranges.push(format!("and {} more", rest.len()));
                    break;
                }
                rest = tail;
                let mut last = first;
                while let Some((&next, tail)) = rest.split_first() {
                    if last.checked_add(1) != Some(next) {
                        break;
                    }
                    last = next;
                    rest = tail;
                }
                ranges.push(if first == last {
                    first.to_string()
                } else {
                    format!("{first}–{last}")
                });
            }
            let unit = if pages.len() == 1 { "page" } else { "pages" };
            message.push_str(&format!(" {label} {unit} {}.", ranges.join(", ")));
        }
        Some(message)
    }

    pub(super) fn appearance_note(&self) -> Option<String> {
        let location = |pages: &[u32]| match pages {
            [] => None,
            [page] => Some(format!("page {page}")),
            [page, ..] => Some(format!("{} pages, starting at page {page}", pages.len())),
        };
        let mut notes = Vec::new();
        if let Some(place) = location(&self.covered_text_pages) {
            notes.push(format!("Filled areas cover source text on {place}. Check the visible page and keep the PDF and word data private."));
        }
        if let Some(place) = location(&self.scanned_layers) {
            notes.push(format!(
                "Read a fresh rendering on {place}. Verify the OCR against the visible print."
            ));
        }
        if let Some(place) = location(&self.blank_text_previews) {
            notes.push(format!("The preview was blank despite text on {place}. Check the original in a second viewer."));
        }
        let numeric: Vec<_> = self.numeric_word_checks.keys().copied().collect();
        if let Some(place) = location(&numeric) {
            notes.push(format!(
                "Check possible digit misreads against the original on {place}."
            ));
        }
        if let Some(rows) = &self.print_checks {
            let mut math = Vec::new();
            let mut mixed = Vec::new();
            let mut measured = 0u64;
            let mut unmeasured = 0u64;
            for r in rows {
                if r.math_signs > 0 {
                    math.push(r.page);
                }
                if r.contrasting_ink > 0 {
                    mixed.push(r.page);
                }
                measured = measured.saturating_add(r.ink_measured as u64);
                unmeasured = unmeasured.saturating_add(r.ink_unmeasured as u64);
            }
            if let Some(place) = location(&math) {
                notes.push(format!(
                    "Check the recovered mathematical symbols against the print on {place}."
                ));
            }
            if let Some(place) = location(&mixed) {
                notes.push(format!("Contrasting ink near text on {place}. Inspect the original before accepting a reading."));
            }
            if unmeasured > 0 {
                notes.push(format!(
                    "Ink check covered {measured} of {} OCR and hidden text positions.",
                    measured.saturating_add(unmeasured)
                ));
            }
        }
        (!notes.is_empty()).then(|| notes.join(" "))
    }

    fn line(&self) -> serde_json::Value {
        let mut line = self.summary();
        if let Some(line) = line.as_object_mut() {
            line.insert("format".into(), self.format.clone().into());
            line.insert("attempts".into(), self.attempts.into());
            line.insert("reader".into(), self.reader.clone().into());
            if let Some(packs) = &self.ocr_language {
                line.insert("ocr_language".into(), packs.clone().into());
            }
            line.insert("already_parsed".into(), self.kept.into());
            if self.kept
                && let Some(timing) = line.get_mut("timing_ms")
            {
                timing["reuse"] = self.total_ms.into();
            }
            // Emit only after publication. The summary inside the layout
            // cannot contain a digest of the file being serialized.
            for (key, digest) in [
                ("source_blake3", &self.source_blake3),
                ("markdown_blake3", &self.markdown_blake3),
                ("layout_blake3", &self.layout_blake3),
            ] {
                if let Some(value) = digest {
                    line.insert(key.into(), value.clone().into());
                }
            }
            for (key, path) in [("markdown", &self.markdown), ("layout", &self.json)] {
                let path = path.as_ref().map(|path| path.display().to_string());
                line.insert(key.into(), path.into());
            }
        }
        line
    }

    pub fn summary(&self) -> serde_json::Value {
        let mut summary = serde_json::json!({
            "status": self.status(),
            "degradation": self.degradation,
            "unread_pages": self.unread_pages,
            "blank_text_previews": self.blank_text_previews,
            "covered_text_pages": self.covered_text_pages,
            "print_checks": self.print_checks,
            "note": self.note,
            "source": self.source.display().to_string(),
            "pages": self.pages,
            "ocr_pages": self.ocr_pages,
            "engines": self.engines,
            "engine_files_blake3": self.engine_files_blake3,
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
        });
        if !self.unavailable_source_pages.is_empty() {
            summary["unavailable_source_pages"] = serde_json::json!(self.unavailable_source_pages);
        }
        if !self.scanned_layers.is_empty() {
            summary["scanned_layers"] = serde_json::json!(self.scanned_layers);
        }
        if !self.numeric_word_checks.is_empty() {
            summary["numeric_word_checks"] = serde_json::json!(self.numeric_word_checks);
        }
        summary
    }
}

/// Evidence from a completed reread that could not replace an intact pair.
/// No target paths or hashes of unpublished outputs belong in this record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreservedRead {
    source: String,
    source_blake3: Option<String>,
    reader: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ocr_language: Option<String>,
    pages: u32,
    engines: BTreeMap<String, u32>,
    engine_files_blake3: BTreeMap<String, String>,
    degradation: Degradation,
    unread_pages: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unavailable_source_pages: Vec<u32>,
    blank_text_previews: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scanned_layers: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    covered_text_pages: Vec<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    numeric_word_checks: BTreeMap<u32, Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    print_checks: Option<Vec<layout::PrintCheck>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadError {
    message: String,
    attempt: Option<Box<PreservedRead>>,
}

impl From<String> for ReadError {
    fn from(message: String) -> Self {
        Self {
            message,
            attempt: None,
        }
    }
}

impl ReadError {
    fn preserved(record: Parsed, degradation: Degradation) -> Self {
        let mut message = record
            .note
            .as_deref()
            .unwrap_or("Incomplete reading.")
            .to_owned();
        if let Some(notice) = record.appearance_note() {
            message.push(' ');
            message.push_str(&notice);
        }
        message.push_str(" The earlier complete output was preserved.");
        Self {
            message,
            attempt: Some(Box::new(PreservedRead {
                source: record.source.display().to_string(),
                source_blake3: record.source_blake3,
                reader: record.reader,
                ocr_language: record.ocr_language,
                pages: record.pages,
                engines: record.engines,
                engine_files_blake3: record.engine_files_blake3,
                degradation,
                unread_pages: record.unread_pages,
                unavailable_source_pages: record.unavailable_source_pages,
                blank_text_previews: record.blank_text_previews,
                scanned_layers: record.scanned_layers,
                covered_text_pages: record.covered_text_pages,
                numeric_word_checks: record.numeric_word_checks,
                print_checks: record.print_checks,
            })),
        }
    }
}

type FileResult = Result<Parsed, (PathBuf, ReadError)>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Outcome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_notice: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preserved_attempts: Vec<PreservedRead>,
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
    pub fn degraded(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.degradation.is_some())
            .count()
    }

    fn incomplete(&self) -> bool {
        self.skipped > 0
            || !self.failures.is_empty()
            || self.files.iter().any(|f| f.degradation.is_some())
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
    each: impl FnMut(&FileResult),
) -> Result<Outcome> {
    execute_selected(request, None, progress, each)
}

pub(crate) enum Selection {
    Files(Vec<PathBuf>),
    Folder(plan::Found),
}

impl Selection {
    // Preflight must describe the exact set the user is about to parse.
    // Discover it once, before installing engines or creating a destination.
    pub(super) fn folder(
        source: &Path,
        recursive: bool,
        destination: &Path,
        stop: &AtomicBool,
    ) -> Result<Self> {
        librarian_native::studio::check_output_folder(destination)?;
        let existing = destination.try_exists()?.then_some(destination);
        anyhow::ensure!(
            existing.is_none_or(Path::is_dir),
            "Choose a folder for the output"
        );
        let found = plan::collect(source, recursive, existing, || stop.load(Ordering::Relaxed))?;
        anyhow::ensure!(
            !found.files.is_empty(),
            "No files that can be parsed were found in {}",
            source.display()
        );
        Ok(Self::Folder(found))
    }

    pub(super) fn needs_reader(&self) -> bool {
        let files = match self {
            Self::Files(files) => files,
            Self::Folder(folder) => &folder.files,
        };
        files.iter().any(|path| parse::drawn(path))
    }
}

pub(crate) fn execute_selected(
    request: &Request<'_>,
    selected: Option<Selection>,
    mut progress: impl FnMut(&str),
    mut each: impl FnMut(&FileResult),
) -> Result<Outcome> {
    if let Some(folder) = request.output {
        librarian_native::studio::check_output_folder(folder)?;
    }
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
    let sources = if let Some(Selection::Files(files)) = selected {
        anyhow::ensure!(
            !files.is_empty() && files.iter().all(|path| parse::readable(path)),
            "Select files of a kind that can be parsed"
        );
        files
    } else if request.source.is_dir() || selected.is_some() {
        if request.output.is_none() {
            bail!("Parsing a folder needs an output folder");
        }
        base = Some(request.source);
        let found = if let Some(Selection::Folder(found)) = selected {
            anyhow::ensure!(
                request.source.is_dir(),
                "The source folder changed before parsing"
            );
            found
        } else {
            plan::collect(request.source, request.recursive, request.output, || {
                request.stopping()
            })?
        };
        others = found.others;
        if found.files.is_empty() {
            bail!(
                "No files that can be parsed were found in {}",
                request.source.display()
            );
        }
        found.files
    } else {
        anyhow::ensure!(
            parse::readable(request.source),
            "{} is not of a kind that can be parsed",
            request.source.display()
        );
        vec![request.source.to_owned()]
    };
    let mut outcome = work(request, sources, base, &mut progress, &mut each)?.0;
    outcome.others = others;
    Ok(outcome)
}

// Changes in output semantics can precede a package or schema version bump.
const PARSE_REVISION: u32 = 122;

fn runtime_digest(path: &Path) -> Result<String> {
    anyhow::ensure!(
        path.is_file(),
        "Expected a runtime file at {}",
        path.display()
    );
    librarian_native::export::file_digest(path)
}

fn work(
    request: &Request<'_>,
    sources: Vec<PathBuf>,
    base: Option<&Path>,
    progress: &mut impl FnMut(&str),
    each: &mut impl FnMut(&FileResult),
) -> Result<(Outcome, Option<String>)> {
    if request.worker_memory.is_some()
        && !cfg!(any(windows, target_os = "linux", target_os = "macos"))
    {
        bail!("This platform cannot sample reader memory");
    }
    let started = Instant::now();
    // Native Office documents never enter a visual reader. Adding a scan to
    // the batch or repairing OCR must not invalidate their completed files.
    let mut office = vec![
        serde_json::json!({
            "parser": PARSE_REVISION,
            "layout": layout::SCHEMA,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
        }),
        serde_json::to_value(request.options)?,
        serde_json::to_value(request.words)?,
    ];
    let mut settings = office.clone();
    settings.push(serde_json::to_value(request.ocr)?);
    settings.push(serde_json::to_value(request.structure)?);
    if request.tesseract {
        settings.push("tesseract".into());
    }
    if request.scan_layers {
        settings.push("scan_layers".into());
    }
    if request.selective {
        settings.push("selective".into());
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
    let visual = sources.iter().any(|path| parse::drawn(path));
    let resumable = request.output.is_some() && visual;
    let optional = if visual && request.ocr.is_some() && !request.tesseract {
        librarian_native::assets::optional_readers(&request.root.join("engines"))
    } else {
        librarian_native::assets::OptionalReaders::default()
    };
    let mut inputs = runtime::Inputs::measure(request, resumable, &optional)?;
    let reader_notice = (!optional.invalid.is_empty()).then(|| format!(
        "Skipped invalid optional OCR files for {}. Repair or reimport these readers to use them.",
        optional.invalid.join(", ")
    ));
    if let Some(message) = &reader_notice {
        progress(message);
    }
    let mut selected_server = None;
    let careful = visual && (request.careful.lines || request.careful.tables);
    let mixed = careful && sources.iter().any(|path| !parse::drawn(path));
    let mut unavailable = None;
    if careful {
        use librarian_native::assets;
        if resumable {
            selected_server = request
                .server
                .map(Path::to_path_buf)
                .or_else(librarian_native::studio::standalone_binary);
            let measured = selected_server.as_deref()
                .context("Careful reading needs llama-server. Install it or name it with --llama-server.")
                .and_then(|program| inputs.attach_vision(request.root, program));
            match measured {
                Ok(()) => {}
                Err(error) if mixed => unavailable = Some(format!("{error:#}")),
                Err(error) => return Err(error),
            }
        }
        settings.push("vision source checks v7".into());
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
    if request.output.is_some() {
        let binary = inputs
            .digests
            .get("librarian")
            .context("Missing executable digest")?;
        office.push(serde_json::json!({"office":binary}));
        settings.push(serde_json::to_value((&inputs.digests, &inputs.invalid))?);
    }
    let digest = |values| {
        blake3::hash(serde_json::Value::Array(values).to_string().as_bytes())
            .to_hex()
            .to_string()
    };
    let recipes = ledger::Recipes {
        drawn: digest(settings),
        office: digest(office),
    };
    let (ledger, items) = ledger::Ledger::plan(request.output, recipes, sources, base)?;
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
    // A local vision startup failure affects drawn inputs only. Keep
    // runtime verification and publication errors fatal for the batch.
    let service = if careful && unavailable.is_none() {
        progress("Starting the careful reader");
        let cores = std::thread::available_parallelism().map_or(2, usize::from);
        match Service::start(
            &request.root.join("engines"),
            selected_server.as_deref().or(request.server),
            cores,
        ) {
            Ok(service) => {
                inputs.verify_vision(request.root)?;
                room = room.map(|bytes| bytes.saturating_sub(VISION_ROOM));
                Some(service)
            }
            Err(error) if mixed => {
                unavailable = Some(format!("{error:#}"));
                None
            }
            Err(error) => return Err(error),
        }
    } else {
        None
    };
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
    .using(inputs)
    .consulting(
        service
            .as_ref()
            .map(|service| service.endpoint().to_owned()),
    )
    .run(progress, each, unavailable)?;
    outcome.reader_notice = reader_notice;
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
        anyhow::ensure!(
            parse::readable(request.source),
            "{} is not of a kind that can be parsed",
            request.source.display()
        );
        let mut say = |line: &str| {
            if !line.starts_with("Parsing ") {
                eprintln!("{line}");
            }
        };
        let (outcome, markdown) = work(
            &request,
            vec![request.source.to_owned()],
            None,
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
        let incomplete = request.stopping() || outcome.incomplete();
        if let Err(error) = io::stdout()
            .lock()
            .write_all(markdown.unwrap_or_default().as_bytes())
            && !(incomplete && error.kind() == io::ErrorKind::BrokenPipe)
        {
            return Err(error.into());
        }
        if let Some(note) = &parsed.note {
            eprintln!("Note: {note}");
        }
        if let Some(notice) = parsed.appearance_note() {
            eprintln!("{notice}");
        }
        eprintln!("{}", serde_json::to_string(&parsed.summary())?);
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
            Ok(parsed) if json => println!("{}", parsed.line()),
            Err((source, error)) if json => {
                let mut line = serde_json::json!({"source": source.display().to_string(), "status":"failed", "error": error.message});
                if let Some(attempt) = &error.attempt {
                    line["attempt"] = serde_json::json!(attempt);
                }
                println!("{line}");
            }
            Err((source, error)) => {
                aside(format!("Failed {}: {}", source.display(), error.message))
            }
            Ok(parsed) => {
                if let Some(note) = &parsed.note {
                    aside(format!("Note on {}: {note}", parsed.source.display()));
                }
                if let Some(notice) = parsed.appearance_note() {
                    aside(format!("Review {}. {notice}", parsed.source.display()));
                }
            }
        },
    )?;
    if let Some(bar) = &live {
        bar.finish_and_clear();
    }
    if !folder_input && let Some((_, error)) = outcome.failures.first() {
        bail!("{error}");
    }
    if !json {
        if folder_input {
            tell(&outcome);
        } else if let Some(file) = outcome.files.first() {
            let action = if file.kept {
                "Verified and reused"
            } else {
                "Parsed"
            };
            println!(
                "{action} {} pages ({} words) in {:.0} ms on this computer",
                file.pages, file.words, file.total_ms
            );
            println!("Elements: {}", counts(&file.roles));
            println!("Pages: {}", routing_words(&file.routing));
            if file.ocr_pages > 0 {
                println!("Pages read by local OCR: {}", file.ocr_pages);
            }
            for path in [&file.markdown, &file.json].into_iter().flatten() {
                let verb = if file.kept { "Reused" } else { "Wrote" };
                println!("{verb} {}", path.display());
            }
        }
    }
    Ok(u8::from(request.stopping() || outcome.incomplete()))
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
        println!("Results in {}", folder.display());
    }
    let degraded = outcome.degraded();
    if degraded > 0 {
        println!("{degraded} file(s) need another pass. See the notes above.");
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
