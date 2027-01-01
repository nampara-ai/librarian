use super::{
    Workspace, clipped, decode, empty,
    imports::{self, Plan},
    reader, token,
};
use crate::parse_cmd::history::load as history;
use crate::parse_cmd::{self, Outcome, Parsed};
use anyhow::{Context, Result, bail, ensure};
use librarian_core::layout::{PageSummary, Rect, RenderOptions, Route};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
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
    history_warning: Option<String>,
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

fn key(workspace: &str, outcome: &Outcome) -> Result<String> {
    let identity = serde_json::to_vec(&(
        workspace,
        &outcome.destination,
        (outcome.seconds * 1e6).round() as u64,
        outcome.skipped,
        outcome
            .files
            .iter()
            .map(|f| {
                (
                    &f.source,
                    &f.markdown,
                    &f.json,
                    f.pages,
                    f.words,
                    &f.layout_blake3,
                )
            })
            .collect::<Vec<_>>(),
        &outcome.failures,
        &outcome.preserved_attempts,
    ))?;
    Ok(blake3::hash(&identity).to_hex().to_string())
}

fn summary(w: &Workspace, outcome: &Outcome) -> Result<Value> {
    let key = key(&w.key, outcome)?;
    let available = readable(w, outcome, &key);
    Ok(
        json!({"key":key,"available":available,"destination":available.then_some(&outcome.destination),"files":outcome.files.len(),
        "pages":outcome.pages(),"degraded":outcome.degraded(),"failures":outcome.failures.len(),"skipped":outcome.skipped,"seconds":outcome.seconds}),
    )
}

// Only the newest unsaved history entry lives here. The workspace
// owns it, so changing profiles cannot grant access to its files.
pub(super) struct Unsaved {
    key: String,
    outcome: Outcome,
    message: String,
}

fn unsaved(w: &Workspace) -> Option<Arc<Unsaved>> {
    w.unsaved.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn retry_history(w: &Workspace, requested: &str) -> Result<Value> {
    let entry = unsaved(w)
        .filter(|entry| entry.key == requested)
        .context("This temporary result is no longer available. Refresh Layout history.")?;
    ensure!(
        readable(w, &entry.outcome, requested) && key(&w.key, &entry.outcome)? == requested,
        "This result belongs to a different workspace."
    );
    parse_cmd::history::remember(&w.library.root, &entry.outcome)
        .context("Could not save history. The temporary result is still available.")?;
    let mut slot = w.unsaved.lock().unwrap_or_else(|p| p.into_inner());
    if slot
        .as_ref()
        .is_some_and(|current| Arc::ptr_eq(current, &entry))
    {
        *slot = None;
    }
    Ok(Value::Null)
}

fn lookup(w: &Workspace, requested: &str) -> Result<Outcome> {
    if let Some(entry) = unsaved(w).filter(|entry| entry.key == requested) {
        ensure!(
            readable(w, &entry.outcome, requested),
            "This result belongs to a different workspace."
        );
        return Ok(entry.outcome.clone());
    }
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
    engine_root: &Path,
    workspace: &str,
    progress: &Mutex<Progress>,
    stop: &AtomicBool,
) -> Result<(String, Outcome)> {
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
        tesseract: false,
        ocr: plan
            .options
            .ocr
            .then_some(&plan.config.processing.ocr_language),
        selective: false,
        multilingual: false,
        scan_layers: false,
        server: None,
        careful: Default::default(),
        structure: None,
        json: false,
        jobs: None,
        worker_memory: None,
        patience: parse_cmd::PATIENCE,
        replace: false,
        stop: Some(stop),
    };
    let files = plan.files.into_iter().map(|f| f.path).collect();
    let outcome = parse_cmd::execute_selected(
        &request,
        Some(parse_cmd::Selection::Files(files)),
        |message| with_progress(progress, |p| p.message = clipped(message, 4096)),
        |_| with_progress(progress, |p| p.done += 1),
    )?;
    let result = key(workspace, &outcome)?;
    Ok((result, outcome))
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
            history_warning: None,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let state = progress.clone();
        let flag = stop.clone();
        let workspace = w.key.clone();
        let root = w.library.root.clone();
        let engine_root = w.library.engine_root().to_owned();
        let completed = w.parses.clone();
        let temporary = w.unsaved.clone();
        let thread = std::thread::Builder::new()
            .name("librarian-parse".into())
            .spawn(move || {
                let result =
                    execute(plan, &engine_root, &workspace, &state, &flag).map(|(key, outcome)| {
                        completed
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(key.clone());
                        let warning =
                            parse_cmd::history::remember(&root, &outcome)
                                .err()
                                .map(|problem| {
                                    let message = clipped(
                                        &format!("History was not saved. {problem:#}"),
                                        4096,
                                    );
                                    *temporary.lock().unwrap_or_else(|p| p.into_inner()) =
                                        Some(Arc::new(Unsaved {
                                            key: key.clone(),
                                            outcome,
                                            message: message.clone(),
                                        }));
                                    message
                                });
                        (key, warning)
                    });
                with_progress(&state, |p| match result {
                    Ok((key, warning)) => {
                        p.history_warning = warning;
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
    let stem = |path: &Option<PathBuf>, ending: &str| {
        let path = path.as_ref()?;
        let name = path.file_name()?.to_str()?.strip_suffix(ending)?;
        (path.parent() == Some(folder)).then(|| name.to_owned())
    };
    let markdown = stem(&record.markdown, ".md").context("Invalid PDF result name")?;
    let layout = stem(&record.json, ".layout.json").context("Invalid PDF result name")?;
    ensure!(
        markdown == layout,
        "The saved PDF output names do not match this result"
    );
    Ok((
        folder.join(format!("{markdown}.md")),
        folder.join(format!("{layout}.layout.json")),
    ))
}

mod index;
pub(super) use index::Layouts;

pub(super) fn request(
    w: &mut Workspace,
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
            let temporary = unsaved(w);
            let past = match history(&w.library.root) {
                Ok(items) => items,
                Err(_) if temporary.is_some() => Vec::new(),
                Err(error) => return Err(error),
            };
            let mut items = past
                .iter()
                .map(|o| summary(w, o))
                .collect::<Result<Vec<_>>>()?;
            if let Some(entry) = temporary {
                let mut row = summary(w, &entry.outcome)?;
                row["temporary"] = json!(true);
                items.retain(|i| i["key"].as_str() != Some(entry.key.as_str()));
                items.insert(0, row);
            }
            let active = task
                .as_mut()
                .filter(|t| t.active())
                .map(|t| t.snapshot(None, false))
                .transpose()?;
            Ok(json!({"items":items,"active":active}))
        }
        "parse_save_history" => {
            let args: Entry = decode(params)?;
            ensure!(
                !task.as_ref().is_some_and(Task::active),
                "Wait for the current PDF batch to finish."
            );
            retry_history(w, &args.key)
        }
        "parse_result" => {
            let args: Entry = decode(params)?;
            let mut outcome = lookup(w, &args.key)?;
            let mut info = summary(w, &outcome)?;
            if let Some(entry) = unsaved(w).filter(|entry| entry.key == args.key) {
                info["history_warning"] = json!(entry.message);
            }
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
            Ok(
                json!({"summary":info,"files":outcome.files,"failures":outcome.failures, "preserved_attempts":outcome.preserved_attempts}),
            )
        }
        "parse_text" => {
            let args: Text = decode(params)?;
            let outcome = lookup(w, &args.key)?;
            let (index, file) = w.layout.open(&outcome, &args.key, args.file)?;
            index.chunk(file, args.offset)
        }
        "parse_page" => {
            let args: Page = decode(params)?;
            let outcome = lookup(w, &args.key)?;
            let record = outcome
                .files
                .get(args.file)
                .context("Choose a successful PDF result")?;
            ensure!(
                (1..=record.pages).contains(&args.page),
                "Choose a valid PDF page"
            );
            let (index, _) = w.layout.open(&outcome, &args.key, args.file)?;
            index.page(args.page, record.pages)
        }
        _ => bail!("Unknown PDF action"),
    }
}
