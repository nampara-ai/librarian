use super::{Careful, Degradation, Parsed, ReadError, Report};
use anyhow::{Context, Result};
use librarian_core::layout::{self, RenderOptions};
use librarian_native::{export, inference, ocr::Vision, parse, parse_outputs};
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, mpsc},
    time::Instant,
};

pub const ARG: &str = "--parse-worker-v3";

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Spot {
    Text(String),
    Units(Vec<u16>),
}

impl From<&Path> for Spot {
    fn from(path: &Path) -> Self {
        if let Some(text) = path.to_str() {
            return Self::Text(text.to_owned());
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            Self::Units(
                path.as_os_str()
                    .as_bytes()
                    .iter()
                    .map(|b| u16::from(*b))
                    .collect(),
            )
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            Self::Units(path.as_os_str().encode_wide().collect())
        }
    }
}

impl From<Spot> for PathBuf {
    fn from(spot: Spot) -> Self {
        let whole: OsString = match spot {
            Spot::Text(text) => text.into(),
            Spot::Units(units) => {
                #[cfg(unix)]
                {
                    use std::os::unix::ffi::OsStringExt;
                    OsString::from_vec(units.into_iter().map(|unit| unit as u8).collect())
                }
                #[cfg(windows)]
                {
                    use std::os::windows::ffi::OsStringExt;
                    OsString::from_wide(&units)
                }
            }
        };
        whole.into()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub(super) inputs: super::runtime::Inputs,
    pub root: Spot,
    pub pdfium: Option<Spot>,
    pub options: RenderOptions,
    pub words: bool,
    pub ocr: Option<String>,
    #[serde(default)]
    pub tesseract: bool,
    pub selective: bool,
    #[serde(default)]
    pub multilingual: bool,
    #[serde(default)]
    pub scan_layers: bool,
    pub vision: Option<String>,
    pub structure: Option<parse::Scope>,
    pub careful: Careful,
    pub spread: Spread,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub threads: usize,
    pub hands: usize,
}

impl Spread {
    fn apply(self) {
        inference::limit_threads(self.threads);
        inference::limit_hands(self.hands);
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Known {
    // A verified previous pair can be protected even if reuse is forbidden.
    pub settings_match: bool,
    pub source: String,
    pub reader: Option<String>,
    pub files: Vec<(Spot, String)>,
}

impl Known {
    fn intact(&self) -> Result<bool> {
        // An unreadable prior result may still be the only complete copy.
        // Do not grant replacement just because verification failed.
        let mut intact = true;
        for (spot, digest) in &self.files {
            let path = PathBuf::from(spot.clone());
            let info = match std::fs::symlink_metadata(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    intact = false;
                    continue;
                }
                result => result.context("Cannot inspect the previous parse output")?,
            };
            anyhow::ensure!(
                info.is_file(),
                "Expected a regular file for the previous parse output"
            );
            let found =
                export::file_digest(&path).context("Cannot verify the previous parse output")?;
            intact &= &found == digest;
        }
        Ok(intact)
    }
}

// Only coordinator measurements may enter the saved report. Reader error
// strings can contain paths and are confined to the command diagnostics.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) enum RetryLimit {
    MemoryMib(u64),
    NoProgressSeconds(u64),
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Job {
    pub source: Spot,
    pub markdown: Spot,
    pub layout: Option<Spot>,
    pub known: Option<Known>,
    pub reduced: bool,
    #[serde(default)]
    pub(super) retry_limit: Option<RetryLimit>,
    pub look: bool,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    Job(Box<Job>),
    Spread(Spread),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Ready,
    Page(usize, usize),
    Busy,
    Drawing,
    Unable(String),
    Failed(ReadError),
    Broken(String),
    Kept,
    Done(Box<Parsed>),
}

// Only the private worker may take this path. Its coordinator owns publication
// and each complete reply has been flushed before control returns to the worker.
fn leave_worker(code: i32) -> ! {
    #[cfg(unix)]
    // SAFETY: _exit accepts any status. A control pipe can close on a different
    // thread during native inference. Running process-wide C++ finalizers here
    // can tear down resources still in use, causing an abort on parent loss.
    unsafe {
        libc::_exit(code)
    }
    #[cfg(not(unix))]
    std::process::exit(code)
}

fn reply(message: &Reply) {
    let mut line = serde_json::to_vec(message).unwrap_or_default();
    line.push(b'\n');
    let mut output = io::stdout().lock();
    if output
        .write_all(&line)
        .and_then(|()| output.flush())
        .is_err()
    {
        leave_worker(1);
    }
}

pub fn serve_if_requested() -> Option<ExitCode> {
    if std::env::args_os().nth(1)? != ARG {
        return None;
    }
    std::panic::set_hook(Box::new(|info| {
        reply(&Reply::Broken(info.to_string().replace('\n', " ")));
        leave_worker(101);
    }));
    let (send, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().split(b'\n') {
            let Ok(line) = line else { break };
            if let Ok(Order::Spread(spread)) = serde_json::from_slice(&line) {
                spread.apply();
            } else if send.send(line).is_err() {
                break;
            }
        }
        leave_worker(0);
    });
    match serve(&lines) {
        Ok(()) => Some(ExitCode::SUCCESS),
        Err(error) => {
            reply(&Reply::Unable(format!("{error:#}")));
            Some(ExitCode::FAILURE)
        }
    }
}

struct Bench {
    settings: Settings,
    root: PathBuf,
    reader: Option<Option<parse::Reader>>,
    modelled: Option<parse::Modelled>,
}

fn serve(lines: &mpsc::Receiver<Vec<u8>>) -> Result<()> {
    // Select the same managed or bundled engines fingerprinted by the parent.
    #[cfg(target_os = "macos")]
    librarian_native::config::read_distribution()?;
    let settings: Settings = serde_json::from_slice(&lines.recv()?)?;
    settings.spread.apply();
    let root = PathBuf::from(settings.root.clone());
    let explicit = settings.pdfium.clone().map(PathBuf::from);
    settings.inputs.verify(&root, explicit.as_deref())?;
    reply(&Reply::Ready);
    let mut bench = Bench {
        root,
        settings,
        reader: None,
        modelled: None,
    };
    while let Ok(line) = lines.recv() {
        if let Order::Job(job) = serde_json::from_slice(&line)? {
            // A reader can be loaded lazily, long after the initial handshake.
            // Drift is fatal to the run, unlike an unavailable reader at startup.
            if parse::drawn(&PathBuf::from(job.source.clone())) {
                bench
                    .settings
                    .inputs
                    .verify(&bench.root, explicit.as_deref())?;
            }
            bench.take(*job);
        }
    }
    Ok(())
}

impl Bench {
    fn prepare(&mut self, reduced: bool) -> Result<()> {
        let explicit = self.settings.pdfium.clone().map(PathBuf::from);
        parse::pdfium(&self.root, explicit.as_deref())?;
        if reduced {
            return Ok(());
        }
        if let Some(language) = &self.settings.ocr
            && self.reader.is_none()
        {
            let mut reader = if self.settings.tesseract {
                // Confirm again in the worker. Pack failure cannot choose another reader.
                Some(parse::Reader::Tesseract(super::installed_packs(language)?))
            } else {
                parse::Reader::for_batch(&self.root, language)?
            };
            if self.settings.multilingual {
                reader
                    .as_mut()
                    .context("Multilingual OCR requires Paddle and Tesseract")?
                    .enable_multilingual()?;
            }
            if self.settings.careful.lines {
                let reader = reader
                    .as_mut()
                    .context("Careful reading requires the bundled OCR engine")?;
                let endpoint = self
                    .settings
                    .vision
                    .as_ref()
                    .context("Careful reading needs the local vision service")?;
                reader.consult(Vision::at(endpoint, Arc::new(|| reply(&Reply::Busy)))?)?;
            }
            self.reader = Some(reader);
        }
        if let Some(scope) = self.settings.structure
            && self.modelled.is_none()
        {
            let mut modelled = parse::Modelled::for_batch(self.root.join("engines"), scope).context(
                "The page structure models could not be loaded. Run `librarian engines install --structure`",
            )?;
            if self.settings.careful.tables {
                let endpoint = self
                    .settings
                    .vision
                    .as_ref()
                    .context("Careful table reading needs the local vision service")?;
                modelled.consult(Vision::at(endpoint, Arc::new(|| reply(&Reply::Busy)))?);
            }
            self.modelled = Some(modelled);
        }
        Ok(())
    }

    fn reader_for(&self, source: &Path) -> Option<&'static str> {
        if !parse::drawn(source) {
            return None;
        }
        Some(match self.reader.as_ref()?.as_ref()? {
            parse::Reader::Paddle(_) if self.settings.multilingual => "paddle+tesseract",
            parse::Reader::Paddle(_) => "paddle",
            parse::Reader::Tesseract(_) => "tesseract",
        })
    }

    // The coordinator bound the recipe to every installed model and this
    // executable. The worker has just rechecked those bindings. Only a
    // complete, deterministic reader can be recognized before loading it.
    fn measured_reader(&self, previous: &Known) -> bool {
        use librarian_native::assets;
        let settings = &self.settings;
        let inputs = &settings.inputs;
        let has = |key: &str| inputs.digests.contains_key(key);
        if !inputs.invalid.is_empty()
            || settings.careful.lines
            || settings.careful.tables
            || settings.tesseract
            || settings.multilingual
            || !has("librarian")
            || !has("pdfium")
        {
            return false;
        }
        if (settings.ocr.is_some() || settings.structure.is_some())
            && !has(&format!("onnxruntime/{}", assets::runtime_name()))
        {
            return false;
        }
        if settings.structure.is_some()
            && assets::STRUCTURE
                .iter()
                .any(|folder| *folder != "onnxruntime" && !has(&format!("{folder}/model.onnx")))
        {
            return false;
        }
        match (settings.ocr.as_ref(), previous.reader.as_deref()) {
            (Some(_), Some("paddle")) => [
                "det/inference.onnx",
                "det/inference.yml",
                "rec/inference.onnx",
                "rec/inference.yml",
            ]
            .into_iter()
            .all(has),
            (None, None) => true,
            _ => false,
        }
    }
    fn take(&mut self, job: Job) {
        let source = PathBuf::from(job.source.clone());
        let done = parse::settled(&source, |digest| {
            let drawn = parse::drawn(&source);
            let matches = |k: &Known| k.source == digest && k.settings_match;
            let mut earlier = job.known.as_ref();
            if drawn
                && !job.reduced
                && let Some(known) = earlier
                && matches(known)
                && self.measured_reader(known)
            {
                if known.intact()? {
                    return Ok(Reply::Kept);
                }
                // A missing or changed member requires a real parse. Never
                // retry the cache decision against a moving destination.
                earlier = None;
            }
            if drawn && let Err(error) = self.prepare(job.reduced) {
                // Do not retain a partial reader set or fail unrelated files.
                self.reader = None;
                self.modelled = None;
                return Err(error);
            }
            if let Some(known) = earlier {
                let reader = self.reader_for(&source);
                // System dictionaries and binaries can change independently.
                let reusable = matches(known)
                    && known.reader.as_deref() == reader
                    && matches!(reader, None | Some("paddle"));
                if (reusable || job.reduced) && known.intact()? {
                    if job.reduced {
                        anyhow::bail!(
                            "The reader was stopped with OCR or models. The earlier complete output was preserved and may refer to a previous revision. Retry with more room."
                        );
                    }
                    return Ok(Reply::Kept);
                }
            }
            self.one(&source, digest, &job)
        });
        reply(&match done {
            Ok(response) => response,
            Err(error) => Reply::Failed(format!("{error:#}").into()),
        });
    }

    fn one(&mut self, source: &Path, digest: &str, job: &Job) -> Result<Reply> {
        let started = Instant::now();
        let mut drawing = |begun| reply(if begun { &Reply::Drawing } else { &Reply::Busy });
        let drawing = job.look.then_some(&mut drawing as &mut dyn FnMut(bool));
        let engines = if job.reduced {
            parse::Engines::default()
        } else {
            parse::Engines {
                reader: self.reader.as_mut().and_then(Option::as_mut),
                modelled: self.modelled.as_mut(),
                drawing,
            }
        };
        let explicit = self.settings.pdfium.clone().map(PathBuf::from);
        let mut told = Instant::now();
        let requested = self.settings.ocr.as_ref().map(|_| {
            if self.settings.scan_layers {
                parse::OcrSelection::ScanLayers
            } else if self.settings.selective {
                parse::OcrSelection::Selective
            } else {
                parse::OcrSelection::All
            }
        });
        let parsed = parse::parse_file_with_coverage(
            || parse::pdfium(&self.root, explicit.as_deref()),
            source,
            engines,
            requested,
            |at, of| {
                if told.elapsed().as_millis() >= 200 {
                    told = Instant::now();
                    reply(&Reply::Page(at, of));
                }
                Ok(())
            },
        )?;
        let unread_pages = parsed.unread_pages;
        // A lost input page must protect an earlier complete pair even when
        // the caller never requested OCR or is using selective recognition.
        let unavailable_source_pages: Vec<u32> = parsed
            .input
            .pages
            .iter()
            .filter(|page| page.unopened)
            .map(|page| page.number)
            .collect();
        let degradation = if job.reduced {
            Some(Degradation::ReducedRetry)
        } else if !unread_pages.is_empty() && !matches!(self.reader, Some(Some(_))) {
            Some(Degradation::OcrUnavailable)
        } else if !unread_pages.is_empty() {
            Some(Degradation::OcrIncomplete)
        } else if !job.look && parse::drawn(source) {
            // Drawing also checks for residual text and ink on native
            // pages when OCR is off. A retry that skipped those checks
            // must not supersede or become a complete resumable result.
            Some(Degradation::ReducedInspection)
        } else if !unavailable_source_pages.is_empty() {
            Some(Degradation::SourceIncomplete)
        } else {
            None
        };
        let stats = &parsed.document.stats;
        // A configured fallback can remain idle for the whole file.
        // Only attach a digest to an invoked engine. The runtime is
        // shared by the ONNX sessions but the table decoder runs in Rust.
        let onnx = parsed.engines.keys().any(|key| {
            matches!(
                key.as_str(),
                "det" | "rec" | "layout" | "table-encoder" | "table-boxes"
            ) || key.starts_with("rec-")
        });
        let files = self
            .settings
            .inputs
            .digests
            .iter()
            .filter(|(name, _)| {
                let folder = name.split('/').next().unwrap_or_default();
                parsed.engines.contains_key(folder) || (onnx && folder == "onnxruntime")
            })
            .map(|(name, pin)| (name.clone(), pin.clone()))
            .collect();
        let mut record = Parsed {
            engine_files_blake3: files,
            engines: parsed.engines,
            source: source.to_owned(),
            format: parsed.document.format.clone(),
            pages: stats.pages,
            ocr_pages: parsed.ocr_pages.len() as u32,
            structure_pages: parsed.structure_pages.len() as u32,
            words: stats.words,
            elements: stats.elements,
            roles: stats.roles.clone(),
            routing: stats.tiers.clone(),
            hyphens_joined: stats.hyphens_removed,
            hyphens_kept: stats.hyphens_kept,
            open_ms: parsed.timing.open_ms,
            extract_ms: parsed.timing.extract_ms,
            layout_ms: parsed.timing.layout_ms,
            ocr_language: if !job.reduced && self.settings.tesseract && parse::drawn(source) {
                self.settings.ocr.clone()
            } else {
                None
            },
            reader: if job.reduced {
                None
            } else {
                self.reader_for(source).map(str::to_owned)
            },
            source_blake3: Some(digest.to_owned()),
            degradation,
            unread_pages,
            unavailable_source_pages,
            scanned_layers: parsed.scanned_layers,
            blank_text_previews: parsed
                .input
                .pages
                .iter()
                .filter(|p| p.blank_text_preview)
                .map(|p| p.number)
                .collect(),
            numeric_word_checks: parsed
                .input
                .pages
                .iter()
                .filter_map(|page| {
                    let words: Vec<_> = page
                        .words
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| layout::decoding::numeric_lookalike_at(page, *i))
                        .map(|(i, _)| i as u32)
                        .collect();
                    (!words.is_empty()).then_some((page.number, words))
                })
                .collect(),
            print_checks: Some(parsed.input.print_checks()),
            covered_text_pages: parsed
                .input
                .pages
                .iter()
                .filter(|p| p.has_covered_text())
                .map(|p| p.number)
                .collect(),
            ..Parsed::default()
        };
        record.note = record.limitation(job.retry_limit);
        // Decide before generating or staging any replacement. On failure the
        // coordinator never claims these files, even with --replace.
        if let Some(reason) = degradation
            && let Some(previous) = &job.known
            && previous.intact()?
        {
            let mut error = ReadError::preserved(record, reason);
            if previous.source != digest {
                error.message.push_str(" The retained files belong to an earlier revision of the source. Choose a new output folder to save this reading.");
            }
            return Ok(Reply::Failed(error));
        }
        let markdown = layout::markdown_with_pages(
            &parsed.document,
            self.settings.options,
            &parsed.input.pages,
        );
        record.markdown_blake3 = Some(blake3::hash(markdown.as_bytes()).to_hex().to_string());
        record.total_ms = started.elapsed().as_secs_f64() * 1e3;
        if let Some(place) = &job.layout {
            let words = self.settings.words;
            let report = Report {
                summary: record.summary(),
                source_blake3: digest.to_owned(),
                markdown_blake3: record.markdown_blake3.clone().unwrap_or_default(),
                document: if words {
                    parsed.document
                } else {
                    parsed.document.without_word_refs()
                },
                pages: words.then_some(&parsed.input.pages),
                fonts: words.then_some(&parsed.input.fonts),
                outline: words.then_some(&parsed.input.outline),
            };
            let bytes = report.bytes()?;
            record.layout_blake3 = Some(blake3::hash(&bytes).to_hex().to_string());
            write(&PathBuf::from(place.clone()), &bytes)?;
        }
        write(&PathBuf::from(job.markdown.clone()), markdown.as_bytes())?;
        record.total_ms = started.elapsed().as_secs_f64() * 1e3;
        Ok(Reply::Done(Box::new(record)))
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = parse_outputs::create(path)?;
    file.write_all(bytes)?;
    parse_outputs::sync(&file)?;
    Ok(())
}
