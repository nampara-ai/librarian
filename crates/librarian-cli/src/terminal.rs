use crate::{
    onboarding::{self, MenuExit, Section},
    progress, theme, tour, ui,
};
use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyModifiers};
use librarian_native::{
    assets,
    budget::{self, Amendment, Limit},
    config::Config,
    credentials::{self, SystemVault},
    pipeline,
    profile::{self, Ai, Location},
    store::{Job, Library},
};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub struct Progress {
    thread: thread::JoinHandle<()>,
}
impl Progress {
    pub fn start(root: PathBuf, stop: Arc<AtomicBool>) -> Result<Self> {
        let thread=thread::Builder::new().name("librarian-progress".into()).spawn(move||{
            let Ok(library)=Library::open(&root)else{return;};
            let bar=indicatif::ProgressBar::new_spinner();bar.enable_steady_tick(Duration::from_millis(100));
            if let Ok(style)=indicatif::ProgressStyle::with_template("{spinner:.cyan} {prefix:.bold} {msg}\n  [{bar:42.cyan/blue}] {pos}/{len}  {elapsed_precise}"){bar.set_style(style.progress_chars("#>-"));}
            let mut last=None;
            while !stop.load(Ordering::Relaxed){
                if let Ok(jobs)=library.jobs(1000)&& let Some(job)=jobs.iter().find(|j|j.status=="running"){
                    if last!=Some(job.id){bar.reset_elapsed();last=Some(job.id);}
                    bar.set_prefix(format!("#{}",job.id));bar.set_message(format!("{} · {} · {} calls / {} cached",Path::new(&job.source).file_name().unwrap_or_default().to_string_lossy(),job.stage,job.requests,job.cache_hits));bar.set_length(job.total.max(1) as u64);bar.set_position(job.done.max(0) as u64);
                }thread::sleep(Duration::from_millis(150));
            }bar.finish_and_clear();
        })?;
        Ok(Self { thread })
    }
    pub fn finish(self) {
        let _ = self.thread.join();
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Import {
    source: String,
    destination: String,
    recursive: bool,
    create: bool,
    extract_only: bool,
    body_only: bool,
    start: bool,
    field: usize,
}
impl Default for Import {
    fn default() -> Self {
        Self {
            source: String::new(),
            destination: String::new(),
            recursive: false,
            create: true,
            extract_only: false,
            body_only: false,
            start: true,
            field: 0,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Actions,
    Documents,
}

pub(crate) struct App {
    pane: Pane,
    action: usize,
    selected: usize,
    pub(crate) message: String,
    child: Option<Child>,
    tick: u64,
    /// The state of the provider and of the engines, refreshed now and then.
    ai: String,
    ai_short: String,
    ai_ready: bool,
    engines: String,
}

/// Home actions: shortcut, label, what it does.
const ACTIONS: [(char, &str, &str); 9] = [
    (
        'n',
        "Clean documents with AI",
        "Pick files and a folder for clean Markdown.",
    ),
    (
        'a',
        "Parse PDFs now",
        "Word, Excel, slides, web, mail too. No AI.",
    ),
    (
        'e',
        "Extract to the library",
        "Read files locally for search and export.",
    ),
    // The description of q is composed from the queue when Home is drawn.
    ('q', "Start the queue", ""),
    (
        's',
        "Search the library",
        "Full-text search of finished documents.",
    ),
    ('f', "Setup", "Provider, key, model, defaults, engines."),
    ('g', "Guided tour", "Every screen explained as you go."),
    (
        'v',
        "PDF Studio",
        "Open, edit, review or clean a PDF project locally.",
    ),
    ('h', "Help", "Every key on one page."),
];

pub fn run(root: &Path, config_path: &Path) -> Result<()> {
    let mut location = Location {
        root: root.to_owned(),
        config: config_path.to_owned(),
    };
    ui::with_terminal(|terminal| {
        loop {
            let result = (|| -> Result<Option<Location>> {
                // A workspace is all that Home needs. The provider is asked
                // for when work that calls a model is first chosen.
                let mut guided = false;
                // The first start: a welcome, then the workspace. Esc in the
                // workspace steps returns to the welcome; Esc there closes.
                while !location.established() {
                    let Some(choice) = tour::welcome(terminal)? else {
                        return Ok(None);
                    };
                    guided = choice;
                    if guided {
                        tour::workspace_caption();
                    }
                    let ready = onboarding::run(terminal, location.clone(), Section::Workspace);
                    match ready {
                        Ok(Some(ready)) => location = ready,
                        Ok(None) => theme::guide_clear(),
                        Err(error) => {
                            theme::guide_clear();
                            return Err(error);
                        }
                    }
                }
                // Settle an activation that an earlier process did not finish,
                // and carry forward a record written by an earlier release.
                let _ = profile::recover(&SystemVault, &location);
                if let Ok(config) = Config::load(&location.config) {
                    profile::Verification::carry_forward(&location, &config);
                }
                let library = Library::open(&location.root)?;
                location.root = library.root.clone();
                dashboard(terminal, &library, &location, guided)
            })();
            match result {
                Ok(Some(next)) => location = next,
                Ok(None) => return Ok(()),
                Err(error) if error.is::<ui::SaveExit>() => {
                    theme::guide_clear();
                    if location.root.join("library.sqlite3").is_file() {
                        Library::open(&location.root)?.control(None, "pause")?;
                    }
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        }
    })
}

const HELP: &str = "GETTING STARTED

g  The guided tour sets up the AI provider, cleans a document you choose
   and explains each screen on the way. Before each step a card offers to
   continue, to skip the step or to end the guide; Esc on a card ends it.
   It can be taken again at any time: g on Home, g on this page, or the
   Setup menu.

READING AND EDITING

n  Clean documents with AI
   Pick a file or a folder, and a folder for the results. Librarian reads
   each file, cleans its text with the AI provider and writes Markdown.
   The first time, it asks for an API key. The quick path proposes
   Cerebras and chooses its model; one test request, billed by the
   provider, checks the key, and Librarian says so before it is sent.
   With \"Start processing as soon as it is queued\" set, as it is by
   default, the work starts at once; otherwise q starts the queue. Files
   run one at a time. The fast pipeline, the default, reads a PDF with
   the parser; the model then edits the text section by section and
   checks each section until it confirms it. The editorial pipeline
   reads every page as an image. Setup selects the pipeline.

   PDF jobs stop for redaction annotations or incomplete annotation
   checks, including on resume. Inspect the original in a private Studio
   project. Painted covers can escape this check.

e  Extract to the library
   Import supported files, including photos and PDFs, with extraction only
   selected. The result can be searched and exported without a provider.

v  PDF Studio · import, edit, review and clean a local project
   In Inspect and edit blocks, s lists visible headings and their PDF
   page ranges. Enter or Space goes to the block. Esc goes back.
   A PDF bookmark appears here only through a visible heading.
a  Parse PDFs now
   Local. No provider, no upload, no charge. Each PDF, Word,
   PowerPoint, Excel, OpenDocument, web, book, mail, image or text file
   becomes a Markdown file and a JSON file of typed blocks: headings,
   paragraphs, lists, tables, pictures. Needs only the workspace; the
   PDF engine can be installed with confirmation. Open Local OCR to
   choose a reader. A separate box enables table and heading models.
   Prepare Tesseract and its language packs before choosing them.
   Parsing the same folder again continues where it stopped.
   Use librarian records FILE.layout.json in a shell to inspect
   table rows, grouped headings and totals. Keep this output private.
   Add --check-bands for a PDF parsed with --words to review sparse
   ledgers. Use --expect-layout HASH to check the layout digest or
   librarian records --schema for the report format.
   To compare printed schedules in a PDF parsed with --words, run
   librarian records FILE.layout.json --check-schedules
   --expect-layout HASH --source ORIGINAL.pdf on one command line.
   Check the proposed headings and amounts on the original page.
   Builds with chart-evidence also accept librarian charts
   FILE.layout.json --expect-layout HASH --source ORIGINAL.pdf
   --page N. Repeat --page for other pages. An unavailable page
   gives exit 2. Use charts --help for experimental review options.

HOME

The line under the title shows the AI provider (● ready, ○ not ready)
and the documents by state. The left pane lists the actions, the right
pane the documents, newest first. A document's mark gives its state:
✓ complete · ! needs review · ▶ running · … queued · ‖ paused ·
$ stopped at a limit · ✗ failed · × cancelled.

Up / Down                    Move within the pane
Tab / Shift+Tab              Switch between actions and documents
Left / Right                 Go to actions / go to documents
Enter / Space                Run the action, or open the document's menu
n a e q s f g h                Run that action from either pane
w                            Watch a document live: the selected one in
                             the documents pane, otherwise the one running
q                            Start the queue. If queued work calls a model
                             and the AI provider is not ready, Librarian
                             asks for it first; if that is declined, the
                             queue is not started
p r c                        Pause, resume or run again, cancel the
                             selected document
Esc                          Close the dashboard; a running worker continues
Ctrl+S                       Save drafts, pause all work in this workspace,
                             and exit

LIVE VIEW (w)

Shows the stage the document is in, the stages before and after it, a bar
of the work counted in the stage, the time, the requests, tokens and cost,
and the latest events. It reads the workspace database, so it also shows
work started from the command line.
p           Pause the document; committed work is kept
Enter       When the document has finished: the result screen
Esc         Back to Home; the work continues

RESULT SCREEN

Opens from the live view when a document has finished, and from the
document menu. It shows the outcome, the files, the time and the usage,
and offers: read the result; read what the cleaning changed; where
everything is (the result, the original, the workspace and the keys to use
next); diagnostics; and raising a limit if the document stopped at one.

SEARCH (s)

Enter runs the search. Enter or Space on a hit reads its published passage.
s shows the retained source evidence. f locates a quotation or value in this
passage and opens its source evidence, including matching table cells. o opens the retained original in the system viewer. On the source
screen, i opens the selected source cell, region or page image. Esc goes back.

DOCUMENT MENU

Enter on a document lists what applies in its current state: read the
result, export a finished edition (Markdown, listenable text or an OKF
bundle), watch live progress, read what the cleaning changed, open the
result screen, read diagnostics, pause, resume, raise a limit, run again
with current settings as a new run, or cancel. Originals and earlier
results are kept. What the cleaning changed is the editing record of the
fast pipeline: the rounds and commands of each section, the sections a
check did not confirm, and the words kept, repaired, replaced, removed
and added.

For documents marked ! (needs review), the document menu and the result
screen offer Review notes. It shows findings and source coverage even
when the Markdown contains only the body.

LIMITS

A document that reaches its request, token or cost ceiling stops and
keeps its work. r, or its menu, shows the ceiling and what was used and
offers to raise the ceiling. Raising it must be authorized on a separate
screen. The document then continues from its last checkpoint. What was
used is never reset, and every change is recorded.

SETUP (f)

The Setup menu shows the workspace, the AI provider and the local
engines, and opens each part on its own: provider, key and model;
processing defaults; output defaults; engines; workspace. It can also go
through every step in order, and start the guided tour. The configuration
and the stored keys are not changed until a part is saved. A key that is
entered is kept in memory and is stored only when the part is saved.
When work that calls a model finds no ready provider, the quick path
opens: it proposes Cerebras, asks for the key, takes the recommended
model, keeps the limits and remembers the key; the Save screen offers to
keep the key for this session only instead. Choosing another provider
leaves the quick path and asks every question. A key kept for one
session is asked for again after a restart, when work that calls a
model is started; entering it sends no request.
A connection check is one request billed by the provider. It is not
repeated while a recorded check still covers the provider, endpoint,
key and model. With the fast pipeline and image reading off, the check
sends text and no image; such a check does not cover image reading or
another pipeline. The menu also offers to test the connection again.

LISTS

Up / Down / Left / Right / Tab / Shift+Tab   Move
Enter / Space                                Choose
Any other character                          Filter the list
Backspace                                    Delete one filter character
PgUp / PgDn                                  Scroll the text above the list
Esc                                          Back

FORMS (Parse PDFs, Clean documents)

Parse → Local OCR  Choose Off, Standard, Selective, Multilingual, Careful
                   or Tesseract. For Tesseract, enter installed names in
                   priority order, joined with +. Esc keeps your previous choice.
Multilingual       Checks scripts and broken font mappings at printed locations.
                   A page with one failed font may use a specialist. Check
                   any recovered values, separators and units against the PDF.
                   A second language in the same script can fill weak slots
                   only when previously accepted text agrees.
                   Compare unreadable words and figures to the original.
Missing engines    Return offline or choose to download. Esc goes back.

Up / Down / Left / Right / Tab / Shift+Tab   Move
Enter / Space      Activate a button, toggle or path field
Ctrl+B             Browse from the source or destination field
e                  Type the path of the source or destination field
PgUp / PgDn        Scroll the text above the form
Esc                Back; the form is saved

FILE BROWSER

Up / Down / Left / Right / Tab / Shift+Tab   Move
Enter       Open a folder / select a file
Space       Select the folder you are currently inside
Esc         Return through folder history, then back to the form
Backspace   Parent folder
/           Type a path
n           Create a folder (when selecting a destination or workspace)

TEXT FIELDS

Enter accepts; Esc discards the edit. Left, Right, Home and End move the
cursor. Backspace and Delete erase. Ctrl+U clears the field. Spaces are
ordinary text and Home shortcuts do not act inside a field. Paste is
accepted. Ctrl+S keeps answers already accepted; an edit not yet accepted,
or an API key not yet saved, is discarded.

READING SCREENS (help, results, diagnostics, messages)

Up / Down / Left / Right / Tab / Shift+Tab   Scroll one line
PgUp / PgDn                                  Scroll fifteen lines
Home / End                                   Go to the top / the end
Enter / Space / Esc / x                      Close
g                                            On this page: the guided tour

AUTOMATIC STEPS

A step shows its progress. When it is done, Enter, Space or x continues.
Esc while it runs stops it and goes back. Esc after it is done goes back
and keeps its result, so the step is not repeated. A step that fails
cannot be passed.

COLORS

The interface uses the terminal's own colors. With the environment
variable NO_COLOR set to any value, no color is used; marks, bold text
and reverse video carry the meaning.

COPY / PASTE

Use the terminal's own copy and paste commands (often Ctrl+Shift+C/V on
Windows and Linux; Cmd+C/V on macOS). Librarian does not bind Ctrl+C here.

RUNTIME

The workspace chosen at the first start is opened at every later start.
Workers load its configuration by themselves. Queued jobs keep the
configuration they were queued with. API keys are never written into the
configuration file.

COMMAND LINE

parse FILE|FOLDER -o FOLDER [--ocr] · clean SOURCE -o FOLDER · status
search QUERY · passage JOB BLOCK [--find TEXT] [--open-original]
        [--source-image N | --cell-image N] [--open-image]
show ID · review JOB · pages ID · print ID · changes ID · doctor
--json review JOB    All findings and zero-based passage indices
export ID --output FOLDER [--format md|txt|okf] [--create-output]
budget ID · budget ID --max-requests N --resume --start
Run librarian --help for every command. The complete reference is the
README in a package, or docs/RUST_FOUNDATION.md in the repository.";

fn pause(app: &mut App, library: &Library, id: i64) -> Result<()> {
    app.message = if library.control(Some(id), "pause")? > 0 {
        format!("Pause requested for #{id}; committed work is kept")
    } else {
        format!("#{id} is neither queued nor running; nothing to pause")
    };
    Ok(())
}

fn cancel(app: &mut App, library: &Library, id: i64) -> Result<()> {
    app.message = if library.control(Some(id), "cancel")? > 0 {
        format!("Cancel requested for #{id}; the original is kept")
    } else {
        format!("#{id} is not queued, running or paused; nothing to cancel")
    };
    Ok(())
}

/// "running · assembling", or just "queued" when the stage says the same.
fn state(job: &Job) -> String {
    let status = job.status.replace('_', " ");
    if job.stage.is_empty() || job.stage == job.status {
        status
    } else {
        format!("{status}  ·  {}", job.stage)
    }
}

fn finished(status: &str) -> bool {
    matches!(status, "complete" | "needs_review" | "prepared" | "failed")
}

/// Resume unfinished work, or run finished work again as a new job. A job
/// stopped at a ceiling is taken to the screen where the ceiling is raised.
fn resume(
    t: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    id: i64,
) -> Result<()> {
    let status = library.job(id)?.status;
    let queued = if finished(&status) {
        let config = Config::load(&location.config)?;
        if !onboarding::ensure_ai(t, location, &config)? {
            app.message = format!("#{id} was not run again: no verified AI provider");
            return Ok(());
        }
        let new_id = pipeline::retry(library, id, &Config::load(&location.config)?)?;
        format!("Queued #{new_id} from #{id} with current settings; the earlier result is kept.")
    } else {
        let outcome = budget::resume(library, Some(id))?;
        if !outcome.blocked.is_empty() {
            return raise_ceiling(t, app, library, location, id);
        }
        if outcome.resumed > 0 {
            format!("Resumed #{id}.")
        } else {
            String::new()
        }
    };
    start_worker(t, app, library, location)?;
    if !queued.is_empty() {
        app.message = format!("{queued} {}", app.message);
    }
    Ok(())
}

/// 12345678 as "12,345,678".
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A job stopped at a ceiling: show what was allowed and what was used, and
/// let the owner authorize a higher ceiling and continue from the checkpoint.
fn raise_ceiling(
    t: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    id: i64,
) -> Result<()> {
    loop {
        let state = budget::state(library, id)?;
        if state.status != "budget_exhausted" {
            return Ok(());
        }
        if state.exhausted.is_empty() {
            // Every ceiling now leaves room: continue.
            budget::resume(library, Some(id))?;
            start_worker(t, app, library, location)?;
            app.message = format!("Resumed #{id}. {}", app.message);
            return Ok(());
        }
        let config = library.config(id)?;
        let mark = |limit: Limit| {
            if state.exhausted.contains(&limit) {
                "   reached"
            } else {
                ""
            }
        };
        let held = |n: u64| {
            if n > 0 {
                format!(" (+{} held)", grouped(n))
            } else {
                String::new()
            }
        };
        let cost_row = match state.ceilings.max_cost {
            Some(cap) => format!(
                "  Estimated cost   ${cap:<15.4} ${:.4}{}{}",
                state.used.cost,
                if state.used.held_cost > 0.0 {
                    format!(" (+${:.4} held)", state.used.held_cost)
                } else {
                    String::new()
                },
                mark(Limit::Cost)
            ),
            None if state.priced => "  Estimated cost   no ceiling".to_owned(),
            None => "  Estimated cost   no ceiling; no rates are configured".to_owned(),
        };
        let body = format!(
            "Document #{id} cannot resume as it is. {}

The work already done is kept and is not repeated.

  Limit            Ceiling          Used
  Requests         {:<16} {}{}
  Output tokens    {:<16} {}{}{}
{cost_row}

A held amount is reserved for a request whose outcome the provider never reported.
Raising a ceiling authorizes that much more use of {} ({}), which the provider bills. What has been used is not reset. The change is recorded with the document.",
            budget::explain(&state),
            grouped(state.ceilings.max_requests),
            grouped(state.used.requests),
            mark(Limit::Requests),
            grouped(state.ceilings.max_generated_tokens),
            grouped(state.used.output_tokens),
            held(state.used.held_tokens),
            mark(Limit::GeneratedTokens),
            config.provider.base_url,
            config.provider.model,
        );
        // One suggested value for each ceiling that stops the job, and a
        // free value.
        let mut entries: Vec<(Limit, Option<f64>, String)> = Vec::new();
        for limit in &state.exhausted {
            let (suggested, text) = match limit {
                Limit::Requests => {
                    let next = (state.ceilings.max_requests * 2).max(state.used.requests + 100);
                    (next as f64, grouped(next))
                }
                Limit::GeneratedTokens => {
                    let next = (state.ceilings.max_generated_tokens * 2).max(
                        state.used.output_tokens
                            + state.used.held_tokens
                            + 10 * state.next_request_tokens,
                    );
                    (next as f64, grouped(next))
                }
                Limit::Cost => {
                    let cap = state.ceilings.max_cost.unwrap_or(0.0);
                    let next = ((cap * 2.0).max(state.used.cost + state.used.held_cost + 0.25)
                        * 100.0)
                        .ceil()
                        / 100.0;
                    (next, format!("${next:.2}"))
                }
            };
            entries.push((
                *limit,
                Some(suggested),
                format!("Raise the {} to {text} and resume", limit.label()),
            ));
            entries.push((
                *limit,
                None,
                format!("Raise the {} to another value…", limit.label()),
            ));
        }
        let mut labels: Vec<String> = entries.iter().map(|e| e.2.clone()).collect();
        labels.push("Back".into());
        let Some(index) = ui::choose(t, &format!("Limits of document #{id}"), &body, &labels, 0)?
        else {
            return Ok(());
        };
        let Some((limit, suggested, _)) = entries.get(index).cloned() else {
            return Ok(());
        };
        let value = match suggested {
            Some(value) => value,
            None => {
                let Some(typed) = ui::input(
                    t,
                    &format!("New {}", limit.label()),
                    match limit {
                        Limit::Cost => {
                            "Enter the new ceiling in dollars, for example 2.50. It must be higher than the present one."
                        }
                        _ => {
                            "Enter the new ceiling as a whole number. It must be higher than the present one."
                        }
                    },
                    "",
                    false,
                )?
                else {
                    continue;
                };
                match typed
                    .trim()
                    .trim_start_matches('$')
                    .replace(',', "")
                    .parse::<f64>()
                {
                    Ok(value) if value.is_finite() && value > 0.0 => value,
                    _ => {
                        ui::notice(t, "That value cannot be used", "Enter a number.")?;
                        continue;
                    }
                }
            }
        };
        let (change, from, to) = match limit {
            Limit::Requests => (
                Amendment {
                    max_requests: Some(value as u64),
                    ..Default::default()
                },
                grouped(state.ceilings.max_requests),
                grouped(value as u64),
            ),
            Limit::GeneratedTokens => (
                Amendment {
                    max_generated_tokens: Some(value as u64),
                    ..Default::default()
                },
                grouped(state.ceilings.max_generated_tokens),
                grouped(value as u64),
            ),
            Limit::Cost => (
                Amendment {
                    max_cost: Some(value),
                    ..Default::default()
                },
                format!("${:.2}", state.ceilings.max_cost.unwrap_or(0.0)),
                format!("${value:.2}"),
            ),
        };
        let confirm = format!(
            "Raise the {} of document #{id} from {from} to {to}?

This authorizes further requests to {} ({}) for this document, up to the new ceiling. The provider bills them. Used so far: {} requests, {} output tokens{}.

The change is recorded with the document. Nothing that was used is reset.",
            limit.label(),
            config.provider.base_url,
            config.provider.model,
            grouped(state.used.requests),
            grouped(state.used.output_tokens),
            library
                .job(id)?
                .cost
                .map(|c| format!(", ${c:.4}"))
                .unwrap_or_default(),
        );
        if ui::choose(
            t,
            "Authorize a higher ceiling",
            &confirm,
            &["Authorize and resume".into(), "Back".into()],
            1,
        )? != Some(0)
        {
            continue;
        }
        if let Err(error) = budget::amend(library, id, &change, "in the terminal interface") {
            ui::notice(t, "The ceiling was not changed", &format!("{error:#}"))?;
        }
    }
}

fn search(terminal: &mut ratatui::DefaultTerminal, library: &Library) -> Result<()> {
    let mut query = String::new();
    while let Some(value) = ui::input(
        terminal,
        "Search",
        "Search the text of finished documents. Enter runs the search; Esc returns Home.",
        &query,
        false,
    )? {
        query = value.to_string();
        let hits = library.search(&query, 30)?;
        if hits.is_empty() {
            ui::notice(terminal, "Search", "No matches")?;
            continue;
        }
        let labels = hits
            .iter()
            .map(|hit| {
                format!(
                    "#{} · {} · {}  · {}",
                    hit["job"],
                    hit["block"],
                    hit["title"].as_str().unwrap_or(""),
                    hit["snippet"]
                        .as_str()
                        .unwrap_or("")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                )
            })
            .collect::<Vec<_>>();
        let mut selected = 0;
        while let Some(index) = ui::choose(
            terminal,
            &format!("Search · {query}"),
            "Select a passage to read its published text and inspect the source.",
            &labels,
            selected,
        )? {
            selected = index;
            let hit = &hits[index];
            let job = hit["job"].as_i64().context("Invalid search job")?;
            let block = hit["block"].as_u64().context("Invalid search block")?;
            let trimmed = query.trim();
            let phrase = trimmed
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(trimmed);
            match library.passage(job, block, Some(phrase)) {
                Ok(passage) => crate::passage::read(terminal, library, passage)?,
                Err(error) => ui::notice(terminal, "Read passage", &format!("{error:#}"))?,
            }
        }
    }
    Ok(())
}

/// Everything that can be done with one document in its current state.
fn document_menu(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    job: &Job,
) -> Result<()> {
    let name = Path::new(&job.source)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let status = job.status.as_str();
    let mut choices: Vec<(&str, String)> = Vec::new();
    if job.output.is_some() {
        choices.push(("open", "Read the result".into()));
    }
    if status == "needs_review" {
        choices.push(("review", "Review notes".into()));
    }
    if matches!(status, "complete" | "needs_review") {
        choices.push(("export", "Export this edition".into()));
    }
    if matches!(status, "running" | "queued") {
        choices.push(("watch", "Watch live progress".into()));
    }
    if has_changes(library, job.id)? {
        choices.push(("changes", "Read what the cleaning changed".into()));
    }
    if finished(status) {
        choices.push(("finished", "Open the result screen".into()));
    }
    choices.push(("log", "Read diagnostics and events".into()));
    if matches!(status, "running" | "queued") {
        choices.push(("pause", "Pause (committed work is kept)".into()));
    }
    if status == "budget_exhausted" {
        choices.push(("raise", "Raise a limit and resume".into()));
    }
    if matches!(status, "paused" | "cancelled" | "budget_exhausted") {
        choices.push(("resume", "Resume from the last checkpoint".into()));
    }
    if finished(status) {
        choices.push((
            "resume",
            "Run again with current settings (keeps this result)".into(),
        ));
    }
    if matches!(status, "running" | "queued" | "paused") {
        choices.push(("cancel", "Cancel (the original is kept)".into()));
    }
    choices.push(("back", "Back to Home".into()));
    let labels: Vec<String> = choices.iter().map(|(_, label)| label.clone()).collect();
    let body = format!(
        "{}Status       {}\nSource       {}\nDestination  {}\nModel calls  {} ({} from cache)",
        job.error
            .as_ref()
            .map(|e| format!("Error        {e}\n"))
            .unwrap_or_default(),
        state(job),
        job.source,
        job.destination,
        job.requests,
        job.cache_hits
    );
    let Some(choice) = ui::choose(
        terminal,
        &format!("Home · #{} {name}", job.id),
        &body,
        &labels,
        0,
    )?
    else {
        return Ok(());
    };
    match choices[choice].0 {
        "open" => {
            if let Some(output) = &job.output {
                ui::notice(
                    terminal,
                    &format!("Result · {}", file_name(output)),
                    &preview(output)?,
                )?;
            }
        }
        "review" => review_notes(terminal, library, job.id)?,
        "export" => {
            use librarian_native::export::edition::{Format, export};
            let formats = [Format::Md, Format::Txt, Format::Okf];
            let labels = [
                "Clean Markdown",
                "Listenable plain text",
                "Open Knowledge Format bundle",
            ]
            .map(String::from);
            let mut selected = 0;
            while let Some(choice) = ui::choose(
                terminal,
                "Export this edition",
                "Choose a format, then the output folder.",
                &labels,
                selected,
            )? {
                selected = choice;
                if let Some(folder) = ui::browse(terminal, Path::new(&job.destination), true)? {
                    let config = Config::load(&location.config)?;
                    let receipt =
                        export(library, job.id, formats[choice], &folder, &config.output)?;
                    ui::notice(
                        terminal,
                        "Export complete",
                        &receipt.path.display().to_string(),
                    )?;
                    break;
                }
            }
        }
        "log" => diagnostics(terminal, library, job.id)?,
        "watch" => watch_and_finish(terminal, app, library, location, job.id)?,
        "finished" => finished_screen(terminal, app, library, location, job.id)?,
        "changes" => {
            let report = librarian_native::fast::report(library, job.id)?;
            ui::notice(
                terminal,
                &format!("What the cleaning changed in #{}", job.id),
                &librarian_native::fast::report_text(&report),
            )?;
        }
        "pause" => pause(app, library, job.id)?,
        "raise" => raise_ceiling(terminal, app, library, location, job.id)?,
        "resume" => resume(terminal, app, library, location, job.id)?,
        "cancel" => cancel(app, library, job.id)?,
        _ => {}
    }
    Ok(())
}

fn dashboard(
    terminal: &mut ratatui::DefaultTerminal,
    library: &Library,
    location: &Location,
    guided: bool,
) -> Result<Option<Location>> {
    let mut app = App {
        pane: Pane::Actions,
        action: 0,
        selected: 0,
        message: crate::parse_tui::latest(&library.root).unwrap_or_default(),
        child: None,
        tick: 0,
        ai: String::new(),
        ai_short: String::new(),
        ai_ready: false,
        engines: String::new(),
    };
    // The guided start continues here once the workspace exists.
    let mut pending_tour = guided;
    loop {
        if pending_tour {
            pending_tour = false;
            match tour::run(terminal, &mut app, library, location, true) {
                Ok(Some(next)) => return Ok(Some(next)),
                Ok(None) => {}
                Err(e) if e.is::<ui::SaveExit>() => return Err(e),
                Err(e) => app.message = format!("{e:#}"),
            }
            app.tick = 0;
        }
        // Every two seconds, and on return from any screen.
        if app.tick.is_multiple_of(20) {
            let config = Config::load(&location.config).unwrap_or_default();
            let state = profile::ai_state(location, &config);
            app.ai = onboarding::ai_line(location, &config);
            app.ai_short = match state {
                Ai::Ready => format!("{} · ready", config.provider.model),
                Ai::NotNeeded => "not needed by the present settings".into(),
                Ai::NotConnected => "not connected · n connects it".into(),
                Ai::KeyMissing => format!("{} · key needed this session", config.provider.model),
                Ai::Unverified => format!("{} · not verified", config.provider.model),
            };
            app.ai_ready = matches!(state, Ai::Ready | Ai::NotNeeded);
            app.engines = onboarding::engines_line(&library.root);
        }
        let jobs = library.jobs(1000)?;
        app.selected = app.selected.min(jobs.len().saturating_sub(1));
        if jobs.is_empty() {
            app.pane = Pane::Actions;
        }
        app.tick += 1;
        if let Some(child) = &mut app.child
            && child.try_wait()?.is_some()
        {
            app.child = None;
        }
        terminal.draw(|frame| draw(frame, &jobs, &app, library))?;
        let Some(key) = ui::key()? else {
            continue;
        };
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            continue;
        }
        match key.code {
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                if !jobs.is_empty() {
                    app.pane = match (app.pane, key.code) {
                        (_, KeyCode::Left) => Pane::Actions,
                        (_, KeyCode::Right) => Pane::Documents,
                        (Pane::Actions, _) => Pane::Documents,
                        (Pane::Documents, _) => Pane::Actions,
                    };
                }
                continue;
            }
            KeyCode::Up | KeyCode::Down => {
                let delta = if key.code == KeyCode::Up { -1 } else { 1 };
                match app.pane {
                    Pane::Actions => app.action = ui::advance(app.action, delta, ACTIONS.len()),
                    Pane::Documents => app.selected = ui::advance(app.selected, delta, jobs.len()),
                }
                continue;
            }
            KeyCode::Esc => return Ok(None),
            _ => {}
        }
        let selected = jobs.get(app.selected).map(|j| j.id);
        // Enter on an action is the same as pressing its letter.
        let command = match key.code {
            code if ui::activate(code) => match app.pane {
                Pane::Actions => Some(ACTIONS[app.action].0),
                Pane::Documents => Some('\n'),
            },
            KeyCode::Char(c) => Some(c),
            _ => None,
        };
        let outcome = (|| -> Result<Option<Location>> {
            match command {
                Some('v') => crate::studio::desk::run(terminal, &library.root, None)?,
                Some('a') => {
                    if let Some(message) =
                        crate::parse_tui::run(terminal, &library.root, &location.config)?
                    {
                        app.message = message;
                    }
                }
                Some(key @ ('e' | 'n')) => {
                    import(terminal, &mut app, library, location, key == 'e')?;
                }
                Some('q') => start_worker(terminal, &mut app, library, location)?,
                Some('s') => search(terminal, library)?,
                Some('f') => match onboarding::menu(terminal, location)? {
                    MenuExit::Home => {}
                    MenuExit::Reopen(next) => return Ok(Some(next)),
                    MenuExit::Tour => {
                        return tour::run(terminal, &mut app, library, location, false);
                    }
                },
                Some('g') => return tour::run(terminal, &mut app, library, location, false),
                Some('h') => {
                    if ui::notice_keys(terminal, "Help", HELP, &[('g', "start the guided tour")])?
                        == Some('g')
                    {
                        return tour::run(terminal, &mut app, library, location, false);
                    }
                }
                Some('w') => {
                    // The selected document, or else the one running now.
                    let id = jobs
                        .iter()
                        .find(|j| Some(j.id) == selected && app.pane == Pane::Documents)
                        .or_else(|| jobs.iter().find(|j| j.status == "running"))
                        .or_else(|| jobs.first())
                        .map(|j| j.id);
                    if let Some(id) = id {
                        watch_and_finish(terminal, &mut app, library, location, id)?;
                    }
                }
                Some('p') => {
                    if let Some(id) = selected {
                        pause(&mut app, library, id)?;
                    }
                }
                Some('r') => {
                    if let Some(id) = selected {
                        resume(terminal, &mut app, library, location, id)?;
                    }
                }
                Some('c') => {
                    if let Some(id) = selected {
                        cancel(&mut app, library, id)?;
                    }
                }
                Some('\n') => {
                    if let Some(job) = jobs.get(app.selected) {
                        document_menu(terminal, &mut app, library, location, job)?;
                    }
                }
                _ => {}
            }
            Ok(None)
        })();
        // What a screen changed is shown at once.
        if command.is_some() {
            app.tick = 0;
        }
        match outcome {
            Ok(Some(next)) => return Ok(Some(next)),
            Ok(None) => {}
            Err(e) if e.is::<ui::SaveExit>() => return Err(e),
            Err(e) => app.message = format!("{e:#}"),
        }
    }
}

/// Watch a document live; when it has finished, show its result screen.
pub(crate) fn watch_and_finish(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    id: i64,
) -> Result<()> {
    if progress::watch(terminal, library, id)? == progress::Watched::Finished {
        finished_screen(terminal, app, library, location, id)?;
    }
    Ok(())
}

/// The screen for a finished document: what happened, and what to do next.
pub(crate) fn finished_screen(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    id: i64,
) -> Result<()> {
    let mut selected = 0;
    loop {
        let job = library.job(id)?;
        let mut choices: Vec<(&str, &str)> = Vec::new();
        if job.output.is_some() {
            choices.push(("open", "Read the result"));
        }
        if job.status == "needs_review" {
            choices.push(("review", "Review notes"));
        }
        if has_changes(library, id)? {
            choices.push(("changes", "Read what the cleaning changed"));
        }
        choices.push(("where", "Where everything is, and what to do next"));
        choices.push(("log", "Read diagnostics and events"));
        if job.status == "budget_exhausted" {
            choices.push(("raise", "Raise a limit and resume"));
        }
        choices.push(("home", "Back to Home"));
        let labels: Vec<String> = choices.iter().map(|(_, l)| (*l).to_owned()).collect();
        let body = progress::summary(library, &job)?;
        let Some(choice) = ui::choose(
            terminal,
            &format!("Result · #{id} {}", file_name(&job.source)),
            &body,
            &labels,
            selected,
        )?
        else {
            return Ok(());
        };
        selected = choice;
        match choices[choice].0 {
            "open" => {
                if let Some(output) = &job.output {
                    ui::notice(
                        terminal,
                        &format!("Result · {}", file_name(output)),
                        &preview(output)?,
                    )?;
                }
            }
            "review" => review_notes(terminal, library, id)?,
            "changes" => {
                let report = librarian_native::fast::report(library, id)?;
                ui::notice(
                    terminal,
                    &format!("What the cleaning changed · #{id}"),
                    &librarian_native::fast::report_text(&report),
                )?;
            }
            "where" => ui::notice(
                terminal,
                "Where everything is",
                &progress::places(library, &job),
            )?,
            "log" => diagnostics(terminal, library, id)?,
            "raise" => {
                raise_ceiling(terminal, app, library, location, id)?;
            }
            _ => return Ok(()),
        }
    }
}

/// The file name of a path, for titles and lists.
pub(crate) fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Whether the cleaning of a document left an account of its changes.
pub(crate) fn has_changes(library: &Library, id: i64) -> Result<bool> {
    let cleaned: i64 = library.db.query_row(
        "SELECT count(*) FROM clean_ledger WHERE job=?",
        [id],
        |row| row.get(0),
    )?;
    Ok(cleaned > 0)
}

fn review_notes(terminal: &mut ratatui::DefaultTerminal, library: &Library, id: i64) -> Result<()> {
    let body = crate::review_output(library, id, false)
        .unwrap_or_else(|error| ui::clean(&format!("Could not read review notes. {error:#}")));
    ui::notice(terminal, &format!("Review notes · #{id}"), &body)
}

fn diagnostics(terminal: &mut ratatui::DefaultTerminal, library: &Library, id: i64) -> Result<()> {
    let body = library
        .events(Some(id), 60)?
        .into_iter()
        .filter(|(_, level, _)| level != "geometry")
        .map(|(_, level, message)| format!("{level}: {message}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    ui::notice(
        terminal,
        &format!("Diagnostics · #{id}"),
        if body.is_empty() {
            "No events recorded yet."
        } else {
            &body
        },
    )
}

/// The "Clean documents with AI" form. Returns the jobs it queued; none when
/// the form was left without queueing.
pub(crate) fn import(
    t: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    local: bool,
) -> Result<Vec<i64>> {
    let path = library.root.join("import-draft.json");
    let mut w = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Import>(&bytes).ok())
        .unwrap_or_default();
    if local {
        w.extract_only = true;
    }
    loop {
        profile::write_json(&path, &w)?;
        let check = |b| if b { "[x]" } else { "[ ]" };
        let fields = vec![
            format!(
                "1  Source        {}",
                if w.source.is_empty() {
                    "Select a file or folder"
                } else {
                    &w.source
                }
            ),
            format!(
                "2  Destination   {}",
                if w.destination.is_empty() {
                    "Select or create an output folder"
                } else {
                    &w.destination
                }
            ),
            format!("   {} Include subfolders", check(w.recursive)),
            format!(
                "   {} Create the destination if it is missing",
                check(w.create)
            ),
            format!(
                "   {} Extraction only (no model calls)",
                check(w.extract_only)
            ),
            format!(
                "   {} Body-only Markdown (no title, summary or front matter)",
                check(w.body_only)
            ),
            format!(
                "   {} Start processing as soon as it is queued",
                check(w.start)
            ),
            "3  Queue import".into(),
        ];
        // This form shares navigation with setup; browse fields also expose an
        // explicit typed-path option, so paths containing spaces work normally.
        let (title, description) = if w.extract_only {
            (
                "Extract to the library",
                "Choose a source and results folder, then queue. Librarian reads the files locally and indexes the extracted Markdown. No model is called.",
            )
        } else {
            (
                "Clean documents with AI",
                "Choose a source and results folder, then queue. Librarian asks for a provider if needed, edits a copy and indexes the finished Markdown.",
            )
        };
        let Some(index) = ui::path_form(t, title, description, &fields, w.field)? else {
            return Ok(Vec::new());
        };
        w.field = index % fields.len();
        if index >= fields.len() {
            let destination = w.field == 1;
            let value = if destination {
                &w.destination
            } else {
                &w.source
            };
            if let Some(path) = ui::input(
                t,
                if destination {
                    "Destination folder"
                } else {
                    "Source file or folder"
                },
                "Enter a path. ~ expands to your home folder. Spaces are preserved.",
                value,
                false,
            )? {
                if destination {
                    w.destination = path.to_string();
                } else {
                    w.source = path.to_string();
                }
            }
            continue;
        }
        match index {
            0 | 1 => {
                let destination = index == 1;
                let value = if destination {
                    &w.destination
                } else {
                    &w.source
                };
                let start = if value.is_empty() {
                    std::env::current_dir()?
                } else {
                    crate::setup::expand_path(value)
                };
                if let Some(chosen) = ui::browse_field(t, &start, destination)? {
                    if destination {
                        w.destination = chosen;
                    } else {
                        w.source = chosen;
                    }
                }
            }
            2 => w.recursive = !w.recursive,
            3 => w.create = !w.create,
            4 => w.extract_only = !w.extract_only,
            5 => w.body_only = !w.body_only,
            6 => w.start = !w.start,
            7 => {
                if w.source.is_empty() || w.destination.is_empty() {
                    ui::notice(
                        t,
                        "Import needs attention",
                        "Select both source and destination first",
                    )?;
                    continue;
                }
                // The settings these jobs will carry.
                let job_config = |w: &Import| -> Result<Config> {
                    let mut config = Config::load(&location.config)?;
                    if w.extract_only {
                        config.processing.edit = false;
                        config.processing.classify = false;
                        config.processing.vision = false;
                    }
                    if w.body_only {
                        config.output.frontmatter = false;
                        config.output.title = false;
                        config.output.summary = false;
                        config.output.page_markers = false;
                        config.output.review_notes = false;
                    }
                    Ok(config)
                };
                // Work that calls a model needs a verified provider. It is
                // asked for here, when it is first needed.
                if !onboarding::ensure_ai(t, location, &job_config(&w)?)? {
                    continue;
                }
                let result = (|| -> Result<Vec<i64>> {
                    let config = job_config(&w)?;
                    pipeline::queue(
                        library,
                        &crate::setup::expand_path(&w.source),
                        &crate::setup::expand_path(&w.destination),
                        &config,
                        w.recursive,
                        w.create,
                    )
                })();
                match result {
                    Ok(ids) => {
                        let n = ids.len();
                        // Queue creation succeeded. Do not leave a submit-ready
                        // draft behind if starting the worker subsequently fails.
                        std::fs::remove_file(&path)?;
                        let queued = format!("Queued {n} file(s).");
                        if w.start {
                            start_worker(t, app, library, location)?;
                            app.message = format!("{queued} {}", app.message);
                        } else {
                            app.message = format!("{queued} Press q to start the queue.");
                        }
                        return Ok(ids);
                    }
                    Err(e) => ui::notice(t, "Import needs attention", &format!("{e:#}"))?,
                }
            }
            _ => {}
        }
    }
}

/// The first 64 KiB of a published result.
fn preview(output: &str) -> Result<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(output)?
        .take(64 * 1024)
        .read_to_end(&mut bytes)?;
    let mut body = String::from_utf8_lossy(&bytes).into_owned();
    if bytes.len() == 64 * 1024 {
        body.push_str(
            "\n\n[Preview limited to 64 KiB. Use librarian print for the full document.]",
        );
    }
    Ok(body)
}
pub(crate) fn start_worker(
    t: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
) -> Result<()> {
    let config = &location.config;
    if app
        .child
        .as_mut()
        .is_some_and(|c| c.try_wait().ok().flatten().is_none())
    {
        app.message = "Worker is already running".into();
        return Ok(());
    }
    if library.worker_running()? {
        app.message = "A worker is already processing this library".into();
        return Ok(());
    }
    // A worker with nothing to do would start and stop at once.
    if !library
        .jobs(100_000)?
        .iter()
        .any(|j| matches!(j.status.as_str(), "queued" | "running"))
    {
        app.message = "Nothing is queued. Import documents first.".into();
        return Ok(());
    }
    // Work that calls a model is not started on a provider that has not passed
    // its connection check; the owner is taken to the check instead.
    let needs_model = {
        let mut statement = library
            .db
            .prepare("SELECT DISTINCT config FROM jobs WHERE status IN ('queued','running')")?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .filter_map(|json| json.ok())
            .filter_map(|json| serde_json::from_str::<Config>(&json).ok())
            .any(|c| c.processing.edit || c.processing.classify || c.processing.vision)
    };
    if needs_model && !onboarding::ensure_ai(t, location, &Config::load(config)?)? {
        app.message = "The queue was not started: the AI provider is not connected.".into();
        return Ok(());
    }
    // The engines the queued jobs need are installed before the first of them
    // runs, so that no job fails for want of one; only those they need.
    let (required, ocr_wanted) = {
        let mut statement = library
            .db
            .prepare("SELECT source,config FROM jobs WHERE status IN ('queued','running')")?;
        let jobs: Vec<(String, Config)> = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .filter_map(|row| row.ok())
            .filter_map(|(source, json)| {
                Some((source, serde_json::from_str::<Config>(&json).ok()?))
            })
            .collect();
        let mut pdf = false;
        let mut ocr = false;
        let mut wanted = false;
        let available_languages =
            std::sync::LazyLock::new(librarian_native::ocr::tesseract_languages);
        for (source, config) in &jobs {
            let format = librarian_native::extract::format(Path::new(source));
            let paddle = config.processing.ocr == "paddle";
            let pages = config.processing.pipeline == "editorial"
                && (config.processing.edit
                    || config.processing.vision
                    || config.processing.prepare_only);
            let image = matches!(
                format.as_str(),
                "png" | "jpg" | "jpeg" | "bmp" | "webp" | "tif" | "tiff" | "gif"
            );
            if pages {
                // The editorial pipeline renders every page and reads it.
                pdf = true;
                ocr |= paddle;
            } else if format == "pdf" || image {
                pdf |= format == "pdf";
                let fallback = paddle
                    && available_languages.as_ref().is_ok_and(|installed| {
                        librarian_native::ocr::tesseract_language(
                            &config.processing.ocr_language,
                            installed,
                        )
                        .is_ok()
                    });
                if image {
                    ocr |= paddle && !fallback;
                    continue;
                }
                // Scanned pages are read when OCR is installed, and reported
                // when it is not: wanted, not required.
                wanted |= paddle && !fallback;
            }
        }
        let required: &'static [&'static str] = if ocr {
            assets::ALL
        } else if pdf {
            assets::PDF
        } else {
            &[]
        };
        (required, wanted && !ocr)
    };
    if (!required.is_empty()
        && !onboarding::ensure_engines(t, &library.root, required, onboarding::EngineUse::Queue)?)
        || (ocr_wanted
            && !onboarding::ensure_engines(
                t,
                &library.root,
                assets::ALL,
                onboarding::EngineUse::OptionalOcr,
            )?)
    {
        app.message = "Queue paused. Press q to start it when ready.".into();
        return Ok(());
    }
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(library.root.join("worker.log"))?;
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .arg("--library")
        .arg(&library.root)
        .arg("--config")
        .arg(config)
        .args(["run", "--quiet"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log);
    // Jobs retain their provider snapshots. Pass each required session key to
    // this child privately, including jobs queued under an earlier profile.
    let providers = {
        let mut statement = library
            .db
            .prepare("SELECT DISTINCT config FROM jobs WHERE status IN ('queued','running')")?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    let mut missing = 0usize;
    for json in providers {
        let config: Config = serde_json::from_str(&json)?;
        if (config.processing.edit || config.processing.classify || config.processing.vision)
            && credentials::attach_session(&mut command, &config.provider).is_err()
        {
            missing += 1;
        }
    }
    let child = command.spawn().context("Could not start worker")?;
    app.child = Some(child);
    app.message = if missing == 0 {
        "Worker started. Files run one at a time.".into()
    } else {
        format!(
            "Worker started; {missing} saved profile(s) need a session key. Affected jobs will report a credential error; other files can proceed."
        )
    };
    Ok(())
}

fn draw(frame: &mut Frame<'_>, jobs: &[Job], app: &App, library: &Library) {
    let count = |status: &str| jobs.iter().filter(|j| j.status == status).count();
    let (queued, running) = (count("queued"), count("running"));
    let keys: Vec<(&str, &str)> = match app.pane {
        Pane::Actions => {
            let mut keys = vec![("↑↓", "move"), ("Enter", "run")];
            if !jobs.is_empty() {
                keys.push(("Tab", "documents"));
            }
            keys.extend([
                ("n a e q s f g h", "shortcuts"),
                ("Esc", "close"),
                ("Ctrl+S", "save, pause & exit"),
            ]);
            keys
        }
        Pane::Documents => vec![
            ("↑↓", "move"),
            ("Enter", "document menu"),
            ("w", "watch"),
            ("p", "pause"),
            ("r", "resume/retry"),
            ("c", "cancel"),
            ("Tab", "actions"),
            ("Esc", "close"),
        ],
    };
    let body = theme::frame(frame, "Home", &keys);
    let roomy = body.height >= 26;
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(6),
            Constraint::Length(if roomy { 8 } else { 6 }),
            Constraint::Length(1),
        ])
        .split(body);

    // The state of the workspace, in one line.
    let (ai_style, ai_mark) = if app.ai_ready {
        (theme::success(), "●")
    } else {
        (theme::warning(), "○")
    };
    // Only the counts that are not zero.
    let summary = [
        (count("complete"), "done"),
        (count("needs_review"), "to review"),
        (running, "running"),
        (queued, "queued"),
        (count("failed"), "failed"),
    ]
    .iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect::<Vec<_>>()
    .join(" · ");
    let summary = if summary.is_empty() {
        "no documents yet".to_owned()
    } else {
        summary
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(format!("{ai_mark} AI "), ai_style),
            Span::raw(app.ai_short.clone()),
            Span::styled("  │  ", theme::border()),
            Span::styled(summary, theme::muted()),
        ])),
        rows[0],
    );

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(52.min(body.width / 2)),
            Constraint::Min(20),
        ])
        .split(rows[1]);

    // Left: what you can do. Every action shows its key and its meaning.
    let describe = columns[0].width >= 40 && rows[1].height >= ACTIONS.len() as u16 * 2 + 2;
    let actions = ACTIONS
        .iter()
        .map(|(key, label, about)| {
            let about = if *key == 'q' {
                match (running, queued) {
                    (0, 0) => "Nothing is queued.".to_owned(),
                    (0, n) => format!("{n} waiting. Files run one at a time."),
                    (_, n) => format!("Running now; {n} more waiting."),
                }
            } else if *key == 'n' && !app.ai_ready {
                "Asks for the API key when you queue.".to_owned()
            } else {
                (*about).to_owned()
            };
            let mut lines = vec![Line::from(vec![
                Span::styled(format!(" {key} "), theme::accent()),
                Span::raw(" "),
                Span::styled(*label, theme::strong()),
            ])];
            // Descriptions need room; a short terminal shows the labels only.
            if describe {
                lines.push(Line::from(Span::styled(
                    format!("    {about}"),
                    theme::muted(),
                )));
            }
            ListItem::new(lines)
        })
        .collect::<Vec<_>>();
    let mut action_state = ListState::default();
    action_state.select(Some(app.action));
    let pick = |pane: Pane| {
        if app.pane == pane {
            theme::selected()
        } else {
            theme::selected_idle()
        }
    };
    frame.render_stateful_widget(
        List::new(actions)
            .block(theme::pane(
                "What do you want to do?",
                app.pane == Pane::Actions,
            ))
            .highlight_style(pick(Pane::Actions))
            .highlight_symbol(if app.pane == Pane::Actions {
                "›"
            } else {
                " "
            }),
        columns[0],
        &mut action_state,
    );

    // Right: documents, or how to get the first one.
    let documents = theme::pane("Documents · newest first", app.pane == Pane::Documents);
    if jobs.is_empty() {
        let lines = vec![
            Line::from(Span::styled("Nothing here yet.", theme::strong())),
            Line::default(),
            Line::from(vec![
                Span::styled("n", theme::accent()),
                Span::raw(
                    "  Clean documents with AI. Pick files and a folder; each file appears here with its progress.",
                ),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("a", theme::accent()),
                Span::raw("  Parse PDFs and other documents: local, no AI and no charge."),
            ]),
            Line::default(),
            Line::from(vec![
                Span::styled("g", theme::accent()),
                Span::raw("  The guided tour explains every screen as you go."),
            ]),
        ];
        frame.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: false })
                .block(documents),
            columns[1],
        );
    } else {
        let width = columns[1].width.saturating_sub(4) as usize;
        let items = jobs
            .iter()
            .map(|job| {
                let (style, mark) = theme::status(&job.status);
                let mark = if job.status == "running" {
                    theme::spinner(app.tick)
                } else {
                    mark
                };
                let name = file_name(&job.source);
                let second = if job.status == "running" {
                    let ratio = if job.total > 0 {
                        job.done as f64 / job.total as f64
                    } else {
                        0.0
                    };
                    format!(
                        "      {} {} {}/{}",
                        progress::stage_label(&job.stage),
                        theme::bar(ratio, 12.min(width.saturating_sub(30))),
                        job.done,
                        if job.total > 0 {
                            job.total.to_string()
                        } else {
                            "?".into()
                        }
                    )
                } else {
                    format!("      {}", state(job))
                };
                ListItem::new(vec![
                    Line::from(vec![
                        Span::styled(format!(" {mark} "), style),
                        Span::styled(format!("#{:<4}", job.id), theme::muted()),
                        Span::raw(name),
                    ]),
                    Line::from(Span::styled(second, style)),
                ])
            })
            .collect::<Vec<_>>();
        let mut state = ListState::default();
        state.select(Some(app.selected));
        frame.render_stateful_widget(
            List::new(items)
                .block(documents)
                .highlight_style(pick(Pane::Documents))
                .highlight_symbol(if app.pane == Pane::Documents {
                    "›"
                } else {
                    " "
                }),
            columns[1],
            &mut state,
        );
    }

    // Detail: the selected document, or the workspace when there is none.
    let (title, detail) = match jobs.get(app.selected) {
        Some(job) => {
            let mut lines = Vec::new();
            if let Some(error) = &job.error {
                lines.push(Line::from(Span::styled(
                    if job.status == "budget_exhausted" {
                        format!(
                            "Stopped at a limit; r raises it and resumes. {}",
                            error.trim_start_matches("budget_exhausted: ")
                        )
                    } else {
                        format!("Error: {error}")
                    },
                    theme::error(),
                )));
            }
            let (style, _) = theme::status(&job.status);
            lines.push(Line::from(vec![
                Span::styled("Status  ", theme::muted()),
                Span::styled(state(job), style),
            ]));
            lines.push(Line::from(vec![
                Span::styled("From    ", theme::muted()),
                Span::raw(job.source.clone()),
            ]));
            lines.push(Line::from(vec![
                Span::styled("To      ", theme::muted()),
                Span::raw(
                    job.output
                        .clone()
                        .unwrap_or_else(|| job.destination.clone()),
                ),
            ]));
            lines.push(Line::from(vec![
                Span::styled("Usage   ", theme::muted()),
                Span::raw(format!(
                    "{} requests ({} from cache) · {} tokens in · {} out · cost {}",
                    job.requests,
                    job.cache_hits,
                    theme::grouped(job.input_tokens.max(0) as u64),
                    theme::grouped(job.output_tokens.max(0) as u64),
                    job.cost
                        .map(|n| format!("${n:.4}"))
                        .unwrap_or_else(|| "not priced".into()),
                )),
            ]));
            (format!("#{} {}", job.id, file_name(&job.source)), lines)
        }
        None => (
            "This workspace".to_owned(),
            vec![
                Line::from(vec![
                    Span::styled("Folder   ", theme::muted()),
                    Span::raw(library.root.display().to_string()),
                ]),
                Line::from(vec![
                    Span::styled("AI       ", theme::muted()),
                    Span::raw(app.ai.clone()),
                ]),
                Line::from(vec![
                    Span::styled("Engines  ", theme::muted()),
                    Span::raw(app.engines.clone()),
                ]),
                Line::from(Span::styled(
                    crate::parse_tui::latest(&library.root)
                        .unwrap_or_else(|| "Nothing has been parsed here yet.".into()),
                    theme::muted(),
                )),
            ],
        ),
    };
    frame.render_widget(
        Paragraph::new(detail)
            .wrap(Wrap { trim: false })
            .block(theme::pane(&title, false)),
        rows[2],
    );

    // The latest message.
    frame.render_widget(
        Paragraph::new(Span::styled(format!(" {}", app.message), theme::muted())),
        rows[3],
    );
}
