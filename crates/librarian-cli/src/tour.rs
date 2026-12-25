//! The guided tour. It runs the real screens of the program with a caption
//! beside them, so that what it teaches is the interface itself. It sets up
//! the workspace and the provider, cleans a first document chosen by the
//! owner, shows the result and ends at Home.
//!
//! Before each step a card says what the step is for and offers to continue,
//! to skip the step or to end the guide. Esc on a card ends the guide. Esc on
//! a real screen leaves that screen as it always does, and the card of the
//! step is shown again.
use crate::{onboarding, progress, terminal::App, theme, ui};
use anyhow::Result;
use librarian_native::{
    config::Config,
    profile::{self, Ai, Location},
    store::Library,
};

/// The steps of the tour.
pub const STEPS: usize = 6;

/// The first start: offer the guided start or Home. Returns `Some(true)` for
/// the guided start, `Some(false)` for Home, and `None` when Esc closes the
/// program.
pub fn welcome(t: &mut ratatui::DefaultTerminal) -> Result<Option<bool>> {
    let body = "Librarian turns documents into clean, readable Markdown: PDFs, scans, transcripts, subtitles and Word files.\n\n\
The guided start sets everything up with you and cleans a first document, explaining each screen as you go. It asks for three things: an API key, the document, and the folder for the result. Everything else has a good default.\n\n\
You can leave the guide at any step, and take it again later with g on Home.";
    Ok(
        match ui::choose(
            t,
            "Welcome",
            body,
            &[
                "Guided start (recommended)".into(),
                "Skip — go to Home  · choose a workspace folder and start on your own".into(),
            ],
            0,
        )? {
            Some(0) => Some(true),
            Some(_) => Some(false),
            None => None,
        },
    )
}

/// The caption of the first step, shown while the workspace is chosen.
pub fn workspace_caption() {
    theme::guide_set(
        1,
        STEPS,
        "Your workspace",
        "The workspace holds Librarian's own records. Press Enter to use the suggested folder.",
    );
}

enum Card {
    Go,
    Skip,
    End,
}

/// The card before a step.
fn card(
    t: &mut ratatui::DefaultTerminal,
    step: usize,
    heading: &str,
    body: &str,
    go: &str,
) -> Result<Card> {
    theme::guide_set(
        step,
        STEPS,
        heading,
        "The first choice starts this step. Skip moves to the next one. Esc ends the guide.",
    );
    Ok(
        match ui::choose(
            t,
            &format!("Guided tour · {heading} · step {step} of {STEPS}"),
            body,
            &[go.into(), "Skip this step".into(), "End the guide".into()],
            0,
        )? {
            Some(0) => Card::Go,
            Some(1) => Card::Skip,
            _ => Card::End,
        },
    )
}

/// Run the tour. `continuing` is true when the first start has just chosen
/// the workspace with the guide, so the workspace step is done.
pub fn run(
    t: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    continuing: bool,
) -> Result<Option<Location>> {
    let result = steps(t, app, library, location, continuing);
    theme::guide_clear();
    match &result {
        Ok(_) => {
            if app.message.is_empty() || !app.message.starts_with("Guide") {
                app.message = "Guide ended. Press g to take it again.".into();
            }
        }
        Err(error) if error.is::<ui::SaveExit>() => {}
        Err(_) => {}
    }
    result
}

fn steps(
    t: &mut ratatui::DefaultTerminal,
    app: &mut App,
    library: &Library,
    location: &Location,
    continuing: bool,
) -> Result<Option<Location>> {
    // 1. The workspace.
    if !continuing {
        let body = format!(
            "The workspace is the folder where Librarian keeps its own records: copies of your originals, the queue of documents, caches, the search index and the settings.\n\nThis workspace is:\n  {}\n\nYour finished Markdown does not go here. You choose a folder for it when you clean a document. A different workspace can be chosen later under Setup.",
            location.root.display()
        );
        if let Card::End = card(t, 1, "Your workspace", &body, "Continue")? {
            return Ok(None);
        }
    }

    // 2. The AI provider and its key.
    loop {
        let config = Config::load(&location.config)?;
        let ready = matches!(profile::ai_state(location, &config), Ai::Ready);
        let body = if ready {
            format!(
                "Cleaning uses a language model run by an AI provider. This workspace is already connected:\n  {}\n\nNothing needs to be done here. Continue moves on; Setup (f on Home) changes the provider, the key or the model at any time.",
                onboarding::ai_line(location, &config)
            )
        } else {
            "Cleaning uses a language model run by an AI provider. Librarian proposes Cerebras, which is fast, and chooses its model and every other setting for you.\n\nYou need an API key from the provider. On the next screens:\n  1. Enter uses Cerebras, or you choose another provider.\n  2. You paste the key. It is shown as dots.\n  3. One small test request checks the key. The provider bills it; Librarian says so first.\n  4. Save. Nothing is stored before this.".to_owned()
        };
        match card(
            t,
            2,
            "Connect the AI",
            &body,
            if ready { "Continue" } else { "Connect" },
        )? {
            Card::End => return Ok(None),
            Card::Skip => break,
            Card::Go if ready => break,
            Card::Go => {
                if onboarding::connect(t, location.clone())?.is_some() {
                    break;
                }
                app.message = "Not connected yet.".into();
            }
        }
    }

    // 3. The document and the folder for the result.
    let mut queued: Vec<i64> = Vec::new();
    loop {
        let body = "Now choose what to clean and where the result goes. The next screen is the form behind n on Home.\n\n  1  Source: press Enter to browse. Enter opens a folder or picks a file. Space picks the whole folder you are inside.\n  2  Destination: the folder for the finished Markdown. In the browser, n makes a new folder.\n  3  Queue import: Librarian starts at once.\n\nIf the local engines are not installed yet, Librarian downloads them first. That happens once.";
        match card(t, 3, "Choose a document", body, "Open the form")? {
            Card::End => return Ok(None),
            Card::Skip => break,
            Card::Go => {
                theme::guide_text(
                    "Choose 1 to pick the source and 2 to pick the folder for the result, then 3 to queue. Enter or Space activates the focused line. Esc returns to the guide; the form is kept.",
                );
                queued = crate::terminal::import(t, app, library, location, false)?;
                if !queued.is_empty() {
                    // The form starts the work unless its box was cleared.
                    if !library.worker_running()? {
                        crate::terminal::start_worker(t, app, library, location)?;
                    }
                    break;
                }
            }
        }
    }

    // 4. Watching the work.
    let mut watched = None;
    if let Some(&id) = queued.first() {
        loop {
            theme::guide_set(
                4,
                STEPS,
                "Watch it work",
                "The stages run from left to right. The events below show what the worker is doing.",
            );
            match progress::watch(t, library, id)? {
                progress::Watched::Finished => {
                    watched = Some(id);
                    break;
                }
                progress::Watched::Left => {
                    let body = "The work continues in the background, whether this screen is open or not. Home lists the document with its progress, and w on Home opens this view again.";
                    match card(t, 4, "Watch it work", body, "Keep watching")? {
                        Card::Go => continue,
                        Card::Skip => break,
                        Card::End => return Ok(None),
                    }
                }
            }
        }
    }

    // 5. The result.
    if let Some(id) = watched {
        theme::guide_set(
            5,
            STEPS,
            "Your result",
            "Read the result opens the Markdown. What the cleaning changed lists every correction. Where everything is shows the folders and the keys to use next.",
        );
        crate::terminal::finished_screen(t, app, library, location, id)?;
    }

    // 6. Home.
    let body = "Home has two panes. The left one lists what you can do, each with its key. The right one lists your documents, newest first, with their progress.\n\n  Tab, ← →   switch between the panes\n  Enter      runs an action, or opens a document's menu\n  n          clean more documents\n  e          extract files locally into the searchable library\n  a          parse PDFs and other documents locally, with no AI and no charge\n  w          watch the selected document live\n  p r c      pause, resume or run again, cancel\n  f          Setup: provider, key, model and defaults\n  h          every key on one page\n  g          this guide again\n\nEsc closes Librarian; work in progress continues in the background. Ctrl+S pauses the work and closes.";
    if let Card::Go = card(t, 6, "Home", body, "Finish the guide")? {
        app.message = "Guide finished. Press g to take it again.".into();
    }
    Ok(None)
}
