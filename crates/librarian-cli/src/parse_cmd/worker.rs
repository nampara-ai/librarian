use super::{Careful, Degradation, Parsed, Report, memory, plan, ranges};
use anyhow::{Context, Result};
use librarian_core::layout::{self, RenderOptions};
use librarian_native::{export, inference, ocr::Vision, parse, parse_outputs, used};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    ffi::OsString,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, mpsc},
    time::Instant,
};

pub const ARG: &str = "--parse-worker-v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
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
    pub root: Spot,
    pub pdfium: Option<Spot>,
    pub options: RenderOptions,
    pub words: bool,
    pub ocr: Option<String>,
    pub selective: bool,
    /// Read scans when an engine is installed, and say nothing of it when no page needed one.
    pub automatic: bool,
    #[serde(default)]
    pub multilingual: bool,
    pub vision: Option<String>,
    pub structure: Option<parse::Scope>,
    pub careful: Careful,
    pub redlines: bool,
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
    pub source: String,
    pub reader: Option<String>,
    pub files: Vec<(Spot, String)>,
}

/// Files that a document brings with it. The staging folder has no inner
/// folders, so each file is staged under `stem` and its number.
#[derive(Debug, Serialize, Deserialize)]
pub struct Side {
    pub stem: Spot,
    pub link: String,
}

pub fn staged(stem: &Path, at: usize) -> PathBuf {
    let mut name = stem.as_os_str().to_owned();
    name.push(format!(".{at}"));
    name.into()
}

impl Known {
    fn intact(&self) -> bool {
        self.files.iter().all(|(path, digest)| {
            export::file_digest(&PathBuf::from(path.clone())).is_ok_and(|found| found == *digest)
        })
    }
}

// Only coordinator measurements may enter the saved report. Reader error
// strings can contain paths and are confined to the command diagnostics.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(super) enum RetryLimit {
    MemoryMib(u64),
    NoProgressSeconds(u64),
}

impl std::fmt::Display for RetryLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MemoryMib(mib) => write!(
                f,
                "it exceeded the sampled worker memory threshold of {mib} MiB"
            ),
            Self::NoProgressSeconds(seconds) => {
                write!(f, "it made no progress for {seconds} seconds")
            }
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Job {
    pub source: Spot,
    pub markdown: Spot,
    pub layout: Option<Spot>,
    pub images: Option<Side>,
    pub attachments: Option<Side>,
    pub known: Option<Known>,
    pub reduced: bool,
    /// Take as little memory as possible: an earlier attempt was stopped.
    pub lean: bool,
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
    Failed(String),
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
        // The page is laid out in a simpler way, and the report names it.
        if librarian_core::layout::guarded() {
            return;
        }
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
    reader: Option<Option<parse::Standby>>,
    modelled: Option<parse::Modelled>,
}

fn serve(lines: &mpsc::Receiver<Vec<u8>>) -> Result<()> {
    // Select the same managed or bundled engines fingerprinted by the parent.
    #[cfg(target_os = "macos")]
    librarian_native::config::read_distribution()?;
    let settings: Settings = serde_json::from_slice(&lines.recv()?)?;
    settings.spread.apply();
    inference::measure_room(memory::available);
    reply(&Reply::Ready);
    let mut bench = Bench {
        root: settings.root.clone().into(),
        settings,
        reader: None,
        modelled: None,
    };
    while let Ok(line) = lines.recv() {
        if let Order::Job(job) = serde_json::from_slice(&line)? {
            bench.take(*job)?;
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
            let mut reader = parse::Standby::find(&self.root, language);
            if self.settings.multilingual {
                reader
                    .as_mut()
                    .context("Multilingual OCR requires Paddle and Tesseract")?
                    .enable_multilingual()?;
            }
            if let (Some(reader), Some(endpoint)) = (&mut reader, &self.settings.vision)
                && self.settings.careful.lines
            {
                reader.consult(Vision::at(endpoint, Arc::new(|| reply(&Reply::Busy)))?)?;
            }
            self.reader = Some(reader);
        }
        if self.modelled.is_none() {
            let engines = self.root.join("engines");
            if let Some(scope) = self.settings.structure {
                let mut modelled = parse::Modelled::find(engines, scope)?;
                if let Some(endpoint) = &self.settings.vision
                    && self.settings.careful.tables
                {
                    modelled.consult(Vision::at(endpoint, Arc::new(|| reply(&Reply::Busy)))?);
                }
                self.modelled = Some(modelled);
            } else if self.settings.automatic && matches!(self.reader, Some(Some(_))) {
                self.modelled = parse::Modelled::find(engines, parse::Scope::Scanned).ok();
            }
        }
        Ok(())
    }

    fn reader_for(&self, source: &Path) -> Option<&'static str> {
        if !parse::drawn(source) {
            return None;
        }
        Some(self.reader.as_ref()?.as_ref()?.name())
    }

    fn take(&mut self, job: Job) -> Result<()> {
        let source = PathBuf::from(job.source.clone());
        if parse::drawn(&source) {
            self.prepare(job.reduced)?;
        }
        let done = parse::settled(&source, |digest| {
            let earlier = job.known.as_ref().filter(|k| k.source == digest);
            if let Some(known) = earlier {
                let reader = self.reader_for(&source);
                // System dictionaries and binaries can change independently.
                let reusable =
                    known.reader.as_deref() == reader && matches!(reader, None | Some("paddle"));
                if (reusable || job.reduced) && known.intact() {
                    if job.reduced {
                        anyhow::bail!(
                            "The reader was stopped with OCR or models. The earlier complete output was preserved. Retry with more room."
                        );
                    }
                    return Ok(None);
                }
            }
            let result = self.one(&source, digest, &job)?;
            // The engine can disappear between runs. A partial result may not
            // displace a matching complete pair, even with --replace.
            if result.degradation.is_some() && earlier.is_some_and(Known::intact) {
                anyhow::bail!(
                    "{} The earlier complete output was preserved.",
                    result.note.as_deref().unwrap_or("Incomplete reading.")
                );
            }
            Ok(Some(result))
        });
        reply(&match done {
            Ok(Some(record)) => Reply::Done(Box::new(record)),
            Ok(None) => Reply::Kept,
            Err(error) => Reply::Failed(format!("{error:#}")),
        });
        Ok(())
    }

    fn one(&mut self, source: &Path, digest: &str, job: &Job) -> Result<Parsed> {
        let started = Instant::now();
        used::begin();
        inference::slim(job.lean);
        let mut drawing = |begun| reply(if begun { &Reply::Drawing } else { &Reply::Busy });
        let drawing = job.look.then_some(&mut drawing as &mut dyn FnMut(bool));
        let engines = if job.reduced {
            parse::Engines::default()
        } else {
            parse::Engines {
                reader: self.reader.as_mut().and_then(Option::as_mut),
                modelled: self.modelled.as_mut(),
                drawing,
                keep: None,
                attach: None,
                redlines: self.settings.redlines,
            }
        };
        let explicit = self.settings.pdfium.clone().map(PathBuf::from);
        let mut told = Instant::now();
        let mut saved = Vec::new();
        let mut place = job
            .images
            .as_ref()
            .filter(|_| !job.reduced)
            .map(|images| (PathBuf::from(images.stem.clone()), &images.link));
        let mut keep = |page: u32, ending: &str, data: &[u8]| {
            let (stem, link) = place.as_mut().context("No place to write pictures")?;
            let name = format!("page-{page}-{}.{ending}", saved.len() + 1);
            write(&staged(stem, saved.len()), data)?;
            let place = format!("{link}/{name}");
            saved.push((name, blake3::hash(data).to_hex().to_string()));
            Ok(place)
        };
        let mut attached = Vec::new();
        let mut taken = HashSet::new();
        let beside = job.attachments.as_ref();
        let beside = beside.map(|side| (PathBuf::from(side.stem.clone()), &side.link));
        let mut attach = |name: &str, data: &[u8]| {
            let (stem, link) = beside.as_ref().context("No place to write attachments")?;
            let name = plan::filed(name, data, &taken);
            taken.insert(name.to_lowercase());
            write(&staged(stem, attached.len()), data)?;
            let place = librarian_core::layout::address(&format!("{link}/{name}"));
            attached.push((name, blake3::hash(data).to_hex().to_string()));
            Ok(place)
        };
        let engines = parse::Engines {
            keep: (job.images.is_some() && !job.reduced).then_some(&mut keep),
            attach: beside.is_some().then_some(&mut attach),
            ..engines
        };
        let requested = self.settings.ocr.as_ref().map(|_| {
            if self.settings.selective {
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
        let engines = used::engines(&self.root.join("engines"), explicit.as_deref());
        let engine = matches!(self.reader, Some(Some(_)));
        let unread_pages = parsed.unread_pages;
        // A page that cannot be opened is not read with an engine either.
        let closed = |number: &u32| {
            let mut pages = parsed.input.pages.iter();
            pages.any(|page| page.number == *number && page.unopened)
        };
        let degradation = if job.reduced {
            Some(Degradation::ReducedRetry)
        } else if !engine && !unread_pages.iter().all(closed) {
            Some(Degradation::OcrUnavailable)
        } else if !unread_pages.is_empty() {
            Some(Degradation::OcrIncomplete)
        } else if !job.look && requested.is_some() && parse::drawn(source) {
            Some(Degradation::ReducedInspection)
        } else {
            None
        };
        let bare = engine && !job.reduced && self.settings.automatic && self.modelled.is_none();
        let bare = (bare && !parsed.ocr_pages.is_empty()).then(|| {
            format!(
                "page(s) {} were read by local OCR and laid out without the page structure models, because these are not installed. Run `librarian engines install --structure`",
                ranges(&parsed.ocr_pages)
            )
        });
        let markdown = layout::markdown(&parsed.document, self.settings.options);
        let stats = &parsed.document.stats;
        let mut record = Parsed {
            source: source.to_owned(),
            format: parsed.document.format.clone(),
            pages: stats.pages,
            ocr_pages: parsed.ocr_pages.len() as u32,
            structure_pages: parsed.structure_pages.len() as u32,
            engines,
            simplified_pages: parsed.document.stats.simplified_pages.clone(),
            amounts: parsed.document.sums.iter().map(|sums| sums.amounts).sum(),
            proved_amounts: parsed
                .document
                .sums
                .iter()
                .map(|sums| sums.proved.len() as u32)
                .sum(),
            broken_sum_pages: parsed.document.broken_sum_pages(),
            words: stats.words,
            elements: stats.elements,
            roles: stats.roles.clone(),
            routing: stats.tiers.clone(),
            hyphens_joined: stats.hyphens_removed,
            hyphens_kept: stats.hyphens_kept,
            open_ms: parsed.timing.open_ms,
            extract_ms: parsed.timing.extract_ms,
            layout_ms: parsed.timing.layout_ms,
            reader: if job.reduced {
                None
            } else {
                self.reader_for(source).map(str::to_owned)
            },
            source_blake3: Some(digest.to_owned()),
            markdown_blake3: Some(blake3::hash(markdown.as_bytes()).to_hex().to_string()),
            degradation,
            unread_pages,
            images: saved,
            attachments: attached,
            ..Parsed::default()
        };
        let limit = job.retry_limit.map(|limit| limit.to_string());
        record.note = record.limitation(limit.as_deref()).or(bare);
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
        Ok(record)
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = parse_outputs::create(path)?;
    file.write_all(bytes)?;
    parse_outputs::sync(&file)?;
    Ok(())
}
