//! Keep unverified evidence visible beside what the comparison did find.
use super::{Item, Kind, Link, Report};
use librarian_core::{layout::Rect, studio::compare::Passage};
use librarian_native::studio::comparison::{Address, Identity, Survey};
use std::fmt::Write;

pub(super) fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::LeftOnly => "Left only",
        Kind::RightOnly => "Right only",
        Kind::Moved => "Moved blocks",
        Kind::Reflow => "Reflow",
        Kind::Placement => "Placement",
        Kind::Structure => "Structure",
        Kind::Picture => "Artwork",
        Kind::Rewrite => "Wording",
        Kind::Spacing => "Spacing",
        Kind::CellValue => "Cell values",
        Kind::TextMarks => "Text marks",
        Kind::TableReview => "Table review",
        Kind::OcrReading => "OCR readings",
        Kind::OcrEvidence => "OCR evidence",
        Kind::SourceEvidence => "Source evidence",
        Kind::OrderReview => "Order review",
    }
}

// Never write document controls to a terminal or collapse a line break
// between two tokens. Backslashes are escaped so a literal "\n" is distinct.
fn visible(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_control()
            || (c.is_whitespace() && c != ' ')
            || c == '\u{00ad}'
            || matches!(c, '\\' | '"' | '\u{061c}' | '\u{200b}'..='\u{200f}' |
            '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

pub(super) fn status(r: &Report) -> String {
    let omitted = r.comparison.omitted + r.forms.omitted + r.annotations.omitted;
    let mut s = format!("Pages A {} · B {}", r.left.pages, r.right.pages);
    let attachments =
        u32::from(r.left.unverified_attachments) + u32::from(r.right.unverified_attachments);
    if attachments > 0 {
        let _ = write!(s, " · Unchecked attachments {attachments}");
    }
    if omitted > 0 {
        let _ = write!(s, " · Omitted {omitted}");
    }
    if r.left.xfa || r.right.xfa {
        s.push_str(" · XFA");
    }
    if [&r.forms, &r.annotations].iter().any(|v| {
        v.unverified_pairs != 0
            || v.left_unreadable_values != 0
            || v.right_unreadable_values != 0
            || !v.left_incomplete_pages.is_empty()
            || !v.right_incomplete_pages.is_empty()
    }) {
        s.push_str(" · Coverage gaps");
    }
    s
}

pub(super) fn summary(r: &Report) -> String {
    let c = &r.comparison;
    let mut s = format!(
        "{}\n\nA is left. B is right. This is a saved snapshot.\n",
        status(r)
    );
    if r.sensitive_copy {
        s.push_str("Sensitive working copy. Keep internal.\n");
    }
    let _ = writeln!(
        s,
        "Block findings · {} of {} details available",
        c.changes.len(),
        c.counts.values().sum::<usize>()
    );
    for (&k, n) in &c.counts {
        let _ = writeln!(s, "  {}  {n}", label(k));
    }
    let _ = writeln!(
        s,
        "Page image differences {} · Field records {} · Annotation records {}",
        r.appearance.differences.len(),
        r.forms.differences.len(),
        r.annotations.differences.len()
    );
    s.push_str("OCR evidence is separate from wording. Review coverage even when counts are zero.");
    s
}

fn survey(s: &mut String, name: &str, v: &Survey) {
    let _ = writeln!(
        s,
        "\n{name} · A {} · B {}\nAvailable {} · omitted {} · unverified pairs {}\nUnreadable values · A {} · B {}",
        v.left_items,
        v.right_items,
        v.differences.len(),
        v.omitted,
        v.unverified_pairs,
        v.left_unreadable_values,
        v.right_unreadable_values
    );
    for (side, pages) in [
        ("A", &v.left_incomplete_pages),
        ("B", &v.right_incomplete_pages),
    ] {
        if !pages.is_empty() {
            let _ = writeln!(s, "{side} incomplete pages · {pages:?}");
        }
    }
}

fn coverage(r: &Report) -> String {
    let a = &r.appearance;
    let pages = &r.comparison.pages;
    let tentative = pages.iter().filter(|p| p.basis == Link::Tentative).count();
    let unpaired = pages.iter().filter(|p| p.basis == Link::Unpaired).count();
    let order = pages
        .iter()
        .filter(|p| p.reordered || p.order_uncertain)
        .count();
    let mut s = format!(
        "A left · B right · saved revisions\nUnverified attachments · A {} · B {}\nXFA present · A {} · B {}\nAttachment contents, XFA data, scripts and signatures were not verified.\n\nPaired {} · tentative {} · unpaired {}\nReordered or uncertain order {}\nIdentical source pages · {} (no rendering)\nExact pixel matches · {} of {} rendered pairs ({} px max edge)\nProject edits and hidden text can differ even on matching images.\n",
        r.left.unverified_attachments,
        r.right.unverified_attachments,
        r.left.xfa,
        r.right.xfa,
        a.paired_pages,
        tentative,
        unpaired,
        order,
        a.identical_source_pages,
        a.exact_raster_matches,
        a.paired_pages - a.identical_source_pages,
        a.max_edge_pixels
    );
    survey(&mut s, "Fields", &r.forms);
    survey(&mut s, "Annotations", &r.annotations);
    let _ = writeln!(
        s,
        "\nBlock details omitted {}. Group counts show available records only.\n{}",
        r.comparison.omitted,
        summary(r)
    );
    s
}

fn identity(name: &str, v: &Identity) -> String {
    format!(
        "{name} · {} pages · {} journal events\nRevision {}\nSource {}\nBase {}",
        v.pages,
        v.journal_events,
        visible(&v.revision),
        visible(&v.source_blake3),
        visible(&v.base_blake3)
    )
}

fn bbox(v: Rect) -> String {
    format!("x {} y {} w {} h {}", v.x, v.y, v.w, v.h)
}

fn source(v: Option<Rect>) -> String {
    v.map(bbox)
        .unwrap_or_else(|| "exact box unavailable".into())
}

fn excerpt(s: &mut String, name: &str, p: Option<&Passage>) {
    let Some(p) = p else {
        let _ = writeln!(s, "{name} · no paired passage");
        return;
    };
    let _ = write!(s, "{name} · p{}", p.page);
    if let Some([row, col]) = p.cell {
        let _ = write!(
            s,
            " · row {} col {}",
            u64::from(row) + 1,
            u64::from(col) + 1
        );
    }
    if p.edited {
        s.push_str(" · edited");
    }
    if let Some(hidden) = &p.hidden_overlap {
        let _ = write!(s, " · excluded hidden words nearby {}", hidden.total);
    }
    if let Some(marks) = p.marks {
        if marks.strikeout {
            s.push_str(" · struck through");
        }
        if marks.underline {
            s.push_str(" · underlined");
        }
        if marks.highlight {
            s.push_str(" · highlighted");
        }
        if !(marks.strikeout || marks.underline || marks.highlight) {
            s.push_str(" · unmarked");
        }
    }
    if p.words.iter().any(|w| w.hidden) {
        s.push_str(" · hidden words");
    }
    let _ = writeln!(
        s,
        "\n\"{}\"{}\n",
        visible(&p.excerpt),
        if p.clipped { " [excerpt clipped]" } else { "" }
    );
}

fn address(s: &mut String, name: &str, p: &Passage) {
    let _ = writeln!(
        s,
        "\n{name} · p{} · {} · {:?} · {:?}\nUTF-8 bytes [{}..{}) in {} text\nSource {}\nProjected block {}\nWord slots shown {} · not shown {}",
        p.page,
        visible(&p.block_id),
        p.role,
        p.layer,
        p.bytes[0],
        p.bytes[1],
        if p.cell.is_some() { "cell" } else { "block" },
        source(p.source_bbox),
        bbox(p.placement),
        p.words.len(),
        p.more_words
    );
    if let Some(hidden) = &p.hidden_overlap {
        let _ = writeln!(
            s,
            "Excluded PDF words centred in this source cell · {} total · slots shown {:?}. Their positions alone cannot establish the cell reading.",
            hidden.total, hidden.slots
        );
    }
    if p.edited && p.cell.is_some() {
        s.push_str("Edited table. Verify this reading against the saved revision and original.\n");
    }
    for w in &p.words {
        let _ = writeln!(
            s,
            "#{} {:?}{}{} · confidence {}\n{}",
            w.index,
            w.origin,
            if w.hidden { " · hidden" } else { "" },
            if w.corroborated {
                " · corroborated"
            } else {
                ""
            },
            w.confidence
                .map_or_else(|| "unavailable".to_owned(), |score| score.to_string()),
            bbox(w.bbox)
        );
    }
}

fn overlay(name: &str, v: Option<&Address>) -> String {
    v.map_or_else(
        || format!("{name} · no paired item"),
        |a| {
            format!(
                "{name} · p{} · {}{} · index {}\n{}",
                a.page,
                visible(&a.kind),
                if a.hidden { " · hidden" } else { "" },
                a.index,
                source(a.bbox)
            )
        },
    )
}
fn flag(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "changed",
        Some(false) => "unchanged",
        None => "undetermined or inapplicable",
    }
}
fn check(uncertain: bool) -> &'static str {
    if uncertain {
        "Inspect source · uncertain\n"
    } else {
        ""
    }
}

pub(super) fn describe(r: &Report, item: &Item<'_>) -> String {
    match item {
        Item::Coverage => coverage(r),
        Item::Identity => format!(
            "Saved snapshots · BLAKE3 digests\n{}\n\n{}",
            identity("A", &r.left),
            identity("B", &r.right)
        ),
        Item::Change(v) => {
            let mut s = check(v.uncertain).to_owned();
            if v.kind == Kind::OcrEvidence {
                s.push_str("Matching reading · check OCR evidence\n");
            } else if v.kind == Kind::TextMarks {
                s.push_str("Same text · marks differ in the saved revisions\n");
            } else if v.kind == Kind::SourceEvidence {
                s.push_str("Matching text · check edits and excluded source words\n");
            }
            excerpt(&mut s, "A", v.left.as_ref());
            excerpt(&mut s, "B", v.right.as_ref());
            s.push_str("Rows and columns start at 1. Word slots start at 0. Boxes use PDF points from top left.");
            if let Some(p) = &v.left {
                address(&mut s, "A", p);
            }
            if let Some(p) = &v.right {
                address(&mut s, "B", p);
            }
            s
        }
        Item::Page(p) => {
            let number =
                |v: Option<u32>| v.map_or_else(|| "unpaired".to_owned(), |n| format!("page {n}"));
            let basis = match p.basis {
                Link::SameSource => "Same source",
                Link::ExactText => "Exact text",
                Link::SharedPassages => "Shared passages",
                Link::Tentative => "Tentative · check the originals",
                Link::Unpaired => "Unpaired · inspect the available page",
            };
            format!(
                "A {} · B {}\n{basis}\nReordered {}\nUncertain order {}",
                number(p.left),
                number(p.right),
                p.reordered,
                p.order_uncertain
            )
        }
        Item::Image(v) => {
            let why = match (v.changed_pixels, v.compared_pixels) {
                (Some(x), Some(y)) if !v.resized => {
                    format!("{x} of {y} pixels differ.\nExtent of all changed pixels")
                }
                _ => "Page sizes differ. Full page bounds".into(),
            };
            let mut details = format!(
                "{}Original pages · max edge {} px\n{why}\nA p{} · {}\nB p{} · {}\nPDF points from top left. Excludes project edits.",
                check(v.uncertain),
                r.appearance.max_edge_pixels,
                v.left,
                bbox(v.left_bbox),
                v.right,
                bbox(v.right_bbox)
            );
            if let Some([w, h]) = v.raster_dimensions {
                let _ = write!(
                    details,
                    "\n\nChanged areas · {w} × {h} raster\nLocations on both pages. Includes form and annotation ink."
                );
                for (i, area) in v.locations.iter().enumerate() {
                    let _ = write!(
                        details,
                        "\n{:>2}   {} px · {}",
                        i + 1,
                        area.changed_pixels,
                        bbox(area.bbox)
                    );
                }
            }
            if !v.changed_crops.is_empty() {
                details.push_str("\n\nDifferences inside paired source crops\nOverlaid text or marks can also change these pixels.");
                for crop in &v.changed_crops {
                    let _ = write!(
                        details,
                        "\n{}A {} · B {}  {} px · {}",
                        check(crop.uncertain),
                        visible(&crop.left_block),
                        visible(&crop.right_block),
                        crop.changed_pixels,
                        bbox(crop.source_bbox)
                    );
                }
                if v.omitted_crops != 0 {
                    let _ = write!(details, "\n{} more crop differences", v.omitted_crops);
                }
            }
            details
        }
        Item::Overlay(v) => format!(
            "{}{}\n{}\nValue or widget state · {}\nGroup selection · {}\nAttributes · {}\nOriginal PDF indices start at 0. Boxes use points from top left. Values and note text stay in the source.",
            check(v.uncertain),
            overlay("A", v.left.as_ref()),
            overlay("B", v.right.as_ref()),
            flag(v.value_changed),
            flag(v.group_value_changed),
            flag(v.attributes_changed)
        ),
    }
}
