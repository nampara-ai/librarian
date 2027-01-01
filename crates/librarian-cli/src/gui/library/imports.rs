use super::{Workspace, boundary, decode, existing_parent, output_folder, path, settings, token};
use anyhow::{Context, Result, bail, ensure};
use librarian_native::{
    assets,
    config::Config,
    extract, ocr,
    pipeline::{
        self,
        selected::{Mode, Reference, Source},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Deserialize, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Kind {
    #[default]
    Extract,
    Clean,
    Parse,
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Options {
    mode: Kind,
    sources: Vec<String>,
    destination: Option<String>,
    retry: Option<i64>,
    create_output: bool,
    recursive: bool,
    body_only: bool,
    no_vision: bool,
    transcript: bool,
    pub furniture: bool,
    pub page_markers: bool,
    pub plain: bool,
    pub words: bool,
    pub ocr: bool,
}

#[derive(Serialize, PartialEq)]
pub(super) struct Candidate {
    pub path: PathBuf,
    bytes: u64,
    format: String,
    warning: Option<String>,
    #[serde(skip)]
    inspected: Source,
}

pub(super) struct Plan {
    key: String,
    pub options: Options,
    pub files: Vec<Candidate>,
    pub destination: PathBuf,
    pub config: Config,
    warnings: Vec<String>,
    blockers: Vec<String>,
    reviewed: Vec<Source>,
    retained: Option<String>,
}

struct Discovery<'a> {
    workspace: &'a Path,
    destination: &'a Path,
    options: &'a Options,
    config: &'a Config,
    files: Vec<Candidate>,
    seen: HashSet<PathBuf>,
    bytes: usize,
}

fn office(extension: &str) -> bool {
    matches!(
        extension,
        "docx" | "pptx" | "ppt" | "doc" | "odt" | "odp" | "rtf" | "xlsx" | "ods"
    )
}

fn image(extension: &str) -> bool {
    matches!(
        extension,
        "png" | "jpg" | "jpeg" | "bmp" | "webp" | "tif" | "tiff" | "gif"
    )
}

fn supported(extension: &str, editorial: bool) -> bool {
    matches!(
        extension,
        "txt"
            | "text"
            | "log"
            | "csv"
            | "tsv"
            | "srt"
            | "vtt"
            | "md"
            | "markdown"
            | "docx"
            | "html"
            | "htm"
            | "xhtml"
            | "pdf"
    ) || image(extension)
        || editorial && office(extension)
}

pub(super) fn managed(root: &Path, source: &Path) -> bool {
    source == root
        || ["assets", "engines", "originals", ".librarian-work"]
            .iter()
            .any(|dir| source.starts_with(root.join(dir)))
        || source.parent() == Some(root)
            && source
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| {
                    name.starts_with("library.sqlite3")
                        || matches!(
                            name,
                            "worker.log"
                                | "worker.lock"
                                | "config.toml"
                                | "verification.json"
                                | "parse-history.json"
                                | "setup-profile.json"
                                | "setup.lock"
                                | "pending-credential.json"
                                | "setup-draft.json"
                                | "import-draft.json"
                        )
                })
}

impl Discovery<'_> {
    fn file(&mut self, source: PathBuf) -> Result<()> {
        let format = extract::format(&source);
        if self.options.mode == Kind::Parse && format != "pdf" {
            return Ok(());
        }
        let name = source
            .to_str()
            .context("A selected filename is not UTF-8")?;
        ensure!(
            name.len() <= 4096,
            "A selected path is longer than 4,096 bytes"
        );
        if !self.seen.insert(source.clone()) {
            return Ok(());
        }
        self.bytes += name.len();
        ensure!(
            self.files.len() < 1000 && self.bytes <= 2 * 1024 * 1024,
            "Select a smaller batch. Preview supports up to 1,000 files and 2 MiB of file paths."
        );
        let metadata = source.symlink_metadata()?;
        ensure!(metadata.is_file(), "Select regular files only");
        fs::File::open(&source).with_context(|| format!("Cannot read {}", source.display()))?;
        let warning = if metadata.len() == 0 {
            Some("Empty file".to_string())
        } else if self.options.mode != Kind::Parse
            && metadata.len() > self.config.processing.max_file_bytes
        {
            Some("File exceeds the configured size limit".into())
        } else if !supported(&format, self.config.processing.pipeline == "editorial") {
            Some("Unsupported format. The job will retain the source and report a failure.".into())
        } else if self.options.mode == Kind::Parse
            && source.file_stem().is_some_and(|stem| {
                let stem = stem.to_string_lossy();
                ["md", "layout.json"]
                    .iter()
                    .any(|ext| self.destination.join(format!("{stem}.{ext}")).exists())
            })
        {
            Some("Existing outputs will only be reused if they match.".into())
        } else {
            None
        };
        self.files.push(Candidate {
            path: source,
            bytes: metadata.len(),
            format,
            warning,
            inspected: Source::inspected(&metadata)?,
        });
        Ok(())
    }

    fn collect(&mut self, source: &Path) -> Result<()> {
        ensure!(
            !managed(self.workspace, source),
            "Choose source documents outside Librarian's managed folders"
        );
        if source.is_file() {
            return self.file(source.to_owned());
        }
        ensure!(
            source.is_dir() && source != self.destination,
            "Source and output folders must be different"
        );
        let mut folders = vec![source.to_path_buf()];
        while let Some(folder) = folders.pop() {
            // A staging directory exists briefly before its privacy marker.
            // Never enumerate it while a project is being assembled.
            if folder
                .file_name()
                .is_some_and(|s| s.as_encoded_bytes().starts_with(b".librarian-"))
                || librarian_native::studio::recover::is_private_folder(&folder)?
            {
                continue;
            }
            let mut children = Vec::new();
            for entry in fs::read_dir(&folder)
                .with_context(|| format!("Cannot read {}", folder.display()))?
            {
                let entry = entry?;
                let kind = entry.file_type()?;
                let path = entry.path();
                if kind.is_symlink() || path == self.destination || managed(self.workspace, &path) {
                    continue;
                }
                if kind.is_dir() && self.options.recursive {
                    children.push(path);
                } else if kind.is_file() {
                    self.file(path)?;
                }
            }
            folders.extend(children);
        }
        Ok(())
    }
}

fn effective(w: &Workspace, args: &Options) -> Result<Config> {
    let mut config = w.config()?;
    let p = &mut config.processing;
    match args.mode {
        Kind::Extract => {
            ensure!(
                !args.transcript && !args.no_vision,
                "These options apply only to AI cleaning"
            );
            p.edit = false;
            p.vision = false;
            p.classify = false;
            p.prepare_only = false;
            p.transcript = false;
            if p.ocr == "vision" {
                p.ocr = "off".into();
            }
            if !w.trusted {
                p.office_renderer = None;
            }
        }
        Kind::Clean => {
            ensure!(
                !p.prepare_only,
                "Disable page preparation in Setup before cleaning"
            );
            if args.no_vision {
                p.vision = false;
            }
            if args.transcript {
                ensure!(
                    p.pipeline == "fast" && p.edit,
                    "Transcript editing needs the fast pipeline with editing enabled"
                );
                p.transcript = true;
            }
        }
        Kind::Parse => {
            ensure!(
                !args.no_vision && !args.transcript && !args.body_only && args.retry.is_none(),
                "Choose PDF parsing options only"
            );
        }
    }
    if args.mode != Kind::Parse {
        ensure!(
            !(args.furniture || args.page_markers || args.plain || args.words || args.ocr),
            "These options apply only to PDF parsing"
        );
    }
    if args.body_only {
        let output = &mut config.output;
        output.frontmatter = false;
        output.title = false;
        output.summary = false;
        output.page_markers = false;
        output.review_notes = false;
    }
    config.validate()?;
    Ok(config)
}

impl Plan {
    fn build(w: &Workspace, options: Options) -> Result<Self> {
        let config = effective(w, &options)?;
        let root = &w.library.root;
        let mut retained = None;
        let retry = match options.retry {
            Some(id) => {
                ensure!(
                    options.sources.is_empty()
                        && options.destination.is_none()
                        && !options.recursive
                        && !options.create_output,
                    "A retry uses its retained source and existing destination"
                );
                let job = w.library.job(super::check_id(id)?)?;
                ensure!(
                    job.status != "running",
                    "Pause the job before running it again"
                );
                let input = w
                    .library
                    .retained_input(&job)?
                    .context("This job has no retained original. Import the file again.")?;
                retained = Some(input.digest);
                Some((root.join("originals").join(input.original), job.destination))
            }
            None => None,
        };
        let output = if let Some((_, destination)) = &retry {
            destination
        } else {
            options
                .destination
                .as_ref()
                .context("Choose an output folder")?
        };
        let destination = existing_parent(&path(output)?)?;
        ensure!(
            retry.is_none() || Path::new(output) == destination,
            "The recorded destination moved. Choose a new import destination."
        );
        ensure!(
            destination == *root || !managed(root, &destination),
            "Use an output folder outside managed storage"
        );
        let mut discovery = Discovery {
            workspace: root,
            destination: &destination,
            options: &options,
            config: &config,
            files: Vec::new(),
            seen: HashSet::new(),
            bytes: 0,
        };
        if let Some((source, _)) = retry {
            discovery.file(source)?;
        } else {
            ensure!(
                (1..=100).contains(&options.sources.len()),
                "Choose 1 to 100 source paths"
            );
            for source in &options.sources {
                let source = path(source)?
                    .canonicalize()
                    .context("Cannot find the selected source")?;
                discovery.collect(&source)?;
            }
        }
        let mut files = discovery.files;
        ensure!(!files.is_empty(), "No suitable files were found");
        files.sort_by(|a, b| a.path.cmp(&b.path));
        let mut blockers = Vec::new();
        let mut warnings = Vec::new();
        if !destination.exists() && !options.create_output {
            blockers.push("The output folder is missing. Allow Librarian to create it.".into());
        } else if destination.exists() && destination.metadata()?.permissions().readonly() {
            warnings.push(
                "The destination may be read-only. Librarian will check before writing.".into(),
            );
        }
        let parsing = options.mode == Kind::Parse;
        let p = &config.processing;
        if options.mode == Kind::Clean
            && let Err(reason) = boundary::check_mode(&w.location, w.trusted, Mode::Clean, &config)
        {
            blockers.push(reason.to_string());
        }
        if options.mode == Kind::Clean
            && retained.is_none()
            && files
                .iter()
                .any(|file| file.bytes == 0 || file.bytes > p.max_file_bytes)
        {
            blockers.push(
                "For AI cleaning, select nonempty files within the configured file size limit."
                    .into(),
            );
        }
        let editorial = !parsing && p.pipeline == "editorial" && (p.edit || p.vision);
        let needs_pdf = parsing
            || editorial
            || files
                .iter()
                .any(|f| f.format == "pdf" || p.pipeline == "editorial" && office(&f.format));
        let raster = files.iter().any(|f| image(&f.format));
        if files
            .iter()
            .any(|f| matches!(f.format.as_str(), "html" | "htm" | "xhtml"))
        {
            warnings.push(
                "HTML text will be extracted without opening images linked from the source folder."
                    .into(),
            );
        }
        if !parsing
            && !w.trusted
            && p.pipeline == "editorial"
            && files.iter().any(|f| office(&f.format))
        {
            blockers.push("Office page rendering needs the launch or active profile.".into());
        }
        let missing = assets::missing(&w.library.engine_root().join("engines"), assets::ALL);
        if needs_pdf && missing.iter().any(|name| name == "pdfium") {
            blockers.push(if w.trusted {"PDFium is missing. Install the PDF engine for this workspace in the CLI."} else {"This folder needs the PDF engine bundled with Librarian. Workspace engines are reserved for the launch or active profile."}.into());
        }
        let wants_ocr = if parsing {
            options.ocr
        } else {
            (needs_pdf || raster) && matches!(p.ocr.as_str(), "paddle" | "tesseract")
        };
        if wants_ocr
            && (missing.iter().any(|name| name != "pdfium") || !parsing && p.ocr == "tesseract")
        {
            let fallback = ocr::tesseract_languages().is_ok_and(|installed| {
                ocr::tesseract_language(&p.ocr_language, &installed).is_ok()
            });
            if !fallback || editorial && p.ocr == "paddle" {
                if editorial || raster && !p.vision {
                    blockers.push("Install the selected local OCR engine or choose an installed reader in Setup.".into());
                } else {
                    warnings
                        .push("Local OCR is unavailable. Scanned regions may be unread.".into());
                }
            }
        }
        Ok(Self {
            key: token(),
            options,
            files,
            destination,
            config,
            warnings,
            blockers,
            reviewed: Vec::new(),
            retained,
        })
    }

    fn verify(&self, w: &Workspace) -> Result<()> {
        let current = Self::build(w, self.options.clone())?;
        ensure!(
            current.files == self.files
                && current.destination == self.destination
                && current.retained == self.retained
                && serde_json::to_vec(&current.config)? == serde_json::to_vec(&self.config)?
                && current.warnings == self.warnings
                && current.blockers == self.blockers,
            "The selection or settings changed. Preview again."
        );
        if let Some(reason) = self.blockers.first() {
            bail!("{reason}");
        }
        Ok(())
    }
}

pub(super) fn preview(w: &Workspace, params: Value) -> Result<(Plan, Value)> {
    let mut plan = Plan::build(w, decode(params)?)?;
    if plan.options.mode != Kind::Parse && plan.retained.is_none() && plan.blockers.is_empty() {
        plan.reviewed = plan
            .files
            .iter()
            .map(|file| {
                file.inspected
                    .review(&file.path, &plan.config)
                    .with_context(|| {
                        format!(
                            "Cannot verify {}. Check the file and preview it again.",
                            file.path.display()
                        )
                    })
            })
            .collect::<Result<_>>()?;
    }
    let fingerprints = if let Some(digest) = plan.retained.as_deref() {
        vec![Some(digest)]
    } else {
        plan.reviewed.iter().map(Source::digest).collect()
    };
    let result = json!({"plan":plan.key,"mode":plan.options.mode,"files":plan.files,"blake3":fingerprints,
        "destination":plan.destination,"settings":(plan.options.mode!=Kind::Parse).then(||settings(w,&plan.config)),
        "warnings":plan.warnings,"blockers":plan.blockers,"retry_of":plan.options.retry});
    Ok((plan, result))
}

pub(super) fn consume(
    w: &Workspace,
    pending: &mut Option<Plan>,
    key: &str,
    parse: bool,
) -> Result<Plan> {
    let preview = pending.as_ref().context("Preview your selection first")?;
    ensure!(
        preview.key == key && (preview.options.mode == Kind::Parse) == parse,
        "Preview changed. Review these files again."
    );
    preview.verify(w)?;
    let plan = pending.take().context("Preview is no longer available")?;
    output_folder(&plan.destination, plan.options.create_output)?;
    Ok(plan)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commit {
    plan: String,
    #[serde(default)]
    authorize_ai: bool,
    #[serde(default)]
    run_now: bool,
}

pub(super) fn queue(w: &mut Workspace, pending: &mut Option<Plan>, params: Value) -> Result<Value> {
    let args: Commit = decode(params)?;
    let mode = match pending
        .as_ref()
        .context("Preview your selection first")?
        .options
        .mode
    {
        Kind::Extract => Mode::Extract,
        Kind::Clean => {
            ensure!(
                args.authorize_ai,
                "AI cleaning can be billed. Authorize this selection before queueing."
            );
            Mode::Clean
        }
        Kind::Parse => bail!("Use Parse for the reviewed PDFs"),
    };
    let _guard = w.library.reserve_worker()?;
    let plan = consume(w, pending, &args.plan, false)?;
    boundary::check_mode(&w.location, w.trusted, mode, &plan.config)?;
    let jobs = if let Some(id) = plan.options.retry {
        vec![pipeline::retry_reviewed(
            &w.library,
            id,
            &plan.config,
            plan.retained
                .as_deref()
                .context("Review the retained source again")?,
            &plan.destination,
        )?]
    } else {
        ensure!(
            plan.reviewed.len() == plan.files.len(),
            "Preview the current files again"
        );
        let tx = w.library.db.unchecked_transaction()?;
        let jobs = plan
            .files
            .iter()
            .zip(&plan.reviewed)
            .map(|(f, source)| {
                let id = w
                    .library
                    .enqueue(&f.path, &plan.destination, &plan.config)?;
                source.save(&w.library, id)?;
                Ok(id)
            })
            .collect::<Result<Vec<_>>>()?;
        tx.commit()?;
        jobs
    };
    let jobs = jobs
        .into_iter()
        .zip(&plan.files)
        .map(|(id, file)| {
            let job = w.library.job(id)?;
            let source = if plan.options.retry.is_some() {
                w.library.original_path(id)?
            } else {
                PathBuf::from(&job.source)
            };
            ensure!(
                source == file.path && Path::new(&job.destination) == plan.destination,
                "The stored job no longer matches the reviewed source and destination"
            );
            let reference = Reference::new(&w.library, &job, &plan.config)?;
            reference.verify(&w.library, &job, &w.library.config(id)?)?;
            Ok(reference)
        })
        .collect::<Result<Vec<_>>>()?;
    w.approved.clear();
    if args.run_now {
        for job in &jobs {
            w.approved.insert(job.id, job.clone());
        }
    }
    Ok(
        json!({"jobs":jobs,"mode":mode,"destination":plan.destination,"retry_of":plan.options.retry}),
    )
}
