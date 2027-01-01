//! Read-only desk for the same verified comparison exported by the CLI.
mod details;

use crate::{theme, ui};
use anyhow::{Result, ensure};
use crossterm::event::KeyCode;
use librarian_core::studio::compare::{Change, Kind, Link, PageMatch};
use librarian_native::studio::comparison::{self, Difference, Report, Step, Visual};
use ratatui::{
    DefaultTerminal as Term,
    layout::{Constraint, Layout},
    widgets::{Borders, List, ListState, Paragraph, Wrap},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};

pub(super) fn review(
    t: &mut Term,
    library: &Path,
    left: PathBuf,
    right: PathBuf,
    left_revision: Option<String>,
    right_revision: Option<String>,
    sensitive: bool,
) -> Result<()> {
    let root = library.to_owned();
    let hint = if sensitive {
        "Internal copy. The screen may expose covered text. Esc requests a stop."
    } else {
        "Read only. Esc requests a stop at the next verification or page check."
    };
    let result = ui::studio_task(t, "Compare projects", hint, move |progress, stop| {
        let mut last = None;
        let report = comparison::compare_with_progress(
            &root,
            &left,
            &right,
            left_revision.as_deref(),
            right_revision.as_deref(),
            sensitive,
            |stage| {
                ensure!(!stop.load(Ordering::Relaxed), ui::StudioStopped);
                if last != Some(stage) {
                    let _ = progress.send(match stage {
                        Step::VerifyLeft => "Checking the left project and its source…".into(),
                        Step::VerifyRight => "Checking the right project and its source…".into(),
                        Step::CheckInk { page } => format!("Checking visible support for embedded text on page {page}…"),
                        Step::Align => "Aligning pages, blocks and table cells…".into(),
                        Step::Inspect { current, total } => format!("Inspecting page match {current} of {total} · originals, fields and annotations"),
                        Step::Recheck => "Rechecking both saved revisions…".into(),
                    });
                    last = Some(stage);
                }
                Ok(())
            },
        )?;
        let _ = progress.send(details::summary(&report));
        Ok(report)
    })?;
    if let ui::Ended::Continue(report) = result {
        browse(t, &report)?;
    }
    Ok(())
}

enum Item<'a> {
    Coverage,
    Identity,
    Change(&'a Change),
    Page(&'a PageMatch),
    Image(&'a Visual),
    Overlay(&'a Difference),
}

struct Group<'a> {
    name: String,
    items: Vec<Item<'a>>,
    cursor: usize,
}

impl<'a> Group<'a> {
    fn add(groups: &mut Vec<Self>, name: &str, items: impl IntoIterator<Item = Item<'a>>) {
        let items: Vec<_> = items.into_iter().collect();
        if !items.is_empty() {
            groups.push(Self {
                name: name.into(),
                items,
                cursor: 0,
            });
        }
    }
}

fn groups(r: &Report) -> Vec<Group<'_>> {
    let mut all = Vec::new();
    Group::add(&mut all, "Coverage", [Item::Coverage]);
    let changes = &r.comparison.changes;
    let add_kind = |all: &mut Vec<_>, kind| {
        Group::add(
            all,
            details::label(kind),
            changes.iter().filter(|v| v.kind == kind).map(Item::Change),
        );
    };
    for kind in [
        Kind::CellValue,
        Kind::TextMarks,
        Kind::Rewrite,
        Kind::OcrReading,
        Kind::LeftOnly,
        Kind::RightOnly,
        Kind::TableReview,
        Kind::SourceEvidence,
        Kind::Spacing,
    ] {
        add_kind(&mut all, kind);
    }
    Group::add(
        &mut all,
        "Fields",
        r.forms.differences.iter().map(Item::Overlay),
    );
    Group::add(
        &mut all,
        "Annotations",
        r.annotations.differences.iter().map(Item::Overlay),
    );
    Group::add(
        &mut all,
        "Page images",
        r.appearance.differences.iter().map(Item::Image),
    );
    let pages = &r.comparison.pages;
    for (index, title) in [
        "Unpaired pages",
        "Tentative pairs",
        "Page order",
        "Other pairs",
    ]
    .iter()
    .enumerate()
    {
        Group::add(
            &mut all,
            title,
            pages
                .iter()
                .filter(|page| {
                    let section = match page.basis {
                        Link::Unpaired => 0,
                        Link::Tentative => 1,
                        _ if page.reordered || page.order_uncertain => 2,
                        _ => 3,
                    };
                    section == index
                })
                .map(Item::Page),
        );
    }
    for kind in [
        Kind::Picture,
        Kind::Moved,
        Kind::OrderReview,
        Kind::Structure,
        Kind::Reflow,
        Kind::Placement,
    ] {
        add_kind(&mut all, kind);
    }
    // Group equal cell readings only within a single matched table pair.
    // The report can contain multiple tables on one page and multiple
    // records in one block. Retain each record and both original addresses.
    let mut tables = BTreeMap::new();
    let mut evidence = Vec::new();
    for change in changes.iter().filter(|v| v.kind == Kind::OcrEvidence) {
        if let (Some(a), Some(b)) = (&change.left, &change.right)
            && a.cell.is_some()
            && b.cell.is_some()
        {
            tables
                .entry((a.page, b.page, &a.block_id, &b.block_id))
                .or_insert_with(Vec::new)
                .push(Item::Change(change));
        } else {
            evidence.push(Item::Change(change));
        }
    }
    for (i, ((a, b, _, _), cells)) in tables.into_iter().enumerate() {
        Group::add(&mut all, &format!("OCR table {} · {a}/{b}", i + 1), cells);
    }
    Group::add(&mut all, "OCR evidence", evidence);
    Group::add(&mut all, "Source IDs", [Item::Identity]);
    all
}

fn fits(width: u16, height: u16) -> bool {
    width >= 44 && height >= 10
}

fn browse(t: &mut Term, r: &Report) -> Result<()> {
    let mut sections = groups(r);
    let mut selected = 0;
    let mut previous = 0;
    let mut expanded = false;
    let mut scroll = 0u16;
    let status = details::status(r);
    let names: Vec<_> = sections
        .iter()
        .map(|g| {
            if matches!(g.items[0], Item::Coverage | Item::Identity) {
                g.name.clone()
            } else {
                format!("{}  {}", g.items.len(), g.name)
            }
        })
        .collect();
    let mut state = ListState::default();
    loop {
        let group = &sections[selected];
        let body = details::describe(r, &group.items[group.cursor]);
        let title = format!("{}  {}/{}", group.name, group.cursor + 1, group.items.len());
        let mut stride = 1;
        let mut limit = 0;
        t.draw(|f| {
            if !fits(f.area().width, f.area().height) {
                f.render_widget(
                    Paragraph::new("Enlarge to 44 × 10 to review. Esc returns.")
                        .wrap(Wrap { trim: false }),
                    f.area(),
                );
                return;
            }
            let split = f.area().width >= 78;
            let mut keys = vec![
                ("↑↓", "Group"),
                ("←→", "Item"),
                ("PgUp/Dn", "Scroll"),
                ("c", "Coverage"),
            ];
            if split {
                keys.push(("Enter", if expanded { "List" } else { "Expand" }));
            }
            keys.extend([("Esc", "Back"), ("Ctrl+S", "Exit")]);
            let area = theme::frame(
                f,
                if r.sensitive_copy {
                    "Compare · Sensitive copy"
                } else {
                    "Compare · Read only"
                },
                &keys,
            );
            let [bar, main] = Layout::vertical([
                Constraint::Length(theme::rows(&status, area.width).min(3)),
                Constraint::Min(3),
            ])
            .areas(area);
            f.render_widget(
                Paragraph::new(status.as_str())
                    .style(theme::warning())
                    .wrap(Wrap { trim: false }),
                bar,
            );
            let pane = if !expanded && split {
                let [list, pane] =
                    Layout::horizontal([Constraint::Length(28), Constraint::Min(1)]).areas(main);
                state.select(Some(selected));
                let label = format!("Groups  {}/{}", selected + 1, sections.len());
                f.render_stateful_widget(
                    List::new(names.iter().map(String::as_str))
                        .block(theme::pane(&label, false))
                        .highlight_style(theme::selected()),
                    list,
                    &mut state,
                );
                pane
            } else {
                main
            };
            // In a short embedded terminal keep the warning and key hints,
            // dropping the sides and bottom rule to make room for evidence.
            let borders = if main.height <= 6 {
                Borders::TOP
            } else {
                Borders::ALL
            };
            let inner = theme::pane("", true).borders(borders).inner(pane);
            let (width, height) = (inner.width, inner.height);
            stride = height.saturating_sub(1).max(1);
            // Use the same Unicode wrapping algorithm as the displayed
            // paragraph. A width estimate can strand the final source slot.
            let description = Paragraph::new(body.as_str()).wrap(Wrap { trim: false });
            limit = u16::try_from(description.line_count(width))
                .unwrap_or(u16::MAX)
                .saturating_sub(height);
            scroll = scroll.min(limit);
            let heading = if limit == scroll {
                title.clone()
            } else {
                format!("{title} · ↓{}", limit - scroll)
            };
            f.render_widget(
                description
                    .block(theme::pane(&heading, true).borders(borders))
                    .scroll((scroll, 0)),
                pane,
            );
        })?;
        let Some(k) = ui::key()? else { continue };
        let size = t.size()?;
        if !fits(size.width, size.height) {
            if k.code == KeyCode::Esc {
                return Ok(());
            }
            continue;
        }
        match k.code {
            KeyCode::Esc if expanded && size.width >= 78 => expanded = false,
            KeyCode::Esc => return Ok(()),
            KeyCode::Enter if size.width >= 78 => expanded = !expanded,
            KeyCode::PageUp => {
                scroll = scroll.saturating_sub(stride);
                continue;
            }
            KeyCode::PageDown => {
                scroll = scroll.saturating_add(stride).min(limit);
                continue;
            }
            KeyCode::Char('c') if selected == 0 => selected = previous,
            KeyCode::Char('c') => {
                previous = selected;
                selected = 0;
            }
            KeyCode::Home => sections[selected].cursor = 0,
            KeyCode::End => sections[selected].cursor = group.items.len() - 1,
            KeyCode::Down | KeyCode::Tab => selected = ui::advance(selected, 1, sections.len()),
            KeyCode::Up | KeyCode::BackTab => selected = ui::advance(selected, -1, sections.len()),
            KeyCode::Left | KeyCode::Right => {
                let step = if k.code == KeyCode::Right { 1 } else { -1 };
                sections[selected].cursor = ui::advance(group.cursor, step, group.items.len());
            }
            _ => continue,
        }
        scroll = 0;
    }
}
