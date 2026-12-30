//! Interactive projection of a Studio revision. Only the native writer commits edits.
use crate::{theme, ui};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyModifiers};
use librarian_core::{
    layout::{Rect, Role},
    studio::{Block, Change, Layer, MAX_CHANGES},
};
use librarian_native::studio::{PageView, Project, ProjectError};
use ratatui::{
    DefaultTerminal,
    layout::{Constraint, Layout},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::{collections::BTreeSet, io::Write, path::Path};

struct Cursor {
    page: u32,
    index: usize,
    anchor: Option<String>,
    query: String,
    reason: Option<&'static str>,
    arrival: Option<String>,
}

pub(super) fn run(
    terminal: &mut DefaultTerminal,
    library: &Path,
    project: Project,
    mut findings: bool,
) -> Result<()> {
    let mut cursor = Cursor {
        page: 1,
        index: 0,
        anchor: None,
        query: String::new(),
        reason: None,
        arrival: None,
    };
    // Bind the first editable view to the directory and map the user
    // selected. A replacement at the same path is a different project.
    let mut next = project.refresh();
    drop(project);
    loop {
        let snapshot = match next {
            Ok(p) => p,
            Err(err) => return report(terminal, "Cannot open Studio project", err),
        };
        if findings {
            if !jump_to_finding(terminal, &snapshot, &mut cursor, None)? {
                return Ok(());
            }
            findings = false;
        }
        cursor.page = cursor.page.min(snapshot.map.input.pages.len() as u32);
        // A successful native commit already loaded and validated the project
        // under the write lock. A later writer can still advance the journal.
        // The next commit must use this exact revision or fail as stale.
        next = match view(terminal, library, &snapshot, &mut cursor)? {
            EditorStep::Exit => return Ok(()),
            EditorStep::Saved(saved)
                if saved.base_digest() == snapshot.base_digest()
                    && matches!(
                        (snapshot.session_binding(), saved.session_binding()),
                        (Ok(before), Ok(after)) if before == after
                    ) =>
            {
                Ok(*saved)
            }
            EditorStep::Saved(_) | EditorStep::Reopen => snapshot.refresh(),
        };
    }
}

fn report(t: &mut DefaultTerminal, title: &str, err: anyhow::Error) -> Result<()> {
    if err.is::<ui::SaveExit>() {
        return Err(err);
    }
    ui::notice(t, title, &snippet(&format!("{err:#}"), 4096))
}

fn snippet(text: &str, limit: usize) -> String {
    let mut chars = text.chars();
    let mut s: String = chars
        .by_ref()
        .take(limit)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if chars.next().is_some() {
        s.push('…');
    }
    s
}

#[derive(Clone, Copy)]
enum Field {
    Id,
    Text,
    Cell(usize),
}

#[derive(Clone, Copy)]
struct Hit {
    block: usize,
    field: Field,
    offset: usize,
}

// Only the open revision owns these positions. Never carry offsets through apply/undo.
#[derive(Default)]
struct Search {
    hits: Vec<Hit>,
    current: Option<usize>,
    ready: bool,
}

impl Search {
    fn active(&self) -> Option<Hit> {
        self.current.map(|i| self.hits[i])
    }

    fn collect(&mut self, blocks: &[Block], query: &str) -> Result<(), &'static str> {
        let mut matcher = librarian_core::studio::search::Matcher::new(query)?;
        self.hits.clear();
        self.current = None;
        self.ready = true;
        for (block, b) in blocks.iter().enumerate().filter(|(_, b)| b.visible()) {
            let mut scan = |field, text: &str| {
                matcher.scan(text, |offset, _| {
                    self.hits.push(Hit {
                        block,
                        field,
                        offset,
                    })
                });
            };
            let e = &b.element;
            scan(Field::Id, &e.id);
            if e.role != Role::Table || e.cells.is_empty() {
                scan(Field::Text, &e.text);
            }
            for (i, cell) in e.cells.iter().enumerate() {
                scan(Field::Cell(i), &cell.text);
            }
        }
        Ok(())
    }

    fn step(&mut self, start: usize, reverse: bool) -> Option<Hit> {
        let n = self.hits.len();
        if n == 0 {
            return None;
        }
        let i = match self.current {
            Some(i) => ui::advance(i, if reverse { -1 } else { 1 }, n),
            None if reverse => self
                .hits
                .partition_point(|h| h.block <= start)
                .checked_sub(1)
                .unwrap_or(n - 1),
            None => self.hits.partition_point(|h| h.block < start) % n,
        };
        self.current = Some(i);
        self.active()
    }
}

// Keep the reason separate from a finding's count. A page with five
// annotations is one stop, while five blocks may have five separate stops.
fn finding_name(reason: librarian_core::studio::Reason) -> &'static str {
    use librarian_core::studio::Reason;
    match reason {
        Reason::NoTextLayer => "Image without a text layer",
        Reason::UnreadRaster => "Image awaiting OCR",
        Reason::UnplacedOcr => "OCR without a reliable position",
        Reason::UnplacedText => "Unplaced text",
        Reason::DuplicatePlacement => "Duplicate placement",
        Reason::VectorPage => "Vector page",
        Reason::FormFields => "Form fields",
        Reason::SignatureFields => "Signature fields",
        Reason::Annotations => "Annotations",
        Reason::RedactionAnnotations => "Redaction annotations",
        Reason::RedactionOverlap => "Possible redaction overlap",
        Reason::RedactionCheckIncomplete => "Incomplete redaction check",
        Reason::OverlaySurveyIncomplete => "Incomplete overlay survey",
        Reason::CoveredText => "Covered text",
        Reason::NoTextRecognized => "OCR found no text",
        Reason::UnmappedGlyphs => "Unmapped characters",
        Reason::TabularDigits => "Tabular digits",
        Reason::ConflictingReadings => "Conflicting readings",
        Reason::LowConfidence => "Low OCR confidence",
        Reason::AmbiguousTable => "Ambiguous table",
        Reason::RaisedMark => "Raised mark",
    }
}

// Conflict records can refer to one evidence block for the entire
// page. Follow only explicit links to unique visible word owners. A
// second possible owner leaves the reading at page level.
fn conflict_host(p: &Project, page: u32, slot: u32) -> Option<u32> {
    use librarian_core::layout::Exclusion;
    let words = &p.map.input.pages.get(page.checked_sub(1)? as usize)?.words;
    let Exclusion::OcrConflict(host) = words.get(slot as usize)?.excluded? else {
        return None;
    };
    words.get(host as usize)?.excluded.is_none().then_some(host)
}

fn destinations<'a>(
    p: &'a Project,
    entries: &[&'a librarian_core::studio::Finding],
) -> Vec<(u32, Option<&'a str>, usize)> {
    use librarian_core::studio::Reason;
    use std::collections::BTreeMap;
    enum Owner<'a> {
        Unseen,
        Unique(&'a str),
        Shared,
    }
    let mut hosts = BTreeMap::new();
    for f in entries
        .iter()
        .filter(|f| f.reason == Reason::ConflictingReadings)
    {
        for &slot in &f.words {
            if let Some(host) = conflict_host(p, f.page, slot) {
                hosts.insert((f.page, host), Owner::Unseen);
            }
        }
    }
    let mut visible = BTreeSet::new();
    for b in p.map.blocks.iter().filter(|b| b.visible()) {
        let e = &b.element;
        let id = e.id.as_str();
        visible.insert((e.page, id));
        if !hosts.is_empty() {
            for &slot in &e.words {
                if let Some(owner) = hosts.get_mut(&(e.page, slot)) {
                    match owner {
                        Owner::Unseen => *owner = Owner::Unique(id),
                        Owner::Unique(first) if *first != id => *owner = Owner::Shared,
                        _ => {}
                    }
                }
            }
        }
    }
    let mut locations = Vec::with_capacity(entries.len());
    for f in entries {
        let direct = f
            .block
            .as_deref()
            .filter(|&id| visible.contains(&(f.page, id)));
        if direct.is_some()
            || f.reason != Reason::ConflictingReadings
            || f.words.is_empty()
            || f.words.len() != f.count
        {
            locations.push((f.page, direct, f.count));
            continue;
        }
        let mut counts = BTreeMap::new();
        for &slot in &f.words {
            let target =
                conflict_host(p, f.page, slot).and_then(|host| match hosts.get(&(f.page, host)) {
                    Some(Owner::Unique(id)) => Some(*id),
                    _ => None,
                });
            *counts.entry(target).or_insert(0) += 1;
        }
        locations.extend(
            counts
                .into_iter()
                .map(|(target, count)| (f.page, target, count)),
        );
    }
    locations
}

fn jump_to_finding(
    t: &mut DefaultTerminal,
    p: &Project,
    cursor: &mut Cursor,
    selected: Option<&Block>,
) -> Result<bool> {
    let findings = &p.map.findings;
    if findings.is_empty() {
        ui::notice(
            t,
            "Studio · Extraction findings",
            "No structural findings. OCR and text may still contain errors.",
        )?;
        return Ok(false);
    }
    let mut groups = std::collections::BTreeMap::<_, Vec<_>>::new();
    for f in findings {
        groups.entry(finding_name(f.reason)).or_default().push(f);
    }
    let groups: Vec<_> = groups.into_iter().collect();
    let names: Vec<_> = groups
        .iter()
        .map(|(name, entries)| format!("{:>5}  {name}", entries.len()))
        .collect();
    let mut focus = groups
        .iter()
        .position(|(name, _)| Some(*name) == cursor.reason)
        .unwrap_or(0);
    let hint = format!(
        "{} findings in revision {}. Choose a reason, then a location. Each row counts findings.",
        findings.len(),
        p.version.sequence
    );
    while let Some(i) = ui::choose(t, "Studio · Extraction findings", &hint, &names, focus)? {
        focus = i;
        let (name, entries) = &groups[i];
        let mut exact = None;
        let mut nearest = u32::MAX;
        let mut first = 0;
        let locations = destinations(p, entries);
        let mut labels = Vec::with_capacity(locations.len());
        for (j, &(page, target, count)) in locations.iter().enumerate() {
            let delta = page.abs_diff(cursor.page);
            if delta < nearest {
                first = j;
                nearest = delta;
            }
            let at = match target {
                Some(id) => {
                    if page == cursor.page && selected.is_some_and(|b| b.element.id == id) {
                        exact = Some(j);
                    }
                    format!("Block {}", snippet(id, 64))
                }
                None => "Page only".to_owned(),
            };
            labels.push(format!("Page {page} · count {count} · {at}"));
        }
        let Some(j) = ui::choose(
            t,
            &format!("Studio · {name}"),
            "One finding can span several blocks. Page only opens at the start of a page. Press p in Blocks to save a page PNG.",
            &labels,
            exact.unwrap_or(first),
        )?
        else {
            continue;
        };
        let (page, target, count) = locations[j];
        cursor.page = page;
        cursor.index = 0;
        cursor.anchor = target.map(str::to_owned);
        cursor.reason = Some(name);
        let scope = if cursor.anchor.is_some() {
            "Block"
        } else {
            "Page only"
        };
        cursor.arrival = Some(format!("{scope} · {name} · count {count}"));
        return Ok(true);
    }
    Ok(false)
}

fn jump_to_section(
    t: &mut DefaultTerminal,
    p: &Project,
    cursor: &mut Cursor,
    selected: Option<&Block>,
) -> Result<bool> {
    let sections = librarian_core::studio::navigation::sections(&p.map);
    if sections.is_empty() {
        ui::notice(
            t,
            "Studio · Sections",
            "This revision has no visible headings. Search with / or jump to a page with g.",
        )?;
        return Ok(false);
    }
    let current = selected
        .and_then(|block| {
            p.map
                .blocks
                .iter()
                .position(|b| b.element.id == block.element.id)
        })
        .and_then(|i| sections.iter().rposition(|s| s.contains(i)))
        .unwrap_or_else(|| {
            sections
                .partition_point(|s| s.page < cursor.page)
                .min(sections.len() - 1)
        });
    let labels: Vec<_> = sections
        .iter()
        .map(|s| {
            let span = if s.page == s.last_page {
                s.page.to_string()
            } else {
                format!("{}–{}", s.page, s.last_page)
            };
            let space = "  ".repeat(usize::from(s.level - 1));
            format!(
                "{span:>9}  {space}{}  · {}",
                snippet(s.title.trim(), 92),
                snippet(s.block_id, 48)
            )
        })
        .collect();
    let Some(index) = ui::choose(
        t,
        "Studio · Sections",
        "PDF pages and visible headings in this revision. Choose one to jump to its block.",
        &labels,
        current,
    )?
    else {
        return Ok(false);
    };
    let s = &sections[index];
    cursor.page = s.page;
    cursor.anchor = Some(s.block_id.to_owned());
    Ok(true)
}

enum EditorStep {
    Exit,
    Reopen,
    Saved(Box<Project>),
}

fn role_picker(
    t: &mut DefaultTerminal,
    description: &str,
    level: Option<u8>,
) -> Result<Option<(Role, Option<u8>)>> {
    let mut roles = vec!["Paragraph".to_owned()];
    roles.extend((1..=6).map(|n| format!("Heading {n}")));
    let choice = ui::choose(
        t,
        "Text role",
        description,
        &roles,
        usize::from(level.unwrap_or(0)).min(6),
    )?;
    Ok(choice.map(|n| {
        if n == 0 {
            (Role::Paragraph, None)
        } else {
            (Role::Heading, Some(n as u8))
        }
    }))
}

fn can_mark(b: &Block) -> bool {
    b.visible()
        && b.layer == Layer::Content
        && matches!(b.element.role, Role::Paragraph | Role::Heading)
}

fn marked_roles(
    t: &mut DefaultTerminal,
    project: &Project,
    marks: &BTreeSet<String>,
) -> Result<Option<Vec<Change>>> {
    let selected: Vec<_> = project
        .map
        .blocks
        .iter()
        .filter(|b| marks.contains(&b.element.id))
        .collect();
    let Some(first) = selected.first() else {
        ui::notice(
            t,
            "Text role",
            "Press m to mark paragraphs or headings first.",
        )?;
        return Ok(None);
    };
    ensure!(
        selected.len() == marks.len() && selected.iter().all(|b| can_mark(b)),
        "Selection changed"
    );
    let prompt = format!(
        "{} marked blocks · choose a shared role, then review changes.",
        marks.len()
    );
    let Some((role, level)) = role_picker(t, &prompt, first.element.level)? else {
        return Ok(None);
    };
    let label = |level: Option<u8>| {
        level.map_or_else(|| "Paragraph".to_string(), |n| format!("Heading {n}"))
    };
    let mut changes = Vec::new();
    let mut preview = String::new();
    let mut pages = BTreeSet::new();
    for block in selected {
        let e = &block.element;
        if (e.role, e.level) == (role, level) {
            continue;
        }
        pages.insert(e.page);
        let from = label(e.level);
        preview.push_str(&format!(
            "\nPage {} · {} · {from} · {}",
            e.page,
            snippet(&e.id, 32),
            snippet(&e.text, 64)
        ));
        changes.push(Change::Structure {
            id: e.id.clone(),
            role,
            level,
        });
    }
    if changes.is_empty() {
        ui::notice(t, "Text role", "All marked blocks already have this role.")?;
        return Ok(None);
    }
    let target = label(level);
    let summary = format!(
        "Change {} → {target} · pages affected {} · unchanged {}\nUndo restores the entire set. Changing a role clears its paragraph join.\n{preview}",
        changes.len(),
        pages.len(),
        marks.len() - changes.len(),
    );
    let choices = [
        "Keep editing".to_owned(),
        format!("Apply {target} in one revision"),
    ];
    let confirm = ui::confirm(t, "Review marked blocks", &summary, &choices)?;
    Ok((confirm == Some(1)).then_some(changes))
}

// Build the visible projection once per page, not on each input poll.
fn view(
    t: &mut DefaultTerminal,
    library: &Path,
    p: &Project,
    cursor: &mut Cursor,
) -> Result<EditorStep> {
    // Keep the original exclusion boundary even if the project disappears during apply.
    let root = p.path().canonicalize()?;
    let count = p.map.input.pages.len() as u32;
    let mut search = Search::default();
    // Marks belong only to this immutable revision. Never carry them through
    // a commit, failed publication or refresh of a replaced project.
    let mut marks = BTreeSet::new();
    'page: loop {
        let mut page = p.page(cursor.page, false)?;
        page.blocks.retain(|b| b.visible());
        let blocks = &page.blocks;
        if let Some(id) = cursor.anchor.take()
            && let Some(i) = blocks.iter().position(|b| b.element.id == id)
        {
            cursor.index = i;
        }
        cursor.index = cursor.index.min(blocks.len().saturating_sub(1));
        loop {
            let stride = draw(t, &page, count, cursor, &search, &marks)?;
            let Some(k) = ui::key()? else { continue };
            if !KeyModifiers::SHIFT.contains(k.modifiers) {
                continue;
            }
            cursor.arrival = None;
            let selected = blocks.get(cursor.index).copied();
            if ui::movement(k.code).is_some()
                || matches!(
                    k.code,
                    KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown
                )
            {
                search.current = None;
            }
            let result = match k.code {
                KeyCode::Esc if !marks.is_empty() => {
                    marks.clear();
                    continue;
                }
                KeyCode::Esc => return Ok(EditorStep::Exit),
                KeyCode::Char('m') => {
                    let Some(b) = selected else { continue };
                    if !can_mark(b) {
                        ui::notice(
                            t,
                            "Mark block",
                            "Only body paragraphs and headings can share a text role.",
                        )?;
                    } else if !marks.remove(&b.element.id) {
                        if marks.len() == MAX_CHANGES {
                            ui::notice(
                                t,
                                "Mark block",
                                "This selection fills one revision. Apply it or clear the marks first.",
                            )?;
                        } else {
                            marks.insert(b.element.id.clone());
                        }
                    }
                    continue;
                }
                KeyCode::Char('u' | 'r') if !marks.is_empty() => {
                    ui::notice(
                        t,
                        "Selection active",
                        "Press Esc to clear marks before undo or redo.",
                    )?;
                    continue;
                }
                code if code == KeyCode::Char('b') || (!marks.is_empty() && ui::activate(code)) => {
                    let Some(changes) = marked_roles(t, p, &marks)? else {
                        continue;
                    };
                    let mut patch = p.template();
                    patch.changes = changes;
                    p.save_patch(patch)
                }
                KeyCode::Left | KeyCode::Right => {
                    let next = if k.code == KeyCode::Left {
                        cursor.page.saturating_sub(1).max(1)
                    } else {
                        cursor.page.saturating_add(1).min(count)
                    };
                    if next != cursor.page {
                        cursor.page = next;
                        cursor.index = 0;
                        continue 'page;
                    }
                    continue;
                }
                KeyCode::Char('f') => {
                    if jump_to_finding(t, p, cursor, selected)? {
                        search.current = None;
                        continue 'page;
                    }
                    continue;
                }
                KeyCode::Char('s') => {
                    if jump_to_section(t, p, cursor, selected)? {
                        search.current = None;
                        continue 'page;
                    }
                    continue;
                }
                KeyCode::Char('g') => {
                    match number(t, "Go to page", count as usize, cursor.page as usize) {
                        Ok(Some(n)) => {
                            search.current = None;
                            cursor.page = n as u32;
                            cursor.index = 0;
                            continue 'page;
                        }
                        Ok(None) => (),
                        Err(e) => report(t, "Page number", e)?,
                    }
                    continue;
                }
                KeyCode::Char('/' | '?' | 'n' | 'N') => {
                    let reverse = matches!(k.code, KeyCode::Char('?' | 'N'));
                    if matches!(k.code, KeyCode::Char('/' | '?')) || cursor.query.is_empty() {
                        let Some(q) = ui::input(
                            t,
                            "Find visible block",
                            "Text, cell or ID · wraps across pages · empty clears",
                            &cursor.query,
                            false,
                        )?
                        else {
                            continue;
                        };
                        cursor.query = q.trim().to_owned();
                        search = Search::default();
                    }
                    if cursor.query.is_empty() {
                        continue;
                    }
                    let all = &p.map.blocks;
                    if !search.ready
                        && let Err(message) = search.collect(all, &cursor.query)
                    {
                        ui::notice(t, "Search", message)?;
                        continue;
                    }
                    let start = selected.map_or_else(
                        || {
                            let next = all.partition_point(|b| b.element.page < cursor.page);
                            if reverse {
                                next.checked_sub(1).unwrap_or(all.len())
                            } else {
                                next
                            }
                        },
                        |b| b.element.order as usize,
                    );
                    let Some(hit) = search.step(start, reverse) else {
                        ui::notice(
                            t,
                            "Find",
                            &format!("No visible matches for “{}”.", snippet(&cursor.query, 80)),
                        )?;
                        continue;
                    };
                    let e = &all[hit.block].element;
                    if cursor.page == e.page {
                        if selected.is_some_and(|b| b.element.id == e.id) {
                            continue;
                        }
                        cursor.index = blocks.partition_point(|b| b.element.order < e.order);
                        ensure!(
                            blocks
                                .get(cursor.index)
                                .is_some_and(|b| b.element.id == e.id),
                            "Search result missing from page"
                        );
                        continue;
                    }
                    cursor.page = e.page;
                    cursor.anchor = Some(e.id.clone());
                    continue 'page;
                }
                KeyCode::Char('p') => {
                    if let Err(e) = preview(t, library, p, cursor.page, None) {
                        report(t, "Page preview", e)?;
                    }
                    continue;
                }
                KeyCode::Char('u') => p.undo_edit(),
                KeyCode::Char('r') => p.redo_edit(),
                code if ui::activate(code) => {
                    let Some(b) = selected else { continue };
                    match action(t, library, p, &page, cursor.index, b, search.active()) {
                        Ok(Some(change)) => {
                            // apply consumes the patch and may fail even after publication.
                            let draft = match &change {
                                Change::Text { after, .. } | Change::Cell { after, .. } => {
                                    Some(after.clone())
                                }
                                Change::Alt { text, .. } | Change::InsertText { text, .. } => {
                                    Some(text.clone())
                                }
                                Change::InsertImage { alt, .. }
                                | Change::InsertCrop { alt, .. } => Some(alt.clone()),
                                _ => None,
                            };
                            let mut patch = p.template();
                            patch.changes.push(change);
                            let applied = p.save_patch(patch);
                            if let (Err(err), Some(text)) = (&applied, draft) {
                                draft_notice(
                                    t,
                                    "Apply error · check project after reopening",
                                    &snippet(&format!("{err:#}"), 4096),
                                )?;
                                document(
                                    t,
                                    "Recover draft · read only",
                                    text,
                                    0,
                                    Mode::Recover(&root),
                                )?;
                                cursor.anchor = Some(b.element.id.clone());
                                return Ok(EditorStep::Reopen);
                            }
                            applied
                        }
                        Ok(None) => continue,
                        Err(e) => {
                            let reopen = matches!(
                                e.downcast_ref::<ProjectError>(),
                                Some(
                                    ProjectError::Stale
                                        | ProjectError::Moved
                                        | ProjectError::ImagePublished(_)
                                )
                            );
                            report(t, "Block action", e)?;
                            if reopen {
                                cursor.anchor = selected.map(|b| b.element.id.clone());
                                return Ok(EditorStep::Reopen);
                            }
                            continue;
                        }
                    }
                }
                code => {
                    let last = blocks.len().saturating_sub(1);
                    cursor.index = match code {
                        KeyCode::Home => 0,
                        KeyCode::End => last,
                        KeyCode::PageUp => cursor.index.saturating_sub(stride),
                        KeyCode::PageDown => (cursor.index + stride).min(last),
                        _ => ui::movement(code)
                            .map_or(cursor.index, |d| ui::advance(cursor.index, d, blocks.len())),
                    };
                    continue;
                }
            };
            // Even a failed commit can require reopening. Never rebase or retry an edit.
            cursor.anchor = selected.map(|b| b.element.id.clone());
            return match result {
                Ok(next) => Ok(EditorStep::Saved(Box::new(next))),
                Err(e) => {
                    report(t, "Studio · reopening project", e)?;
                    Ok(EditorStep::Reopen)
                }
            };
        }
    }
}

fn draw(
    t: &mut DefaultTerminal,
    page: &PageView<'_>,
    count: u32,
    cursor: &Cursor,
    search: &Search,
    marks: &BTreeSet<String>,
) -> Result<usize> {
    let mut stride = 1;
    let blocks = &page.blocks;
    let mut keys = vec![
        ("←→", "page"),
        ("g", "go"),
        ("s", "sections"),
        ("f", "findings"),
        ("/ ?", "find fwd/back"),
        ("n/N", "next/prev"),
        ("p", "page PNG"),
        ("m", "mark"),
        ("b", "text role"),
        (
            "Esc",
            if marks.is_empty() {
                "back"
            } else {
                "clear marks"
            },
        ),
        ("Ctrl+S", "save & exit"),
    ];
    if marks.is_empty() {
        keys.insert(7, ("u/r", "undo/redo"));
    }
    if !blocks.is_empty() {
        keys.splice(
            0..0,
            [
                ("↑↓/Tab/⇧Tab", "block"),
                ("PgUp/Dn", "jump"),
                ("Home/End", "limits"),
                (
                    "Enter/Space",
                    if marks.is_empty() {
                        "actions"
                    } else {
                        "marked roles"
                    },
                ),
            ],
        );
    }
    t.draw(|f| {
        let body = theme::frame(f, "Studio · Blocks", &keys);
        let parts = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(3),
            Constraint::Length(6),
        ])
        .split(body);
        let header = format!(
            "Page {}/{} · {:.1} × {:.1} pt · {} visible · rev {}",
            cursor.page,
            count,
            page.width,
            page.height,
            blocks.len(),
            snippet(&page.version.revision, 10)
        );
        let header = cursor.arrival.as_ref().map_or(header, |arrival| {
            format!("Page {}/{} · {arrival}", cursor.page, count)
        });
        let header = if marks.is_empty() {
            header
        } else {
            format!("{} marked · b role · Esc clear · {header}", marks.len())
        };
        f.render_widget(Paragraph::new(header).style(theme::accent()), parts[0]);
        let Some(b) = blocks.get(cursor.index) else {
            f.render_widget(Paragraph::new("No visible blocks on this page."), parts[1]);
            return;
        };
        let rows = usize::from(parts[1].height.saturating_sub(2));
        stride = rows.max(1);
        let first = cursor
            .index
            .saturating_sub(rows / 2)
            .min(blocks.len().saturating_sub(rows));
        let lines: Vec<_> = blocks
            .iter()
            .enumerate()
            .skip(first)
            .take(rows)
            .map(|(i, block)| {
                let e = &block.element;
                let active = i == cursor.index;
                let mark = if active { '›' } else { ' ' };
                let checked = if marks.contains(&e.id) { '*' } else { ' ' };
                let line = Line::from(format!(
                    "{mark}{checked}{:>4} {:<12} {}",
                    i + 1,
                    e.role.name(),
                    snippet(&e.text, 120)
                ));
                if active {
                    line.style(theme::selected())
                } else {
                    line
                }
            })
            .collect();
        f.render_widget(
            Paragraph::new(lines).block(theme::pane("Reading order", true)),
            parts[1],
        );
        let e = &b.element;
        let r = e.bbox;
        let detail = match e.role {
            Role::Table => format!("{} rows × {} columns", e.rows, e.cols),
            Role::Picture if e.image_asset.is_some() => "Replacement PNG · Alt".into(),
            Role::Picture => "Source crop · Alt".into(),
            Role::Heading => format!("Heading {}", e.level.unwrap_or_default()),
            _ => e.role.name().to_owned(),
        };
        let (title, context) = if let Some(hit) = search.active() {
            let (label, value) = match hit.field {
                Field::Id => ("ID".to_owned(), &e.id),
                Field::Text => ("Text".to_owned(), &e.text),
                Field::Cell(i) => {
                    let c = &e.cells[i];
                    (format!("Row {} col {}", c.row + 1, c.col + 1), &c.text)
                }
            };
            let left = &value[..hit.offset];
            let start = left.char_indices().rev().nth(13).map_or(0, |(i, _)| i);
            (
                format!(
                    "Hit {}/{} · {label} · {}",
                    search.current.unwrap_or(0) + 1,
                    search.hits.len(),
                    snippet(&cursor.query, 20)
                ),
                format!(
                    "{}›{}",
                    snippet(&left[start..], 14),
                    snippet(&value[hit.offset..], 100)
                ),
            )
        } else {
            ("Selection".to_owned(), snippet(&e.text, 120))
        };
        let text = format!(
            "ID {}\n{:.2} × {:.2} pt at ({:.2}, {:.2}) · {}\n{}",
            snippet(&e.id, 64),
            r.w,
            r.h,
            r.x,
            r.y,
            detail,
            context
        );
        f.render_widget(
            Paragraph::new(text)
                .wrap(Wrap { trim: false })
                .block(theme::pane(&title, false)),
            parts[2],
        );
    })?;
    Ok(stride)
}

fn number(
    t: &mut DefaultTerminal,
    title: &str,
    max: usize,
    current: usize,
) -> Result<Option<usize>> {
    let prompt = format!("Enter a number from 1 to {max}. Leave blank to stay at {current}.");
    let Some(input) = ui::input(t, title, &prompt, "", false)? else {
        return Ok(None);
    };
    if input.trim().is_empty() {
        return Ok(None);
    }
    let n = input
        .trim()
        .parse::<usize>()
        .context("Enter a whole number")?;
    ensure!((1..=max).contains(&n), "{prompt}");
    Ok(Some(n))
}

enum Mode<'a> {
    Read,
    Edit { root: &'a Path, before: &'a str },
    Recover(&'a Path),
}

fn edit(
    t: &mut DefaultTerminal,
    p: &Project,
    title: &str,
    before: &str,
    at: usize,
) -> Result<Option<String>> {
    let root = p.path().canonicalize()?;
    let mode = Mode::Edit {
        root: &root,
        before,
    };
    Ok(document(t, title, before.to_owned(), at, mode)?.filter(|s| s != before))
}

// Nested UI shortcuts must not unwind past the only copy of an unsaved draft.
fn draft_notice(t: &mut DefaultTerminal, title: &str, message: &str) -> Result<()> {
    match ui::notice(t, title, message) {
        Err(e) if e.is::<ui::SaveExit>() => Ok(()),
        result => result,
    }
}

fn save_draft(t: &mut DefaultTerminal, root: &Path, text: &str, exit: bool) -> Result<bool> {
    let title = if exit {
        "Save draft copy and exit"
    } else {
        "Save draft copy"
    };
    let prompt = "New UTF-8 file outside the project. Enter saves a copy only; no project edit. Esc or Ctrl+S returns to the draft.";
    let mut name = String::from("draft.txt");
    loop {
        match ui::input(t, title, prompt, &name, false) {
            Ok(Some(path)) => name = path.to_string(),
            Ok(None) => return Ok(false),
            Err(e) if e.is::<ui::SaveExit>() => return Ok(false),
            Err(e) => return Err(e),
        }
        match write_draft(root, Path::new(&name), text) {
            Ok(()) => {
                if !exit {
                    ui::notice(t, "Draft copy saved", &snippet(&name, 4096))?;
                }
                return Ok(true);
            }
            Err(e) => draft_notice(
                t,
                "Draft not saved · choose another path",
                &snippet(&format!("{e:#}"), 4096),
            )?,
        }
    }
}

fn write_draft(root: &Path, path: &Path, text: &str) -> Result<()> {
    let parent = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    ensure!(
        !parent.starts_with(root),
        "Choose a location outside the project"
    );
    let out = parent.join(path.file_name().context("Expected a filename")?);
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(out)
        .context("Cannot save draft; choose a new filename")?;
    Ok(())
}

// Positions refer to the original UTF-8 buffer, never to the rendered projection.
#[derive(Default)]
struct Flow {
    width: usize,
    rows: Vec<usize>,
    stops: Vec<(usize, usize)>, // byte and terminal column
}

impl Flow {
    fn wrap(&mut self, text: &str, width: usize) {
        use ratatui::text::Span;
        self.width = width;
        self.rows.clear();
        self.rows.push(0);
        self.stops.clear();
        let (mut byte, mut col) = (0, 0);
        for line in text.split_inclusive('\n') {
            let content = line
                .strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line);
            let span = Span::raw(content);
            for g in span.styled_graphemes(ratatui::style::Style::default()) {
                let cells = if g.symbol.chars().any(char::is_control) {
                    1
                } else {
                    Span::raw(g.symbol).width()
                };
                if col > 0 && col + cells > width {
                    self.rows.push(self.stops.len());
                    col = 0;
                }
                self.stops.push((byte, col));
                col += cells;
                byte += g.symbol.len();
            }
            if line.len() != content.len() {
                self.stops.push((byte, col));
                self.rows.push(self.stops.len());
                byte += line.len() - content.len();
                col = 0;
            }
        }
        self.stops.push((text.len(), col));
    }

    fn end(&self, row: usize) -> usize {
        self.rows.get(row + 1).copied().unwrap_or(self.stops.len()) - 1
    }
}

fn confirm_discard(t: &mut DefaultTerminal) -> Result<bool> {
    match ui::confirm(
        t,
        "Discard draft?",
        "Discarding closes this draft without saving a copy. Esc or Ctrl+S returns to it.",
        &["Keep draft open".into(), "Discard draft".into()],
    ) {
        Ok(choice) => Ok(choice == Some(1)),
        Err(e) if e.is::<ui::SaveExit>() => Ok(false),
        Err(e) => Err(e),
    }
}

fn draft_problem(input: &str, existing_bytes: usize) -> Option<String> {
    let bytes = existing_bytes.saturating_add(input.len());
    if input.contains('\0') {
        Some("Remove NUL characters from the text. The draft is unchanged.".into())
    } else if bytes > 1024 * 1024 {
        Some(format!(
            "{bytes} UTF-8 bytes would exceed 1 MiB (1,048,576 bytes). Shorten the text. The draft is unchanged."
        ))
    } else {
        None
    }
}

fn document(
    t: &mut DefaultTerminal,
    title: &str,
    mut text: String,
    mut at: usize,
    mode: Mode<'_>,
) -> Result<Option<String>> {
    use crossterm::event::{self, Event, KeyEventKind};
    let editing = matches!(mode, Mode::Edit { .. });
    let mut keys = vec![
        ("Arrows", "move"),
        ("PgUp/Dn", "scroll"),
        ("Home/End", "row"),
        ("Ctrl+Home/End", "all"),
    ];
    if editing {
        keys.extend([
            ("Enter", "newline"),
            ("Backspace/Del", "erase"),
            ("Ctrl+E/F2", "apply"),
        ]);
    } else {
        keys.push(("Tab/⇧Tab", "row"));
    }
    let root = match mode {
        Mode::Read => {
            keys.extend([("Esc", "back"), ("Ctrl+S", "save & exit")]);
            None
        }
        Mode::Edit { root, .. } | Mode::Recover(root) => {
            let copy = if editing {
                "save copy"
            } else {
                "save copy & close"
            };
            keys.extend([
                ("Ctrl+D/F3", copy),
                ("Esc", "cancel"),
                ("Ctrl+S", "copy changes & exit"),
            ]);
            Some(root)
        }
    };
    let mut flow = Flow::default();
    let mut goal = None;
    loop {
        let (mut pos, mut row, mut height) = (0, 0, 1);
        t.draw(|f| {
            let area = theme::frame(f, title, &keys);
            let width = usize::from(area.width.saturating_sub(3).max(1));
            if flow.width != width {
                flow.wrap(&text, width);
            }
            pos = flow
                .stops
                .partition_point(|&(byte, _)| byte < at)
                .min(flow.stops.len() - 1);
            row = flow.rows.partition_point(|&start| start <= pos) - 1;
            height = usize::from(area.height.saturating_sub(2).max(1));
            let first = row
                .saturating_sub(height / 2)
                .min(flow.rows.len().saturating_sub(height));
            let lines: Vec<_> = (first..(first + height).min(flow.rows.len()))
                .map(|i| {
                    let start = flow.stops[flow.rows[i]].0;
                    let end = flow
                        .rows
                        .get(i + 1)
                        .map_or(text.len(), |&j| flow.stops[j].0);
                    let raw = &text[start..end];
                    let value = raw
                        .strip_suffix("\r\n")
                        .or_else(|| raw.strip_suffix('\n'))
                        .unwrap_or(raw);
                    let safe: String = value
                        .chars()
                        .map(|c| match c {
                            '\t' => '→',
                            c if c.is_control() => '�',
                            _ => c,
                        })
                        .collect();
                    let mut line = Line::from(safe);
                    if editing && raw.ends_with('\n') {
                        line.spans
                            .push(ratatui::text::Span::styled("↵", theme::muted()));
                    }
                    line
                })
                .collect();
            let label = format!(
                "Row {}/{} · col {}",
                row + 1,
                flow.rows.len(),
                flow.stops[pos].1 + 1
            );
            f.render_widget(Paragraph::new(lines).block(theme::pane(&label, true)), area);
            if area.width >= 5 && area.height >= 3 {
                f.set_cursor_position((
                    area.x + 1 + flow.stops[pos].1 as u16,
                    area.y + 1 + (row - first) as u16,
                ));
            }
        })?;
        at = flow.stops[pos].0;
        // ui::key intentionally drops paste. Consume bracketed paste here as data only.
        let key = match event::read()? {
            Event::Paste(s) if editing => {
                let paste = s.replace("\r\n", "\n").replace('\r', "\n");
                if let Some(problem) = draft_problem(&paste, text.len()) {
                    draft_notice(t, "Paste rejected", &problem)?;
                    continue;
                }
                if paste
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
                {
                    draft_notice(
                        t,
                        "Paste rejected",
                        "Unexpected control character. Nothing was inserted.",
                    )?;
                    continue;
                }
                text.insert_str(at, &paste);
                at += paste.len();
                flow.width = 0;
                goal = None;
                continue;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => k,
            _ => continue,
        };
        let needs_copy = || match mode {
            Mode::Read => false,
            Mode::Edit { before, .. } => before != text.as_str(),
            Mode::Recover(_) => true,
        };
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
            if let Some(root) = root
                && needs_copy()
                && (key.kind != KeyEventKind::Press || !save_draft(t, root, &text, true)?)
            {
                continue;
            }
            return Err(ui::SaveExit.into());
        }
        let shortcut = |letter, number| {
            key.kind == KeyEventKind::Press
                && ((key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char(letter))
                    || (key.modifiers.is_empty() && key.code == KeyCode::F(number)))
        };
        if let Some(root) = root
            && shortcut('d', 3)
        {
            if save_draft(t, root, &text, false)? && !editing {
                return Ok(None);
            }
            continue;
        }
        if editing && shortcut('e', 2) {
            if let Some(problem) = draft_problem(&text, 0) {
                draft_notice(t, "Cannot apply draft", &problem)?;
                continue;
            }
            return Ok(Some(text));
        }
        let preferred = goal.take().unwrap_or(flow.stops[pos].1);
        if key.modifiers == KeyModifiers::CONTROL {
            match key.code {
                KeyCode::Home => at = 0,
                KeyCode::End => at = text.len(),
                _ => (),
            }
            continue;
        }
        if !KeyModifiers::SHIFT.contains(key.modifiers) {
            continue;
        }
        let last = flow.stops.len() - 1;
        let prev = flow.stops[pos.saturating_sub(1)].0;
        let next = flow.stops[(pos + 1).min(last)].0;
        match key.code {
            KeyCode::Esc if key.kind == KeyEventKind::Press => {
                if !needs_copy() || confirm_discard(t)? {
                    return Ok(None);
                }
            }
            KeyCode::Left => at = prev,
            KeyCode::Right => at = next,
            KeyCode::Home => at = flow.stops[flow.rows[row]].0,
            KeyCode::End => at = flow.stops[flow.end(row)].0,
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Tab
            | KeyCode::BackTab => {
                if editing && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                    continue;
                }
                let target = match key.code {
                    KeyCode::PageUp => row.saturating_sub(height),
                    KeyCode::PageDown => row + height,
                    KeyCode::Up | KeyCode::BackTab => row.saturating_sub(1),
                    _ => row + 1,
                }
                .min(flow.rows.len() - 1);
                let stops = &flow.stops[flow.rows[target]..=flow.end(target)];
                at = stops[stops
                    .partition_point(|&(_, col)| col <= preferred)
                    .saturating_sub(1)]
                .0;
                goal = Some(preferred);
            }
            code if editing => {
                match code {
                    KeyCode::Backspace => {
                        text.replace_range(prev..at, "");
                        at = prev;
                    }
                    KeyCode::Delete => text.replace_range(at..next, ""),
                    KeyCode::Enter => {
                        text.insert(at, '\n');
                        at += 1;
                    }
                    KeyCode::Char(c) if !c.is_control() => {
                        text.insert(at, c);
                        at += c.len_utf8();
                    }
                    _ => continue,
                }
                flow.width = 0;
            }
            _ => (),
        }
    }
}

fn rectangle(t: &mut DefaultTerminal, crop: bool, r: Rect) -> Result<Option<Rect>> {
    let title = if crop {
        "Crop from PDF · replaces any imported image"
    } else {
        "Place block"
    };
    let initial = format!("{} {} {} {}", r.x, r.y, r.w, r.h);
    let Some(input) = ui::input(
        t,
        title,
        "x y width height · points from page top left, separated by spaces",
        &initial,
        false,
    )?
    else {
        return Ok(None);
    };
    let mut fields = input.split_whitespace();
    let mut next =
        || -> Result<f32> { Ok(fields.next().context("Expected four numbers")?.parse()?) };
    let bbox = Rect {
        x: next()?,
        y: next()?,
        w: next()?,
        h: next()?,
    };
    ensure!(fields.next().is_none(), "Expected four numbers");
    Ok(Some(bbox))
}

fn action(
    t: &mut DefaultTerminal,
    library: &Path,
    p: &Project,
    page: &PageView<'_>,
    index: usize,
    b: &Block,
    hit: Option<Hit>,
) -> Result<Option<Change>> {
    let e = &b.element;
    let id = e.id.clone();
    let text_at = match hit {
        Some(Hit {
            field: Field::Text,
            offset,
            ..
        }) => offset,
        _ => 0,
    };
    let mut labels = vec!["Read block"];
    match e.role {
        Role::Picture => labels.extend([
            "Edit alternative text",
            "Crop from source PDF",
            "Replace with PNG",
        ]),
        Role::Table => labels.push("Correct cell"),
        _ => labels.extend(["Edit text", "Heading or paragraph"]),
    }
    labels.push("Place or resize");
    if page.blocks.len() > 1 {
        labels.push("Move in page order");
    }
    labels.extend(["Save block preview PNG", "Remove from reading order"]);
    let choices: Vec<_> = labels.iter().map(|s| s.to_string()).collect();
    let description = format!(
        "Page {} · {} · {}\n{}",
        e.page,
        e.role.name(),
        snippet(&id, 64),
        snippet(&e.text, 90)
    );
    let Some(i) = ui::choose(t, "Studio · Block", &description, &choices, 0)? else {
        return Ok(None);
    };
    Ok(match labels[i] {
        "Read block" => {
            read(t, b, hit)?;
            None
        }
        "Edit text" => edit(t, p, "Edit text", &e.text, text_at)?.map(|after| Change::Text {
            id,
            before: e.text.clone(),
            after,
        }),
        "Edit alternative text" => edit(t, p, "Picture · alternative text", &e.text, text_at)?
            .map(|text| Change::Alt { id, text }),
        "Correct cell" => {
            let initial = match hit {
                Some(Hit {
                    field: Field::Cell(i),
                    ..
                }) => {
                    let c = &e.cells[i];
                    format!("{} {}", c.row + 1, c.col + 1)
                }
                _ => String::new(),
            };
            let Some(input) = ui::input(
                t,
                "Table · correct cell",
                "Row column · count from 1. For merged cells use the top left.",
                &initial,
                false,
            )?
            else {
                return Ok(None);
            };
            let mut fields = input.split_whitespace();
            let mut address = || fields.next()?.parse::<u32>().ok()?.checked_sub(1);
            let row = address().context("Expected row number")?;
            let col = address().context("Expected column number")?;
            ensure!(fields.next().is_none(), "Expected row and column only");
            let (i, cell) = e
                .cells
                .iter()
                .enumerate()
                .find(|(_, c)| c.row == row && c.col == col)
                .context("No cell starts at this address")?;
            e.legend_owners().map_err(|msg| anyhow::anyhow!(msg))?;
            if let Some(key) = cell.legend_col {
                ui::notice(
                    t,
                    "Shared chart key",
                    &format!(
                        "Edit row {}, column {} to change this label for all panels.",
                        row + 1,
                        key.saturating_add(1)
                    ),
                )?;
                return Ok(None);
            }
            let at = match hit {
                Some(Hit {
                    field: Field::Cell(j),
                    offset,
                    ..
                }) if i == j => offset,
                _ => 0,
            };
            let title = format!("Row {} · column {}", row + 1, col + 1);
            edit(t, p, &title, &cell.text, at)?.map(|after| Change::Cell {
                id,
                row,
                col,
                before: cell.text.clone(),
                after,
            })
        }
        "Heading or paragraph" => {
            let Some((role, level)) = role_picker(t, &description, e.level)? else {
                return Ok(None);
            };
            (role != e.role || level != e.level).then_some(Change::Structure { id, role, level })
        }
        "Place or resize" => rectangle(t, false, e.bbox)?
            .filter(|r| *r != e.bbox)
            .map(|bbox| Change::Place { id, bbox }),
        "Crop from source PDF" => {
            rectangle(t, true, b.crop.unwrap_or(e.bbox))?.map(|bbox| Change::Crop { id, bbox })
        }
        "Replace with PNG" => {
            let Some(path) = ui::browse(t, p.path().parent().unwrap_or(p.path()), false)? else {
                return Ok(None);
            };
            ensure!(path.is_file() && png_name(&path), "Select a PNG file");
            let reader = image::ImageReader::open(&path)?.with_guessed_format()?;
            ensure!(
                reader.format() == Some(image::ImageFormat::Png),
                "Expected PNG image data"
            );
            let asset = p.import_image(&path)?;
            Some(Change::ReplaceImage { id, asset })
        }
        "Move in page order" => {
            let Some(n) = number(t, "Final position on page", page.blocks.len(), index + 1)? else {
                return Ok(None);
            };
            if n == index + 1 {
                return Ok(None);
            }
            let after = n
                .checked_sub(2)
                .map(|a| page.blocks[a + usize::from(a >= index)].element.id.clone());
            Some(Change::Reorder { id, after })
        }
        "Save block preview PNG" => {
            preview(t, library, p, e.page, Some(&id))?;
            None
        }
        "Remove from reading order" => {
            let confirm = ui::confirm(
                t,
                "Remove block?",
                &description,
                &["Keep block".into(), "Remove · can undo".into()],
            )?;
            (confirm == Some(1)).then_some(Change::Remove { id })
        }
        _ => unreachable!(),
    })
}

fn read(t: &mut DefaultTerminal, b: &Block, hit: Option<Hit>) -> Result<()> {
    let e = &b.element;
    let mut body = format!("ID {}\n", e.id);
    let mut at = match hit {
        Some(Hit {
            field: Field::Id,
            offset,
            ..
        }) => 3 + offset,
        _ => 0,
    };
    if e.role == Role::Picture {
        body.push_str("Alternative text: ");
    }
    if let Some(Hit {
        field: Field::Text,
        offset,
        ..
    }) = hit
    {
        at = body.len() + offset;
    }
    body.push_str(&e.text);
    let labels = e.legend_owners();
    if labels.is_err() {
        body.push_str("\nInvalid shared chart key. Showing each cell as stored.\n");
    }
    for (i, c) in e.cells.iter().enumerate() {
        body.push_str(&format!(
            "\nRow {}, column {} ({} × {}): ",
            c.row + 1,
            c.col + 1,
            c.rowspan,
            c.colspan
        ));
        if let Some(Hit {
            field: Field::Cell(j),
            offset,
            ..
        }) = hit
            && i == j
        {
            at = body.len() + offset;
        }
        if labels.is_ok()
            && let Some(key) = c.legend_col
        {
            body.push_str(&format!("Shared key from column {}", key.saturating_add(1)));
        } else {
            body.push_str(&c.text);
        }
    }
    document(t, "Read block", body, at, Mode::Read)?;
    Ok(())
}

fn png_name(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
}

fn preview(
    t: &mut DefaultTerminal,
    library: &Path,
    p: &Project,
    page: u32,
    id: Option<&str>,
) -> Result<()> {
    let name = if let Some(id) = id {
        let safe: String = id
            .chars()
            .take(64)
            .map(|c| match c {
                'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => c,
                _ => '_',
            })
            .collect();
        let stem = format!("block-{page}-{safe}");
        let mut name = format!("{stem}.png");
        // A suggestion only. Publication still checks for races and edited paths.
        for n in 2..=1000 {
            if !Path::new(&name).exists() {
                break;
            }
            name = format!("{stem}-{n}.png");
        }
        name
    } else {
        format!("page-{page}.png")
    };
    let Some(path) = ui::input(
        t,
        "Save preview PNG",
        "New path outside the project. Preview shows the source or replacement, not typeset edits.",
        &name,
        false,
    )?
    else {
        return Ok(());
    };
    let path = Path::new(path.as_str());
    ensure!(png_name(path), "Use a .png filename");
    let parent = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    ensure!(
        !parent.starts_with(p.path().canonicalize()?),
        "Choose a location outside the project"
    );
    let out = parent.join(path.file_name().context("Expected a filename")?);
    let preview = p.preview_with_info(library, page, 1600, id)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(&preview.png)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(&out)
        .context("Cannot save preview; choose a new filename")?;
    let path = snippet(&out.to_string_lossy(), 4096);
    if preview.info.whole_page_fallback {
        ui::notice(
            t,
            "Whole page saved",
            &format!("No source location for this block. Saved the whole page.\n{path}"),
        )
    } else {
        ui::notice(t, "Preview saved", &path)
    }
}
