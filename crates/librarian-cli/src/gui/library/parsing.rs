use super::{
    Workspace, clipped, decode, empty,
    imports::{self, Plan},
    reader, token,
};
use crate::parse_cmd::{self, Outcome, Parsed};
use anyhow::{Context, Result, bail, ensure};
use librarian_core::layout::{PageSummary, Rect, RenderOptions, Route};
use librarian_native::profile;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Serialize)]
struct Progress {
    task: String,
    status: &'static str,
    done: usize,
    total: usize,
    message: String,
    result: Option<String>,
    error: Option<String>,
}

pub(super) struct Task {
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    plan: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Poll {
    task: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    key: String,
    file: usize,
    #[serde(default)]
    offset: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    key: String,
    file: usize,
    page: u32,
}

#[derive(Deserialize)]
struct Layout {
    summary: Summary,
    markdown_blake3: String,
    document: Document,
}

#[derive(Deserialize)]
struct Summary {
    source: PathBuf,
    pages: u32,
}

#[derive(Deserialize)]
struct Document {
    pages: Vec<PageSummary>,
    routing: Vec<Route>,
    elements: Vec<Element>,
}

#[derive(Serialize, Deserialize)]
struct Element {
    #[serde(skip_serializing)]
    page: u32,
    id: String,
    role: String,
    level: Option<u8>,
    text: String,
    bbox: Rect,
}

fn history(root: &Path) -> Result<Vec<Outcome>> {
    let path = root.join("parse-history.json");
    if !path.try_exists()? {
        return Ok(Vec::new());
    }
    let file = reader::regular_file(&path)?;
    ensure!(
        file.metadata()?.len() <= 128 * 1024 * 1024,
        "The parse history is too large to open safely"
    );
    let mut outcomes: Vec<Outcome> = serde_json::from_reader(BufReader::new(file))
        .context("Cannot read parse-history.json. Existing history was preserved.")?;
    outcomes.truncate(20);
    Ok(outcomes)
}

fn key(workspace: &str, outcome: &Outcome) -> Result<String> {
    let identity = serde_json::to_vec(&(
        workspace,
        &outcome.destination,
        (outcome.seconds * 1e6).round() as u64,
        outcome.skipped,
        outcome
            .files
            .iter()
            .map(|f| (&f.source, &f.markdown, &f.json, f.pages, f.words))
            .collect::<Vec<_>>(),
        &outcome.failures,
    ))?;
    Ok(blake3::hash(&identity).to_hex().to_string())
}

fn summary(w: &Workspace, outcome: &Outcome) -> Result<Value> {
    let key = key(&w.key, outcome)?;
    let available = readable(w, outcome, &key);
    Ok(
        json!({"key":key,"available":available,"destination":available.then_some(&outcome.destination),"files":outcome.files.len(),
        "pages":outcome.pages(),"failures":outcome.failures.len(),"skipped":outcome.skipped,"seconds":outcome.seconds}),
    )
}

fn lookup(w: &Workspace, requested: &str) -> Result<Outcome> {
    for outcome in history(&w.library.root)? {
        if key(&w.key, &outcome)? == requested {
            ensure!(
                readable(w, &outcome, requested),
                "Open the launch or active profile to inspect external PDF history, or parse the original PDF again."
            );
            return Ok(outcome);
        }
    }
    bail!("This parse is no longer in the history. Refresh earlier results.")
}

fn readable(w: &Workspace, outcome: &Outcome, requested: &str) -> bool {
    w.trusted
        || w.parses
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(requested)
        || outcome.destination.as_ref().is_some_and(|d| {
            d.starts_with(&w.library.root) && d.canonicalize().is_ok_and(|actual| actual == *d)
        })
}

fn with_progress(progress: &Mutex<Progress>, f: impl FnOnce(&mut Progress)) {
    let mut state = progress.lock().unwrap_or_else(|p| p.into_inner());
    f(&mut state);
}

fn execute(
    plan: Plan,
    root: &Path,
    engine_root: &Path,
    workspace: &str,
    progress: &Mutex<Progress>,
    stop: &AtomicBool,
) -> Result<String> {
    let mut options = if plan.options.plain {
        RenderOptions::plain()
    } else {
        RenderOptions::default()
    };
    options.furniture |= plan.options.furniture;
    options.page_markers = plan.options.page_markers;
    let source = plan
        .files
        .first()
        .context("Select at least one PDF")?
        .path
        .clone();
    let request = parse_cmd::Request {
        root: engine_root,
        source: &source,
        output: Some(&plan.destination),
        create_output: false,
        recursive: false,
        options,
        words: plan.options.words,
        pdfium: None,
        ocr: plan
            .options
            .ocr
            .then_some(&plan.config.processing.ocr_language),
        json: false,
        stop: Some(stop),
    };
    let files = plan.files.into_iter().map(|f| f.path).collect();
    let outcome = parse_cmd::execute_selected(
        &request,
        Some(files),
        |message| with_progress(progress, |p| p.message = clipped(message, 4096)),
        |_| with_progress(progress, |p| p.done += 1),
    )?;
    let result = key(workspace, &outcome)?;
    let mut previous = history(root)?;
    previous.insert(0, outcome);
    previous.truncate(20);
    profile::write_json(&root.join("parse-history.json"), &previous)
        .context("Files were processed but the parse history could not be saved")?;
    Ok(result)
}

impl Task {
    pub(super) fn active(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    fn start(w: &Workspace, plan: Plan) -> Result<Self> {
        let progress = Arc::new(Mutex::new(Progress {
            task: token(),
            status: "running",
            done: 0,
            total: plan.files.len(),
            message: "Opening the PDF engine".into(),
            result: None,
            error: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let state = progress.clone();
        let flag = stop.clone();
        let workspace = w.key.clone();
        let root = w.library.root.clone();
        let engine_root = w.library.engine_root().to_owned();
        let completed = w.parses.clone();
        let thread = std::thread::Builder::new()
            .name("librarian-parse".into())
            .spawn(move || {
                let result = execute(plan, &root, &engine_root, &workspace, &state, &flag);
                with_progress(&state, |p| match result {
                    Ok(key) => {
                        completed
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(key.clone());
                        p.status = "finished";
                        p.result = Some(key);
                        p.message = if p.done < p.total {
                            "Stopped after the current file"
                        } else {
                            "Parsing finished"
                        }
                        .into();
                    }
                    Err(error) => {
                        p.status = "failed";
                        p.message = "Parsing stopped".into();
                        p.error = Some(clipped(&error.to_string(), 4096));
                    }
                });
            })?;
        Ok(Self {
            progress,
            stop,
            thread: Some(thread),
        })
    }

    fn snapshot(&mut self, task: Option<&str>, stop: bool) -> Result<Value> {
        if !self.active()
            && let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            with_progress(&self.progress, |p| {
                p.status = "failed";
                p.error = Some("The PDF worker could not finish the current file".into());
            });
        }
        let mut progress = self.progress.lock().unwrap_or_else(|p| p.into_inner());
        ensure!(
            task.is_none_or(|key| key == progress.task),
            "A different parse task is selected"
        );
        if stop && progress.status == "running" {
            self.stop.store(true, Ordering::Relaxed);
            progress.status = "stopping";
            progress.message = "Finishing the current file".into();
        }
        Ok(serde_json::to_value(&*progress)?)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn output_paths(record: &Parsed, folder: Option<&Path>) -> Result<(PathBuf, PathBuf)> {
    let folder = folder.context("No parse destination recorded")?;
    ensure!(
        folder.is_absolute() && folder.canonicalize()? == folder,
        "The parse folder changed"
    );
    let stem = record
        .source
        .file_stem()
        .and_then(|s| s.to_str())
        .context("Invalid PDF result name")?;
    let markdown = folder.join(format!("{stem}.md"));
    let json = folder.join(format!("{stem}.layout.json"));
    ensure!(
        record.markdown.as_ref() == Some(&markdown) && record.json.as_ref() == Some(&json),
        "The saved PDF output names do not match this result"
    );
    Ok((markdown, json))
}

fn checked_files(outcome: &Outcome, index: usize) -> Result<(&Parsed, Layout, std::fs::File)> {
    let record = outcome
        .files
        .get(index)
        .context("Choose a successful PDF result")?;
    let (markdown, json) = output_paths(record, outcome.destination.as_deref())?;
    let file = reader::regular_file(&json)?;
    ensure!(
        file.metadata()?.len() <= 512 * 1024 * 1024,
        "Open the large layout file directly"
    );
    let layout: Layout = serde_json::from_reader(BufReader::new(file))
        .context("Cannot read the recorded PDF layout")?;
    ensure!(
        layout.summary.source == record.source && layout.summary.pages == record.pages,
        "The PDF layout has changed"
    );
    let file = reader::verified_file(&markdown, &layout.markdown_blake3)?;
    Ok((record, layout, file))
}

fn page(w: &Workspace, args: Page) -> Result<Value> {
    let outcome = lookup(w, &args.key)?;
    let (record, layout, _) = checked_files(&outcome, args.file)?;
    let p = layout
        .document
        .pages
        .iter()
        .find(|p| p.number == args.page)
        .context("Choose a valid PDF page")?;
    let reasons = layout
        .document
        .routing
        .iter()
        .filter(|r| r.page == args.page)
        .flat_map(|r| r.reasons.iter())
        .collect::<Vec<_>>();
    let elements = layout
        .document
        .elements
        .into_iter()
        .filter(|element| element.page == args.page)
        .collect::<Vec<_>>();
    Ok(
        json!({"page":p.number,"pages":record.pages,"width":p.width,"height":p.height,"words":p.words,
        "tier":p.tier,"reasons":reasons,"elements":elements}),
    )
}

pub(super) fn request(
    w: &Workspace,
    pending: &mut Option<Plan>,
    task: &mut Option<Task>,
    action: &str,
    params: Value,
) -> Result<Value> {
    match action {
        "parse" => {
            let args: Start = decode(params)?;
            ensure!(
                !task.as_ref().is_some_and(Task::active),
                "A PDF parse is already running"
            );
            let plan = imports::consume(w, pending, &args.plan, true)?;
            let mut next = Task::start(w, plan)?;
            let value = next.snapshot(None, false)?;
            *task = Some(next);
            Ok(value)
        }
        "parse_status" | "parse_stop" => {
            let args: Poll = decode(params)?;
            task.as_mut()
                .context("No PDF task is running")?
                .snapshot(Some(&args.task), action == "parse_stop")
        }
        "parse_history" => {
            empty(&params)?;
            let items = history(&w.library.root)?
                .iter()
                .map(|o| summary(w, o))
                .collect::<Result<Vec<_>>>()?;
            let active = task
                .as_mut()
                .filter(|t| t.active())
                .map(|t| t.snapshot(None, false))
                .transpose()?;
            Ok(json!({"items":items,"active":active}))
        }
        "parse_result" => {
            let args: Entry = decode(params)?;
            let mut outcome = lookup(w, &args.key)?;
            let info = summary(w, &outcome)?;
            for record in &mut outcome.files {
                if output_paths(record, outcome.destination.as_deref()).is_err() {
                    record.markdown = None;
                    record.json = None;
                    continue;
                }
                record.markdown = record
                    .markdown
                    .take()
                    .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()));
                record.json = record
                    .json
                    .take()
                    .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()));
            }
            Ok(json!({"summary":info,"files":outcome.files,"failures":outcome.failures}))
        }
        "parse_text" => {
            let args: Text = decode(params)?;
            let outcome = lookup(w, &args.key)?;
            let (_, _, file) = checked_files(&outcome, args.file)?;
            reader::chunk(file, args.offset)
        }
        "parse_page" => page(w, decode(params)?),
        _ => bail!("Unknown PDF action"),
    }
}
