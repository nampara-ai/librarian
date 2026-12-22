//! The live view of one document, and the summary of a finished one. Both
//! read only the job's record and its events in the workspace database, so
//! they show the work of any pipeline and of any worker process.
use crate::{theme, ui};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyModifiers};
use librarian_native::store::{Job, Library, now};
use ratatui::{
    layout::{Constraint, Layout},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph, Wrap},
};

/// How the live view was left.
#[derive(Debug, PartialEq, Eq)]
pub enum Watched {
    /// The document finished and the owner asked for its result.
    Finished,
    /// The owner went back. The work goes on.
    Left,
}

/// A stage of a cleaning run, as the worker records it in the job.
struct Stage {
    key: &'static str,
    /// The word in the timeline.
    short: &'static str,
    /// The word in labels.
    label: &'static str,
    /// What is counted while the stage runs.
    unit: &'static str,
    about: &'static str,
}

/// The stages in the order a run passes through them.
const STAGES: [Stage; 8] = [
    Stage {
        key: "snapshotting",
        short: "copy",
        label: "Copying the source",
        unit: "",
        about: "Copying the source into the workspace. Your file itself is never changed.",
    },
    Stage {
        key: "extracting",
        short: "read",
        label: "Reading the document",
        unit: "",
        about: "Reading the document's text and structure on this computer. No model is called.",
    },
    Stage {
        key: "interpreting",
        short: "pictures",
        label: "Reading pictures",
        unit: "",
        about: "Reading pictures and scanned pages, where there are any, with local OCR or the model.",
    },
    Stage {
        key: "surveying",
        short: "survey",
        label: "Surveying",
        unit: "sections",
        about: "The model reads the document section by section to learn its subject, names and terms before anything is edited.",
    },
    Stage {
        key: "editing",
        short: "edit",
        label: "Editing",
        unit: "sections",
        about: "The model corrects each section in place: words that were mis-scanned or mis-heard, punctuation and paragraphs. Only what needs fixing is changed.",
    },
    Stage {
        key: "checking",
        short: "check",
        label: "Checking",
        unit: "sections",
        about: "The model is shown every change it made to a section, word by word. It keeps the right ones, undoes wrong ones and repairs what it missed, until it confirms the section.",
    },
    Stage {
        key: "classifying",
        short: "classify",
        label: "Classifying",
        unit: "",
        about: "Giving the document a title, a short synopsis, tags and a class.",
    },
    Stage {
        key: "exporting",
        short: "write",
        label: "Writing the result",
        unit: "",
        about: "Writing the finished Markdown into the output folder.",
    },
];

/// Stages of other pipelines that have a plain description.
fn other(stage: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match stage {
        "cleaning" => (
            "Cleaning",
            "passages",
            "The model repairs each passage of text, and every source word is accounted for.",
        ),
        "recovering" => (
            "Resuming",
            "",
            "The worker is picking the document up again from its last checkpoint.",
        ),
        "queued" | "" => (
            "Waiting",
            "",
            "The document waits for its turn. Files run one at a time.",
        ),
        _ => return None,
    })
}

fn find(stage: &str) -> Option<usize> {
    let stage = if stage == "cleaning" {
        "editing"
    } else {
        stage
    };
    STAGES.iter().position(|s| s.key == stage)
}

/// A readable name for a stage, also for stages this screen does not know.
pub fn stage_label(stage: &str) -> String {
    if let Some(i) = find(stage).filter(|_| stage != "cleaning") {
        return STAGES[i].label.to_owned();
    }
    if let Some((label, _, _)) = other(stage) {
        return label.to_owned();
    }
    let text = stage.replace('_', " ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn about(stage: &str) -> &'static str {
    if let Some((_, _, about)) = other(stage) {
        return about;
    }
    find(stage).map_or("The worker is processing the document.", |i| {
        STAGES[i].about
    })
}

fn unit(stage: &str) -> &'static str {
    if let Some((_, unit, _)) = other(stage) {
        return unit;
    }
    find(stage).map_or("", |i| STAGES[i].unit)
}

/// The document has stopped for good or for now; the live view ends.
pub fn done(status: &str) -> bool {
    matches!(
        status,
        "complete" | "needs_review" | "failed" | "cancelled" | "budget_exhausted" | "prepared"
    )
}

/// When the current run of a job began: its latest "Started processing" event.
fn started(library: &Library, job: &Job) -> i64 {
    library
        .events(Some(job.id), 500)
        .ok()
        .and_then(|events| {
            events
                .into_iter()
                .find(|(_, _, message)| message == "Started processing")
                .map(|(at, _, _)| at)
        })
        .unwrap_or(job.created)
}

fn duration(library: &Library, job: &Job) -> i64 {
    let end = if job.status == "running" {
        now()
    } else {
        job.updated
    };
    end - started(library, job)
}

fn usage(job: &Job) -> String {
    format!(
        "{} requests ({} from cache) · {} tokens in · {} out · cost {}",
        job.requests,
        job.cache_hits,
        theme::grouped(job.input_tokens.max(0) as u64),
        theme::grouped(job.output_tokens.max(0) as u64),
        job.cost
            .map(|n| format!("${n:.4}"))
            .unwrap_or_else(|| "not priced".into())
    )
}

/// Follow one document as it is processed.
pub fn watch(
    terminal: &mut ratatui::DefaultTerminal,
    library: &Library,
    id: i64,
) -> Result<Watched> {
    let mut tick = 0u64;
    let mut message = String::new();
    loop {
        let job = library.job(id)?;
        let finished = done(&job.status);
        let events: Vec<(i64, String, String)> = library
            .events(Some(id), 40)?
            .into_iter()
            .filter(|(_, level, _)| level != "geometry")
            .take(12)
            .collect();
        if theme::touring() {
            theme::guide_text(&if finished {
                "The document is finished. Press Enter to see the result.".to_owned()
            } else {
                format!(
                    "{}\nEsc returns to Home; the work continues in the background.",
                    about(&job.stage)
                )
            });
        }
        let mut keys: Vec<(&str, &str)> = Vec::new();
        if finished {
            keys.push(("Enter", "see the result"));
        } else if job.status == "running" || job.status == "queued" {
            keys.push(("p", "pause"));
        }
        keys.extend([("Esc", "back to Home"), ("Ctrl+S", "save, pause & exit")]);
        let place = format!(
            "Home · #{id} {} · live",
            crate::terminal::file_name(&job.source)
        );
        terminal.draw(|f| {
            let body = theme::frame(f, &place, &keys);
            let areas = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(if body.width < 96 { 2 } else { 1 }),
                Constraint::Length(1),
                Constraint::Length(4),
                Constraint::Length(if body.width < 96 { 3 } else { 2 }),
                Constraint::Length(1),
                Constraint::Min(3),
            ])
            .split(body);
            let (style, mark) = theme::status(&job.status);
            let mark = if job.status == "running" {
                theme::spinner(tick)
            } else {
                mark
            };
            f.render_widget(
                Paragraph::new(Line::from(vec![
                    Span::styled(format!("{mark} {}", job.status.replace('_', " ")), style),
                    Span::styled("   │   ", theme::border()),
                    Span::styled(crate::terminal::file_name(&job.source), theme::strong()),
                ])),
                areas[0],
            );

            // The path a run takes, with the present stage marked.
            let current = find(&job.stage);
            // The fast pipeline's single cleaning stage has no survey or check.
            let single = job.stage == "cleaning";
            let mut timeline = vec![Span::styled("Stages  ", theme::muted())];
            let mut first = true;
            for (i, stage) in STAGES.iter().enumerate() {
                if single && matches!(stage.key, "surveying" | "checking") {
                    continue;
                }
                if !first {
                    timeline.push(Span::styled(" › ", theme::border()));
                }
                first = false;
                let (style, text) = match current {
                    _ if finished && job.status == "complete" => {
                        (theme::success(), format!("✓ {}", stage.short))
                    }
                    Some(c) if i < c => (theme::success(), format!("✓ {}", stage.short)),
                    Some(c) if i == c && job.status == "paused" => {
                        (theme::warning(), format!("‖ {}", stage.short))
                    }
                    Some(c) if i == c && !finished => {
                        (theme::accent(), format!("▶ {}", stage.short))
                    }
                    _ => (theme::muted(), stage.short.to_owned()),
                };
                timeline.push(Span::styled(text, style));
            }
            // A finished document's record no longer says which stages ran.
            if finished && job.status == "complete" {
                timeline = vec![
                    Span::styled("Stages  ", theme::muted()),
                    Span::styled("✓ all done", theme::success()),
                ];
            }
            f.render_widget(
                Paragraph::new(Line::from(timeline)).wrap(Wrap { trim: false }),
                areas[2],
            );

            // The present stage, with a bar where it counts something.
            let ratio = if job.total > 0 {
                job.done as f64 / job.total as f64
            } else if finished {
                1.0
            } else {
                0.0
            };
            let counted = if job.total > 0 {
                let unit = unit(&job.stage);
                format!(
                    "{} of {}{}",
                    job.done,
                    job.total,
                    if unit.is_empty() {
                        String::new()
                    } else {
                        format!(" {unit}")
                    }
                )
            } else if job.done > 0 {
                format!("{} done", job.done)
            } else {
                String::new()
            };
            let label = if finished {
                "Finished".to_owned()
            } else {
                stage_label(&job.stage)
            };
            let width = (body.width as usize).saturating_sub(label.chars().count() + counted.chars().count() + 6).max(8);
            f.render_widget(
                Paragraph::new(vec![
                    Line::from(vec![
                        Span::styled(format!("{label}  "), theme::strong()),
                        Span::styled(theme::bar(ratio, width), style),
                        Span::raw(format!("  {counted}")),
                    ]),
                    Line::default(),
                    Line::from(Span::styled(
                        if finished {
                            match job.status.as_str() {
                                "complete" => "Done. Press Enter to see the result.".to_owned(),
                                "needs_review" => "Done, with parts to look at. Press Enter to see the result and the notes.".to_owned(),
                                "budget_exhausted" => "Stopped at a limit. Its work is kept; Enter shows how to raise the limit and continue.".to_owned(),
                                "failed" => format!("Stopped by an error: {}", job.error.clone().unwrap_or_default()),
                                _ => "Stopped. Its work is kept.".to_owned(),
                            }
                        } else if job.status == "paused" {
                            "Paused. Its work is kept; r on Home resumes it.".to_owned()
                        } else {
                            about(&job.stage).to_owned()
                        },
                        theme::muted(),
                    )),
                ])
                .wrap(Wrap { trim: false }),
                areas[4],
            );
            f.render_widget(
                Paragraph::new(vec![
                    Line::from(vec![
                        Span::styled("Time    ", theme::muted()),
                        Span::raw(theme::elapsed(duration(library, &job))),
                    ]),
                    Line::from(vec![
                        Span::styled("Usage   ", theme::muted()),
                        Span::raw(usage(&job)),
                    ]),
                ])
                .wrap(Wrap { trim: false }),
                areas[5],
            );
            f.render_widget(
                Paragraph::new(Span::styled(message.clone(), theme::warning())),
                areas[6],
            );
            let items = events
                .iter()
                .map(|(at, level, text)| {
                    let style = match level.as_str() {
                        "error" => theme::error(),
                        "warning" | "budget" => theme::warning(),
                        _ => theme::muted(),
                    };
                    let clock = {
                        let s = at.rem_euclid(86_400);
                        format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(format!("{clock} UTC  "), theme::muted()),
                        Span::styled(format!("{level:<7} "), style),
                        Span::raw(ui::clean(text)),
                    ]))
                })
                .collect::<Vec<_>>();
            f.render_widget(
                List::new(items).block(theme::pane("Latest events · newest first", false)),
                areas[7],
            );
        })?;
        tick += 1;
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
            KeyCode::Esc => return Ok(Watched::Left),
            code if ui::activate(code) && finished => return Ok(Watched::Finished),
            KeyCode::Char('p') if !finished => {
                message = if library.control(Some(id), "pause")? > 0 {
                    "Pause requested. Work committed so far is kept.".into()
                } else {
                    "This document is neither queued nor running.".into()
                };
            }
            _ => {}
        }
    }
}

/// What happened to a finished document, for the top of its result screen.
pub fn summary(library: &Library, job: &Job) -> Result<String> {
    let verdict = match job.status.as_str() {
        "complete" => "✓ Complete.".to_owned(),
        "needs_review" => "! Complete, with parts to look at. The review notes are listed at the end of the result.".to_owned(),
        "budget_exhausted" => "$ Stopped at a limit. Its work is kept. Raise the limit below to continue from where it stopped.".to_owned(),
        "failed" => format!("✗ Stopped by an error: {}", job.error.clone().unwrap_or_default()),
        "running" | "queued" => "▶ Still in progress.".to_owned(),
        other => other.replace('_', " "),
    };
    Ok(format!(
        "{verdict}\n\nResult   {}\nSource   {}\nTime     {}\nUsage    {}",
        job.output.as_deref().unwrap_or("not written"),
        job.source,
        theme::elapsed(duration(library, job)),
        usage(job)
    ))
}

/// Where a document's files are, and the keys to use next.
pub fn places(library: &Library, job: &Job) -> String {
    format!(
        "YOUR RESULT\n  {}\n  Plain Markdown. Open it in any text editor or Markdown viewer.\n\n\
         YOUR ORIGINAL\n  {}\n  Never changed. A copy is kept in the workspace under originals/.\n\n\
         THIS WORKSPACE\n  {}\n  Librarian's own records: the queue, copies of originals, caches,\n  the search index and the settings.\n\n\
         NEXT, FROM HOME\n  n  Clean more documents          a  Parse PDFs locally, no AI\n  s  Search everything cleaned     w  Watch a running document\n  r  Run a document again          f  Setup: provider, key, model\n  h  Every key                     g  The guided tour again\n\n\
         FROM A COMMAND LINE\n  librarian print {id}        prints the result\n  librarian changes {id}      lists what the cleaning changed",
        job.output.as_deref().unwrap_or("not written yet"),
        job.source,
        library.root.display(),
        id = job.id
    )
}
