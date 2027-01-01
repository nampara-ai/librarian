//! Interactive entry to the same portable projects used by the CLI.
use super::{batch, blocks, decide, reread::supports_cache};
use crate::ui;
use anyhow::{Context, Result, ensure};
use librarian_core::studio::Edition;
use librarian_native::studio::{
    Backend, CacheMode, ChatMode, CleanOptions, Engine, ExportOptions, Profile, Project, Recognize,
    RereadMode, RereadOptions, RereadReport,
};
use ratatui::DefaultTerminal as Term;
use std::{
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Duration,
};

pub(super) fn terminal(work: impl FnOnce(&mut Term) -> Result<()>) -> Result<()> {
    match ui::with_terminal(work) {
        Err(e) if e.is::<ui::SaveExit>() => Ok(()),
        r => r,
    }
}

fn menu(
    t: &mut Term,
    title: &str,
    hint: &str,
    labels: &[&str],
    focus: usize,
) -> Result<Option<usize>> {
    ui::choose(
        t,
        title,
        hint,
        &labels.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        focus,
    )
}

fn confirm(t: &mut Term, title: &str, hint: &str, labels: &[&str]) -> Result<Option<usize>> {
    ui::confirm(
        t,
        title,
        hint,
        &labels.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
    )
}

pub(super) fn error(t: &mut Term, e: anyhow::Error) -> Result<()> {
    if e.is::<ui::SaveExit>() {
        return Err(e);
    }
    ui::notice(
        t,
        "PDF Studio · could not complete",
        &ui::clean(&format!("{e:#}")),
    )
}

pub(super) fn display(p: &Path) -> String {
    match p.to_str().filter(|name| typed_path(name)) {
        Some(name) => name.to_owned(),
        None => format!("{p:?}"),
    }
}

fn typed_path(name: &str) -> bool {
    !name
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn folder(t: &mut Term, start: &Path, title: &str) -> Result<Option<PathBuf>> {
    let Some(mode) = menu(
        t,
        title,
        "Enter opens a folder. Space selects it.",
        &["Browse folders", "Type a path"],
        0,
    )?
    else {
        return Ok(None);
    };
    if mode == 0 {
        return ui::browse(t, start, true);
    }
    let path = ui::input(
        t,
        title,
        "Enter the full path. No shell expansion.",
        // Never turn an escaped or lossy display path into a destination.
        start
            .to_str()
            .filter(|name| typed_path(name))
            .unwrap_or_default(),
        false,
    )?;
    Ok(path
        .filter(|s| !s.trim().is_empty())
        .map(|p| PathBuf::from(p.as_str())))
}

fn destination(t: &mut Term, p: &Path, label: &str) -> Result<Option<PathBuf>> {
    let base = p.parent().unwrap_or(Path::new("."));
    let Some(parent) = folder(t, base, "PDF Studio · destination parent")? else {
        return Ok(None);
    };
    let stem = p
        .file_stem()
        .context("Select a named project or PDF")?
        .to_str()
        .filter(|name| typed_path(name))
        .unwrap_or("Document");
    let Some(name) = ui::input(
        t,
        "New folder",
        &format!("New folder in {}. Choose an unused name.", display(&parent)),
        &format!("{stem}{label}"),
        false,
    )?
    else {
        return Ok(None);
    };
    ensure!(
        !name.trim().is_empty()
            && typed_path(name.as_str())
            && Path::new(name.as_str()).file_name() == Some(name.as_str().as_ref()),
        "Choose a simple folder name"
    );
    let result = parent.join(name.as_str());
    ensure!(
        !result.try_exists()?,
        "That folder already exists. Choose a new name."
    );
    Ok(Some(result))
}

pub(super) fn reader(t: &mut Term, suggested: Engine) -> Result<Option<(&'static str, Engine)>> {
    let restricted = librarian_native::studio::restricted();
    let mut readers = vec![
        #[cfg(target_os = "macos")]
        (
            if restricted {
                "Automatic  · Apple Vision"
            } else {
                "Automatic  · Vision, PaddleOCR, Tesseract"
            },
            Engine::Auto,
        ),
        #[cfg(not(target_os = "macos"))]
        (
            if restricted {
                "Automatic  · Bundled PaddleOCR"
            } else {
                "Automatic  · PaddleOCR, then Tesseract"
            },
            Engine::Auto,
        ),
        ("PaddleOCR  · Bundled reader", Engine::Paddle),
        ("Tesseract  · Installed locally", Engine::Tesseract),
        #[cfg(target_os = "macos")]
        ("Apple Vision  · English", Engine::Vision),
        #[cfg(target_os = "macos")]
        ("Apple Vision  · Detect language", Engine::VisionDetect),
        #[cfg(target_os = "macos")]
        ("Apple Vision  · Fast English", Engine::VisionFast),
    ];
    if restricted {
        readers.retain(|r| r.1 != Engine::Tesseract);
    }
    let Some(i) = menu(
        t,
        "PDF Studio · reader",
        "Runs on this computer.",
        &readers.iter().map(|r| r.0).collect::<Vec<_>>(),
        readers
            .iter()
            .position(|r| r.1 == suggested)
            .unwrap_or_default(),
    )?
    else {
        return Ok(None);
    };
    let (label, engine) = readers[i];
    if engine != Engine::Tesseract {
        return Ok(Some((label, engine)));
    }
    Ok(ui::choose_packs(t, None)?.map(|packs| (label, Engine::TesseractWith(packs))))
}

fn import_totals(report: &batch::Batch) -> String {
    use batch::Status;
    let count = |status| {
        report
            .outcomes
            .iter()
            .filter(|o| o.status == status)
            .count()
    };
    let mut message = format!("{} saved", report.completed.len());
    for (status, label) in [
        (Status::Failed, "failed"),
        (Status::ExistingUnverified, "existing, unchecked"),
        (Status::Cancelled, "cancelled"),
        (Status::NotStarted, "not started"),
    ] {
        let n = count(status);
        if n != 0 {
            message.push_str(&format!(" · {n} {label}"));
        }
    }
    message
}

fn import(t: &mut Term, library: &Path, source: PathBuf) -> Result<Option<PathBuf>> {
    let directory = source.is_dir();
    let Some(index) = menu(
        t,
        "PDF Studio · recognition",
        &display(&source),
        &[
            "Embedded text  · Fast. Keep scans available as pictures.",
            "Missing text  · Read gaps in scans and badly damaged fonts.",
            "All images  · Read even overlapping images and badly damaged fonts.",
            "Scan from pixels  · OCR every page and ignore PDF text. Keeps the PDF.",
        ],
        0,
    )?
    else {
        return Ok(None);
    };
    let ocr = [
        Recognize::Off,
        Recognize::Missing,
        Recognize::All,
        Recognize::Scan,
    ][index];
    let engine = if ocr == Recognize::Off {
        Engine::Auto
    } else {
        let Some((_, engine)) = reader(t, Engine::Auto)? else {
            return Ok(None);
        };
        engine
    };
    let (out, recursive) = if directory {
        let Some(scope) = menu(
            t,
            "Import PDFs",
            "Process one document at a time.",
            &["This folder only", "Include subfolders"],
            0,
        )?
        else {
            return Ok(None);
        };
        let Some(out) = folder(t, &source, "Folder to receive projects")? else {
            return Ok(None);
        };
        (out, scope == 1)
    } else {
        let Some(out) = destination(t, &source, ".librarian")? else {
            return Ok(None);
        };
        (out, false)
    };
    let library = library.to_owned();
    let ended = ui::studio_task(
        t,
        "PDF Studio · Import",
        "Esc requests a stop. Completed projects remain available.",
        move |tx, cancel| {
            let jobs = if directory {
                let _ = tx.send("Looking for PDFs…".into());
                match batch::queue(&source, &out, recursive, &cancel)? {
                    batch::Discovery::Interrupted(partial) => return Ok(partial),
                    batch::Discovery::Ready(jobs) => jobs,
                }
            } else {
                batch::explicit(source, out)
            };
            ensure!(!jobs.is_empty(), "No eligible PDFs in this folder");
            let result = batch::run(
                jobs,
                &library,
                None,
                ocr,
                engine,
                &cancel,
                |i, n, path, page, pages| {
                    if page == 0 || page % 8 == 0 || ocr != Recognize::Off {
                        let file = path.file_name().unwrap_or_default().to_string_lossy();
                        let _ = tx.send(format!(
                            "File {i}/{n} · {} · page {}/{pages}",
                            ui::clean(&file),
                            page + 1
                        ));
                    }
                    Ok(())
                },
            )?;
            let _ = tx.send(import_totals(&result));
            Ok(result)
        },
    )?;
    let (report, back) = match ended {
        ui::Ended::Continue(value) => (value, false),
        ui::Ended::Back(Some(value)) => (value, true),
        ui::Ended::Back(None) => return Ok(None),
    };
    if back || report.stop_reason.is_some() || !report.failed.is_empty() {
        let mut lines = vec![import_totals(&report)];
        if report.stop_reason == Some(batch::StopReason::DiscoveryInterrupted) {
            lines.push("Search stopped early. More files may remain.".into());
        }
        for row in &report.outcomes {
            let label = match row.status {
                batch::Status::Completed => "Saved",
                batch::Status::Failed => "Failed",
                batch::Status::ExistingUnverified => "Exists, unchecked",
                batch::Status::Cancelled => "Cancelled",
                batch::Status::NotStarted => "Not started",
            };
            lines.push(format!(
                "{label} · {} → {}",
                display(&row.source),
                display(&row.target)
            ));
            if row.status == batch::Status::Failed
                && let Some(reason) = row.index.and_then(|i| report.failed.get(i))
            {
                lines.push(ui::clean(&reason.message));
            }
        }
        ui::notice(t, "PDF Studio · Import report", &lines.join("\n"))?;
        if back || report.stop_reason.is_some() {
            return Ok(None);
        }
    }
    if report.completed.len() <= 1 {
        return Ok(report.completed.into_iter().next().map(|r| r.project));
    }
    let files: Vec<_> = report
        .completed
        .iter()
        .map(|r| format!("{}  · {} pages", display(&r.project), r.pages))
        .collect();
    Ok(ui::choose(
        t,
        "PDF Studio · saved projects",
        "Select a project to open.",
        &files,
        0,
    )?
    .map(|i| report.completed[i].project.clone()))
}

pub(super) fn review(
    t: &mut Term,
    library: &Path,
    project: &Path,
    edition: Option<&Path>,
    against: Option<&Path>,
) -> Result<()> {
    let p = Project::open(project)?;
    let (mut sheet, history) = p.review_with_history(edition)?;
    if let Some(path) = against {
        let scan = Project::open(path)?;
        p.annotate_scan(&mut sheet, &scan)?;
    }
    decide::review(t, &mut sheet, &history, &p, library, edition)
}

#[cfg(feature = "rank-only")]
fn backend(t: &mut Term, project: &Path) -> Result<Option<(Backend, Profile, ChatMode)>> {
    if menu(
        t,
        "Clean with AI · likelihood",
        "Bundled librarian-rank scores fixed choices locally. You must review the result.",
        &["Select a local GGUF model", "Back"],
        0,
    )? != Some(0)
    {
        return Ok(None);
    }
    let start = project.parent().unwrap_or(Path::new("."));
    ui::browse(t, start, false)?
        .map(|model| crate::proof::likelihood(model, 3).map(|(b, p)| (b, p, ChatMode::Automatic)))
        .transpose()
}

#[cfg(not(feature = "rank-only"))]
fn backend(t: &mut Term, project: &Path) -> Result<Option<(Backend, Profile, ChatMode)>> {
    let bundled = crate::proof::bundled_ranker();
    let mut choices = vec![
        "Scored · Local GGUF with llama-server",
        "Private service · Unix socket, loopback or private HTTPS",
        "Likelihood · Local GGUF with a custom librarian-rank path",
    ];
    let default = match &bundled {
        Ok(Some(_)) => {
            choices.push("Likelihood · Fast local GGUF scoring with bundled librarian-rank");
            choices.len() - 1
        }
        Ok(None) => 0,
        Err(error) => {
            ui::notice(t, "Bundled librarian-rank unavailable", &error.to_string())?;
            0
        }
    };
    let small_chat = choices.len();
    choices.push("Scored · Low memory · Local GGUF on CPU with one thread");
    let Some(mode) = menu(
        t,
        "Clean with AI · choose a runtime",
        "The model sees fixed choices and nearby text. You must review the result.",
        &choices,
        default,
    )?
    else {
        return Ok(None);
    };
    let start = project.parent().unwrap_or(Path::new("."));
    let (mode, chat_mode) = if mode == small_chat {
        (0, ChatMode::LowMemory)
    } else {
        (mode, ChatMode::Automatic)
    };
    if mode != 1 {
        let Some(model) = ui::browse(t, start, false)? else {
            return Ok(None);
        };
        ensure!(model.is_file(), "Select a local GGUF model file");
        let installed = match mode {
            0 => crate::proof::standalone_binary().ok(),
            2 => None,
            _ => Some(bundled?.context("Bundled librarian-rank unavailable")?),
        };
        let executable = if let Some(file) = installed {
            file
        } else {
            let title = if mode == 0 {
                "Select a trusted llama-server executable"
            } else {
                "Select a trusted librarian-rank executable"
            };
            ui::notice(t, title, "Use a verified offline installation.")?;
            let Some(binary) = ui::browse(t, start, false)? else {
                return Ok(None);
            };
            if confirm(
                t,
                "Confirm executable",
                &display(&binary),
                &["Go back", "Run this trusted program"],
            )? != Some(1)
            {
                return Ok(None);
            }
            binary
        };
        if mode != 0 {
            return crate::proof::likelihood(executable, model, 3)
                .map(|(b, p)| Some((b, p, ChatMode::Automatic)));
        }
        return Ok(Some((
            Backend::Standalone {
                model,
                executable,
                threads: if chat_mode == ChatMode::LowMemory {
                    1
                } else {
                    3
                },
            },
            Profile::Scored,
            chat_mode,
        )));
    }
    let Some(address) = ui::input(
        t,
        "Private service",
        "Literal address only. The assistant never chooses a server.",
        "http://127.0.0.1:8080",
        false,
    )?
    else {
        return Ok(None);
    };
    let Some(model) = ui::input(
        t,
        "Model ID",
        "Enter the model alias served by this installation.",
        "",
        false,
    )?
    else {
        return Ok(None);
    };
    let Some(revision) = ui::input(
        t,
        "Service revision",
        "Use a different label when weights change under the same alias. Optional.",
        "",
        false,
    )?
    else {
        return Ok(None);
    };
    let revision = (!revision.trim().is_empty()).then(|| revision.to_string());
    let Some(protocol) = menu(
        t,
        "Service capabilities",
        "Choose a mode the server supports.",
        &[
            "Single token",
            "Single token with log probabilities",
            "Structured JSON response",
        ],
        0,
    )?
    else {
        return Ok(None);
    };
    let profile = [Profile::Portable, Profile::Scored, Profile::Structured][protocol];
    let Some(auth) = menu(
        t,
        "Service authentication",
        "Using a token turns off saved decisions for this run.",
        &["No token", "Use LIBRARIAN_LOCAL_TOKEN from the environment"],
        0,
    )?
    else {
        return Ok(None);
    };
    let bearer = if auth == 1 {
        Some(
            std::env::var("LIBRARIAN_LOCAL_TOKEN")
                .ok()
                .context("Set LIBRARIAN_LOCAL_TOKEN before starting Studio")?,
        )
    } else {
        None
    };
    let ca = if address.starts_with("https://") {
        let Some(trust) = menu(
            t,
            "Service trust",
            "Select server trust roots.",
            &["Standard roots", "Add a trusted PEM file"],
            0,
        )?
        else {
            return Ok(None);
        };
        if trust == 1 {
            let Some(path) = ui::browse(t, start, false)? else {
                return Ok(None);
            };
            ensure!(
                path.is_file() && path.metadata()?.len() <= 1_048_576,
                "Select a PEM file up to 1 MiB"
            );
            Some(std::fs::read(path)?)
        } else {
            None
        }
    } else {
        None
    };
    Ok(Some((
        Backend::Service {
            endpoint: address.to_string(),
            model: model.to_string(),
            ca,
            bearer,
            revision,
        },
        profile,
        ChatMode::Automatic,
    )))
}

fn internal_copy(t: &mut Term, project: &Project, output: &Path) -> Result<Option<bool>> {
    let pages = project.sensitive_pages();
    if pages.is_empty() {
        return Ok(Some(false));
    }
    let hint = format!(
        "{} page(s) have covered text, redaction marks, blank previews with text or incomplete annotation checks. Check {:?}. Text, images and AI requests can reveal hidden material. Studio cannot remove or certify redactions.\nDestination  {}",
        pages.len(),
        &pages[..pages.len().min(10)],
        display(output)
    );
    Ok(
        match confirm(
            t,
            "Check sensitive content",
            &hint,
            &["Back to project", "Continue with a sensitive working copy"],
        )? {
            Some(1) => Some(true),
            _ => None,
        },
    )
}

fn confirm_pending_ocr(t: &mut Term, project: &Project, action: &str) -> Result<bool> {
    let pages = project.pending_ocr_pages();
    if pages.is_empty() {
        return Ok(true);
    }
    let hint = format!(
        "{}\nText may be incomplete. Choose Reread locally to try OCR first.",
        super::pending_ocr_notice(&pages)
    );
    Ok(confirm(
        t,
        "Unread image regions",
        &hint,
        &["Back to project", action],
    )? == Some(1))
}

fn clean(t: &mut Term, library: &Path, path: &Path, project: Project) -> Result<()> {
    if !confirm_pending_ocr(t, &project, "Clean as a working copy")? {
        return Ok(());
    }
    let Some((backend, profile, chat_mode)) = backend(t, path)? else {
        return Ok(());
    };
    let Some(out) = destination(t, path, " - Reading")? else {
        return Ok(());
    };
    let Some(sensitive_copy) = internal_copy(t, &project, &out)? else {
        return Ok(());
    };
    let target = match &backend {
        Backend::Ranker { model, .. } => format!("Likelihood · {}", display(model)),
        #[cfg(feature = "rank-only")]
        _ => anyhow::bail!("This build requires bundled librarian-rank"),
        #[cfg(not(feature = "rank-only"))]
        Backend::Standalone { model, .. } => match chat_mode {
            ChatMode::Automatic => display(model),
            ChatMode::LowMemory => format!("Low-memory chat · {}", display(model)),
        },
        #[cfg(not(feature = "rank-only"))]
        Backend::Service {
            model, endpoint, ..
        } => format!("{} at {}", ui::clean(model), ui::clean(endpoint)),
    };
    let no_reuse = backend.decision_cache_mode(CacheMode::Reuse) == CacheMode::Off;
    let cache = if no_reuse {
        CacheMode::Off
    } else {
        let hint = format!(
            "A reusable local decision cache may be written in the original project.\n{target}\nPublish to {}.",
            display(&out)
        );
        match confirm(
            t,
            "Clean with AI",
            &hint,
            &[
                "Back",
                "Run or resume",
                "Recompute decisions and cache them",
                "Run without cache",
            ],
        )? {
            Some(1) => CacheMode::Reuse,
            Some(2) => CacheMode::Fresh,
            Some(3) => CacheMode::Off,
            _ => return Ok(()),
        }
    };
    #[cfg(not(feature = "rank-only"))]
    if let Backend::Service { endpoint, .. } = &backend {
        let hint = if no_reuse {
            format!(
                "This service receives excerpts from the document.\n{target}\nDecisions are not cached with a token.\nPublish to {}.",
                display(&out)
            )
        } else {
            format!(
                "This service receives excerpts from the document.\n{}",
                ui::clean(endpoint)
            )
        };
        if confirm(
            t,
            "Clean with AI · confirm service",
            &hint,
            &["Back to project", "Send excerpts and clean"],
        )? != Some(1)
        {
            return Ok(());
        }
    }
    let options = CleanOptions {
        sensitive_copy,
        parent: None,
        mark_revision: project.marks_for(&[])?.1,
        backend,
        profile,
        output: out.clone(),
        page: None,
        cache,
    };
    let lib = library.to_owned();
    let hint = match cache {
        CacheMode::Off => "Esc stops work. Decisions are not cached.",
        _ if profile == Profile::Likelihood => {
            "Esc requests a stop. Allow up to five seconds to confirm scored comparisons."
        }
        _ => "Esc stops work. Saved decisions can be reused.",
    };
    let saved = ui::studio_task(t, "Clean with AI", hint, move |tx, cancel| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let summary = runtime.block_on(async {
            let scores = crate::proof::ScoreCheckpoint::default();
            let run = project.clean_with_chat_mode(&lib, options, chat_mode, |p| {
                scores.observe(&p);
                ensure!(!cancel.load(Ordering::Relaxed), ui::StudioStopped);
                let _ = tx.send(p.to_string());
                Ok(())
            });
            // The synchronous save cannot poll the timer. Read the flag
            // again under the project lock, immediately before publication.
            let guard = cancel.clone();
            let run = librarian_native::studio::host::with_publication_check(
                move || {
                    ensure!(!guard.load(Ordering::Relaxed), ui::StudioStopped);
                    Ok(())
                },
                run,
            );
            tokio::pin!(run);
            let stop = async {
                while !cancel.load(Ordering::Relaxed) {
                    tokio::time::sleep(Duration::from_millis(80)).await;
                }
            };
            let r = tokio::select! {
                biased;
                result = run.as_mut() => result?,
                _ = stop => {
                    ensure!(scores.pending(profile, cache), ui::StudioStopped);
                    crate::proof::ScoreCheckpoint::finish(
                        run.as_mut(),
                        "Stopped. Could not confirm the last checkpoint. Choose Recompute decisions and cache them to retry.",
                    ).await?
                }
            };
            Ok::<_, anyhow::Error>(format!(
                "{} proposed · {} kept · {} for review · {} unresolved. Saved {}",
                r.recommended,
                r.kept,
                r.review,
                r.unresolved,
                display(&r.output)
            ))
        })?;
        let _ = tx.send(summary.clone());
        Ok((summary, cancel))
    })?;
    match saved {
        ui::Ended::Continue(_) => review(t, library, path, Some(&out), None)?,
        ui::Ended::Back(Some((summary, cancel))) if cancel.load(Ordering::Relaxed) => {
            ui::notice(
                t,
                "PDF Studio · edition saved despite stop request",
                &summary,
            )?;
        }
        ui::Ended::Back(_) => {}
    }
    Ok(())
}

fn export(t: &mut Term, library: &Path, path: &Path, project: Project) -> Result<()> {
    let Some(kind) = menu(
        t,
        "Export project",
        "Export the current revision. A model is never started.",
        &[
            "Reading copy  · Flowing Markdown and local images",
            "Transcript  · Keep page markers and running matter",
            "Text only  · Reading copy for search and indexing",
            "Text only  · Transcript with page markers",
        ],
        0,
    )?
    else {
        return Ok(());
    };
    if kind >= 2 && !confirm_pending_ocr(t, &project, "Export a text-only working copy")? {
        return Ok(());
    }
    let mode = [Edition::Reading, Edition::Transcript][kind % 2];
    let amounts = project.amount_review();
    if !amounts.is_empty()
        && confirm(
            t,
            "Review table amounts",
            &super::amount_notice(&amounts),
            &["Back to project", "Export a working copy"],
        )? != Some(1)
    {
        return Ok(());
    }
    let legacy_marks = project.legacy_mark_pages(mode);
    if !legacy_marks.is_empty()
        && confirm(
            t,
            "Check earlier edits",
            &super::legacy_mark_notice(&legacy_marks),
            &["Back to project", "Export with advisory"],
        )? != Some(1)
    {
        return Ok(());
    }
    let references = project.uncertain_reference_pages(mode);
    if !references.is_empty()
        && confirm(
            t,
            "Check edited references",
            &super::reference_notice(&references),
            &["Back to project", "Export with advisory"],
        )? != Some(1)
    {
        return Ok(());
    }
    let replacement_pages = project.replacement_character_pages(mode);
    if !replacement_pages.is_empty()
        && confirm(
            t,
            "Replacement characters",
            &super::replacement_notice(&replacement_pages),
            &["Back to project", "Export with replacement characters"],
        )? != Some(1)
    {
        return Ok(());
    }
    let Some(out) = destination(t, path, " - Export")? else {
        return Ok(());
    };
    let Some(sensitive_copy) = internal_copy(t, &project, &out)? else {
        return Ok(());
    };
    let lib = library.to_owned();
    let dest = display(&out);
    ui::studio_publish(t, move |messages| {
        let n = project.pending_ocr_pages().len();
        let caution = if n == 0 {
            String::new()
        } else {
            format!("\nPossible unread text on {n} page(s). Check receipt.json or run Reread.")
        };
        let dest = format!("{dest}\n{RECEIPT_SCOPE}");
        let text_only = kind >= 2;
        let images = project.publish_with_progress(
            &lib,
            &out,
            ExportOptions {
                edition: mode,
                text_only,
                reuse_page: !text_only,
                sensitive_copy,
            },
            |step| {
                messages.send(step.to_string())?;
                Ok(())
            },
        )?;
        if text_only {
            return Ok(format!("Saved text.md and receipt.json{caution}\n{dest}"));
        }
        Ok(format!(
            "Saved {images} images, edition.md, text.md and receipt.json{caution}\n{dest}"
        ))
    })
}

fn verify_edition(t: &mut Term, path: &Path) -> Result<()> {
    let Some(dir) = folder(
        t,
        path.parent().unwrap_or(Path::new(".")),
        "Choose an edition with a receipt",
    )?
    else {
        return Ok(());
    };
    let check = librarian_native::studio::verify(&dir, None, Some(path))?;
    let mut rows = vec![
        display(&dir),
        format!(
            "{} files match the receipt. The project revision matches.",
            check.files
        ),
    ];
    match &check.print_summary {
        None => rows.push("No source measurement report. Coverage unknown.".into()),
        Some(report) if report.pages == 0 => rows.push("No print checks recorded on this source.".into()),
        Some(report) => rows.push(format!(
            "Source counts match on {} pages. Readings with ink measurements {}. Without {}. Contrasting ink {}. Recovered signs {}.",
            report.pages, report.ink_measured, report.ink_unmeasured, report.contrasting_ink, report.math_signs
        )),
    }
    if check.proposal {
        rows.push(format!(
            "Replayed proposed readings against the project ({})",
            check.proposed_changes
        ));
        if check.marks_current == Some(false) {
            rows.push("Review marks changed. Run Clean again before applying the patch.".into());
        }
    }
    rows.push(format!(
        "\nReceipt BLAKE3\n{}\n\nCompare with an independently saved digest. This does not prove authorship.",
        check.receipt_blake3
    ));
    rows.push(RECEIPT_SCOPE.into());
    ui::notice(t, "Edition check", &rows.join("\n"))
}

const RECEIPT_SCOPE: &str = "The receipt checks file integrity. Check wording against the PDF.\n\
    studio audit --against reports both revision IDs separately.\n\
    It compares original source words. Review saved edits separately.";

fn require_unused(path: &Path) -> Result<()> {
    // Unlike exists(), this also rejects a dangling symlink.
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => anyhow::bail!("Already exists: {}. Choose another name.", display(path)),
    }
}

fn reread_pages(t: &mut Term, mode: RereadMode) -> Result<Option<Vec<u32>>> {
    let (title, hint) = match mode {
        RereadMode::Scan => (
            "Scan pages in a new copy",
            "Enter PDF page numbers separated by commas. The scan replaces text, links and document outline entries on these pages in the new copy.",
        ),
        RereadMode::Selective | RereadMode::Structure | RereadMode::Dividers => (
            "Reread · PDF pages",
            "Enter PDF page numbers separated by commas, or leave blank for all eligible pages. Sensitive and protected pages are skipped.",
        ),
        _ => return Ok(Some(Vec::new())),
    };
    let Some(selection) = ui::input(t, title, hint, "", false)? else {
        return Ok(None);
    };
    if mode != RereadMode::Scan && selection.trim().is_empty() {
        return Ok(Some(Vec::new()));
    }
    let pages = selection
        .split(',')
        .map(|token| token.trim().parse::<u32>())
        .collect::<Result<Vec<_>, _>>()
        .context("Enter page numbers separated by commas")?;
    Ok(Some(pages))
}

fn page_summary(label: &str, mut pages: impl Iterator<Item = u32>) -> String {
    let shown = pages
        .by_ref()
        .take(6)
        .map(|page| page.to_string())
        .collect::<Vec<_>>();
    if shown.is_empty() {
        return format!("{label} (0)");
    }
    let more = pages.count();
    let total = shown.len() + more;
    let suffix = if more == 0 { "" } else { " …" };
    format!("{label} ({total}) · {}{suffix}", shown.join(", "))
}

fn reread_result(report: &RereadReport, child: &Project) -> String {
    let mut result = match report.plan.mode {
        RereadMode::Structure => {
            format!(
                "{}\n{}\n{}",
                page_summary("Layout inferred", report.structure_pages.iter().copied()),
                page_summary(
                    "Unavailable, empty or sideways",
                    report.plan.structure_skipped.keys().copied()
                ),
                page_summary(
                    "Protected or sensitive",
                    report.plan.protected.iter().copied()
                )
            )
        }
        RereadMode::Dividers => {
            use librarian_native::studio::DividerOutcome;
            let held: std::collections::BTreeSet<_> = report
                .divider_readings
                .iter()
                .filter(|r| !matches!(r.outcome, DividerOutcome::Added | DividerOutcome::Clear))
                .map(|r| r.page)
                .collect();
            format!(
                "Index letters · {} gaps · {} OCR calls · {} letters added\n{}\nCheck the printed letters and reread.json before using the copy.",
                report.plan.regions,
                report.recognized,
                report.words_added,
                page_summary("Pages with unresolved marks", held.into_iter())
            )
        }
        RereadMode::Selective => {
            let mut summary = format!(
                "Selective OCR · {} calls · {} words added · {} new conflicts",
                report.recognized, report.words_added, report.new_conflicts
            );
            let pending = child.pending_ocr_pages();
            if !pending.is_empty() {
                summary.push_str(&format!(
                    "\nWhole copy · {}",
                    super::pending_ocr_notice(&pending)
                ));
            }
            summary
        }
        _ => {
            let mut summary = String::new();
            if !report.scan_no_text.is_empty() {
                summary.push_str(&format!(
                    "No text recognized on PDF pages {:?}. Check the scans.\n",
                    report.scan_no_text
                ));
            }
            if let Some(slots) = report.mapping_displaced {
                summary.push_str(&format!(
                    "{} · {slots} original words retained for inspection\n{}\n",
                    page_summary(
                        "Font recovery accepted",
                        report.mapping_recovered.iter().copied()
                    ),
                    page_summary(
                        "Original text kept",
                        report.mapping_retained.iter().copied()
                    )
                ));
            }
            if let Some(before) = report.words_replaced {
                summary.push_str(&format!(
                    "Words on selected pages · {before} before · {} after\n",
                    report.words_added
                ));
            }
            format!(
                "{summary}{} cached · {} OCR calls",
                report.cached, report.recognized
            )
        }
    };
    if !report.detached_pages.is_empty() {
        result.push('\n');
        result.push_str(&page_summary(
            "Check page breaks",
            report.detached_pages.iter().copied(),
        ));
    }
    result
}

fn reread(t: &mut Term, library: &Path, path: &Path, project: Project) -> Result<Option<PathBuf>> {
    let modes = [
        ("Focused  · Recommended", RereadMode::Focused),
        ("Missing  · Only where text is missing", RereadMode::Missing),
        ("All  · All eligible regions", RereadMode::All),
        (
            "Scan pages  · Replace selected pages from visible print",
            RereadMode::Scan,
        ),
        (
            "Selective  · OCR for likely text in unread images",
            RereadMode::Selective,
        ),
        (
            "Structure  · Infer layout with installed models, no OCR",
            RereadMode::Structure,
        ),
        (
            "Dividers  · Check missing letters in scanned indexes",
            RereadMode::Dividers,
        ),
    ];
    let Some(i) = menu(
        t,
        "PDF Studio · reread locally",
        "Keep the original project. Choose how to read the new copy.",
        &modes.map(|(label, _)| label),
        0,
    )?
    else {
        return Ok(None);
    };
    let mode = modes[i].1;
    let Some(pages) = reread_pages(t, mode)? else {
        return Ok(None);
    };
    let plan = project.plan_reread(mode, &pages)?;
    if mode == RereadMode::Scan && !plan.protected.is_empty() {
        ui::notice(
            t,
            "Cannot replace protected pages",
            &format!(
                "Check edit history, covered text, redactions, blank previews with text or missing annotation checks on PDF pages {:?}. Choose other pages.",
                plan.protected
            ),
        )?;
        return Ok(None);
    }
    let skipped = || {
        page_summary(
            "Skipped protected or sensitive pages",
            plan.protected.iter().copied(),
        )
    };
    let (counts, empty) = match mode {
        RereadMode::Structure => {
            let candidates =
                page_summary("Layout candidates", plan.structure_pages.iter().copied());
            (
                format!(
                    "{candidates}\n{}\n{}",
                    page_summary(
                        "Unavailable, empty or sideways",
                        plan.structure_skipped.keys().copied()
                    ),
                    skipped()
                ),
                plan.structure_pages.is_empty(),
            )
        }
        RereadMode::Dividers => {
            let targets = page_summary("PDF pages", plan.pages.iter().map(|job| job.page));
            (
                format!(
                    "{} possible divider gaps · {targets}\n{}",
                    plan.regions,
                    skipped()
                ),
                plan.regions == 0,
            )
        }
        RereadMode::Selective => {
            let targets = page_summary("PDF pages", plan.pages.iter().map(|job| job.page));
            (
                format!("{} OCR regions · {targets}\n{}", plan.regions, skipped()),
                plan.regions == 0,
            )
        }
        _ => {
            let mut summary = format!(
                "{} pages · {} OCR regions · {} bullet checks · {} protected pages skipped",
                plan.pages.len(),
                plan.regions,
                plan.marker_probes,
                plan.protected.len()
            );
            let mut mappings = plan
                .pages
                .iter()
                .filter(|job| !job.mapping_slots.is_empty())
                .map(|job| job.page)
                .peekable();
            if mappings.peek().is_some() {
                summary.push('\n');
                summary.push_str(&page_summary("Check damaged text against print", mappings));
            }
            (summary, plan.pages.is_empty())
        }
    };
    if empty {
        let title = match mode {
            RereadMode::Structure => "PDF Studio · no eligible layout pages",
            RereadMode::Selective => "PDF Studio · no regions selected for OCR",
            RereadMode::Dividers => "PDF Studio · no eligible index gaps",
            _ => "PDF Studio · nothing to reread",
        };
        ui::notice(t, title, &counts)?;
        return Ok(None);
    }
    let (label, engine) = if mode == RereadMode::Structure {
        ("Requires installed structure models · no OCR", Engine::Auto)
    } else if plan.regions == 0 {
        ("Marker check", Engine::Auto)
    } else {
        // The terminal always asks for an explicit choice, including after a move
        // to a platform where the previous page reader is unavailable.
        let suggested = super::reread::default_reader(&project, mode, &pages).unwrap_or_default();
        let Some(chosen) = reader(t, suggested)? else {
            return Ok(None);
        };
        chosen
    };
    drop(plan);
    let source = path.canonicalize()?;
    let parent = source.parent().context("Select a named project folder")?;
    let stem = source
        .file_stem()
        .context("Select a named project folder")?
        .to_str()
        .filter(|name| typed_path(name))
        .unwrap_or("Document");
    let hint = format!(
        "New sibling in {}. Enter a folder name only.",
        display(parent)
    );
    let Some(name) = ui::input(
        t,
        "Reread · new project",
        &hint,
        &format!("{stem} - Reread.librarian"),
        false,
    )?
    else {
        return Ok(None);
    };
    let name = name.as_str();
    ensure!(
        !name.trim().is_empty()
            && !name.chars().any(char::is_control)
            && Path::new(name).file_name() == Some(name.as_ref()),
        "Choose a simple folder name"
    );
    let output = parent.join(name);
    require_unused(&output)?;
    if internal_copy(t, &project, &output)?.is_none() {
        return Ok(None);
    }
    let action = if mode == RereadMode::Scan {
        format!("Scan PDF pages {pages:?} in the new copy")
    } else {
        format!("{mode:?}")
    };
    let disclosure = match mode {
        RereadMode::Selective => {
            "No cache. Some images may remain unread. Skipped pages stay in the copy."
        }
        RereadMode::Dividers => {
            "No cache. Only matching isolated letters are added. Automatic tries fast Apple Vision first on macOS."
        }
        RereadMode::Structure => {
            "No cache. Reading order and tables may change. Skipped pages stay in the copy."
        }
        _ => "A reusable local OCR cache may be written in the original project.",
    };
    let summary = format!(
        "{action} · {label}\n{counts}\n{disclosure}\nThe copy keeps the original PDF and pre-edit text. No AI edition carries over.\nNew project  {}",
        display(&output)
    );
    let cache = if supports_cache(mode) {
        match confirm(
            t,
            "Confirm local reread",
            &summary,
            &[
                "Back",
                "Reread and open new project",
                "Reread fresh and update cache",
                "Reread without cache",
            ],
        )? {
            Some(1) => CacheMode::Reuse,
            Some(2) => CacheMode::Fresh,
            Some(3) => CacheMode::Off,
            _ => return Ok(None),
        }
    } else {
        if confirm(
            t,
            "Confirm local reread",
            &summary,
            &["Back", "Reread and open new project"],
        )? != Some(1)
        {
            return Ok(None);
        }
        CacheMode::Off
    };

    let title = match mode {
        RereadMode::Selective => "PDF Studio · selective OCR",
        RereadMode::Dividers => "PDF Studio · checking index letters",
        RereadMode::Structure => "PDF Studio · layout inference",
        _ => "PDF Studio · local reread",
    };
    let root = library.to_owned();
    let ended = ui::studio_task(
        t,
        title,
        "Esc requests a stop at the next progress check. Saving may finish first.",
        move |tx, cancel| {
            require_unused(&output)?;
            ensure!(!cancel.load(Ordering::Relaxed), ui::StudioStopped);
            let options = RereadOptions {
                mode,
                engine,
                pages: &pages,
                cache,
            };
            let report = project.reread(&root, &output, options, |done, total, page| {
                ensure!(!cancel.load(Ordering::Relaxed), ui::StudioStopped);
                let _ = tx.send(if page == 0 {
                    "Saving and verifying the new project…".into()
                } else {
                    format!("Page {page} · {done}/{total} complete")
                });
                Ok(())
            })?;
            let child = Project::open(&output)
                .with_context(|| format!("Could not reopen {}", display(&output)))?;
            // StudioProgress retains just the latest message. Keep any warning
            // and the destination together in the final report.
            let summary = format!(
                "{}\nSaved {}",
                reread_result(&report, &child),
                display(&output)
            );
            let _ = tx.send(summary.clone());
            Ok((output, summary, cancel))
        },
    )?;
    Ok(match ended {
        ui::Ended::Continue((output, ..)) => Some(output),
        // A stop after the last progress check can race publication. Back
        // skips the normal report in that case, but the child still exists.
        ui::Ended::Back(Some((_, summary, cancel))) if cancel.load(Ordering::Relaxed) => {
            ui::notice(
                t,
                "PDF Studio · reread saved despite stop request",
                &summary,
            )?;
            None
        }
        ui::Ended::Back(_) => None,
    })
}

fn workspace(t: &mut Term, library: &Path, path: &Path) -> Result<()> {
    let mut active = path.to_owned();
    let mut last = 0;
    loop {
        let path = active.as_path();
        let p = Project::open(path)?;
        let mut hint = format!(
            "{} · {} pages · revision {} · {} findings",
            display(path),
            p.map.input.pages.len(),
            p.version.sequence,
            p.map.findings.len()
        );
        let holds = p.publication_holds();
        if let Some(first) = holds.first() {
            hint = format!(
                "Publication held on {} page(s) · Page {} has {} · {}",
                holds.len(),
                first.page,
                first
                    .reasons
                    .iter()
                    .map(|r| r.label())
                    .collect::<Vec<_>>()
                    .join(" and "),
                hint
            );
        }
        let marked = p.legacy_mark_pages(Edition::Transcript).len();
        if marked > 0 {
            hint.push_str(&format!(" · Check earlier marks on {marked} page(s)"));
        }
        let replacement = p.replacement_character_pages(Edition::Transcript).len();
        if replacement > 0 {
            hint.push_str(&format!(" · U+FFFD on {replacement} page(s)"));
        }
        let unread = p.pending_ocr_pages().len();
        if unread > 0 {
            hint.push_str(&format!(" · Pages needing OCR ({unread})"));
        }
        if p.version.legacy_history {
            hint.push_str(" · earlier history has no checksum");
        }
        if !p.damaged_images().is_empty() {
            hint.push_str(" · damaged images");
        }
        let labels = [
            "Inspect and edit blocks",
            "Review OCR choices",
            "Clean with AI",
            "Review a saved AI edition",
            "Export current revision",
            "Inspect findings",
            "Reread locally  · New sibling project",
            "Check a saved edition",
            "Compare with another project",
            "Close project",
        ];
        let Some(n) = menu(t, "PDF Studio", &hint, &labels, last)? else {
            return Ok(());
        };
        last = n;
        let result = match n {
            0 => blocks::run(t, library, p, false),
            1 => review(t, library, path, None, None),
            2 => clean(t, library, path, p),
            3 => {
                if let Some(folder) = folder(
                    t,
                    path.parent().unwrap_or(Path::new(".")),
                    "Select a saved AI edition",
                )? {
                    review(t, library, path, Some(&folder), None)
                } else {
                    Ok(())
                }
            }
            4 => export(t, library, path, p),
            5 => blocks::run(t, library, p, true),
            6 => reread(t, library, path, p).map(|next| {
                if let Some(output) = next {
                    active = output;
                    last = 0;
                }
            }),
            7 => verify_edition(t, path),
            8 => {
                let revision = p.version.revision.clone();
                drop(p);
                if let Some(other) = folder(
                    t,
                    path.parent().unwrap_or(Path::new(".")),
                    "Select the right project folder",
                )? {
                    super::comparison::review(
                        t,
                        library,
                        path.to_owned(),
                        other,
                        Some(revision),
                        None,
                        false,
                    )
                } else {
                    Ok(())
                }
            }
            _ => return Ok(()),
        };
        if let Err(e) = result {
            error(t, e)?;
        }
    }
}

pub(crate) fn run(t: &mut Term, library: &Path, path: Option<PathBuf>) -> Result<()> {
    if let Some(project) = path {
        return workspace(t, library, &project);
    }
    let start = std::env::current_dir()?;
    let mut last = 0;
    loop {
        let Some(n) = menu(
            t,
            "PDF Studio",
            "Create a portable project or open its folder. Import never calls a model.",
            &[
                "Open a project folder",
                "Import a PDF",
                "Import a folder of PDFs",
                "Back",
            ],
            last,
        )?
        else {
            return Ok(());
        };
        if n == 3 {
            return Ok(());
        }
        last = n;
        let result = (|| -> Result<()> {
            let Some(path) = ui::browse(t, &start, n != 1)? else {
                return Ok(());
            };
            if n == 0 {
                return workspace(t, library, &path);
            }
            ensure!(
                path.is_dir() == (n == 2),
                "Choose the requested file or folder"
            );
            if let Some(project) = import(t, library, path)? {
                workspace(t, library, &project)?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            error(t, e)?;
        }
    }
}
