mod gui;
mod onboarding;
mod parse_cmd;
mod parse_tui;
mod passage;
mod progress;
mod proof;
mod setup;
mod studio;
mod terminal;
mod theme;
mod tour;
mod ui;
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use librarian_native::{
    config::Config,
    convert_file, pipeline,
    store::{Library, sql_params},
    write_new_markdown,
};
use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Parser)]
#[command(
    version,
    about = "Librarian — turn source documents into a clean, searchable Markdown library"
)]
struct Cli {
    /// Workspace folder to use instead of the active profile's workspace.
    #[arg(long, global = true)]
    library: Option<PathBuf>,
    /// Configuration file to use instead of config.toml in the workspace.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Print JSON in place of text where a command prints text; most
    /// inspection commands print JSON in any case.
    #[arg(long, global = true)]
    json: bool,
    /// Return a bounded failure code on stdout for a single JSON job.
    #[arg(long, requires = "json")]
    job_errors: bool,
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    /// Create a local editable PDF project with source, blocks, schemas and raw Markdown.
    ///
    /// Use --json for per-project wall times in stages_ms, from setup to publication.
    Rip(studio::Rip),
    /// Print proposed location blocks without rewriting text or reading order.
    ///
    /// Run parse --words --json first. Supply the original file and the layout_blake3
    /// from that receipt. The JSON references slots in the unchanged private layout.
    Locate {
        #[arg(required_unless_present = "schema")]
        layout: Option<PathBuf>,
        /// Expected layout_blake3 from the trusted parse receipt.
        #[arg(long, required_unless_present = "schema")]
        expect_layout: Option<String>,
        /// Report an image's oriented display points using the separate image schema.
        #[arg(long)]
        image: bool,
        /// Index complete elements and table cells for read-only word selection.
        #[arg(long)]
        targets: bool,
        /// Resolve a unique word interior in top-left display points.
        #[arg(long,value_name="PAGE,X,Y", requires="targets",conflicts_with="schema",value_parser=hit_point)]
        hit: Option<Point>,
        /// The original PDF or image. Its bytes must match the layout declaration.
        #[arg(long, required_unless_present = "schema")]
        source: Option<PathBuf>,
        /// Print the JSON Schema instead.
        #[arg(long, conflicts_with_all = ["layout", "expect_layout", "source"])]
        schema: bool,
    },
    /// Inspect printed charts on selected PDF pages without opening a Studio project.
    ///
    /// Requires a trusted parse --words --json receipt. Keep this review separate from
    /// the transcript. Exit 2 reports unavailable pages, including partial results.
    #[cfg(feature = "chart-evidence")]
    Charts {
        /// Input .layout.json from the same parse. Keep it private.
        #[arg(required_unless_present = "schema")]
        layout: Option<PathBuf>,
        /// Expected layout_blake3 from the trusted parse receipt.
        #[arg(long, required_unless_present = "schema")]
        expect_layout: Option<String>,
        /// Original regular PDF file, at most 128 MiB.
        #[arg(long, required_unless_present = "schema")]
        source: Option<PathBuf>,
        /// One-based page. Repeat for more pages in the same review.
        #[arg(long,required_unless_present = "schema",value_parser=clap::value_parser!(u32).range(1..))]
        page: Vec<u32>,
        /// Include unverified estimates and proposed label associations.
        #[arg(long)]
        experimental_series: bool,
        /// Print a separate worksheet instead of JSON.
        #[arg(long, requires = "experimental_series", conflicts_with = "json")]
        review_markdown: bool,
        /// Use this local PDFium library.
        #[arg(long)]
        pdfium: Option<PathBuf>,
        /// Print the JSON Schema of the report.
        #[arg(long,conflicts_with_all=["layout","expect_layout","source","page","experimental_series","review_markdown","pdfium"])]
        schema: bool,
    },
    /// Print source-addressed table records and arithmetic review hints from an existing parse.
    Records {
        /// Input .layout.json from parse. Keep the output private.
        #[arg(required_unless_present = "schema")]
        layout: Option<PathBuf>,
        /// Require this layout_blake3 from the successful parse receipt.
        #[arg(long, requires = "layout")]
        expect_layout: Option<String>,
        /// Compare this file's bytes with the declared source_blake3.
        /// This does not authenticate the layout.
        #[arg(long, value_name = "PATH", requires = "layout")]
        source: Option<PathBuf>,
        /// Check sparse ledgers against native PDF word positions and drawn rules. Requires parse --words.
        #[arg(long, requires = "layout")]
        check_bands: bool,
        /// Compare native PDF columns with printed heading rules. Requires --words at parse time.
        /// Supply the receipt digest with --expect-layout and the original PDF with --source.
        /// Keep these tentative readings separate and compare signs and headings with the source.
        #[arg(long, requires_all = ["layout", "expect_layout", "source"])]
        check_schedules: bool,
        /// Print the JSON Schema of the records report.
        #[arg(long, conflicts_with_all = ["layout", "expect_layout", "source", "check_bands", "check_schedules"])]
        schema: bool,
    },
    /// Inspect, edit, undo, preview and publish an editable PDF project.
    Studio {
        #[command(subcommand)]
        action: studio::Action,
    },
    #[command(about = "Open a private local browser interface for a library")]
    Gui {
        #[arg(long, hide = true)]
        pipe: bool,
    },
    #[command(hide = true)]
    GuiWorker,
    /// Go through every Setup step in order: workspace, provider, key, model,
    /// limit, defaults, engines and the connection check. The configuration
    /// and the stored keys are not changed until the last step is saved.
    Setup,
    #[command(hide = true)]
    SetupVerify,
    /// Open the terminal interface. The first start shows a welcome screen, offers the guided tour and asks for a workspace.
    Tui,
    /// Show, locate, describe, change, edit or reset the configuration file.
    Config {
        #[command(subcommand)]
        action: ConfigCommand,
    },
    /// Choose source/destination, queue files, and process them sequentially.
    ///
    /// The worker checks retained PDFs before processing, including on resume.
    /// A redaction annotation or an incomplete check stops the job. Inspect the
    /// original in a private Studio project. Painted covers can escape this check.
    Clean {
        /// Source file or folder. Omit on a terminal to choose it in the browser.
        source: Option<PathBuf>,
        /// Destination folder for the finished Markdown. Omit on a terminal to
        /// choose it in the browser.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Include files in subfolders when the source is a folder.
        #[arg(long)]
        recursive: bool,
        /// Create the destination folder if it does not exist.
        #[arg(long)]
        create_output: bool,
        /// Extract without paid editing, classification or vision calls.
        #[arg(long)]
        extract_only: bool,
        /// Use the fast transcript copyedit for untimed speech. SRT and VTT select it automatically.
        #[arg(long, conflicts_with = "extract_only")]
        transcript: bool,
        /// Send no image requests to the model.
        #[arg(long)]
        no_vision: bool,
        /// Omit front matter, title, synopsis, page markers and review notes
        /// from the Markdown.
        #[arg(long)]
        body_only: bool,
        /// Queue without starting the worker.
        #[arg(long)]
        queue_only: bool,
    },
    /// Process queued files, resuming committed work after an interruption.
    ///
    /// The worker checks retained PDFs before processing, including on resume.
    /// A redaction annotation or an incomplete check stops the job. Inspect the
    /// original in a private Studio project. Painted covers can escape this check.
    Run {
        /// Show no progress display and print no per-job result lines.
        #[arg(long)]
        quiet: bool,
    },
    /// Print the queue as JSON, or open the dashboard with --watch.
    Status {
        /// Open the dashboard instead of printing. Ignored with --json.
        #[arg(long)]
        watch: bool,
    },
    /// Pause a job, or all active/queued jobs if no id is supplied.
    Pause {
        /// Job number. Omit to pause every queued and running job.
        id: Option<i64>,
    },
    /// Return paused, cancelled and failed jobs to the queue. A job stopped at
    /// a ceiling is returned only once the ceiling allows another request;
    /// see `budget`.
    Resume {
        /// Job number. Omit to resume every eligible job.
        id: Option<i64>,
        /// Start the worker after resuming and wait for it to finish.
        #[arg(long)]
        start: bool,
    },
    /// Reprocess an immutable original with current configuration as a new job.
    Retry {
        /// Job number whose retained original is processed again.
        id: i64,
        /// Start the worker after queueing and wait for it to finish.
        #[arg(long)]
        start: bool,
    },
    /// Show the ceilings and consumption of a job, or raise a ceiling so that a
    /// job stopped at it can continue from its checkpoint.
    Budget {
        /// Job number.
        id: i64,
        /// New request ceiling. Giving it authorizes that many requests in all.
        #[arg(long)]
        max_requests: Option<u64>,
        /// New ceiling on generated tokens.
        #[arg(long)]
        max_generated_tokens: Option<u64>,
        /// New cost ceiling in dollars. The job must already have one.
        #[arg(long)]
        max_cost: Option<f64>,
        /// Return the job to the queue after raising the ceiling. Requires a
        /// ceiling option.
        #[arg(long)]
        resume: bool,
        /// Also start the worker and wait for it. Implies --resume and requires
        /// a ceiling option.
        #[arg(long)]
        start: bool,
    },
    /// Cancel without deleting originals or committed work.
    Cancel {
        /// Job number. Omit to cancel every queued, running and paused job.
        id: Option<i64>,
    },
    /// Full-text search of accepted document content.
    Search {
        /// Words to find. Every word must occur in the same passage; each is
        /// matched literally.
        query: String,
        /// Maximum number of results.
        #[arg(short, long, default_value_t = 20)]
        limit: usize,
    },
    /// Read a published passage and its retained source locations.
    Passage {
        /// Job number from the search hit.
        job: i64,
        /// Zero-based block number from the same hit.
        block: u64,
        #[arg(
            long,
            group = "cell_query",
            help = "Find literal text in source excerpts and table cells"
        )]
        find: Option<String>,
        #[arg(long, group = "cell_query", value_name = "LINE,ROW,COLUMN", value_parser = passage::display_cell, help = "Select by first table line within the block, display row and cell in that row (one-based)")]
        cell: Option<librarian_native::passage::DisplayCell>,
        /// Produce an image of source block N (zero-based).
        #[arg(long, group = "image_target")]
        source_image: Option<usize>,
        /// Produce an image of matching cell N (zero-based).
        #[arg(long, group = "image_target", requires = "cell_query")]
        cell_image: Option<usize>,
        /// Open the selected source or cell image in the system viewer.
        #[arg(long, requires = "image_target")]
        open_image: bool,
        /// Open the retained original file in the system viewer.
        #[arg(long)]
        open_original: bool,
    },
    /// Show job details, diagnostics and metadata.
    Show {
        /// Job number.
        id: i64,
    },
    /// Show review notes and source coverage for a library job.
    ///
    /// Notes remain available for jobs cleaned with --body-only.
    /// Use --json for all findings and zero-based passage indices.
    Review {
        /// Job number.
        job: i64,
    },
    /// Show what the fast pipeline's editor did to a job: rounds, commands, words changed.
    Changes {
        /// Job number.
        id: i64,
    },
    /// Render the source and run local OCR only; no paid calls or document export.
    ///
    /// The worker checks retained PDFs before processing, including on resume.
    /// A redaction annotation or an incomplete check stops the job. Inspect the
    /// original in a private Studio project. Painted covers can escape this check.
    Prepare {
        /// Source file, or a folder whose files are each prepared.
        source: PathBuf,
    },
    /// Inspect the ordered image/OCR/visual/copyeditor matrix for a run.
    Pages {
        /// Job number.
        id: i64,
        /// Print the full contents of this page instead of the summary.
        #[arg(long)]
        page: Option<i64>,
    },
    /// Print an immutable role prompt; omit the role to list versions and hashes.
    Prompts {
        /// copyeditor, reviewer, protocol, edit, check, survey or brief.
        role: Option<String>,
    },
    /// Inspect editorial request packets, evidence, interventions and revisions.
    Editorial {
        /// Job number.
        id: i64,
    },
    /// Save an expert correction privately for later calibration; does not re-export.
    Feedback {
        /// Job number.
        id: i64,
        /// Reviewed segment the correction applies to, in the form review:N.
        #[arg(long)]
        segment: String,
        /// File holding the corrected text.
        #[arg(long)]
        replacement: PathBuf,
        /// Why the correction is right. Required.
        #[arg(long)]
        reason: String,
    },
    /// List finished documents with their metadata, class and accession number.
    Catalog,
    /// Show library totals by status and classification.
    Stats,
    /// Print the resulting Markdown to stdout.
    Print {
        /// Job number.
        id: i64,
    },
    /// Export a finished edition as Markdown, listenable text or an OKF bundle.
    Export {
        /// Job number of a complete or needs_review job.
        id: i64,
        /// Output format. Markdown uses the current presentation settings.
        #[arg(long, default_value = "md", value_name = "md|txt|okf")]
        format: librarian_native::export::edition::Format,
        /// Destination folder for the new copy.
        #[arg(short, long)]
        output: PathBuf,
        /// Create the destination folder if it does not exist.
        #[arg(long)]
        create_output: bool,
    },
    /// Print the configuration in use, the pinned engine assets and the office
    /// renderer found. No provider request is made.
    Doctor {
        /// Also load PDFium and the OCR models, to confirm they are installed
        /// and usable.
        #[arg(long)]
        load_engines: bool,
    },
    /// Install, verify or list the pinned PDF and OCR engine assets.
    Engines {
        #[command(subcommand)]
        action: EngineCommand,
    },
    /// Parse a document, or a folder of documents, locally into typed layout
    /// blocks, Markdown and JSON. Reads PDF, Word, PowerPoint, Excel,
    /// OpenDocument, RTF, HTML, EPUB, mail, CSV, text and image files. Nothing
    /// is sent to a provider.
    /// A missing source page, skipped requested OCR or a reduced retry
    /// degrades the result and returns exit code 1. See unavailable_source_pages
    /// for lost source content and unread_pages for skipped OCR.
    /// Keep installed readers fixed during a resumable batch. A change to
    /// measured files stops the run. Repeat the command after setup finishes.
    Parse {
        /// Document file, or a folder of documents.
        source: PathBuf,
        /// Folder for <name>.md and <name>.layout.json. Use one writer per
        /// folder. Repeat the command to resume. Omit to print Markdown.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Create the output folder if it does not exist.
        #[arg(long)]
        create_output: bool,
        /// Include subfolders when the source is a folder. The output folder repeats them.
        #[arg(short, long)]
        recursive: bool,
        /// Keep running headers, footers and page numbers in the Markdown.
        #[arg(long)]
        furniture: bool,
        /// Mark page boundaries in the Markdown with HTML comments.
        #[arg(long)]
        page_markers: bool,
        /// Text only: no bold/italic/link markup or picture markers.
        #[arg(long)]
        plain: bool,
        /// Keep visible hyperlink text in Markdown for speech and indexing.
        /// Destinations stay in the layout JSON when writing files.
        #[arg(long)]
        link_labels: bool,
        /// Include word indices and positioned words in the JSON.
        #[arg(long)]
        words: bool,
        /// Read pages that have no text with local OCR: the bundled engine when
        /// it is installed, otherwise Tesseract. Such pages are routed `review`.
        /// The bundled reader can recheck the script on later lines of a mixed scan.
        /// Verify amounts and language changes against the original.
        /// `selective` checks noisy hidden transcripts and reads uncovered scans and large regions, skipping small
        /// illustrations on text pages. `multilingual` adds script checks on uncertain scans
        /// with Paddle and installed Tesseract language packs (requires osd).
        /// On a failed text layer it can select a whole-page reader by word position.
        /// Shorter damaged faces need separate agreement at their own positions.
        /// A changed numeric suffix requires confirmation at a second scale.
        /// A mixed page can use a second language in the same script to fill gaps.
        /// Check any remaining garbled words and figures against the original.
        /// `scan-layers` reads the visible page afresh on scans with a fully
        /// invisible transcript. Other pages use standard OCR. Verify the printed values.
        /// `tesseract` selects only the installed packs even if Paddle is present.
        /// `careful` checks doubtful lines with a local vision model.
        #[arg(long, value_enum, num_args = 0..=1, require_equals = true, default_missing_value = "standard")]
        ocr: Option<OcrEffort>,
        /// Installed packs in priority order for --ocr=tesseract, e.g. mar+kan+eng.
        /// Omit to use processing.ocr_language. Missing data stops the run.
        #[arg(long, requires = "ocr", value_name = "PACKS")]
        ocr_language: Option<librarian_core::studio::TesseractLanguages>,
        /// The llama-server program that careful reading starts. The default is the one beside this program or an installed one
        #[arg(long, value_name = "PATH")]
        llama_server: Option<PathBuf>,
        /// Find tables and page structure with the local models: `routed` reads the pages that hold a table or an image, `all` reads every page.
        /// `careful` keeps the initial tables and adds an advisory local vision check. Verify flagged pages against the source. Combining both careful modes defaults to one worker
        #[arg(long, value_enum, num_args = 0..=1, require_equals = true, default_missing_value = "routed")]
        structure: Option<StructureScope>,
        /// Parse at most this many files at a time. Memory and shared reader limits can reduce concurrency
        #[arg(short, long, value_parser = clap::value_parser!(u16).range(1..=256))]
        jobs: Option<u16>,
        /// Lower the sampled memory threshold for each reader, including retries. Requires working memory measurements. Excludes separate servers.
        #[arg(long, value_name = "MIB", value_parser = clap::value_parser!(u32).range(1..))]
        worker_memory_mib: Option<u32>,
        /// Stop reading a file after this many seconds without progress
        #[arg(long, value_name = "SECONDS", default_value_t = parse_cmd::PATIENCE, value_parser = clap::value_parser!(u64).range(5..=86400))]
        timeout: u64,
        /// Allow replacing conflicting outputs. Verified results can still be reused.
        #[arg(long)]
        replace: bool,
        /// Use this PDFium library instead of the installed engine.
        #[arg(long, hide = true)]
        pdfium: Option<PathBuf>,
    },
    /// Convert UTF-8 text/Markdown directly, without adding it to the library.
    Convert {
        /// A .txt, .md or .markdown file.
        source: PathBuf,
        /// Markdown file to write. It must end in .md and must not exist. Omit
        /// to print.
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Report Markdown syntax counts.
    Inspect {
        /// A .txt, .md or .markdown file.
        source: PathBuf,
    },
}
#[derive(Subcommand)]
enum ConfigCommand {
    /// Print the configuration as TOML.
    Show,
    /// Print the path of the configuration file.
    Path,
    /// Print the JSON Schema of the configuration.
    Schema,
    /// Set one value, for example processing.page_concurrency 3.
    Set {
        /// Dotted key: section.field.
        key: String,
        /// New value. JSON is accepted; other text is taken as a string.
        value: String,
    },
    /// Open the file in $VISUAL or $EDITOR, then validate it.
    Edit,
    /// Copy an existing file to config.toml.backup-SECONDS, then write the
    /// defaults.
    Reset,
}
#[derive(Clone, Copy, PartialEq, clap::ValueEnum, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum OcrEffort {
    Selective,
    Multilingual,
    ScanLayers,
    Tesseract,
    Standard,
    Careful,
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum StructureScope {
    Routed,
    All,
    Careful,
}

#[derive(Subcommand)]
enum EngineCommand {
    /// Download, verify and install the engines into the workspace.
    Install {
        /// Also install the page structure models that `parse --structure` uses
        #[arg(long)]
        structure: bool,
        /// Also install the vision model that `parse --ocr=careful` and `parse --structure=careful` use (1.0 GB)
        #[arg(long)]
        careful: bool,
    },
    /// Check the installed engine inventories offline without loading models or writing files.
    Verify {
        /// Also check the page structure models.
        #[arg(long)]
        structure: bool,
        /// Also check the local vision model.
        #[arg(long)]
        careful: bool,
    },
    /// Print the pinned engine assets for this platform.
    List,
}

fn engine_folders(structure: bool, careful: bool) -> Vec<&'static str> {
    use librarian_native::assets;
    let mut folders = [assets::ALL, assets::LANGUAGES].concat();
    if structure {
        for &folder in assets::STRUCTURE {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    if careful {
        folders.extend(assets::CAREFUL);
    }
    folders
}

fn check_engines(root: &std::path::Path, structure: bool, careful: bool, json: bool) -> Result<u8> {
    use librarian_native::assets;
    let specs = assets::defaults()?;
    let mut results = Vec::new();
    let mut incomplete = 0;
    for folder in engine_folders(structure, careful) {
        let spec = specs
            .iter()
            .find(|s| s.folder == folder)
            .with_context(|| format!("Unknown engine {folder}"))?;
        let (files, problem) = match assets::verify_installed(&root.join("engines"), spec) {
            Ok(n) => (Some(n), None),
            Err(error) => {
                incomplete += 1;
                (None, Some(ui::clean(&format!("{error:#}"))))
            }
        };
        if json {
            results.push(serde_json::json!({"folder":folder,"verified":problem.is_none(),"files":files,"issue":problem}));
        } else if let Some(note) = problem {
            println!("CHECK  {folder}  {note}");
        } else {
            println!(
                "OK     {folder}  {} files checked",
                files.unwrap_or_default()
            );
        }
    }
    if json {
        println!(
            "{}",
            serde_json::json!({"schema":"librarian-engines-v1","incomplete":incomplete,"engines":results})
        );
    } else if incomplete > 0 {
        println!(
            "Check {incomplete} engine folders. Keep damaged folders aside before importing a verified copy."
        );
    } else {
        println!(
            "Engine files match their inventories. Run doctor --load-engines to check the PDF and OCR sessions."
        );
    }
    Ok(u8::from(incomplete > 0))
}

fn main() -> ExitCode {
    let code = dispatch();
    librarian_native::inference::shutdown();
    code
}

fn dispatch() -> ExitCode {
    if let Some(code) = librarian_native::studio::ink_worker_if_requested() {
        return code;
    }
    if let Some(code) = parse_cmd::serve_if_requested() {
        return code;
    }
    #[cfg(unix)]
    if let Some(code) = librarian_native::studio::supervisor::supervise_if_requested() {
        return code;
    }
    cli_main()
}

#[tokio::main]
async fn cli_main() -> ExitCode {
    let cli = Cli::parse();
    // A broken pipe during a Studio operation can be a failed OCR worker.
    // Only the legacy command paths allow early output cancellation.
    let studio = matches!(&cli.command, Some(Command::Rip(_) | Command::Studio { .. }));
    #[cfg(feature = "chart-evidence")]
    let early_pipe = !studio && !matches!(&cli.command, Some(Command::Charts { .. }));
    #[cfg(not(feature = "chart-evidence"))]
    let early_pipe = !studio;
    let job_errors = cli.job_errors;
    if job_errors
        && (!studio || matches!(&cli.command, Some(Command::Studio { action }) if !action.is_job()))
    {
        studio::job::emit("unsupported_job");
        return ExitCode::FAILURE;
    }
    match run(cli).await {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            if error.is::<ui::SaveExit>() {
                return ExitCode::SUCCESS;
            }
            if early_pipe
                && error
                    .downcast_ref::<io::Error>()
                    .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
            {
                return ExitCode::SUCCESS;
            }
            if job_errors {
                studio::job::emit_error(&error);
                return ExitCode::FAILURE;
            }
            if !studio::job::stderr_unavailable(&error) {
                eprintln!("error: {error:#}");
            }
            ExitCode::FAILURE
        }
    }
}

fn records_input(path: &std::path::Path) -> Result<(std::fs::File, u64)> {
    #[cfg(unix)]
    let file = {
        // Opening a FIFO for reading can block before the regular-file check.
        use rustix::fs::{Mode, OFlags, open};
        let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC;
        std::fs::File::from(open(path, flags, Mode::empty())?)
    };
    #[cfg(not(unix))]
    let file = std::fs::File::open(path)?;
    let metadata = file.metadata()?;
    anyhow::ensure!(metadata.is_file(), "Expected a regular file");
    Ok((file, metadata.len()))
}

fn read_sidecar(path: &std::path::Path) -> Result<Vec<u8>> {
    use librarian_core::records;
    use std::io::Read;
    let (file, len) = records_input(path).context("Cannot open parse layout")?;
    anyhow::ensure!(
        len <= records::MAX_BYTES as u64,
        "Parse layout exceeds 128 MiB"
    );
    let mut bytes = Vec::with_capacity(len as usize + 1);
    file.take(len + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(
        bytes.len() as u64 == len,
        "Layout size changed while reading"
    );
    Ok(bytes)
}

// Report schemas describe bytes produced by the CLI. The default
// deserialization contract requires some lists that we omit when empty.
fn output_schema<T: schemars::JsonSchema>() -> schemars::Schema {
    schemars::generate::SchemaSettings::default()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<T>()
}

// The optional wrapper keeps both v1 location responses byte-compatible.
#[derive(Clone, Copy, Debug, serde::Serialize, schemars::JsonSchema)]
struct Point {
    page: u32,
    x: f64,
    y: f64,
}

fn hit_point(value: &str) -> std::result::Result<Point, &'static str> {
    let err = "Expected a positive page number and two finite display coordinates (PAGE,X,Y)";
    let mut parts = value.split(',').map(str::trim);
    let page: u32 = parts.next().ok_or(err)?.parse().map_err(|_| err)?;
    let x: f64 = parts.next().ok_or(err)?.parse().map_err(|_| err)?;
    let y: f64 = parts.next().ok_or(err)?.parse().map_err(|_| err)?;
    if page == 0 || !x.is_finite() || !y.is_finite() || parts.next().is_some() {
        return Err(err);
    }
    Ok(Point { page, x, y })
}

#[derive(serde::Serialize, schemars::JsonSchema)]
enum SelectionSchema {
    #[serde(rename = "librarian.targets.v1")]
    V1,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
struct PointResult {
    point: Point,
    result: librarian_core::locations::Hit,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
struct Selection<T> {
    schema: SelectionSchema,
    /// The unchanged v1 location report for this source and layout.
    locations: T,
    /// One index per reported page. Match by number.
    targets: Vec<librarian_core::locations::TargetPage>,
    /// Null unless a point was requested.
    hit: Option<PointResult>,
}

fn describe_locations<T: schemars::JsonSchema>(targets: bool) -> schemars::Schema {
    if targets {
        output_schema::<Selection<T>>()
    } else {
        output_schema::<T>()
    }
}

fn emit_locations<T: serde::Serialize>(
    out: impl io::Write,
    locations: T,
    targets: Option<Vec<librarian_core::locations::TargetPage>>,
    point: Option<Point>,
) -> Result<()> {
    use serde::Serialize;
    let mut writer = serde_json::Serializer::with_formatter(out, parse_cmd::Coordinates);
    if let Some(targets) = targets {
        let hit = if let Some(point) = point {
            let page = targets
                .iter()
                .find(|p| p.number == point.page)
                .context("Hit page is absent from the layout")?;
            Some(PointResult {
                point,
                result: page.hit(point.x, point.y),
            })
        } else {
            None
        };
        Selection {
            schema: SelectionSchema::V1,
            locations,
            targets,
            hit,
        }
        .serialize(&mut writer)?;
    } else {
        locations.serialize(&mut writer)?;
    }
    Ok(())
}

async fn run(cli: Cli) -> Result<u8> {
    #[cfg(target_os = "macos")]
    librarian_native::config::read_distribution()?;
    match &cli.command {
        #[cfg(feature = "chart-evidence")]
        Some(Command::Charts { schema: true, .. }) => {
            let mut out = io::BufWriter::new(io::stdout().lock());
            serde_json::to_writer(
                &mut out,
                &output_schema::<librarian_native::studio::LayoutCharts>(),
            )?;
            writeln!(out)?;
            out.flush()?;
            return Ok(0);
        }
        Some(Command::Locate {
            layout,
            image,
            targets,
            hit,
            expect_layout,
            source,
            schema,
        }) => {
            use librarian_core::locations;
            let mut out = io::BufWriter::new(io::stdout().lock());
            if *schema {
                let contract = if *image {
                    describe_locations::<librarian_native::parse::ImageLocations>(*targets)
                } else {
                    describe_locations::<locations::Report>(*targets)
                };
                serde_json::to_writer(&mut out, &contract)?;
            } else {
                let bytes = read_sidecar(layout.as_deref().context("Choose a parse layout")?)?;
                let receipt = expect_layout.as_deref().context("Supply --expect-layout")?;
                let (file, len) = records_input(source.as_deref().context("Supply --source")?)
                    .context("Cannot open original source")?;
                let mut index = targets.then(Vec::new);
                if *image {
                    let report = librarian_native::parse::image_locations(
                        &bytes,
                        receipt,
                        file,
                        len,
                        index.as_mut(),
                    )?;
                    emit_locations(&mut out, report, index, *hit)?;
                } else {
                    let report = locations::locate_pdf(&bytes, receipt, file, len, index.as_mut())
                        .map_err(anyhow::Error::msg)?;
                    emit_locations(&mut out, report, index, *hit)?;
                }
            }
            writeln!(out)?;
            out.flush()?;
            return Ok(0);
        }
        Some(Command::Records {
            layout,
            expect_layout,
            source,
            check_bands,
            check_schedules,
            schema,
        }) => {
            use librarian_core::records;
            use serde::Serialize;
            let mut out = io::BufWriter::new(io::stdout().lock());
            if *schema {
                serde_json::to_writer(&mut out, &output_schema::<records::Report>())?;
            } else {
                let path = layout.as_ref().context("Choose a parse layout")?;
                let bytes = read_sidecar(path)?;
                let original = source
                    .as_ref()
                    .map(|path| records_input(path).context("Cannot open original source"))
                    .transpose()?;
                let report = if *check_schedules {
                    let (file, len) = original.context("Schedule checks require --source")?;
                    let digest = expect_layout
                        .as_deref()
                        .context("Schedule checks require --expect-layout")?;
                    records::check_schedules(&bytes, digest, file, len, *check_bands)
                        .map_err(anyhow::Error::msg)?
                } else {
                    let read = if *check_bands {
                        records::check_bands
                    } else {
                        records::project
                    };
                    let mut report =
                        read(&bytes, expect_layout.as_deref()).map_err(anyhow::Error::msg)?;
                    if let Some((file, len)) = original {
                        records::verify_source(&mut report, file, len)
                            .map_err(anyhow::Error::msg)?;
                    }
                    report
                };
                report.serialize(&mut serde_json::Serializer::with_formatter(
                    &mut out,
                    parse_cmd::Coordinates,
                ))?;
            }
            writeln!(out)?;
            out.flush()?;
            return Ok(0);
        }
        Some(Command::Gui { pipe }) => {
            gui::run(cli.library, cli.config, *pipe).await?;
            return Ok(0);
        }
        Some(Command::GuiWorker) => {
            gui::library::worker().await?;
            return Ok(0);
        }
        _ => {}
    }
    let mut location = match cli.library {
        Some(root) => librarian_native::profile::Location::for_root(if root.is_absolute() {
            root
        } else {
            std::env::current_dir()?.join(root)
        }),
        None => librarian_native::profile::Location::active()?,
    };
    if let Some(path) = cli.config {
        location.config = if path.is_absolute() {
            path
        } else {
            std::env::current_dir()?.join(path)
        };
    }
    let root = location.root.clone();
    let config_path = location.config.clone();
    let command = cli.command.unwrap_or(Command::Tui);
    match command {
        Command::Engines {
            action: EngineCommand::Verify { structure, careful },
        } => return check_engines(&root, structure, careful, cli.json),
        Command::Engines {
            action: EngineCommand::List,
        } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&librarian_native::assets::defaults()?)?
            );
            return Ok(0);
        }
        #[cfg(feature = "chart-evidence")]
        Command::Charts {
            layout,
            expect_layout,
            source,
            page,
            experimental_series,
            review_markdown,
            pdfium,
            ..
        } => {
            let bytes = read_sidecar(layout.as_deref().context("Choose a parse layout")?)?;
            let report = librarian_native::studio::LayoutCharts::inspect(
                &root,
                pdfium.as_deref(),
                &bytes,
                expect_layout.as_deref().context("Supply --expect-layout")?,
                source.as_deref().context("Supply --source")?,
                &page,
                experimental_series,
            )?;
            let mut out = io::BufWriter::new(io::stdout().lock());
            if review_markdown {
                out.write_all(report.review_markdown()?.as_bytes())?;
            } else {
                serde_json::to_writer(&mut out, &report)?;
                writeln!(out)?;
            }
            out.flush()?;
            return Ok(if report.complete { 0 } else { 2 });
        }
        Command::Rip(args) => return args.run(&root, cli.json, cli.job_errors).await,
        Command::Studio { action } => return action.run(&root, cli.json).await,
        Command::Prompts { ref role } => {
            use librarian_core::editorial;
            let roles = [
                (
                    "copyeditor",
                    editorial::COPYEDITOR_VERSION,
                    editorial::COPYEDITOR,
                ),
                ("reviewer", editorial::REVIEWER_VERSION, editorial::REVIEWER),
                (
                    "protocol",
                    "editorial-protocol-v2",
                    editorial::contract::PROTOCOL,
                ),
                ("edit", "editor-edit-v1", librarian_core::editor::EDIT_V1),
                ("check", "editor-check-v1", librarian_core::editor::CHECK_V1),
                (
                    "transcript-edit",
                    "editor-edit-v2",
                    librarian_core::editor::EDIT,
                ),
                (
                    "transcript-check",
                    "editor-check-v2",
                    librarian_core::editor::CHECK,
                ),
                ("survey", "editor-survey-v1", librarian_core::editor::SURVEY),
                ("brief", "editor-brief-v1", librarian_core::editor::BRIEF),
            ];
            if let Some(name) = role {
                let (_, version, text) = roles
                    .iter()
                    .find(|(r, v, _)| r == name || v == name)
                    .context(
                        "Role must be copyeditor, reviewer, protocol, edit, check, transcript-edit, transcript-check, survey or brief",
                    )?;
                if cli.json {
                    println!(
                        "{}",
                        serde_json::json!({"version":version,"sha256":editorial::contract::digest(text),"text":text})
                    );
                } else {
                    print!("{text}");
                }
            } else {
                println!("{}",serde_json::to_string_pretty(&roles.iter().map(|(role,version,text)|serde_json::json!({"role":role,"version":version,"sha256":editorial::contract::digest(text)})).collect::<Vec<_>>())?);
            }
            return Ok(0);
        }
        Command::Parse {
            ref source,
            ref output,
            create_output,
            recursive,
            furniture,
            page_markers,
            plain,
            link_labels,
            words,
            ocr,
            ocr_language,
            ref llama_server,
            structure,
            jobs,
            worker_memory_mib,
            timeout,
            replace,
            ref pdfium,
        } => {
            let tesseract = ocr == Some(OcrEffort::Tesseract);
            let language = match (ocr, ocr_language) {
                (_, Some(_)) if !tesseract => bail!("Use --ocr-language with --ocr=tesseract"),
                (Some(_), packs) if tesseract => {
                    let configured = match packs {
                        Some(names) => names.as_str().to_owned(),
                        None => parse_cmd::configured_language(&config_path)?,
                    };
                    Some(parse_cmd::installed_packs(&configured)?)
                }
                (Some(_), _) => Some(parse_cmd::configured_language(&config_path)?),
                (None, _) => None,
            };
            let mut options = if plain {
                librarian_core::layout::RenderOptions::plain()
            } else {
                librarian_core::layout::RenderOptions::default()
            };
            options.furniture |= furniture;
            options.page_markers = page_markers;
            options.link_labels = link_labels;
            return parse_cmd::run(parse_cmd::Request {
                root: &root,
                source,
                output: output.as_deref(),
                create_output,
                recursive,
                options,
                words,
                ocr: language.as_deref(),
                tesseract,
                selective: matches!(ocr, Some(OcrEffort::Selective | OcrEffort::Multilingual)),
                multilingual: ocr == Some(OcrEffort::Multilingual),
                scan_layers: ocr == Some(OcrEffort::ScanLayers),
                server: llama_server.as_deref(),
                careful: parse_cmd::Careful {
                    lines: ocr == Some(OcrEffort::Careful),
                    tables: structure == Some(StructureScope::Careful),
                },
                structure: structure.map(|scope| match scope {
                    StructureScope::Routed => librarian_native::parse::Scope::Routed,
                    StructureScope::All | StructureScope::Careful => {
                        librarian_native::parse::Scope::Every
                    }
                }),
                pdfium: pdfium.as_deref(),
                json: cli.json,
                jobs: jobs.map(usize::from),
                worker_memory: worker_memory_mib.map(|mib| u64::from(mib) << 20),
                patience: timeout,
                replace,
                stop: None,
            });
        }
        Command::Convert { source, output } => {
            let doc = convert_file(&source)?;
            if let Some(path) = output {
                write_new_markdown(&path, &doc.markdown)?;
                eprintln!("Wrote {}", path.display());
            } else {
                io::stdout().lock().write_all(doc.markdown.as_bytes())?;
            }
            return Ok(0);
        }
        Command::Inspect { source } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&convert_file(&source)?.stats)?
            );
            return Ok(0);
        }
        Command::Setup => {
            setup::configure(location)?;
            return Ok(0);
        }
        // The terminal interface establishes the workspace itself, so the
        // folder is not created before the owner has chosen it.
        Command::Tui => {
            terminal::run(&root, &config_path)?;
            return Ok(0);
        }
        Command::Status { watch: true } if !cli.json => {
            terminal::run(&root, &config_path)?;
            return Ok(0);
        }
        Command::SetupVerify => {
            let result = async {
                let config = Config::load(&config_path)?;
                librarian_native::catalog::verify(&config, &root).await
            }
            .await;
            return match result {
                Ok(report) => {
                    println!("{}", serde_json::to_string(&report)?);
                    Ok(0)
                }
                Err(error) => {
                    println!("{}", serde_json::json!({"error":format!("{error:#}")}));
                    Ok(1)
                }
            };
        }
        Command::Config { action } => {
            configure(action, &config_path)?;
            return Ok(0);
        }
        Command::Review { job } => {
            let output = Library::open_for_review(&root)
                .and_then(|library| review_output(&library, job, cli.json))
                .map_err(|error| anyhow::Error::msg(ui::clean(&format!("{error:#}"))))?;
            writeln!(io::stdout().lock(), "{output}")?;
            return Ok(0);
        }
        _ => {}
    }
    let library = Library::open(&root)?;
    match command {
        Command::Clean {
            source,
            output,
            recursive,
            create_output,
            extract_only,
            transcript,
            no_vision,
            body_only,
            queue_only,
        } => {
            let mut config = Config::load(&config_path)?;
            if transcript {
                anyhow::ensure!(
                    config.processing.pipeline == "fast" && config.processing.edit,
                    "--transcript requires the fast pipeline with copyediting enabled"
                );
                config.processing.transcript = true;
            }
            if extract_only {
                config.processing.edit = false;
                config.processing.classify = false;
                config.processing.vision = false;
            }
            if no_vision {
                config.processing.vision = false;
            }
            if body_only {
                config.output.frontmatter = false;
                config.output.title = false;
                config.output.summary = false;
                config.output.page_markers = false;
                config.output.review_notes = false;
            }
            let (source, output, create_output) = setup::paths(source, output, create_output)?;
            let jobs = pipeline::queue(
                &library,
                &source,
                &output,
                &config,
                recursive,
                create_output,
            )?;
            if cli.json {
                println!(
                    "{}",
                    serde_json::json!({"queued":jobs,"destination":output})
                );
            } else {
                eprintln!("==> Queued {} file(s) → {}", jobs.len(), output.display());
            }
            if !queue_only {
                worker(&library, &config_path, cli.json, false).await?;
                return result_code(&library, &jobs);
            }
        }
        Command::Run { quiet } => {
            let jobs = library
                .jobs(100000)?
                .iter()
                .filter(|j| matches!(j.status.as_str(), "queued" | "running"))
                .map(|j| j.id)
                .collect::<Vec<_>>();
            worker(&library, &config_path, cli.json, quiet).await?;
            return result_code(&library, &jobs);
        }
        Command::Status { .. } => {
            println!("{}", serde_json::to_string_pretty(&library.jobs(1000)?)?);
        }
        Command::Pause { id } => {
            let n = library.control(id, "pause")?;
            println!("{}", serde_json::json!({"paused":n}));
        }
        Command::Cancel { id } => {
            let n = library.control(id, "cancel")?;
            println!("{}", serde_json::json!({"cancelled":n}));
        }
        Command::Budget {
            id,
            max_requests,
            max_generated_tokens,
            max_cost,
            resume,
            start,
        } => {
            use librarian_native::budget;
            let change = budget::Amendment {
                max_requests,
                max_generated_tokens,
                max_cost,
            };
            if (resume || start) && change.is_empty() {
                bail!("Name the ceiling to raise, for example --max-requests N, with --resume");
            }
            if !change.is_empty() {
                // Naming a ceiling on the command line is the authorization.
                budget::amend(&library, id, &change, "from the command line")?;
            }
            let resumed = if resume || start {
                Some(budget::resume(&library, Some(id))?.resumed)
            } else {
                None
            };
            let state = budget::state(&library, id)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "explanation": if state.exhausted.is_empty() {
                        "No ceiling stops the next request.".to_owned()
                    } else {
                        budget::explain(&state)
                    },
                    "state": state,
                    "amendments": budget::amendments(&library, id)?,
                    "resumed": resumed,
                }))?
            );
            if start {
                worker(&library, &config_path, cli.json, false).await?;
                return result_code(&library, &[id]);
            }
        }
        Command::Resume { id, start } => {
            let outcome = librarian_native::budget::resume(&library, id)?;
            let blocked: Vec<_> = outcome
                .blocked
                .iter()
                .map(|state| {
                    serde_json::json!({
                        "job": state.job,
                        "reason": librarian_native::budget::explain(state),
                        "next": format!(
                            "librarian budget {} --{} N --resume",
                            state.job,
                            state.exhausted[0].key().replace('_', "-")
                        ),
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::json!({"resumed":outcome.resumed,"blocked":blocked})
            );
            for state in &outcome.blocked {
                eprintln!(
                    "Job {} was not resumed. {} Raise the ceiling with: librarian budget {} --{} N --resume",
                    state.job,
                    librarian_native::budget::explain(state),
                    state.job,
                    state.exhausted[0].key().replace('_', "-")
                );
            }
            if id.is_some() && !outcome.blocked.is_empty() {
                return Ok(1);
            }
            if start {
                let jobs = library
                    .jobs(100000)?
                    .into_iter()
                    .filter(|j| matches!(j.status.as_str(), "queued" | "running"))
                    .map(|j| j.id)
                    .collect::<Vec<_>>();
                worker(&library, &config_path, cli.json, false).await?;
                return result_code(&library, &jobs);
            }
        }
        Command::Retry { id, start } => {
            let config = Config::load(&config_path)?;
            let new_id = pipeline::retry(&library, id, &config)?;
            println!("{}", serde_json::json!({"queued":new_id,"retry_of":id}));
            if start {
                worker(&library, &config_path, cli.json, false).await?;
                return result_code(&library, &[new_id]);
            }
        }
        Command::Search { query, limit } => {
            let results = library.search(&query, limit)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else {
                for hit in results {
                    println!(
                        "#{} · block {} · {}\n{}\n",
                        hit["job"],
                        hit["block"],
                        hit["title"].as_str().unwrap_or(""),
                        hit["snippet"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Command::Passage {
            job,
            block,
            find,
            cell,
            open_original,
            source_image,
            cell_image,
            open_image,
        } => {
            use librarian_native::passage::{ImageTarget, image_path};
            let mut result = library.passage_at(job, block, find.as_deref(), cell)?;
            if let Some(target) = source_image
                .map(ImageTarget::Source)
                .or_else(|| cell_image.map(ImageTarget::Cell))
            {
                result.image_path = Some(image_path(&library, &result, target)?);
            }
            if let Some(path) = result.image_path.as_ref().filter(|_| open_image) {
                passage::open_file(path)?;
            }
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&result)?);
            } else {
                println!(
                    "#{} · block {} · {}\n\n{}\n\n{}",
                    result.job,
                    result.block,
                    result.title,
                    result.markdown,
                    passage::source_text(&result)
                );
            }
            if open_original {
                passage::open_file(&library.original_path(job)?)?;
            }
        }
        Command::Changes { id } => {
            library.job(id)?;
            let report = librarian_native::fast::report(&library, id)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", librarian_native::fast::report_text(&report));
            }
        }
        Command::Show { id } => {
            let job = library.job(id)?;
            let metadata = if job.document.is_some() {
                Some(librarian_native::export::metadata(&library, id)?)
            } else {
                None
            };
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"job":job,"metadata":metadata,"editorial":librarian_native::editorial::progress(&library,id)?,"events":library.events(Some(id),100)?})
                )?
            );
        }
        Command::Prepare { source } => {
            let mut config = Config::load(&config_path)?;
            config.processing.pipeline = "editorial".into();
            config.processing.prepare_only = true;
            config.processing.edit = false;
            config.processing.vision = false;
            config.processing.classify = false;
            let destination = library.root.join("prepared");
            let jobs = pipeline::queue(&library, &source, &destination, &config, false, true)?;
            println!(
                "{}",
                serde_json::json!({"queued":jobs,"mode":"page images and local OCR only"})
            );
            worker(&library, &config_path, cli.json, false).await?;
            return result_code(&library, &jobs);
        }
        Command::Pages { id, page } => {
            let mut query=library.db.prepare("SELECT page,image,native,ocr,reading,cleaned FROM editorial_pages WHERE job=? AND (? IS NULL OR page=?) ORDER BY page")?;
            let rows=query.query_map(sql_params![id,page,page],|r|{
                let number:i64=r.get(0)?;let image:String=r.get(1)?;let native:String=r.get(2)?;
                let ocr:Option<String>=r.get(3)?;let reading:Option<String>=r.get(4)?;let cleaned:Option<String>=r.get(5)?;
                Ok(if page.is_some(){serde_json::json!({"page":number,"A_image":image,"native":native,"B_ocr":ocr.and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok()),"C_visual":reading,"copyeditor":cleaned})}
                else{serde_json::json!({"page":number,"image":image,"native_bytes":native.len(),"ocr_done":ocr.is_some(),"visual_done":reading.is_some(),"copyedit_done":cleaned.is_some()})})
            })?.collect::<Result<Vec<_>,_>>()?;
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::Editorial { id } => println!(
            "{}",
            serde_json::to_string_pretty(&librarian_native::editorial::v2::inspect(&library, id)?)?
        ),
        Command::Feedback {
            id,
            segment,
            replacement,
            reason,
        } => {
            let text = std::fs::read_to_string(&replacement)
                .with_context(|| format!("Read expert correction {}", replacement.display()))?;
            let record =
                librarian_native::editorial::v2::feedback(&library, id, &segment, &text, &reason)?;
            println!(
                "{}",
                serde_json::json!({"feedback_id":record,"job":id,"segment":segment,"publication_changed":false})
            );
        }
        Command::Catalog => {
            let mut query=library.db.prepare("SELECT j.id,j.source,j.output,j.status,m.payload,a.class,a.sequence FROM jobs j LEFT JOIN job_metadata m ON m.job=j.id LEFT JOIN accessions a ON a.job=j.id WHERE j.status IN ('complete','needs_review') ORDER BY COALESCE(a.class,''),j.id")?;
            let rows=query.query_map([],|r|{let metadata:Option<String>=r.get(4)?;Ok(serde_json::json!({"job":r.get::<_,i64>(0)?,"source":r.get::<_,String>(1)?,"output":r.get::<_,Option<String>>(2)?,"status":r.get::<_,String>(3)?,"metadata":metadata.and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok()),"class":r.get::<_,Option<String>>(5)?,"sequence":r.get::<_,Option<i64>>(6)?}))})?.collect::<Result<Vec<_>,_>>()?;
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Command::Stats => {
            let mut query=library.db.prepare("SELECT status,count(*),sum(requests),sum(input_tokens),sum(output_tokens) FROM jobs GROUP BY status")?;
            let statuses=query.query_map([],|r|Ok(serde_json::json!({"status":r.get::<_,String>(0)?,"documents":r.get::<_,i64>(1)?,"requests":r.get::<_,i64>(2)?,"input_tokens":r.get::<_,i64>(3)?,"output_tokens":r.get::<_,i64>(4)?})))?.collect::<Result<Vec<_>,_>>()?;
            let mut query = library
                .db
                .prepare("SELECT class,count(*) FROM accessions GROUP BY class ORDER BY class")?;
            let categories=query.query_map([],|r|Ok(serde_json::json!({"class":r.get::<_,String>(0)?,"documents":r.get::<_,i64>(1)?})))?.collect::<Result<Vec<_>,_>>()?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"statuses":statuses,"categories":categories})
                )?
            );
        }
        Command::Print { id } => {
            let job = library.job(id)?;
            let path = job.output.context("Job has no published output")?;
            let mut file = std::fs::File::open(path)?;
            io::copy(&mut file, &mut io::stdout().lock())?;
        }
        Command::Export {
            id,
            format,
            output,
            create_output,
        } => {
            librarian_native::studio::check_output_folder(&output)?;
            if !output.try_exists()? {
                if create_output {
                    std::fs::create_dir_all(&output)?;
                } else {
                    bail!("Destination is missing; pass --create-output");
                }
            }
            let config = Config::load(&config_path)?;
            let receipt = librarian_native::export::edition::export(
                &library,
                id,
                format,
                &output,
                &config.output,
            )?;
            if cli.json {
                println!("{}", serde_json::to_string(&receipt)?);
            } else {
                println!("{}", receipt.path.display());
            }
        }
        Command::Doctor { load_engines } => {
            let config = Config::load(&config_path)?;
            let engines = librarian_native::assets::defaults()?;
            if load_engines {
                librarian_native::assets::load_engines(&library.root.join("engines"))?;
            }
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &serde_json::json!({"library":library.root,"config":config_path,"platform":format!("{}-{}",std::env::consts::OS,std::env::consts::ARCH),"provider":config.provider.kind,"model_configured":!config.provider.model.is_empty(),"credential_storage":config.provider.credential.as_ref().map(|r|if r.session_only{"session"}else{"system"}),"credential_environment_present":!config.provider.key_env.is_empty()&&std::env::var_os(&config.provider.key_env).is_some(),"engines":engines,"engine_sessions_loaded":load_engines,"office_renderer":librarian_native::editorial::pages::office_executable(&library.root,&config)})
                )?
            );
        }
        Command::Engines {
            action: EngineCommand::Install { structure, careful },
        } => {
            let pb = indicatif::ProgressBar::new_spinner();
            pb.set_style(indicatif::ProgressStyle::with_template(
                "{spinner:.cyan} {msg} [{bar:30.cyan/blue}] {bytes}/{total_bytes}",
            )?);
            let folders = engine_folders(structure, careful);
            librarian_native::assets::install_selected(
                &library.root.join("engines"),
                &folders,
                |name, done, total| {
                    pb.set_message(name.to_owned());
                    if let Some(n) = total {
                        pb.set_length(n);
                    }
                    pb.set_position(done);
                },
            )
            .await?;
            pb.finish_with_message("PDF/OCR engines installed");
        }
        _ => unreachable!(),
    }
    Ok(0)
}

fn review_output(library: &Library, job: i64, json: bool) -> Result<String> {
    let report = librarian_native::export::review::report(library, job)?;
    if json {
        return Ok(serde_json::to_string_pretty(&report)?);
    }
    Ok(report.text())
}

/// The command line starts the worker whatever the state of the connection
/// check, because a key supplied in the environment has no record. It says so
/// when queued work calls a model and the workspace's provider is not verified.
fn provider_notice(library: &Library, config_path: &std::path::Path) {
    use librarian_native::profile::{Ai, Location, ai_state};
    let Ok(jobs) = library.jobs(100_000) else {
        return;
    };
    let needs_model = jobs
        .iter()
        .filter(|j| matches!(j.status.as_str(), "queued" | "running"))
        .filter_map(|j| library.config(j.id).ok())
        .any(|c| c.processing.edit || c.processing.classify || c.processing.vision);
    let Ok(config) = Config::load(config_path) else {
        return;
    };
    let location = Location {
        root: library.root.clone(),
        config: config_path.to_owned(),
    };
    let state = match ai_state(&location, &config) {
        Ai::Ready | Ai::NotNeeded => return,
        Ai::NotConnected => "no provider, key or model is configured",
        Ai::KeyMissing => "the key was kept for one session and is not present",
        Ai::Unverified => {
            "the provider has not passed a connection check with its present settings"
        }
    };
    if needs_model {
        eprintln!(
            "Notice: {state}. Queued work that calls a model may fail at its first request; its committed work is kept. `librarian tui` checks the connection under Setup."
        );
    }
}

async fn worker(
    library: &Library,
    config_path: &std::path::Path,
    json: bool,
    quiet: bool,
) -> Result<()> {
    if !quiet {
        provider_notice(library, config_path);
    }
    let started = librarian_native::store::now();
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    let signal_root = library.root.clone();
    let handler = tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        signal.store(true, Ordering::Relaxed);
        if let Ok(library) = Library::open(&signal_root) {
            let _ = library.control(None, "pause");
        }
    });
    let progress = if !quiet && !json && io::stderr().is_terminal() {
        Some(terminal::Progress::start(
            library.root.clone(),
            stop.clone(),
        )?)
    } else {
        None
    };
    let result = pipeline::run_queue(library, stop.clone()).await;
    stop.store(true, Ordering::Relaxed);
    handler.abort();
    if let Some(progress) = progress {
        progress.finish();
    }
    result?;
    if !quiet {
        for job in library
            .jobs(1000)?
            .into_iter()
            .rev()
            .filter(|j| j.updated >= started)
        {
            if json {
                println!("{}", serde_json::to_string(&job)?);
            } else {
                eprintln!(
                    "{} #{} {}{}",
                    match job.status.as_str() {
                        "complete" => "✓",
                        "needs_review" => "!",
                        "failed" => "✗",
                        _ => "·",
                    },
                    job.id,
                    job.status,
                    job.output
                        .map(|p| format!(" → {p}"))
                        .or_else(|| job.error.map(|s| format!(" — {s}")))
                        .unwrap_or_default()
                );
            }
        }
    }
    Ok(())
}
fn result_code(library: &Library, ids: &[i64]) -> Result<u8> {
    let mut code = 0;
    for id in ids {
        let job = library.job(*id)?;
        if matches!(job.status.as_str(), "failed" | "budget_exhausted") {
            return Ok(1);
        }
        if job.status == "needs_review" {
            code = 2;
        }
        if matches!(job.status.as_str(), "paused" | "cancelled") {
            code = 3;
        }
    }
    Ok(code)
}

fn configure(action: ConfigCommand, path: &std::path::Path) -> Result<()> {
    match action {
        ConfigCommand::Path => println!("{}", path.display()),
        ConfigCommand::Show => println!("{}", toml::to_string_pretty(&Config::load(path)?)?),
        ConfigCommand::Schema => println!(
            "{}",
            serde_json::to_string_pretty(&schemars::schema_for!(Config))?
        ),
        ConfigCommand::Reset => {
            let backup =
                path.with_extension(format!("toml.backup-{}", librarian_native::store::now()));
            if Config::check_target(path)? {
                let mut source = std::fs::File::open(path)?;
                let mut copy = tempfile::NamedTempFile::new_in(
                    path.parent().context("Missing configuration folder")?,
                )?;
                std::io::copy(&mut source, &mut copy)?;
                librarian_native::persist_new(copy, &backup).with_context(|| {
                    format!(
                        "Cannot reserve backup {}. Configuration unchanged",
                        backup.display()
                    )
                })?;
            }
            Config::default().save(path)?;
            println!("Wrote {}", path.display());
        }
        ConfigCommand::Set { key, value } => {
            Config::check_target(path)?;
            let mut config = serde_json::to_value(Config::load(path)?)?;
            let mut current = &mut config;
            let parts: Vec<_> = key.split('.').collect();
            for part in &parts[..parts.len() - 1] {
                current = current
                    .get_mut(*part)
                    .with_context(|| format!("Unknown configuration section {part}"))?;
            }
            let field = parts.last().context("Missing key")?;
            let object = current
                .as_object_mut()
                .context("Configuration section is not an object")?;
            if !object.contains_key(*field)
                && !key.starts_with("taxonomy.")
                && !key.starts_with("output.fields.")
                && !key.starts_with("processing.glossary.")
            {
                bail!("Unknown configuration field {key}");
            }
            let string_field = object.get(*field).is_some_and(serde_json::Value::is_string)
                || matches!(
                    key.as_str(),
                    "processing.classification_override" | "processing.office_renderer"
                );
            let parsed = if string_field && value != "null" {
                serde_json::Value::String(serde_json::from_str::<String>(&value).unwrap_or(value))
            } else {
                serde_json::from_str(&value).unwrap_or(serde_json::Value::String(value))
            };
            object.insert((*field).into(), parsed);
            let config: Config = serde_json::from_value(config)?;
            config.save(path)?;
            println!("Updated {key}");
        }
        ConfigCommand::Edit => {
            if !Config::check_target(path)? {
                Config::default().save(path)?;
            }
            let editor = std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| {
                    if cfg!(windows) {
                        "notepad".into()
                    } else {
                        "vi".into()
                    }
                });
            let mut args = editor.split_whitespace();
            let program = args.next().context("Empty editor command")?;
            let status = std::process::Command::new(program)
                .args(args)
                .arg(path)
                .status()?;
            if !status.success() {
                bail!("Editor exited unsuccessfully");
            }
            Config::load(path)?;
            println!("Configuration saved");
        }
    }
    Ok(())
}
