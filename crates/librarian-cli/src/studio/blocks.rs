//! Interactive projection of a Studio revision. Only the native writer commits edits.
use crate::{theme, ui};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyModifiers};
use librarian_core::{
    layout::{Rect, Role, Span as SourceSpan},
    studio::{Block, Change, Layer, MAX_CHANGES, ReferenceCheck, TextEdit},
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
    index: Option<usize>,
    anchor: Option<String>,
    query: String,
    reason: Option<&'static str>,
    arrival: Option<String>,
    linked_word: Option<u32>,
}

pub(super) fn run(
    terminal: &mut DefaultTerminal,
    library: &Path,
    project: Project,
    mut findings: bool,
) -> Result<()> {
    let mut cursor = Cursor {
        page: 1,
        index: Some(0),
        anchor: None,
        query: String::new(),
        reason: None,
        arrival: None,
        linked_word: None,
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
    checked: Option<Hit>,
    ready: bool,
}

impl Search {
    fn clear_position(&mut self) {
        self.current = None;
        self.checked = None;
    }

    // A checked amount is a source slot, not a search string. Repeated
    // amounts in the same row can belong to entirely different columns.
    fn select_cell(&mut self, b: &Block, slot: u32) {
        let e = &b.element;
        if e.role != Role::Table {
            return;
        }
        let mut owners = e
            .cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.words.contains(&slot));
        if let Some((i, c)) = owners.next()
            && owners.next().is_none()
            && !c.text.is_empty()
        {
            // This proves the cell, not a byte offset in a projected field.
            self.checked = Some(Hit {
                block: e.order as usize,
                field: Field::Cell(i),
                offset: 0,
            });
        }
    }

    fn active(&self) -> Option<Hit> {
        self.checked
            .or_else(|| self.hits.get(self.current?).copied())
    }

    // Search uses global reading order. A page cursor indexes only the
    // visible projection and may have moved since the last match.
    fn active_for(&self, b: &Block) -> Option<Hit> {
        let hit = self.active()?;
        let e = &b.element;
        if hit.block != e.order as usize {
            return None;
        }
        let field = match hit.field {
            Field::Id => &e.id,
            Field::Text => &e.text,
            Field::Cell(i) => &e.cells.get(i)?.text,
        };
        // A manual deletion can erase the entire value but keep its address.
        let empty_cell = self.checked.is_some()
            && matches!(hit.field, Field::Cell(_))
            && hit.offset == 0
            && field.is_empty();
        (empty_cell || (hit.offset < field.len() && field.is_char_boundary(hit.offset)))
            .then_some(hit)
    }

    fn collect(&mut self, blocks: &[Block], query: &str) -> Result<(), &'static str> {
        let mut matcher = librarian_core::studio::search::Matcher::new(query)?;
        self.hits.clear();
        self.clear_position();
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
        self.checked = None;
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
        Reason::SuspectEncoding => "Check font mapping against the page",
        Reason::RecoveryMissing => "Check source positions with missing OCR coverage",
        Reason::RecoveryWeak => "Check source positions with weak OCR coverage",
        Reason::RecoveryUnmeasured => "Inspect unmeasured OCR coverage on the page",
        Reason::TabularDigits => "Tabular digits",
        Reason::CurrencySigns => "Currency signs",
        Reason::MathSigns => "Measured math signs",
        Reason::ConflictingReadings => "Conflicting readings",
        Reason::LowConfidence => "Low OCR confidence",
        Reason::NumericLookalike => "Check a possible digit misread against the original",
        Reason::AdjacentSchedules => "Check whether the two schedules should read separately",
        Reason::AmbiguousTable => "Ambiguous table",
        Reason::RaisedMark => "Raised mark",
        Reason::ContrastingInk => "Contrasting ink near print",
    }
}

// Select a physical cell in this page snapshot. There is no inferred word
// or edit position in the current text and there may be no text left at all.
fn jump_to_reference(
    t: &mut DefaultTerminal,
    page: &PageView<'_>,
    cursor: &mut Cursor,
    search: &mut Search,
) -> Result<()> {
    let mut labels = Vec::new();
    let mut targets = Vec::new();
    let mut focus = None;
    for (b, block) in page.blocks.iter().enumerate() {
        let e = &block.element;
        let Some(check) = page.table_reference_checks.get(e.id.as_str()) else {
            continue;
        };
        let id = snippet(&e.id, 60);
        if cursor.index == Some(b) {
            focus = Some(labels.len());
        }
        match check {
            ReferenceCheck::Table => {
                labels.push(format!("Whole table · {id} · cell history uncertain"));
                targets.push((b, None));
            }
            ReferenceCheck::Cells { cells } => {
                let mut rows: Vec<_> = e
                    .cells
                    .iter()
                    .enumerate()
                    .filter_map(|(index, c)| {
                        cells
                            .binary_search(&[c.row, c.col])
                            .ok()
                            .map(|order| (order, index, c))
                    })
                    .collect();
                rows.sort_unstable_by_key(|(order, _, _)| *order);
                if rows.len() != cells.len() {
                    labels.push(format!("Whole table · {id} · check cell addresses"));
                    targets.push((b, None));
                    continue;
                }
                for (_, index, c) in rows {
                    if let Some(Hit {
                        field: Field::Cell(i),
                        ..
                    }) = search.active_for(block)
                        && index == i
                    {
                        focus = Some(labels.len());
                    }
                    labels.push(format!("Row {} col {} · {}", c.row + 1, c.col + 1, id));
                    targets.push((
                        b,
                        Some(Hit {
                            block: e.order as usize,
                            field: Field::Cell(index),
                            offset: 0,
                        }),
                    ));
                }
            }
        }
    }
    if labels.is_empty() {
        ui::notice(
            t,
            "Edited references",
            "No edited reference notices in visible tables on this page. Inspect running material separately.",
        )?;
        return Ok(());
    }
    let Some(i) = ui::choose(
        t,
        "Studio · Edited references",
        "On this page · rows and columns start at 1. Check the saved text and Markdown against the PDF. Selecting a cell leaves the warning in place.",
        &labels,
        focus.unwrap_or(0),
    )?
    else {
        return Ok(());
    };
    let (b, hit) = targets[i];
    search.clear_position();
    search.checked = hit;
    cursor.index = Some(b);
    cursor.arrival = Some(format!("Check reference · {}", labels[i]));
    Ok(())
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
        let locations = p.map.finding_locations(entries);
        let mut labels = Vec::with_capacity(locations.len());
        for (j, (location, slot)) in locations.iter().enumerate() {
            let (page, target, count) = (location.page, location.block, location.count);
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
            let word = slot.map_or_else(String::new, |s| format!(" · word {s}"));
            labels.push(format!("Page {page} · count {count}{word} · {at}"));
        }
        let Some(j) = ui::choose(
            t,
            &format!("Studio · {name}"),
            "Word numbers are zero-based on the source page. Page only leaves text unselected. In Blocks use w for linked readings or p to save a page PNG.",
            &labels,
            exact.unwrap_or(first),
        )?
        else {
            continue;
        };
        let (location, slot) = locations[j];
        cursor.linked_word = slot;
        let (page, target, count) = (location.page, location.block, location.count);
        cursor.page = page;
        cursor.index = None;
        cursor.anchor = target.map(str::to_owned);
        cursor.reason = Some(name);
        let scope = if cursor.anchor.is_some() {
            "Block"
        } else {
            "Page only"
        };
        cursor.arrival = Some(match slot {
            Some(n) => format!("Word {n} · {name} · count {count}"),
            None => format!("{scope} · {name} · count {count}"),
        });
        return Ok(true);
    }
    Ok(false)
}

// Keep capture text out of summary counts and routine movement. Open
// the detailed evidence only for a selected block, on explicit request.
fn inspect_words(
    t: &mut DefaultTerminal,
    p: &Project,
    b: &Block,
    cursor: &mut Cursor,
    search: &mut Search,
) -> Result<()> {
    let links = p.map.block_finding_words(b);
    if links.is_empty() {
        return ui::notice(
            t,
            "Finding words",
            "No individual findings link uniquely to this block. Inspect page findings with f.",
        );
    }
    let page = cursor
        .page
        .checked_sub(1)
        .and_then(|i| p.map.input.pages.get(i as usize))
        .filter(|page| page.number == cursor.page && page.number == b.element.page)
        .context("Cannot resolve the selected page")?;
    let words = &page.words;
    let mut labels = Vec::with_capacity(links.len());
    for &(reason, original, host) in &links {
        // Resolution has checked both page indexes, even for an alternate.
        let word = &words[original as usize];
        let r = word.bbox;
        let origin = match word.origin {
            librarian_core::layout::Origin::Native => "Native",
            librarian_core::layout::Origin::OcrLayer => "Embedded OCR",
            librarian_core::layout::Origin::Ocr => "OCR",
            librarian_core::layout::Origin::Model => "Model",
        };
        let other = if original == host {
            String::new()
        } else {
            format!(
                " · linked word {host} “{}”",
                snippet(&words[host as usize].text, 28)
            )
        };
        labels.push(format!(
            "Word {original} · {origin} “{}”{other} · ({:.1}, {:.1}) pt · {}",
            snippet(&word.text, 32),
            r.x,
            r.y,
            finding_name(reason)
        ));
    }
    let prompt = format!(
        "Page {} · {} linked readings. Capture before edits. Coordinates from the top left. Enter locates the linked word. Esc returns without changes.",
        cursor.page,
        links.len()
    );
    if let Some(i) = ui::choose(t, "Studio · Finding words", &prompt, &labels, 0)? {
        search.clear_position();
        search.select_cell(b, links[i].2);
        cursor.arrival = Some(labels.swap_remove(i));
    }
    Ok(())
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
    cursor.arrival = None;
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
        // Consume the address once in the revision that resolved it.
        // Current cell text can differ from the source word.
        let linked_word = cursor.linked_word.take();
        if let Some(id) = cursor.anchor.take() {
            cursor.index = blocks.iter().position(|b| b.element.id == id);
            if let Some(i) = cursor.index {
                if let Some(slot) = linked_word {
                    search.select_cell(blocks[i], slot);
                }
            } else {
                cursor.arrival = Some("Previous block unavailable · choose a block".to_owned());
            }
        }
        cursor.index = cursor.index.filter(|&i| i < blocks.len());
        loop {
            let (stride, drawn) = draw(t, &page, count, cursor, &search, &marks)?;
            let Some(k) = ui::stable_key(t, drawn)? else {
                continue;
            };
            if !KeyModifiers::SHIFT.contains(k.modifiers) {
                continue;
            }
            if cursor.index.is_some() {
                cursor.arrival = None;
            }
            let selected = cursor.index.and_then(|i| blocks.get(i)).copied();
            let result = match k.code {
                KeyCode::Esc if !marks.is_empty() => {
                    marks.clear();
                    continue;
                }
                KeyCode::Esc => return Ok(EditorStep::Exit),
                code if selected.is_none() && ui::activate(code) => continue,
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
                        search.clear_position();
                        cursor.page = next;
                        cursor.index = Some(0);
                        cursor.arrival = None;
                        continue 'page;
                    }
                    continue;
                }
                KeyCode::Char('t') => {
                    if marks.is_empty() {
                        jump_to_reference(t, &page, cursor, &mut search)?;
                    } else {
                        ui::notice(
                            t,
                            "Selection active",
                            "Press Esc to clear marks before selecting a table reference.",
                        )?;
                    }
                    continue;
                }
                KeyCode::Char('f') => {
                    if jump_to_finding(t, p, cursor, selected)? {
                        search.clear_position();
                        continue 'page;
                    }
                    continue;
                }
                KeyCode::Char('s') => {
                    if jump_to_section(t, p, cursor, selected)? {
                        search.clear_position();
                        continue 'page;
                    }
                    continue;
                }
                KeyCode::Char('g') => {
                    match number(t, "Go to page", count as usize, cursor.page as usize) {
                        Ok(Some(n)) => {
                            search.clear_position();
                            cursor.page = n as u32;
                            cursor.index = Some(0);
                            cursor.arrival = None;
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
                        let index = blocks.partition_point(|b| b.element.order < e.order);
                        cursor.index = Some(index);
                        cursor.arrival = None;
                        ensure!(
                            blocks.get(index).is_some_and(|b| b.element.id == e.id),
                            "Search result missing from page"
                        );
                        continue;
                    }
                    cursor.page = e.page;
                    cursor.anchor = Some(e.id.clone());
                    cursor.arrival = None;
                    continue 'page;
                }
                KeyCode::Char('w') => {
                    if let Some(b) = selected {
                        inspect_words(t, p, b, cursor, &mut search)?;
                    } else {
                        ui::notice(
                            t,
                            "Finding words",
                            "Choose a block first. Page-only findings do not identify a word.",
                        )?;
                    }
                    continue;
                }
                KeyCode::Char('d') => {
                    match super::numbers::check(t, library, p, cursor.page) {
                        Ok(Some(slot)) => {
                            search.clear_position();
                            let mut owners = blocks.iter().enumerate().filter(|(_, b)| {
                                b.visible() && b.unedited_source_slots().any(|i| i == slot)
                            });
                            cursor.index = owners
                                .next()
                                .map(|(i, _)| i)
                                .filter(|_| owners.next().is_none());
                            let Some(i) = cursor.index else {
                                ui::notice(
                                    t,
                                    "Check numbers",
                                    "No unique source block for this word. Inspect the original page.",
                                )?;
                                continue;
                            };
                            search.select_cell(blocks[i], slot);
                            let word =
                                &p.map.input.pages[cursor.page as usize - 1].words[slot as usize];
                            let origin = match word.origin {
                                librarian_core::layout::Origin::Native => "Native",
                                _ => "OCR",
                            };
                            cursor.arrival = Some(format!(
                                "{origin} word {slot} · check the printed sign and value"
                            ));
                        }
                        Ok(None) => (),
                        Err(e) => {
                            let stale = matches!(
                                e.downcast_ref::<ProjectError>(),
                                Some(ProjectError::Stale | ProjectError::Moved)
                            );
                            report(t, "Check numbers", e)?;
                            if stale {
                                cursor.anchor = selected.map(|b| b.element.id.clone());
                                return Ok(EditorStep::Reopen);
                            }
                        }
                    }
                    continue;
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
                    let (Some(index), Some(b)) = (cursor.index, selected) else {
                        continue;
                    };
                    match action(t, library, p, &page, index, b, search.active_for(b)) {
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
                    if blocks.is_empty() {
                        continue;
                    }
                    let last = blocks.len() - 1;
                    let index = match code {
                        KeyCode::Home => 0,
                        KeyCode::End => last,
                        KeyCode::PageUp => cursor.index.map_or(last, |i| i.saturating_sub(stride)),
                        KeyCode::PageDown => cursor.index.map_or(0, |i| (i + stride).min(last)),
                        _ => {
                            let Some(d) = ui::movement(code) else {
                                continue;
                            };
                            cursor.index.map_or(if d < 0 { last } else { 0 }, |i| {
                                ui::advance(i, d, blocks.len())
                            })
                        }
                    };
                    // A clamped navigation key must not detach an active
                    // occurrence from the edit cursor when the block did not change.
                    if cursor.index != Some(index) {
                        search.clear_position();
                    }
                    cursor.index = Some(index);
                    cursor.arrival = None;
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
) -> Result<(usize, ratatui::layout::Rect)> {
    let mut stride = 1;
    let blocks = &page.blocks;
    let mut keys = vec![
        ("←→", "page"),
        ("g", "go"),
        ("s", "sections"),
        ("f", "findings"),
        ("w", "finding words"),
        ("/ ?", "find fwd/back"),
        ("n/N", "next/prev"),
        ("p", "page PNG"),
        ("d", "check numbers"),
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
    if !page.table_reference_checks.is_empty() {
        keys.insert(0, ("t", "check references"));
    }
    if marks.is_empty() {
        keys.insert(8, ("u/r", "undo/redo"));
    }
    if !blocks.is_empty() {
        keys.splice(
            0..0,
            [
                ("↑↓/Tab/⇧Tab", "block"),
                ("PgUp/Dn", "jump"),
                ("Home/End", "limits"),
                (
                    if cursor.index.is_none() {
                        "↓"
                    } else {
                        "Enter/Space"
                    },
                    if cursor.index.is_none() {
                        "select first"
                    } else if marks.is_empty() {
                        "actions"
                    } else {
                        "marked roles"
                    },
                ),
            ],
        );
    }
    let frame = t.draw(|f| {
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
        let header = if let Some(summary) = &page.optical_recovery {
            let support = summary.coverage.as_ref().map_or_else(
                || "coverage unknown".to_owned(),
                |g| format!("{} missing · {} weak", g.missing.len(), g.weak.len()),
            );
            format!(
                "Page {}/{} · OCR replaced {} · {support} · check print",
                cursor.page, count, summary.displaced
            )
        } else {
            header
        };
        let header = cursor.arrival.as_ref().map_or(header, |arrival| {
            format!("Page {}/{} · {arrival}", cursor.page, count)
        });
        let header = if marks.is_empty() {
            header
        } else {
            format!("{} marked · b role · Esc clear · {header}", marks.len())
        };
        f.render_widget(Paragraph::new(header).style(theme::accent()), parts[0]);
        if blocks.is_empty() {
            f.render_widget(Paragraph::new("No visible blocks on this page."), parts[1]);
            return;
        }
        let rows = usize::from(parts[1].height.saturating_sub(2));
        stride = rows.max(1);
        let first = cursor
            .index
            .unwrap_or(0)
            .saturating_sub(rows / 2)
            .min(blocks.len().saturating_sub(rows));
        let lines: Vec<_> = blocks
            .iter()
            .enumerate()
            .skip(first)
            .take(rows)
            .map(|(i, block)| {
                let e = &block.element;
                let active = Some(i) == cursor.index;
                let mark = if active { '›' } else { ' ' };
                let checked = if marks.contains(&e.id) { '*' } else { ' ' };
                let line = Line::from(format!(
                    "{mark}{checked}{:>4} {:<12} {}{}",
                    i + 1,
                    e.role.name(),
                    printed(block),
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
        let Some(b) = cursor.index.and_then(|i| blocks.get(i)) else {
            f.render_widget(
                Paragraph::new("Use ↓ or ↑ to select a block. Press p for the page image.")
                    .wrap(Wrap { trim: false })
                    .block(theme::pane("No block selected", false)),
                parts[2],
            );
            return;
        };
        let e = &b.element;
        let r = e.bbox;
        let detail = match e.role {
            Role::Table => format!("{} rows × {} columns", e.rows, e.cols),
            Role::Picture if e.image_asset.is_some() => "Replacement PNG · Alt".into(),
            Role::Picture => "Source crop · Alt".into(),
            Role::Heading => format!("Heading {}", e.level.unwrap_or_default()),
            _ => e.role.name().to_owned(),
        };
        let (title, context) = if let Some(hit) = search.active_for(b) {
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
                if let Some(pos) = search.current {
                    format!(
                        "Hit {}/{} · {label} · {}",
                        pos + 1,
                        search.hits.len(),
                        snippet(&cursor.query, 20)
                    )
                } else {
                    format!("Selection · {label}")
                },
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
    Ok((stride, frame.area))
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

fn printed(b: &Block) -> &'static str {
    let e = &b.element;
    mark_label(
        e.spans
            .iter()
            .chain(e.cells.iter().flat_map(|cell| &cell.spans)),
    )
}

// Confirming a restoration can involve the same characters twice. Name
// script runs separately from the plain journal text, even on a dumb terminal.
fn restoration_preview(text: &str, spans: &[SourceSpan]) -> String {
    let mut positions = spans.iter().filter(|s| s.superscript != s.subscript);
    let mut notes = Vec::new();
    for s in positions.by_ref().take(3) {
        let kind = if s.superscript { "raised" } else { "lowered" };
        let fragment = text
            .get(s.start as usize..s.end as usize)
            .unwrap_or_default();
        notes.push(format!("{kind} “{}”", snippet(fragment, 16)));
    }
    if positions.next().is_some() {
        notes.push("…".to_owned());
    }
    if notes.is_empty() {
        format!("{}{}", mark_label(spans.iter()), snippet(text, 125))
    } else {
        format!("{} · {}", notes.join(", "), snippet(text, 92))
    }
}

fn mark_label<'a>(spans: impl Iterator<Item = &'a SourceSpan>) -> &'static str {
    let (mut highlight, mut underline, mut script) = (false, false, false);
    for s in spans {
        if s.strikeout {
            return "Struck text · ";
        }
        highlight |= s.highlight;
        underline |= s.underline;
        script |= s.superscript || s.subscript;
    }
    if highlight {
        "Highlight · "
    } else if underline {
        "Underline · "
    } else if script {
        "Raised or lowered text · "
    } else {
        ""
    }
}

// Keep printed decoration separate from cursor stops. An annotation must
// never shift an edit, a search hit or the saved UTF-8 text.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Ink {
    flags: ratatui::style::Modifier,
    raised: bool,
    lowered: bool,
}
type Decoration = (usize, Ink);

fn decorations(text: &str, spans: &[SourceSpan], base: usize) -> Vec<Decoration> {
    use ratatui::style::Modifier;
    let mut events = Vec::new();
    for s in spans {
        let (start, end) = (s.start as usize, s.end as usize);
        if end <= start || text.get(start..end).is_none() {
            continue;
        }
        for (slot, set) in [
            s.strikeout,
            s.underline,
            s.highlight,
            s.bold,
            s.italic,
            s.superscript,
            s.subscript,
        ]
        .into_iter()
        .enumerate()
        {
            if set {
                events.push((base + start, slot, true));
                events.push((base + end, slot, false));
            }
        }
    }
    events.sort_unstable();
    let mut count = [0usize; 7];
    let mut out = Vec::new();
    for (at, slot, begin) in events {
        if begin {
            count[slot] += 1;
        } else {
            count[slot] -= 1;
        }
        let mut flags = Modifier::empty();
        for (n, flag) in count.iter().zip([
            Modifier::CROSSED_OUT,
            Modifier::UNDERLINED,
            Modifier::REVERSED,
            Modifier::BOLD,
            Modifier::ITALIC,
        ]) {
            flags.set(flag, *n != 0);
        }
        out.push((
            at,
            Ink {
                flags,
                raised: count[5] != 0,
                lowered: count[6] != 0,
            },
        ));
    }
    out
}

fn marked_line(
    value: &str,
    start: usize,
    stops: &[(usize, usize)],
    changes: &[Decoration],
    owners: Option<&Owners>,
) -> Line<'static> {
    use ratatui::{style::Style, text::Span};
    // Read mode can show measured decimal digits at the printed height.
    // The editor always shows the stored characters, even in marked text.
    const HIGH: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    const LOW: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
    let safe = |part: &str, ink: Ink| {
        part.chars()
            .map(|c| match c {
                '\t' => '→',
                c if c.is_control() => '�',
                c if owners.is_none() && ink.raised != ink.lowered && c.is_ascii_digit() => {
                    let digits = if ink.raised { &HIGH } else { &LOW };
                    digits[(c as u8 - b'0') as usize]
                }
                _ => c,
            })
            .collect::<String>()
    };
    if changes.is_empty() {
        return Line::from(safe(value, Ink::default()));
    }
    let mut pieces = Vec::new();
    let mut ink = Ink::default();
    let mut from = 0;
    for &(at, _) in stops.iter().take_while(|(p, _)| *p < start + value.len()) {
        // Use the original offset of each visible cursor stop. A paste
        // between two struck letters has no source ink of its own.
        let idx = match owners {
            None => changes.partition_point(|&(offset, _)| offset <= at),
            Some(owners) => match owners.0.get(at) {
                Some(&src) if src != u32::MAX => {
                    changes.partition_point(|&(offset, _)| offset <= src as usize)
                }
                _ => 0,
            },
        };
        let active = if idx == 0 {
            Ink::default()
        } else {
            changes[idx - 1].1
        };
        if active == ink {
            continue;
        }
        let pos = at - start;
        if pos > from {
            pieces.push(Span::styled(
                safe(&value[from..pos], ink),
                Style::default().add_modifier(ink.flags),
            ));
        }
        from = pos;
        ink = active;
    }
    pieces.push(Span::styled(
        safe(&value[from..], ink),
        Style::default().add_modifier(ink.flags),
    ));
    Line::from(pieces)
}

struct Draft {
    text: String,
    edits: Option<Vec<TextEdit>>,
}

// The two occurrences of the same words can have opposite printed marks.
// Keep byte ownership only while editing marked text. A newly typed or
// pasted byte has no source owner, even when it repeats a deleted word.
struct Owners(Vec<u32>);

impl Owners {
    fn replace(&mut self, from: usize, to: usize, inserted: usize) {
        self.0
            .splice(from..to, std::iter::repeat_n(u32::MAX, inserted));
    }

    fn edits(&self, before: &str, after: &str) -> Vec<TextEdit> {
        let mut ranges = Vec::new();
        let (mut start, mut dst) = (0usize, 0usize);
        for (new_end, end) in self
            .0
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, at)| at != u32::MAX)
            .map(|(at, owner)| (at, owner as usize))
            .chain(std::iter::once((after.len(), before.len())))
        {
            // Cuts and insertions always begin and end on character boundaries.
            if end != start || new_end != dst {
                ranges.push(TextEdit {
                    start,
                    end,
                    new_end,
                });
            }
            start = end + 1;
            dst = new_end + 1;
        }
        ranges
    }
}

// A plain cursor must still address the stored UTF-8. Keep one saved
// reading separate from that value, including for identical retyping.
// Choose the printed decimal mark nearest the original search hit.
fn saved_digits(
    before: &str,
    spans: &[SourceSpan],
    marks: &[Decoration],
    at: usize,
) -> Option<Line<'static>> {
    use ratatui::text::Span;
    let span = spans
        .iter()
        .filter(|s| {
            s.superscript != s.subscript
                && s.start < s.end
                && s.end - s.start <= 16
                && before
                    .get(s.start as usize..s.end as usize)
                    .is_some_and(|v| v.bytes().all(|b| b.is_ascii_digit()))
        })
        .min_by_key(|s| (s.start as usize).abs_diff(at))?;
    let (a, b) = (span.start as usize, span.end as usize);
    let left = before[..a].rsplit(['\r', '\n']).next()?;
    let right = before[b..].split(['\r', '\n']).next()?;
    let cut = left.char_indices().rev().nth(23).map_or(0, |(i, _)| i);
    let take = right.char_indices().nth(16).map_or(right.len(), |(i, _)| i);
    let start = a - (left.len() - cut);
    let part = &before[start..b + take];
    // This projection has no cursor stops. The renderer needs only
    // the absolute start of each character to look up its source ink.
    let places: Vec<_> = part.char_indices().map(|(i, _)| (start + i, 0)).collect();
    let mut saved = Line::from(Span::styled("Saved reading · ", theme::accent()));
    if cut > 0 {
        saved.push_span("…");
    }
    saved
        .spans
        .extend(marked_line(part, start, &places, marks, None).spans);
    if take < right.len() {
        saved.push_span("…");
    }
    Some(saved)
}

enum Mode<'a> {
    Read(&'a [Decoration]),
    Edit {
        root: &'a Path,
        before: &'a str,
        marks: &'a [Decoration],
        saved: Option<&'a Line<'static>>,
    },
    Recover(&'a Path),
}

fn edit(
    t: &mut DefaultTerminal,
    p: &Project,
    title: &str,
    before: &str,
    at: usize,
    spans: &[SourceSpan],
) -> Result<Option<Draft>> {
    let root = p.path().canonicalize()?;
    let marks = decorations(before, spans, 0);
    let saved = saved_digits(before, spans, &marks, at);
    let mode = Mode::Edit {
        root: &root,
        before,
        marks: &marks,
        saved: saved.as_ref(),
    };
    Ok(
        document(t, title, before.to_owned(), at, mode)?.filter(|draft| {
            draft.text != before || draft.edits.as_ref().is_some_and(|edits| !edits.is_empty())
        }),
    )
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
    librarian_native::studio::check_output_folder(&parent)?;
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
) -> Result<Option<Draft>> {
    use crossterm::event::{self, Event, KeyEventKind};
    let editing = matches!(mode, Mode::Edit { .. });
    let mut owners = match mode {
        Mode::Edit { marks, .. } if !marks.is_empty() && text.len() <= 1_048_576 => {
            Some(Owners((0..text.len() as u32).collect()))
        }
        _ => None,
    };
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
        Mode::Read(_) => {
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
            let mut area = theme::frame(f, title, &keys);
            if let Mode::Edit {
                saved: Some(saved), ..
            } = mode
                && area.height >= 5
                && saved.width() <= usize::from(area.width)
            {
                let [row, draft] =
                    Layout::vertical([Constraint::Length(1), Constraint::Min(4)]).areas(area);
                let remaining = usize::from(row.width).saturating_sub(saved.width());
                let reminder = [
                    "   Check references against PDF and export",
                    "   Check references",
                    "   Check PDF",
                ]
                .into_iter()
                .find(|hint| hint.len() <= remaining);
                if let Some(hint) = reminder {
                    let mut line = saved.clone();
                    line.push_span(ratatui::text::Span::styled(hint, theme::muted()));
                    f.render_widget(line, row);
                } else {
                    f.render_widget(saved, row);
                }
                area = draft;
            }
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
                    let changes = match mode {
                        Mode::Read(runs) => runs,
                        Mode::Edit { marks, .. } if owners.is_some() => marks,
                        _ => &[],
                    };
                    let mut line = marked_line(
                        value,
                        start,
                        &flow.stops[flow.rows[i]..],
                        changes,
                        owners.as_ref(),
                    );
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
                if let Some(o) = &mut owners {
                    o.replace(at, at, paste.len());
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
            Mode::Read(_) => false,
            Mode::Edit { before, .. } => {
                before != text.as_str() || owners.as_ref().is_some_and(|o| o.0.contains(&u32::MAX))
            }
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
            let edits = match (&owners, &mode) {
                (Some(o), Mode::Edit { before, .. }) => Some(o.edits(before, &text)),
                _ => None,
            };
            if edits
                .as_ref()
                .is_some_and(|items| items.len() > MAX_CHANGES)
            {
                draft_notice(
                    t,
                    "A smaller edit is needed",
                    "Save a draft copy or make fewer separate changes in one revision.",
                )?;
                continue;
            }
            return Ok(Some(Draft { text, edits }));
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
                        if let Some(o) = &mut owners {
                            o.replace(prev, at, 0);
                        }
                        text.replace_range(prev..at, "");
                        at = prev;
                    }
                    KeyCode::Delete => {
                        if let Some(o) = &mut owners {
                            o.replace(at, next, 0);
                        }
                        text.replace_range(at..next, "");
                    }
                    KeyCode::Enter => {
                        if let Some(o) = &mut owners {
                            o.replace(at, at, 1);
                        }
                        text.insert(at, '\n');
                        at += 1;
                    }
                    KeyCode::Char(c) if !c.is_control() => {
                        if let Some(o) = &mut owners {
                            o.replace(at, at, c.len_utf8());
                        }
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
        Role::Table => {
            labels.push("Correct cell");
            if b.can_restore_cells() {
                labels.push("Restore original cell");
            }
        }
        _ => labels.extend(["Edit text", "Heading or paragraph"]),
    }
    labels.push("Place or resize");
    if page.blocks.len() > 1 {
        labels.push("Move in page order");
    }
    labels.extend(["Save block preview PNG", "Remove from reading order"]);
    let choices: Vec<_> = labels.iter().map(|s| s.to_string()).collect();
    let description = format!(
        "{}Page {} · {} · {}\n{}",
        printed(b),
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
        "Edit text" => edit(
            t,
            p,
            &format!("{}Edit text", printed(b)),
            &e.text,
            text_at,
            &e.spans,
        )?
        .map(|draft| Change::Text {
            id,
            before: e.text.clone(),
            after: draft.text,
            edits: draft.edits,
        }),
        "Edit alternative text" => edit(t, p, "Picture · alternative text", &e.text, text_at, &[])?
            .map(|draft| Change::Alt {
                id,
                text: draft.text,
            }),
        choice @ ("Correct cell" | "Restore original cell") => {
            let restore = choice == "Restore original cell";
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
                if restore {
                    "Table · restore original cell"
                } else {
                    "Table · correct cell"
                },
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
            if restore {
                let (original, spans) = b
                    .original_cell(row, col)
                    .context("No recorded edit at that address. Select a cell you edited.")?;
                let question = format!(
                    "Page {} · row {} · column {}\nCurrent · {}\nExtracted · {}\n\nReplace the entire cell and its formatting with the first extraction? Other cells stay as they are. Saving clears Redo.",
                    e.page,
                    row + 1,
                    col + 1,
                    restoration_preview(&cell.text, &cell.spans),
                    restoration_preview(original, spans)
                );
                let confirmed = ui::confirm(
                    t,
                    "Restore original cell?",
                    &question,
                    &["Keep current cell".into(), "Restore cell · can undo".into()],
                )?;
                return Ok((confirmed == Some(1)).then(|| Change::RestoreCell {
                    id,
                    row,
                    col,
                    before: cell.text.clone(),
                }));
            }
            let at = match hit {
                Some(Hit {
                    field: Field::Cell(j),
                    offset,
                    ..
                }) if i == j => offset,
                _ => 0,
            };
            let title = format!(
                "{}Row {} · column {}",
                mark_label(cell.spans.iter()),
                row + 1,
                col + 1
            );
            edit(t, p, &title, &cell.text, at, &cell.spans)?.map(|draft| Change::Cell {
                id,
                row,
                col,
                before: cell.text.clone(),
                after: draft.text,
                edits: draft.edits,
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
    let mut decoration = decorations(&e.text, &e.spans, body.len());
    // The compact grid and the addressed cells below show the same ink.
    // Preserve the stored overview without guessing at a mismatched grid.
    if e.spans.is_empty()
        && e.cells.iter().any(|c| !c.spans.is_empty())
        && let Some(offsets) = b.cell_text_offsets()
    {
        for (cell, start) in e.cells.iter().zip(offsets) {
            decoration.extend(decorations(&cell.text, &cell.spans, body.len() + start));
        }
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
            decoration.extend(decorations(&c.text, &c.spans, body.len()));
            body.push_str(&c.text);
        }
    }
    let title = format!("{}Read block", printed(b));
    document(t, &title, body, at, Mode::Read(&decoration))?;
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
    librarian_native::studio::check_output_folder(&parent)?;
    let preview = p.preview_with_info(library, page, 1600, id)?;
    librarian_native::studio::check_output_folder(&parent)?;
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
