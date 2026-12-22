//! `librarian parse`: deterministic PDF parsing for one file or a folder.
//! The same executor serves the command line and the terminal interface.
use anyhow::{Context, Result, bail};
use librarian_core::layout::{self, RenderOptions};
use librarian_native::{NativeError, parse, write_new_file};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Instant,
};

pub struct Request<'a> {
    pub root: &'a Path,
    pub source: &'a Path,
    pub output: Option<&'a Path>,
    pub create_output: bool,
    pub recursive: bool,
    pub options: RenderOptions,
    pub words: bool,
    pub pdfium: Option<&'a Path>,
    /// Read pages that have no text with local OCR. The value is the Tesseract
    /// language to use when the bundled engine is not installed.
    pub ocr: Option<&'a str>,
    pub json: bool,
    /// Set by the caller to stop before the next file.
    pub stop: Option<&'a std::sync::atomic::AtomicBool>,
}

/// What parsing one file produced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Parsed {
    pub source: PathBuf,
    pub markdown: Option<PathBuf>,
    pub json: Option<PathBuf>,
    pub pages: u32,
    /// Pages read by local OCR.
    #[serde(default)]
    pub ocr_pages: u32,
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
}

impl Parsed {
    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "source": self.source.display().to_string(),
            "pages": self.pages,
            "ocr_pages": self.ocr_pages,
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
    pub failures: Vec<(PathBuf, String)>,
    pub seconds: f64,
    pub destination: Option<PathBuf>,
    /// Files found but not parsed because the run was stopped.
    #[serde(default)]
    pub skipped: usize,
}

impl Outcome {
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

pub fn collect(folder: &Path, recursive: bool, found: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .with_context(|| format!("Cannot read {}", folder.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if recursive {
                collect(&path, recursive, found)?;
            }
        } else if parse::supported(&path) {
            found.push(path);
        }
    }
    Ok(())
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

/// Parse one file; write `<stem>.md` and `<stem>.layout.json` when a folder
/// is given. Existing files are never replaced.
fn one(
    engine: &parse::Pdfium,
    reader: Option<&mut parse::Reader>,
    source: &Path,
    folder: Option<&Path>,
    options: RenderOptions,
    words: bool,
) -> Result<(Parsed, String)> {
    let started = Instant::now();
    let parsed = parse::parse_with(engine, source, reader)?;
    let markdown = layout::markdown(&parsed.document, options);
    let stats = &parsed.document.stats;
    let mut result = Parsed {
        source: source.to_owned(),
        markdown: None,
        json: None,
        pages: stats.pages,
        ocr_pages: parsed.ocr_pages.len() as u32,
        words: stats.words,
        elements: stats.elements,
        roles: stats.roles.clone(),
        routing: stats.tiers.clone(),
        hyphens_joined: stats.hyphens_removed,
        hyphens_kept: stats.hyphens_kept,
        open_ms: parsed.timing.open_ms,
        extract_ms: parsed.timing.extract_ms,
        layout_ms: parsed.timing.layout_ms,
        total_ms: started.elapsed().as_secs_f64() * 1e3,
    };
    let Some(folder) = folder else {
        return Ok((result, markdown));
    };
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Source file has no usable name")?;
    let md_path = folder.join(format!("{stem}.md"));
    let json_path = folder.join(format!("{stem}.layout.json"));
    let mut body = serde_json::json!({ "summary": result.summary() });
    body["source_blake3"] = librarian_native::export::file_digest(source)?.into();
    body["markdown_blake3"] = blake3::hash(markdown.as_bytes())
        .to_hex()
        .to_string()
        .into();
    if words {
        body["pages"] = serde_json::to_value(&parsed.input.pages)?;
        body["fonts"] = serde_json::to_value(&parsed.input.fonts)?;
        body["outline"] = serde_json::to_value(&parsed.input.outline)?;
        body["document"] = serde_json::to_value(&parsed.document)?;
    } else {
        body["document"] = serde_json::to_value(parsed.document.without_word_refs())?;
    }
    let layout = serde_json::to_vec_pretty(&body)?;
    let members = [
        (&json_path, layout.as_slice(), true),
        (&md_path, markdown.as_bytes(), false),
    ];
    // Check both names before creating either. If the first member survived an
    // interruption, only publish the missing one. Another writer uses the same
    // exclusive create and must have produced the same result to be accepted.
    let mut missing = Vec::new();
    for (path, bytes, is_layout) in members {
        if !matches_parse_output(path, bytes, is_layout)? {
            missing.push((path, bytes, is_layout));
        }
    }
    for (path, bytes, is_layout) in missing {
        match write_new_file(path, bytes) {
            Ok(()) => {}
            Err(NativeError::Io(error)) if error.kind() == io::ErrorKind::AlreadyExists => {
                anyhow::ensure!(
                    matches_parse_output(path, bytes, is_layout)?,
                    "Output disappeared: {}",
                    path.display()
                );
            }
            Err(error) => return Err(error.into()),
        }
    }
    result.total_ms = started.elapsed().as_secs_f64() * 1e3;
    result.markdown = Some(md_path);
    result.json = Some(json_path);
    Ok((result, markdown))
}

fn matches_parse_output(path: &Path, expected: &[u8], is_layout: bool) -> Result<bool> {
    let file_type = match path.symlink_metadata() {
        Ok(metadata) => metadata.file_type(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    if file_type.is_file() {
        let existing = std::fs::read(path)?;
        if existing == expected {
            return Ok(true);
        }
        if is_layout {
            let without_timing = |bytes: &[u8]| -> Option<serde_json::Value> {
                let mut body: serde_json::Value = serde_json::from_slice(bytes).ok()?;
                body.get_mut("summary")?
                    .as_object_mut()?
                    .remove("timing_ms");
                Some(body)
            };
            if let Some(existing) = without_timing(&existing)
                && Some(existing) == without_timing(expected)
            {
                return Ok(true);
            }
        }
    }
    bail!(
        "{} already contains a different result. Choose another output folder.",
        path.display()
    )
}

/// Parse a file or every PDF in a folder. One bad file does not stop the rest.
/// The OCR engine for a request that asks for one: the bundled engine when it
/// is installed in the workspace, otherwise Tesseract. When neither is found
/// the request goes on without OCR and says so.
fn reader(request: &Request<'_>, progress: &mut impl FnMut(&str)) -> Option<parse::Reader> {
    let language = request.ocr?;
    let reader = parse::Reader::find(request.root, "paddle", language);
    if reader.is_none() {
        progress(
            "No local OCR engine was found. Scanned pages are reported and not read. Install the engines, or install Tesseract.",
        );
    }
    reader
}

/// `progress` receives a line before each file. A stop request takes effect
/// between files; the file in hand is finished and its outputs are kept.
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
    let engine = parse::pdfium(request.root, request.pdfium)?;
    let mut reader = reader(request, &mut progress);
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
    let mut sources = Vec::new();
    if let Some(files) = selected {
        anyhow::ensure!(
            !files.is_empty() && files.iter().all(|p| parse::supported(p)),
            "Select PDF files to parse"
        );
        sources = files;
    } else if request.source.is_dir() {
        if request.output.is_none() {
            bail!("Parsing a folder needs an output folder");
        }
        collect(request.source, request.recursive, &mut sources)?;
        if sources.is_empty() {
            bail!("No PDF files found in {}", request.source.display());
        }
    } else {
        sources.push(request.source.to_owned());
    }
    let started = Instant::now();
    let mut outcome = Outcome {
        destination: request.output.map(Path::to_owned),
        ..Default::default()
    };
    let total = sources.len();
    for (index, source) in sources.iter().enumerate() {
        if request
            .stop
            .is_some_and(|stop| stop.load(std::sync::atomic::Ordering::Relaxed))
        {
            outcome.skipped = total - index;
            break;
        }
        let name = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        progress(&format!("Parsing {} of {total}: {name}", index + 1));
        match one(
            &engine,
            reader.as_mut(),
            source,
            request.output,
            request.options,
            request.words,
        ) {
            Ok((parsed, _)) => {
                each(&Ok(parsed.clone()));
                outcome.files.push(parsed);
            }
            Err(error) => {
                let failure = (source.clone(), format!("{error:#}"));
                each(&Err(failure.clone()));
                outcome.failures.push(failure);
            }
        }
    }
    outcome.seconds = started.elapsed().as_secs_f64();
    Ok(outcome)
}

pub fn run(request: Request<'_>) -> Result<u8> {
    // A single file without an output folder prints its Markdown.
    if !request.source.is_dir() && request.output.is_none() {
        let engine = parse::pdfium(request.root, request.pdfium)?;
        let mut reader = reader(&request, &mut |line: &str| eprintln!("{line}"));
        let (parsed, markdown) = one(
            &engine,
            reader.as_mut(),
            request.source,
            None,
            request.options,
            false,
        )?;
        io::stdout().lock().write_all(markdown.as_bytes())?;
        eprintln!("{}", serde_json::to_string(&parsed.summary())?);
        return Ok(0);
    }
    let json = request.json;
    let folder_input = request.source.is_dir();
    let outcome = execute(
        &request,
        |_| {},
        |result| match result {
            Ok(parsed) if json => {
                println!("{}", parsed.summary());
            }
            Err((source, error)) if json => {
                println!(
                    "{}",
                    serde_json::json!({"source": source.display().to_string(), "error": error})
                );
            }
            Err((source, error)) => eprintln!("Failed {}: {error}", source.display()),
            Ok(_) => {}
        },
    )?;
    if !folder_input && let Some((_, error)) = outcome.failures.first() {
        bail!("{error}");
    }
    if !json {
        if folder_input {
            println!(
                "Parsed {} of {} files ({} pages) in {:.1} s with no model calls",
                outcome.files.len(),
                outcome.files.len() + outcome.failures.len(),
                outcome.pages(),
                outcome.seconds
            );
            if let Some(folder) = &outcome.destination {
                println!("Wrote results to {}", folder.display());
            }
            if !outcome.failures.is_empty() {
                println!(
                    "{} file(s) could not be parsed; see messages above",
                    outcome.failures.len()
                );
            }
        } else if let Some(file) = outcome.files.first() {
            println!(
                "Parsed {} pages ({} words) in {:.0} ms with no model calls",
                file.pages, file.words, file.total_ms
            );
            println!("Elements: {}", counts(&file.roles));
            println!("Pages: {}", routing_words(&file.routing));
            if file.ocr_pages > 0 {
                println!("Pages read by local OCR: {}", file.ocr_pages);
            }
            for path in [&file.markdown, &file.json].into_iter().flatten() {
                println!("Wrote {}", path.display());
            }
        }
    }
    Ok(u8::from(!outcome.failures.is_empty()))
}
