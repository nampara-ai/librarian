//! Single-project, serial request/reply interface. Reads describe a verified
//! snapshot. Every mutation is rechecked at the disk transaction boundary.
//! Only command-line options name files. An editor message never grants a path.
use super::{summary, wire};
use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use librarian_core::studio::{
    Change, EditError, Edition,
    search::{self, SearchOptions},
};
use librarian_native::studio::{BookmarkPlan, Mark, PreviewCache, Project, ProjectError};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Snapshot {
        #[serde(default)]
        include_binding: bool,
    },
    Refresh {},
    At {
        revision: String,
        action: Action,
    },
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Page {
        page: u32,
        #[serde(default)]
        words: bool,
    },
    TraceCell(super::CellTarget),
    ReferencePreview(super::CellTarget),
    TraceSpan(super::SpanTarget),
    Preview {
        page: u32,
        width: u32,
        block: Option<String>,
    },
    SectionSchema {},
    Sections {
        at: Option<String>,
        query: Option<String>,
        offset: Option<usize>,
        limit: Option<usize>,
    },
    Search {
        query: String,
        page: Option<u32>,
        #[serde(default)]
        include_hidden: bool,
        #[serde(default)]
        include_removed: bool,
        #[serde(default)]
        offset: usize,
        limit: Option<usize>,
    },
    Findings {
        page: Option<u32>,
    },
    Schema {},
    Markdown {
        #[serde(default)]
        page: Option<u32>,
        #[serde(default)]
        transcript: bool,
        #[serde(default)]
        include_ranges: bool,
    },
    Plan {
        #[serde(default)]
        attach: bool,
        #[serde(default)]
        include_alignment: bool,
    },
    ComparePrint {
        plan_id: String,
        mark_revision: String,
        question: usize,
        #[serde(default)]
        attach: bool,
        #[serde(default)]
        confirm_only: bool,
    },

    Inspection {
        plan_id: String,
        mark_revision: String,
        stamp: String,
        pair_id: String,
        reviewed: bool,
        #[serde(default)]
        attach: bool,
    },
    Mark {
        plan_id: String,
        mark_revision: String,
        questions: Vec<usize>,
        status: Bookmark,
    },
    Accept {
        plan_id: String,
        mark_revision: String,
        questions: Vec<usize>,
    },
    Edit {
        changes: Vec<Change>,
    },
    Undo {},
    Redo {},
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Bookmark {
    Keep,
    Later,
    Clear,
}

// A larger plan still works. Its marks rebuild the question list each time.
const MARK_QUESTIONS: usize = 16_384;

struct Session<'a> {
    root: &'a Path,
    edition: Option<&'a Path>,
    project: Project,
    previews: PreviewCache,
    // Only the question keys from a successful plan are kept for marking.
    mark_sheet: Option<BookmarkPlan>,
    blocked: bool,
}

pub(super) fn run(root: &Path, project: &Path, edition: Option<&Path>) -> Result<()> {
    let mut session = Session {
        root,
        edition,
        project: Project::open(project)?,
        previews: PreviewCache::default(),
        mark_sheet: None,
        blocked: false,
    };
    wire::run(|message| {
        session.call(message).map_err(|error| {
            session.previews = PreviewCache::default();
            session.mark_sheet = None;
            session.explain(error)
        })
    })
}
impl Session<'_> {
    fn reload(&mut self) -> Result<()> {
        self.blocked = true;
        self.project = self.project.refresh()?;
        self.blocked = false;
        Ok(())
    }

    fn call(&mut self, message: Request) -> Result<Value> {
        if matches!(
            &message,
            Request::Refresh {}
                | Request::At {
                    action: Action::Accept { .. }
                        | Action::Edit { .. }
                        | Action::Undo {}
                        | Action::Redo {},
                    ..
                }
        ) {
            self.previews = PreviewCache::default();
            self.mark_sheet = None;
        }
        let (revision, action) = match message {
            Request::Refresh {} => {
                self.reload()?;
                return Ok(summary(&self.project));
            }
            _ if self.blocked => anyhow::bail!("Refresh required"),
            Request::Snapshot { include_binding } => {
                let mut view = summary(&self.project);
                if include_binding {
                    view["binding"] = json!(self.project.session_binding()?);
                }
                return Ok(view);
            }
            Request::At { revision, action } => (revision, action),
        };
        let p = &self.project;
        ensure!(revision == p.version.revision, ProjectError::Stale);
        let next: Project = match action {
            Action::Page { page, words } => return Ok(serde_json::to_value(p.page(page, words)?)?),
            // Check the on-disk revision without advancing the session's snapshot.
            Action::TraceCell(target) => return target.trace(p, &revision),
            Action::ReferencePreview(cell) => {
                let (text, spans) =
                    p.reference_preview(cell.page, &cell.block, cell.row, cell.col)?;
                ensure!(
                    text.len() <= 16384 && spans.len() <= 2048,
                    "Inspect the cell directly"
                );
                let scripts: Vec<_> = spans
                    .iter()
                    .filter(|s| s.superscript || s.subscript)
                    .map(|s| {
                        json!({"start":s.start,"end":s.end,
                        "superscript":s.superscript,"subscript":s.subscript})
                    })
                    .collect();
                return Ok(json!({
                    "version":p.version, "page":cell.page, "block":cell.block, "row":cell.row, "col":cell.col,
                    "original":{"text":text,"spans":scripts}
                }));
            }
            Action::TraceSpan(target) => return target.trace(p, &revision, None),
            Action::Preview { page, width, block } => {
                let preview = p.preview_in_session(
                    self.root,
                    page,
                    width,
                    block.as_deref(),
                    Some(&mut self.previews),
                )?;
                ensure!(
                    preview.png.len() <= 32 * 1024 * 1024,
                    "Choose a smaller preview"
                );
                return Ok(
                    json!({"version":p.version,"page":page,"info":preview.info,"png":STANDARD.encode(preview.png)}),
                );
            }
            Action::SectionSchema {} => return Ok(serde_json::to_value(super::section_schema())?),
            Action::Sections {
                at,
                query,
                offset,
                limit,
            } => {
                return super::section_report(p, at.as_deref(), query.as_deref(), offset, limit);
            }
            Action::Search {
                query,
                page,
                include_hidden,
                include_removed,
                offset,
                limit,
            } => {
                let options = SearchOptions {
                    page,
                    include_hidden,
                    include_removed,
                    offset,
                    limit: limit.unwrap_or(50),
                };
                let results =
                    search::search(&p.map, &query, options).map_err(anyhow::Error::msg)?;
                return Ok(json!({"version":p.version,"results":results}));
            }
            Action::Findings { page } => {
                if let Some(n) = page {
                    p.page(n, false)?;
                }
                let findings = p
                    .map
                    .findings
                    .iter()
                    .filter(|f| page.is_none_or(|n| n == f.page))
                    .collect::<Vec<_>>();
                return Ok(json!({"version":p.version,"findings":findings}));
            }
            Action::Schema {} => return Ok(librarian_native::studio::schemas()),
            Action::Markdown {
                transcript,
                page,
                include_ranges,
            } => {
                ensure!(
                    !include_ranges || page.is_some(),
                    "Pass a single page to request ranges"
                );
                let edition = if transcript {
                    Edition::Transcript
                } else {
                    Edition::Reading
                };
                if let Some(n) = page {
                    ensure!(
                        n > 0 && n as usize <= p.map.input.pages.len(),
                        "Page outside the project"
                    );
                    p.check_readings()?;
                    if include_ranges {
                        let (markdown, ranges) =
                            librarian_core::studio::page_markdown_ranges(&p.map, edition, n);
                        return Ok(
                            json!({"version":p.version,"page":n,"markdown":markdown,"ranges":ranges}),
                        );
                    }
                    let markdown = librarian_core::studio::page_markdown(&p.map, edition, n);
                    return Ok(json!({"version":p.version,"page":n,"markdown":markdown}));
                }
                let markdown = p.transcript(edition)?;
                return Ok(json!({"version":p.version,"markdown":markdown}));
            }
            Action::Plan {
                attach,
                include_alignment,
            } => {
                let edition = if attach {
                    Some(
                        self.edition
                            .ok_or_else(|| anyhow::anyhow!("No edition attached"))?,
                    )
                } else {
                    None
                };
                // Release the old sheet before building its replacement.
                self.mark_sheet = None;
                let sheet = p.review(edition)?;
                let reply = if include_alignment {
                    let mut reply = p.private_plan(&sheet)?;
                    // A hint only. Recheck page, examples and bookmarks when opened.
                    let candidates: Vec<_> = sheet
                        .questions
                        .iter()
                        .enumerate()
                        .filter(|(_, q)| super::print::eligible(q))
                        .map(|(i, _)| i + 1)
                        .collect();
                    reply["compare_print"] = json!(candidates);
                    reply
                } else {
                    sheet.plan_json(false)?
                };
                if sheet.questions.len() <= MARK_QUESTIONS {
                    // An ambiguous question can still be inspected. A mark
                    // will go through the ordinary path and explain the error.
                    self.mark_sheet = p.prepare_marks(&sheet).ok();
                }
                return Ok(reply);
            }
            Action::ComparePrint {
                plan_id,
                mark_revision,
                question,
                attach,
                confirm_only,
            } => {
                let edition = if attach {
                    Some(
                        self.edition
                            .ok_or_else(|| anyhow::anyhow!("No edition attached"))?,
                    )
                } else {
                    None
                };
                return super::print::in_session(
                    p,
                    self.root,
                    edition,
                    &plan_id,
                    &mark_revision,
                    question,
                    confirm_only,
                );
            }

            Action::Inspection {
                plan_id,
                mark_revision,
                stamp,
                pair_id,
                reviewed,
                attach,
            } => {
                let edition = if attach {
                    Some(
                        self.edition
                            .ok_or_else(|| anyhow::anyhow!("No edition attached"))?,
                    )
                } else {
                    None
                };
                let sheet = p.inspection_sheet(edition, &plan_id, &mark_revision)?;
                let next = p.set_inspection(&sheet, &stamp, &pair_id, reviewed)?;
                return Ok(json!({"version":p.version,"stamp":next}));
            }
            Action::Mark {
                plan_id,
                mark_revision,
                questions,
                status,
            } => {
                let mark = match status {
                    Bookmark::Keep => Some(Mark::Keep),
                    Bookmark::Later => Some(Mark::Later),
                    Bookmark::Clear => None,
                };
                // Reuse the sheet only when both pins match. Take it first so
                // that only a successful write can put it back.
                let held = self
                    .mark_sheet
                    .take()
                    .filter(|s| s.matches(&plan_id, &mark_revision));
                let stamp = if let Some(mut sheet) = held {
                    let stamp = p.mark_prepared(&mut sheet, &questions, mark)?;
                    self.mark_sheet = Some(sheet);
                    stamp
                } else {
                    p.mark(&plan_id, &mark_revision, &questions, mark)?
                };
                return Ok(json!({"version":p.version,"mark_revision":stamp}));
            }
            Action::Accept {
                plan_id,
                mark_revision,
                questions,
            } => {
                // The same selection and commit as Project::accept.
                let patch = p.select(&plan_id, &mark_revision, &questions)?;
                p.save_patch(patch)?
            }
            Action::Edit { changes } => {
                let mut patch = p.template();
                patch.changes = changes;
                p.save_patch(patch)?
            }
            Action::Undo {} => p.undo_edit()?,
            Action::Redo {} => p.redo_edit()?,
        };
        // Continue from the projection verified under the write lock. Another
        // operator can move the journal forward after that lock is released.
        // The next write then reports a stale revision. The save is durable
        // here, so never retry it just because we couldn't display it.
        let version = next.version.clone();
        let ready = next.base_digest() == self.project.base_digest();
        if ready {
            self.project = next;
        }
        self.blocked = !ready;
        Ok(json!({"version":version,"committed":true,"refresh_required":!ready}))
    }
    // Paths, OCR contents and internal error chains stay outside the renderer.
    fn explain(&mut self, error: anyhow::Error) -> Value {
        let (code, message) = match error.downcast_ref::<ProjectError>() {
            Some(ProjectError::Moved) => {
                self.blocked = true;
                (
                    "refresh_required",
                    "The project folder or block map changed. Reopen the intended project.",
                )
            }
            Some(ProjectError::Stale) => (
                "stale",
                "A newer revision is available. Refresh before editing.",
            ),
            Some(ProjectError::Busy) => (
                "busy",
                "Another operation holds the project lock. Try again shortly.",
            ),
            Some(issue @ ProjectError::UnsupportedReading(_)) => {
                return json!({"code":"unsupported_reading","outcome":"not_committed","message":issue.to_string()});
            }
            Some(ProjectError::MarksChanged) => {
                ("marks_changed", "Review marks changed. Reload the review.")
            }
            Some(ProjectError::InspectionsChanged) => (
                "inspections_changed",
                "Inspection status changed. Reload the review.",
            ),
            // Image staging is a separate job. Only a record write has a committed token.
            Some(ProjectError::DirectoryPublished(_)) => {
                return json!({"code":"not_durable","outcome":"committed","message":"The output folder was published. Check the saved copy before trying again."});
            }
            Some(ProjectError::ImagePublished(_)) => {
                self.blocked = true;
                (
                    "refresh_required",
                    "The PNG was installed but could not be verified. No history edit was made. Reopen the intended project and check the image.",
                )
            }
            Some(ProjectError::Published(v))
            | Some(ProjectError::MarksPublished(v))
            | Some(ProjectError::InspectionsPublished(v)) => {
                self.blocked = true;
                let kind = if matches!(
                    error.downcast_ref::<ProjectError>(),
                    Some(ProjectError::Published(_))
                ) {
                    "revision"
                } else if matches!(
                    error.downcast_ref::<ProjectError>(),
                    Some(ProjectError::InspectionsPublished(_))
                ) {
                    "stamp"
                } else {
                    "mark_revision"
                };
                return json!({"code":"not_durable","outcome":"committed","kind":kind,"value":v,"message":"The change was written but the final check failed. Reopen the intended project to verify it."});
            }
            None if self.blocked => (
                "refresh_required",
                "Reopen this project and verify its source before continuing.",
            ),
            None if error.is::<EditError>() => (
                "invalid_edit",
                "The edit does not fit the current block or page. Review your changes.",
            ),
            None => (
                "rejected",
                "The project could not complete this request. Check the source, selection and current review.",
            ),
        };
        json!({"code":code,"outcome":"not_committed","message":message})
    }
}
