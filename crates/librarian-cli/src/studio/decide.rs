//! Marks persist immediately. Alternatives stay pending until confirmed acceptance.
use crate::{theme, ui};
use anyhow::{Context, Result, ensure};
use crossterm::event::{KeyCode, KeyModifiers};
use librarian_core::studio::clean::{SourceKind, Unresolved};
use librarian_native::studio::{Disposition, Mark, Project, ProjectError, ReviewSheet};
use ratatui::{
    DefaultTerminal,
    layout::{Constraint, Layout},
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

fn save_original(
    terminal: &mut DefaultTerminal,
    project: &Project,
    library: &Path,
    page: u32,
) -> Result<()> {
    let Some(name) = ui::input(
        terminal,
        &format!("Save full original PDF page {page} as PNG"),
        "Enter an unused .png path in a private folder outside the project. Esc cancels.",
        "",
        false,
    )?
    else {
        return Ok(());
    };
    let path = Path::new(name.as_str());
    let filename = path.file_name().context("Expected a filename")?;
    ensure!(
        name.ends_with(filename.to_str().context("Invalid filename")?)
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png")),
        "Use a .png filename"
    );
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    ensure!(
        !parent.starts_with(project.path().canonicalize()?),
        "Choose a location outside the project"
    );
    librarian_native::studio::check_output_folder(&parent)?;
    let out = parent.join(filename);
    let png = project.preview(library, page, 1600, None)?;
    librarian_native::write_new_file(&out, &png)?;
    ui::notice(
        terminal,
        "Original page saved",
        &ui::clean(&out.to_string_lossy()),
    )
}

fn assessment(value: Option<Disposition>) -> &'static str {
    match value {
        Some(Disposition::Recommend) => "Saved: recommend edit",
        Some(Disposition::Keep) => "Saved: keep current",
        Some(Disposition::Review) => "Saved: review",
        None => "No saved decision",
    }
}

fn saved_choice(sheet: &ReviewSheet, i: usize) -> String {
    use librarian_native::studio::{BatchEvidence, GuidanceKind};

    let origin = sheet.origins[i];
    let mut label = assessment(sheet.decisions[i]).to_owned();
    let source = match origin.map(|g| g.kind) {
        _ if sheet.questions[i].review => "protected: manual only",
        Some(GuidanceKind::Manual) => "manual only",
        Some(GuidanceKind::InspectSource) => "check the source · no model comparison",
        Some(GuidanceKind::HumanMark) => "carried human mark",
        Some(GuidanceKind::Abstain) => "abstention",
        Some(GuidanceKind::InvalidAnswer) => "invalid answer",
        Some(GuidanceKind::Votes) => "model votes",
        Some(GuidanceKind::Likelihood) => "model likelihood",
        None if sheet.source_checks[i] => "both readings need a source check",
        None if sheet.decisions[i].is_none() => return label,
        Some(GuidanceKind::Unknown) | None => "source unknown",
    };
    label.push_str(" · ");
    label.push_str(source);
    match origin.and_then(|g| g.cached) {
        Some(true) => label.push_str(" (reused)"),
        Some(false) => label.push_str(" (new at cleanup)"),
        None => {}
    }
    if origin.is_some_and(|g| {
        g.both_require_review && g.held.is_none() && !matches!(g.kind, GuidanceKind::InspectSource)
    }) {
        label.push_str(" · both readings need a source check");
    }
    match origin.and_then(|g| g.held) {
        Some(librarian_native::studio::Disposition::Recommend) => {
            label.push_str(" · favored alternative, check scan")
        }
        Some(librarian_native::studio::Disposition::Keep) => {
            label.push_str(" · favored current, check scan")
        }
        _ => {}
    }
    match origin.and_then(|g| g.batch) {
        Some(BatchEvidence::Insufficient) => {
            label.push_str(" · select individually, insufficient evidence")
        }
        Some(BatchEvidence::Contested) => label.push_str(" · select individually, check scan"),
        _ => {}
    }
    match origin.and_then(|g| g.mark_then) {
        Some(Mark::Keep) => label.push_str(" · human mark then: keep"),
        Some(Mark::Later) => label.push_str(" · human mark then: defer"),
        None => {}
    }
    label
}

#[derive(Clone, Copy)]
enum Filter {
    All,
    Pending,
    Deferred,
    Verified,
    Selected,
    Assessment(Option<Disposition>),
    // Live source conflicts plus any saved holds, never batch suggestions.
    Held,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Self::All => "All questions",
            Self::Pending => "Pending",
            Self::Deferred => "Deferred",
            Self::Verified => "Verified",
            Self::Selected => "Selected",
            Self::Assessment(value) => assessment(value),
            Self::Held => "Held for review",
        }
    }

    fn matches(self, sheet: &ReviewSheet, i: usize, selected: bool) -> bool {
        match self {
            Self::All => true,
            Self::Pending => !selected && sheet.marks[i].is_none(),
            Self::Deferred => sheet.marks[i] == Some(Mark::Later),
            Self::Verified => sheet.marks[i] == Some(Mark::Keep),
            Self::Selected => selected,
            Self::Assessment(value) => sheet.decisions[i] == value,
            Self::Held => sheet.marks[i].is_none() && sheet.source_checks[i],
        }
    }
}

struct View {
    filter: Filter,
    // Original zero-based sheet positions, never positions in a filtered list.
    indices: Vec<usize>,
    cursor: usize,
}

impl View {
    fn new(filter: Filter) -> Self {
        Self {
            filter,
            indices: Vec::new(),
            cursor: 0,
        }
    }

    fn refresh(&mut self, sheet: &ReviewSheet, selected: &BTreeSet<usize>) {
        let anchor = self.indices.get(self.cursor).copied().unwrap_or(0);
        self.indices.clear();
        self.indices.extend(
            (0..sheet.questions.len())
                .filter(|&i| self.filter.matches(sheet, i, selected.contains(&i))),
        );
        self.focus(anchor);
    }

    fn focus(&mut self, anchor: usize) {
        // A question leaving this filter exposes its successor, not row one.
        self.cursor = self
            .indices
            .partition_point(|&i| i < anchor)
            .min(self.indices.len().saturating_sub(1));
    }
}

fn question_views(sheet: &ReviewSheet) -> Vec<View> {
    let mut views = vec![
        View::new(Filter::All),
        View::new(Filter::Pending),
        View::new(Filter::Deferred),
        View::new(Filter::Verified),
        View::new(Filter::Selected),
    ];
    for value in [
        Some(Disposition::Recommend),
        Some(Disposition::Keep),
        Some(Disposition::Review),
        None,
    ] {
        if sheet.decisions.contains(&value) && sheet.decisions.iter().any(|&d| d != value) {
            views.push(View::new(Filter::Assessment(value)));
        }
    }
    // Keep the shortcut available when the last hold is bookmarked.
    // Clearing it can bring the question back without rebuilding the views.
    if sheet.source_checks.contains(&true) {
        views.push(View::new(Filter::Held));
    }
    views
}

fn confirm(terminal: &mut DefaultTerminal, prompt: &str) -> Result<bool> {
    let mut scroll = 0u16;
    loop {
        let mut max_scroll = 0;
        let mut visible = false;
        let drawn = terminal
            .draw(|f| {
                let mut keys = vec![("y", "Yes"), ("n/Esc", "Back")];
                if theme::rows(prompt, f.area().width) > f.area().height.saturating_sub(4) {
                    keys.push(("PgUp/PgDn", "Scroll"));
                }
                let area = theme::frame(f, "Proof sheet · Confirm", &keys);
                if area.width < 24 || area.height < 3 {
                    ui::enlarge(f);
                    return;
                }
                visible = true;
                max_scroll = theme::rows(prompt, area.width).saturating_sub(area.height);
                scroll = scroll.min(max_scroll);
                f.render_widget(
                    Paragraph::new(prompt)
                        .scroll((scroll, 0))
                        .style(theme::strong())
                        .wrap(Wrap { trim: false }),
                    area,
                );
            })?
            .area;
        if let Some(key) = ui::stable_key(terminal, drawn)? {
            match key.code {
                KeyCode::PageDown => scroll = scroll.saturating_add(1).min(max_scroll),
                KeyCode::PageUp => scroll = scroll.saturating_sub(1),
                KeyCode::Char('y') if visible && key.modifiers.is_empty() => return Ok(true),
                KeyCode::Esc | KeyCode::Char('n') => return Ok(false),
                _ => {}
            }
        }
    }
}

// Keep the OCR list in its original order. Its unaligned entries are annotations,
// not extra rows. Only the disjoint non-OCR failures extend the cursor range.
fn reading(sheet: &ReviewSheet, i: usize) -> Reading<'_> {
    let alignment = &sheet.alignment;
    if let Some(row) = sheet.unresolved.get(i) {
        Reading {
            row,
            source: SourceKind::AlternativeOcr,
            unaligned: alignment.unresolved_indices.binary_search(&i).ok(),
        }
    } else {
        let offset = i - sheet.unresolved.len();
        let failure = &alignment.non_ocr[offset];
        Reading {
            row: failure.review_row(),
            source: failure.source,
            unaligned: Some(alignment.unresolved_indices.len() + offset),
        }
    }
}

struct Reading<'a> {
    row: &'a Unresolved,
    source: SourceKind,
    unaligned: Option<usize>,
}

fn source_label(source: SourceKind) -> &'static str {
    match source {
        SourceKind::AlternativeOcr => "Another OCR reading",
        SourceKind::Document => "Elsewhere in this document",
        SourceKind::English => "English spelling",
        SourceKind::Recovery => "Possible word or spacing repair",
    }
}

fn evidence(sheet: &ReviewSheet, unresolved: bool, i: usize) -> String {
    let (page, block, current, alternative, reason, source) = if unresolved {
        let item = reading(sheet, i);
        let u = item.row;
        (
            u.page,
            u.block.as_deref().unwrap_or("unknown"),
            &u.current,
            &u.alternative,
            u.reason,
            item.source,
        )
    } else {
        let q = &sheet.questions[i];
        (
            q.page,
            q.block.as_str(),
            &q.current,
            &q.alternative,
            q.reason,
            q.source,
        )
    };
    let current = ui::clean(current);
    let (primary, other) = if unresolved && i < sheet.unresolved.len() {
        ("Raw primary", "Raw alternative")
    } else if unresolved {
        ("Source token", "Candidate")
    } else {
        ("    Current", "Alternative")
    };
    let mut text = format!(
        "Source page {page}   Block {}\n\n{primary}: “{current}”\n{other}: “{}”\n\nReason: {}\nAlternative source: {}",
        ui::clean(block),
        ui::clean(alternative),
        ui::clean(reason),
        source_label(source),
    );
    if !unresolved {
        let q = &sheet.questions[i];
        if let Some(hit) = sheet
            .optical_evidence
            .as_ref()
            .and_then(|scan| scan.questions.get(&(i + 1)))
        {
            let comparison = if hit.matches_alternative {
                "matches the alternative"
            } else {
                "differs from both readings. Select changes individually"
            };
            text.push_str(&format!("\nScan OCR on page {} {comparison}.", hit.page));
            if hit.numeric {
                text.push_str(" OCR can misread digits.");
            }
        }
        text.push_str(&format!(
            "\n\nContext: {}⟦{current}⟧{}",
            ui::clean(&q.left),
            ui::clean(&q.right),
        ));
    }
    text.retain(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    text
}

#[derive(serde::Deserialize, PartialEq)]
struct Pair {
    unresolved_index: usize,
    pair_id: String,
    reviewed: bool,
}

struct Inspections {
    stamp: String,
    pairs: BTreeMap<usize, Pair>,
    reviewed: usize,
}

impl Inspections {
    fn load(project: &Project, sheet: &ReviewSheet) -> Result<Self> {
        #[derive(serde::Deserialize)]
        struct Snapshot {
            stamp: String,
            entries: Vec<Pair>,
        }
        let Snapshot { stamp, entries } = serde_json::from_value(project.inspections(sheet)?)?;
        let mut ids = BTreeSet::new();
        let mut pairs = BTreeMap::new();
        let mut reviewed = 0;
        for pair in entries {
            let i = pair.unresolved_index;
            ensure!(
                i < sheet.unresolved.len()
                    && ids.insert(pair.pair_id.clone())
                    && !pairs.contains_key(&i),
                "Ambiguous inspection list"
            );
            reviewed += usize::from(pair.reviewed);
            pairs.insert(i, pair);
        }
        Ok(Self {
            stamp,
            pairs,
            reviewed,
        })
    }

    fn toggle(
        &mut self,
        project: &Project,
        edition: Option<&Path>,
        sheet: &ReviewSheet,
        i: usize,
    ) -> Result<()> {
        let pair = self
            .pairs
            .get_mut(&i)
            .context("No inspection for this row")?;
        let live = project.refresh()?;
        let (fresh, _) = live.review_with_history(edition)?;
        ensure!(
            fresh.source_blake3 == sheet.source_blake3
                && fresh.revision == sheet.revision
                && fresh.plan_id == sheet.plan_id
                && fresh.mark_revision == sheet.mark_revision,
            "Project, plan or marks changed. Reopen the proof sheet."
        );
        // The plan ID pins questions, not the position of an unresolved pair.
        let current = Self::load(&live, &fresh)?;
        ensure!(
            current.stamp == self.stamp && current.pairs.get(&i) == Some(&*pair),
            ProjectError::InspectionsChanged
        );
        self.stamp = live.set_inspection(&fresh, &self.stamp, &pair.pair_id, !pair.reviewed)?;
        pair.reviewed = !pair.reviewed;
        if pair.reviewed {
            self.reviewed += 1;
        } else {
            self.reviewed -= 1;
        }
        Ok(())
    }
}

// Resolve only on explicit inspection. Native eligibility pins the unique owner
// and both sets of raw word slots; neither raw reading is necessarily saved text.
fn location(project: &Project, row: &Unresolved) -> Option<String> {
    let id = row.block.as_deref()?;
    let block = project.map.blocks.iter().find(|b| b.element.id == id)?;
    let page = project
        .map
        .input
        .pages
        .get(row.page.checked_sub(1)? as usize)?;
    if page.number != row.page || block.element.page != row.page {
        return None;
    }
    let mut text = format!("Source page {} · Block {}", row.page, ui::clean(id));
    for (label, slots, raw) in [
        ("Raw primary", &row.words, &row.current),
        ("Raw alternative", &row.other_words, &row.alternative),
    ] {
        text.push_str(&format!("\n{label}: “{}”", ui::clean(raw)));
        for &slot in slots {
            let rect = page.words.get(slot as usize)?.bbox;
            text.push_str(&format!(
                "\n  Slot {slot}: x {} y {} w {} h {}",
                rect.x, rect.y, rect.w, rect.h
            ));
        }
    }
    let label = if block.visible() {
        "Saved block"
    } else {
        "Hidden block"
    };
    text.push_str(&format!("\n\n{label}: {}", ui::clean(&block.element.text)));
    text.retain(|c| !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'));
    Some(text)
}

#[derive(Default)]
struct Selection {
    indices: BTreeSet<usize>,
    // Each action flips these indices; undo a group as one action.
    history: Vec<Vec<usize>>,
}

impl Selection {
    fn choice(&self, sheet: &ReviewSheet, i: usize) -> (&'static str, &'static str) {
        match sheet.marks[i] {
            Some(Mark::Keep) => ("Verified current", "Clear mark before selecting."),
            Some(Mark::Later) => ("Deferred", "Clear mark before selecting."),
            None if self.indices.contains(&i) => {
                ("[x] Use alternative", "Deselect before marking.")
            }
            None => ("[ ] Pending", "Space selects the alternative."),
        }
    }

    fn flip(&mut self, i: usize) {
        if !self.indices.insert(i) {
            self.indices.remove(&i);
        }
    }

    fn mark(
        &mut self,
        project: &Project,
        sheet: &mut ReviewSheet,
        i: usize,
        mark: Option<Mark>,
    ) -> Result<()> {
        ensure!(!self.indices.contains(&i), "Deselect the alternative first");
        let revision = project
            .mark_sheet(sheet, &[i + 1], mark)
            .context("Cannot save review mark. Reopen the proof sheet before retrying")?;
        sheet.mark_revision = revision;
        sheet.marks[i] = mark;
        // Undo must never resurrect a selection superseded by a persisted mark.
        for action in &mut self.history {
            action.retain(|&j| j != i);
        }
        self.history.retain(|action| !action.is_empty());
        Ok(())
    }
}

// Compare the original strings. Only the menu labels are shortened or cleaned.
fn change(sheet: &ReviewSheet, i: usize) -> (&str, &str) {
    let q = &sheet.questions[i];
    (&q.current, &q.alternative)
}

fn choose_repeat(
    terminal: &mut DefaultTerminal,
    sheet: &ReviewSheet,
    view: &View,
    selected: &Selection,
    focus: Option<usize>,
) -> Result<Option<usize>> {
    let mut by_change = BTreeMap::<_, Vec<usize>>::new();
    for &i in &view.indices {
        by_change.entry(change(sheet, i)).or_default().push(i);
    }
    let mut groups: Vec<_> = by_change.into_values().filter(|g| g.len() > 1).collect();
    groups.sort_unstable_by_key(|g| g[0]);
    let title = format!("Proof sheet · {} · Repeated changes", view.filter.name());
    if groups.is_empty() {
        ui::notice(terminal, &title, "No change occurs twice in this filter.")?;
        return Ok(None);
    }

    let clean = |mut label: String| {
        label.retain(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        });
        label
    };
    let labels: Vec<_> = groups
        .iter()
        .map(|group| {
            let (current, alternative) = change(sheet, group[0]);
            let pending = group
                .iter()
                .filter(|&&i| Filter::Pending.matches(sheet, i, selected.indices.contains(&i)))
                .count();
            clean(format!(
                "{}×  “{current}” → “{alternative}”  · {pending} pending",
                group.len()
            ))
        })
        .collect();
    let summary = format!(
        "{} repeated changes · {} occurrences. Choose a change to see its locations.",
        groups.len(),
        groups.iter().map(Vec::len).sum::<usize>()
    );
    let mut group = groups
        .iter()
        .position(|g| focus.is_some_and(|i| g.contains(&i)))
        .unwrap_or(0);
    while let Some(n) = ui::choose(terminal, &title, &summary, &labels, group)? {
        group = n;
        let indices = &groups[n];
        let rows: Vec<_> = indices
            .iter()
            .map(|&i| {
                let q = &sheet.questions[i];
                let flank = 18;
                let start = q
                    .left
                    .char_indices()
                    .rev()
                    .nth(flank - 1)
                    .map_or(0, |(p, _)| p);
                clean(format!(
                    "#{}  p.{}  {}  · {}⟦{}⟧{:.flank$}",
                    i + 1,
                    q.page,
                    selected.choice(sheet, i).0,
                    &q.left[start..],
                    q.current,
                    q.right,
                ))
            })
            .collect();
        let initial = focus
            .and_then(|i| indices.binary_search(&i).ok())
            .unwrap_or(0);
        let prompt = format!(
            "{}\nEnter opens one question for review. Use p there to save the original page.",
            labels[n]
        );
        if let Some(row) = ui::choose(terminal, &title, &prompt, &rows, initial)? {
            return Ok(Some(indices[row]));
        }
    }
    Ok(None)
}

fn discard(terminal: &mut DefaultTerminal, count: usize) -> Result<bool> {
    let prompt = format!(
        "Discard pending selections ({count}) across all filters and leave? Saved marks remain."
    );
    loop {
        match confirm(terminal, &prompt) {
            Err(e) if e.is::<ui::SaveExit>() => continue,
            result => return result,
        }
    }
}

pub(super) fn review(
    terminal: &mut DefaultTerminal,
    sheet: &mut ReviewSheet,
    history: &[Option<Mark>],
    project: &Project,
    library: &Path,
    edition: Option<&Path>,
) -> Result<()> {
    let total = sheet.questions.len();
    ensure!(
        total == sheet.decisions.len()
            && total == sheet.origins.len()
            && total == sheet.source_checks.len()
            && total == sheet.marks.len()
            && total == history.len(),
        "Proof sheet question, assessment, origin and mark counts differ"
    );
    let mut selected = Selection::default();
    loop {
        // Ctrl+S can also arrive inside a prompt or notice.
        let result = select(
            terminal,
            sheet,
            history,
            project,
            library,
            edition,
            &mut selected,
        );
        match result {
            Err(e) if e.is::<ui::SaveExit>() && !selected.indices.is_empty() => {
                if discard(terminal, selected.indices.len())? {
                    return Err(e);
                }
            }
            other => return other,
        }
    }
}

fn select(
    terminal: &mut DefaultTerminal,
    sheet: &mut ReviewSheet,
    history: &[Option<Mark>],
    project: &Project,
    library: &Path,
    edition: Option<&Path>,
    selected: &mut Selection,
) -> Result<()> {
    let has_pairs = !sheet.unresolved.is_empty();
    let mut inspections = if has_pairs {
        Inspections::load(project, sheet).ok()
    } else {
        None
    };
    let total = sheet.questions.len();
    let pending = project.pending_ocr_pages().len();
    let limited = pending > 0 || sheet.protected_blocks > 0 || sheet.unaligned > 0;
    let coverage = format!(
        "{pending} pages need OCR · {} protected blocks · {} unaligned",
        sheet.protected_blocks, sheet.unaligned,
    );
    let mut views = question_views(sheet);
    let held_view = views.iter().position(|v| matches!(v.filter, Filter::Held));
    // The source question stays fixed even when it leaves the active filter.
    let mut pair_anchor: Option<usize> = None;
    let mut paired = View::new(Filter::All);
    let mut before_held = 0;
    let mut filter = usize::from(
        (0..total).any(|i| Filter::Pending.matches(sheet, i, selected.indices.contains(&i))),
    );
    let evidence_count = sheet.unresolved.len() + sheet.alignment.non_ocr.len();
    let mut unresolved = total == 0 && evidence_count > 0;
    let mut unresolved_cursor = 0usize;
    let can_switch = total > 0 && evidence_count > 0;
    let mut additions = Vec::new();
    let mut overview = String::new();
    let mut dirty = true;
    let mut scroll = 0u16;
    loop {
        if dirty {
            for view in &mut views {
                view.refresh(sheet, &selected.indices);
            }
            additions.clear();
            additions.extend(sheet.questions.iter().enumerate().filter_map(|(i, q)| {
                (!q.review
                    && !sheet.source_checks[i]
                    && history[i].is_none()
                    && sheet.decisions[i] == Some(Disposition::Recommend)
                    && sheet.origins[i].and_then(|g| g.batch)
                        == Some(librarian_native::studio::BatchEvidence::Supported)
                    && sheet.marks[i].is_none()
                    // A scan cannot authorize an edit. A third reading needs an individual choice.
                    && sheet.optical_evidence.as_ref()
                        .and_then(|scan| scan.questions.get(&(i + 1)))
                        .is_none_or(|hit| hit.matches_alternative)
                    && !selected.indices.contains(&i))
                .then_some(i)
            }));
            overview = views[1..5]
                .iter()
                .map(|v| format!("{} {}", v.filter.name(), v.indices.len()))
                .collect::<Vec<_>>()
                .join("   ");
            if let Some(anchor) = pair_anchor {
                let source = change(sheet, anchor);
                let focus = paired.indices.get(paired.cursor).copied().unwrap_or(anchor);
                paired.filter = views[filter].filter;
                paired.indices.clear();
                paired.indices.extend(
                    views[filter]
                        .indices
                        .iter()
                        .copied()
                        .filter(|&i| change(sheet, i) == source),
                );
                paired.focus(focus);
            }
            dirty = false;
        }
        let view = if pair_anchor.is_some() {
            &paired
        } else {
            &views[filter]
        };
        let (name, cursor, count, index) = if unresolved {
            (
                "Evidence",
                unresolved_cursor,
                evidence_count,
                Some(unresolved_cursor),
            )
        } else {
            (
                view.filter.name(),
                view.cursor,
                view.indices.len(),
                view.indices.get(view.cursor).copied(),
            )
        };
        let inspection = inspections
            .as_ref()
            .filter(|_| unresolved)
            .and_then(|state| state.pairs.get(&cursor))
            .map(|pair| pair.reviewed);
        let mut keys = Vec::new();
        if inspection.is_some() {
            keys.push(("i", "Inspect pair"));
        }
        if index.is_some() {
            if !unresolved {
                keys.push(("v", "View print"));
                if index.is_some_and(|i| {
                    sheet.marks[i].is_none() && super::print::eligible(&sheet.questions[i])
                }) {
                    keys.push(("b", "Compare print"));
                }
            }
            keys.push(("p", "Save original page PNG"));
        }
        if count > 1 {
            keys.push(("↑/↓ Tab/Shift+Tab", "Move"));
        }
        if count > 10 {
            keys.push(("←/→", "Jump 10"));
        }
        if index.is_some() {
            keys.push(("PgUp/PgDn", "Scroll"));
        }
        if !unresolved && total > 0 {
            if let Some(i) = index {
                if sheet.marks[i].is_some() {
                    keys.push(("c", "Clear mark"));
                } else {
                    keys.push(("Space/Enter", "Toggle edit"));
                }
                if !selected.indices.contains(&i) {
                    if sheet.marks[i] != Some(Mark::Keep) {
                        keys.push(("k", "Verified current"));
                    }
                    if sheet.marks[i] != Some(Mark::Later) {
                        keys.push(("d", "Defer"));
                    }
                }
            }
            keys.push(("f", "Filter"));
            keys.push(("r", "Repeats"));
            if pair_anchor.is_none()
                && let Some(held) = held_view
            {
                keys.push((
                    "h",
                    if held == filter {
                        "Previous filter"
                    } else {
                        "Show held"
                    },
                ));
            }
            if pair_anchor.is_none() && Some(filter) != held_view && !additions.is_empty() {
                keys.push(("s", "Select suggested"));
            }
            if !selected.history.is_empty() {
                keys.push(("z", "Undo selection"));
            }
            if !selected.indices.is_empty() {
                keys.push(("a", "Apply"));
            }
        }
        if can_switch {
            keys.push(("u", if unresolved { "Questions" } else { "Evidence" }));
        }
        keys.push(("Esc", "Back"));
        let mut max_scroll = 0;
        let mut visible = false;
        let drawn = terminal.draw(|f| {
            let title = sheet.optical_evidence.as_ref().map(|scan| {
                format!(
                    "Proof sheet · Scan OCR differences shown for {} of {total} choices",
                    scan.questions.len()
                )
            });
            let area = theme::frame(f, title.as_deref().unwrap_or("Proof sheet"), &keys);
            let coverage_line = if pending > 0 {
                Line::styled(coverage.as_str(), theme::warning())
            } else {
                Line::raw(coverage.as_str())
            };
            if total == 0 && !unresolved {
                let mut lines = vec![coverage_line];
                if pending > 0 {
                    lines.push(Line::styled(
                        "Review incomplete. Unread regions need local OCR.",
                        theme::warning(),
                    ));
                }
                lines.push(Line::raw(
                    "No questions or unresolved readings in this sheet.",
                ));
                f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
                return;
            }
            let saved = index
                .filter(|_| !unresolved)
                .map(|i| saved_choice(sheet, i));
            let saved_rows = saved.as_ref().map_or(0, |s| theme::rows(s, area.width));
            let [summary, counts, scope, status, provenance, note, body] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(if limited {
                    theme::rows(&coverage, area.width)
                } else {
                    0
                }),
                Constraint::Length(1),
                Constraint::Length(saved_rows),
                Constraint::Length(u16::from(!unresolved)),
                Constraint::Min(1),
            ])
            .areas(area);
            if area.width < 24 || body.height < 3 || status.is_empty() {
                ui::enlarge(f);
                return;
            }
            visible = true;
            if limited {
                f.render_widget(
                    Paragraph::new(coverage_line).wrap(Wrap { trim: false }),
                    scope,
                );
            }
            let heading = format!(
                "{name} {}/{}  Total questions {total}  OCR evidence {}  Settled {}",
                cursor + usize::from(index.is_some()),
                count,
                sheet.unresolved.len(),
                sheet.settled.len(),
            );
            f.render_widget(Line::styled(heading, theme::strong()), summary);
            let summary_line = if unresolved && has_pairs {
                match &inspections {
                    Some(state) => Line::raw(format!(
                        "Eligible OCR pairs · {} to inspect · {} reviewed · Text unchanged",
                        state.pairs.len() - state.reviewed,
                        state.reviewed
                    )),
                    None => Line::styled("Inspections unavailable · View only", theme::warning()),
                }
            } else {
                Line::raw(overview.as_str())
            };
            f.render_widget(summary_line, counts);
            let Some(i) = index else {
                let message = if let Some(anchor) = pair_anchor {
                    format!(
                        "No matches for question #{}. m clear pair · f change filter",
                        anchor + 1
                    )
                } else if matches!(view.filter, Filter::Pending) {
                    "Nothing pending. Press f for all questions, including marks and selections."
                        .into()
                } else {
                    "No matches. Press f for the next filter.".into()
                };
                f.render_widget(Line::raw(message), status);
                return;
            };
            let (label, hint) = if unresolved {
                let item = reading(sheet, i);
                let status = match inspection {
                    Some(true) => "Reviewed",
                    Some(false) => "Not reviewed",
                    None => "View only",
                };
                let mut label = format!("{status} · {}", source_label(item.source));
                if let Some(rank) = item.unaligned {
                    label.push_str(&format!(" · Unaligned {}/{}", rank + 1, sheet.unaligned));
                }
                (Line::styled(label, theme::warning()), "")
            } else {
                let (choice, hint) = selected.choice(sheet, i);
                let pair_hint = match pair_anchor {
                    Some(anchor) => format!("Pair #{} · m clear pair", anchor + 1),
                    None => "m same change".to_owned(),
                };
                let label = format!("#{}  Now: {choice}  {pair_hint}", i + 1);
                (Line::styled(label, theme::accent()), hint)
            };
            f.render_widget(label, status);
            if let Some(saved) = saved {
                f.render_widget(Paragraph::new(saved).wrap(Wrap { trim: false }), provenance);
                let help = format!("Marks save now for review only. {hint}");
                f.render_widget(Line::styled(help, theme::muted()), note);
            }
            let text = evidence(sheet, unresolved, i);
            max_scroll = theme::rows(&text, body.width).saturating_sub(body.height);
            scroll = scroll.min(max_scroll);
            f.render_widget(
                Paragraph::new(text)
                    .wrap(Wrap { trim: false })
                    .scroll((scroll, 0)),
                body,
            );
        })?.area;
        let Some(key) = ui::stable_key(terminal, drawn)? else {
            continue;
        };
        if (!visible && key.code != KeyCode::Esc)
            || !(key.modifiers - KeyModifiers::SHIFT).is_empty()
        {
            continue;
        }
        match key.code {
            KeyCode::Esc => {
                if selected.indices.is_empty() || discard(terminal, selected.indices.len())? {
                    return Ok(());
                }
                continue;
            }
            KeyCode::Char('v') if !unresolved && key.modifiers.is_empty() => {
                if index.is_none() {
                    continue;
                }
                let next = super::original::show(
                    terminal,
                    project,
                    library,
                    sheet,
                    &view.indices,
                    cursor,
                )?;
                if next != cursor {
                    if pair_anchor.is_some() {
                        paired.cursor = next;
                    } else {
                        views[filter].cursor = next;
                    }
                    scroll = 0;
                }
                continue;
            }
            KeyCode::Char('b') if !unresolved && key.modifiers.is_empty() => {
                let Some(i) = index else { continue };
                if sheet.marks[i].is_none() && super::print::eligible(&sheet.questions[i]) {
                    if let Err(e) = super::print::save_question(
                        terminal,
                        project,
                        library,
                        sheet,
                        i + 1,
                        edition,
                    ) {
                        super::desk::error(terminal, e)?;
                    }
                } else {
                    ui::notice(
                        terminal,
                        "Compare print",
                        "Choose an unmarked question with one digit 1 versus lowercase L disagreement between two OCR readings.",
                    )?;
                }
                continue;
            }
            KeyCode::Char('p') if key.modifiers.is_empty() => {
                let Some(i) = index else { continue };
                let page = if unresolved {
                    reading(sheet, i).row.page
                } else {
                    sheet.questions[i].page
                };
                if let Err(e) = save_original(terminal, project, library, page) {
                    super::desk::error(terminal, e)?;
                }
                continue;
            }
            KeyCode::PageUp => {
                scroll = scroll.saturating_sub(1);
                continue;
            }
            KeyCode::PageDown => {
                scroll = scroll.saturating_add(1).min(max_scroll);
                continue;
            }
            code if count > 1 && ui::movement(code).is_some() => {
                let next = match code {
                    KeyCode::Left | KeyCode::Right if count <= 10 => continue,
                    KeyCode::Left => cursor.saturating_sub(10),
                    KeyCode::Right => (cursor + 10).min(count - 1),
                    KeyCode::Up | KeyCode::BackTab => ui::advance(cursor, -1, count),
                    _ => ui::advance(cursor, 1, count),
                };
                if unresolved {
                    unresolved_cursor = next;
                } else if pair_anchor.is_some() {
                    paired.cursor = next;
                } else {
                    views[filter].cursor = next;
                }
            }
            KeyCode::Char('i') if key.modifiers.is_empty() && unresolved => {
                let (Some(reviewed), Some(state)) = (inspection, inspections.as_mut()) else {
                    continue;
                };
                let Some(detail) = location(project, &sheet.unresolved[cursor]) else {
                    ui::notice(
                        terminal,
                        "Inspection unavailable",
                        "Cannot locate this pair.",
                    )?;
                    continue;
                };
                let action = if reviewed {
                    "Reopen"
                } else {
                    "Record as reviewed"
                };
                let prompt = format!(
                    "{action}? Status only. Neither reading is accepted. Text stays unchanged.\n\n{detail}"
                );
                if confirm(terminal, &prompt)?
                    && let Err(e) = state.toggle(project, edition, sheet, cursor)
                {
                    let message = match e.downcast_ref::<ProjectError>() {
                        Some(ProjectError::Moved) => {
                            inspections = None;
                            "Inspection not saved"
                        }
                        Some(ProjectError::InspectionsChanged) => {
                            inspections = Inspections::load(project, sheet).ok();
                            "Inspection status changed. Check the current status before retrying."
                        }
                        Some(ProjectError::InspectionsPublished(_)) => {
                            inspections = None;
                            "Inspection published, durability uncertain. Reopen before retrying."
                        }
                        _ => {
                            inspections = None;
                            "Cannot save inspection. Reopen the proof sheet before retrying."
                        }
                    };
                    super::desk::error(terminal, e.context(message))?;
                }
                continue;
            }
            KeyCode::Char('u') if can_switch => unresolved = !unresolved,
            _ if unresolved || total == 0 => continue,
            KeyCode::Char(ch @ ('m' | 'r')) if key.modifiers.is_empty() => {
                if ch == 'm'
                    && let Some(anchor) = pair_anchor.take()
                {
                    views[filter].focus(index.unwrap_or(anchor));
                } else {
                    let target = if ch == 'r' {
                        choose_repeat(
                            terminal,
                            sheet,
                            &views[filter],
                            selected,
                            index.or(pair_anchor),
                        )?
                    } else {
                        index
                    };
                    let Some(i) = target else { continue };
                    pair_anchor = Some(i);
                    paired.indices.clear();
                    dirty = true;
                }
            }
            KeyCode::Char('f') => {
                // Cycle by sheet-wide counts even when this pair has no pending rows.
                let previous = filter;
                filter = match view.filter {
                    Filter::Pending if views[1].indices.is_empty() => 0,
                    Filter::All if views[1].indices.is_empty() => 2,
                    _ => (filter + 1) % views.len(),
                };
                if Some(filter) == held_view {
                    before_held = previous;
                }
                dirty = pair_anchor.is_some();
            }
            KeyCode::Char('h') if key.modifiers.is_empty() && pair_anchor.is_none() => {
                let Some(held) = held_view else { continue };
                if filter == held {
                    filter = before_held;
                } else {
                    before_held = filter;
                    filter = held;
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                let Some(i) = index.filter(|&i| sheet.marks[i].is_none()) else {
                    continue;
                };
                selected.flip(i);
                selected.history.push(vec![i]);
                dirty = true;
            }
            KeyCode::Char(ch @ ('k' | 'd' | 'c')) if key.modifiers.is_empty() => {
                let Some(i) = index.filter(|i| !selected.indices.contains(i)) else {
                    continue;
                };
                let mark = match ch {
                    'k' => Some(Mark::Keep),
                    'd' => Some(Mark::Later),
                    _ => None,
                };
                if sheet.marks[i] == mark {
                    continue;
                }
                if let Err(e) = selected.mark(project, sheet, i, mark) {
                    if matches!(
                        e.downcast_ref::<ProjectError>(),
                        Some(ProjectError::MarksPublished(_))
                    ) {
                        return Err(e);
                    }
                    super::desk::error(terminal, e)?;
                    continue;
                }
                dirty = true;
            }
            KeyCode::Char('z') => {
                let Some(action) = selected.history.pop() else {
                    continue;
                };
                for i in action {
                    selected.flip(i);
                }
                dirty = true;
            }
            KeyCode::Char('s')
                if pair_anchor.is_none() && Some(filter) != held_view && !additions.is_empty() =>
            {
                let prompt = format!(
                    "Add all eligible recommendations ({}) across all filters?\nOnly unmarked, unprotected choices supported by current checks qualify. Existing selections stay selected.\nTotal after selection: {}. Nothing is applied yet.",
                    additions.len(),
                    selected.indices.len() + additions.len(),
                );
                if !confirm(terminal, &prompt)? {
                    continue;
                }
                selected.indices.extend(additions.iter().copied());
                selected.history.push(std::mem::take(&mut additions));
                dirty = true;
            }
            KeyCode::Char('a') if !selected.indices.is_empty() => {
                let protected = selected
                    .indices
                    .iter()
                    .filter(|&&i| sheet.questions[i].review)
                    .count();
                let held = selected
                    .indices
                    .iter()
                    .filter(|&&i| sheet.source_checks[i])
                    .count();
                let mut prompt = format!(
                    "Apply all selected corrections ({}) across all filters?\nProtected selections: {protected}. Selected readings needing a source check: {held}.\nOnly selected, unmarked readings will change.",
                    selected.indices.len(),
                );
                let mut pending_checks = 0;
                let mut deferred = 0;
                for (i, &check) in sheet.source_checks.iter().enumerate() {
                    if !check || sheet.origins[i].is_none() || selected.indices.contains(&i) {
                        continue;
                    }
                    match sheet.marks[i] {
                        Some(Mark::Keep) => continue,
                        Some(Mark::Later) => deferred += 1,
                        None => {}
                    }
                    pending_checks += 1;
                }
                if pending_checks > 0 {
                    let plural = if pending_checks == 1 { "" } else { "s" };
                    prompt.push_str(&format!(
                        "\nApplying detaches saved guidance for {pending_checks} other source check{plural}"
                    ));
                    if deferred > 0 {
                        prompt.push_str(&format!(" ({deferred} marked Later)"));
                    }
                    prompt.push_str(". Press n to inspect first.");
                }
                if !additions.is_empty() {
                    prompt.push_str(&format!(
                        "\n\nUnselected recommendations ({}). This edition closes for review after applying. Run Clean again to reassess them.\nPress n or Esc to review them first.",
                        additions.len(),
                    ));
                }
                if confirm(terminal, &prompt)? {
                    let indices: Vec<_> = selected.indices.iter().map(|&i| i + 1).collect();
                    // Never rebase pending positions onto a newer plan or mark stamp.
                    // Every retry needs fresh confirmation and native validation.
                    match project.accept(&sheet.plan_id, &sheet.mark_revision, &indices) {
                        Ok(v) => {
                            selected.indices.clear();
                            return ui::notice(
                                terminal,
                                "PDF Studio · saved",
                                &format!(
                                    "Saved changes ({}) in revision {}. Undo in the block editor.",
                                    indices.len(),
                                    v.sequence
                                ),
                            );
                        }
                        Err(e) if matches!(e.downcast_ref::<ProjectError>(), Some(ProjectError::Published(_))) => return Err(e),
Err(e) => super::desk::error(
                            terminal,
                            e.context("Selections retained. If the project or marks changed, reopen to review the current state."),
                        )?,
                    }
                }
                continue;
            }
            _ => continue,
        }
        scroll = 0;
    }
}
