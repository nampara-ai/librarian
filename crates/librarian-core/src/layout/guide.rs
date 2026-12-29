use super::geom::union_all;
use super::tables::TableNode;
use super::text::{section_number, word_baseline, word_size};
use super::{ModelRegion, PageInput, Rect, RegionKind, Role, Word};

fn textual(kind: RegionKind) -> bool {
    !matches!(
        kind,
        RegionKind::Picture
            | RegionKind::Table
            | RegionKind::Form
            | RegionKind::KeyValueRegion
            | RegionKind::DocumentIndex
            | RegionKind::CheckboxSelected
            | RegionKind::CheckboxUnselected
    )
}

pub(crate) fn region_of<'a>(page: &'a PageInput, bbox: &Rect) -> Option<(usize, &'a ModelRegion)> {
    page.regions
        .as_ref()?
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            textual(r.kind)
                && r.bbox.intersection_area(bbox) > 0.5 * bbox.area().max(f32::MIN_POSITIVE)
        })
        .max_by(|a, b| a.1.score.total_cmp(&b.1.score))
}

pub(crate) fn boundary(page: &PageInput, before: &Rect, after: &Rect) -> Option<bool> {
    let (first, region) = region_of(page, before)?;
    let (second, _) = region_of(page, after)?;
    if first != second {
        return Some(true);
    }
    // A section proposal can enclose distinct headings. Keep ordinary
    // wraps and aligned two-line letterheads together. A blank line
    // plus a new margin gives each printed heading its own anchor.
    if region.kind == RegionKind::SectionHeader {
        let height = before.h.max(after.h).max(1.0);
        let gap = after.y - before.bottom();
        let inset = (before.x - after.x)
            .abs()
            .max((before.right() - after.right()).abs());
        return Some(gap > 1.25 * height && inset > 2.5 * height);
    }
    matches!(region.kind, RegionKind::Title | RegionKind::Caption).then_some(false)
}

pub(crate) fn titled(page: &PageInput, bbox: &Rect) -> bool {
    page.regions.iter().flatten().any(|r| {
        matches!(r.kind, RegionKind::Title | RegionKind::SectionHeader)
            && r.bbox.intersection_area(bbox) > 0.5 * bbox.area()
    })
}

pub(crate) fn role(
    page: &PageInput,
    bbox: &Rect,
    current: Role,
    text: &str,
    clause: bool,
    heading: bool,
) -> Role {
    let numbered = section_number(text);
    let Some((_, region)) = region_of(page, bbox) else {
        return current;
    };
    match (region.kind, current) {
        (RegionKind::Title | RegionKind::SectionHeader, Role::Paragraph) => Role::Heading,
        (RegionKind::Text, Role::Paragraph) if heading && titled(page, bbox) => Role::Heading,
        (_, Role::Heading) if titled(page, bbox) => Role::Heading,
        (RegionKind::ListItem, Role::Heading) if clause => Role::Heading,
        (_, Role::ListItem) if clause && titled(page, bbox) => Role::Heading,
        (RegionKind::Title | RegionKind::SectionHeader, Role::ListItem) if numbered || heading => {
            Role::Heading
        }
        (RegionKind::ListItem, Role::Heading) => Role::ListItem,
        (RegionKind::Caption, Role::Heading | Role::Paragraph) => Role::Caption,
        (RegionKind::Footnote, Role::Heading | Role::Paragraph) => Role::Footnote,
        (_, Role::Heading) => Role::Paragraph,
        _ => current,
    }
}

pub(crate) fn divides(page: &PageInput, left: &Rect, right: &Rect) -> bool {
    let Some(regions) = page.regions.as_ref() else {
        return false;
    };
    let (from, to) = (left.right(), right.x);
    let (top, bottom) = (left.y.min(right.y), left.bottom().max(right.bottom()));
    let within = |r: &ModelRegion| r.bbox.cy() >= top && r.bbox.cy() <= bottom;
    let crossed = regions.iter().any(|r| {
        within(r) && r.bbox.x < from - 0.3 * left.w && r.bbox.right() > to + 0.3 * right.w
    });
    let beside = |side: &Rect| {
        regions
            .iter()
            .any(|r| within(r) && r.bbox.intersection_area(side) > 0.5 * r.bbox.area())
    };
    !crossed && beside(left) && beside(right)
}

pub(crate) fn disputed(page: &PageInput, grid: &Rect, available: &[bool]) -> bool {
    let rivals: Vec<&Rect> = page
        .regions
        .iter()
        .flatten()
        .filter(|r| r.table.is_some())
        .map(|r| &r.bbox)
        .filter(|r| r.intersection_area(grid) > 0.5 * grid.area().min(r.area()))
        .collect();
    let (mut both, mut missed, mut foreign) = (0usize, 0usize, 0usize);
    for (word, _) in page.words.iter().zip(available).filter(|(_, a)| **a) {
        let held = grid.contains_center(&word.bbox);
        let claimed = rivals.iter().any(|r| r.contains_center(&word.bbox));
        both += usize::from(held && claimed);
        missed += usize::from(claimed && !held);
        foreign += usize::from(held && !claimed);
    }
    !rivals.is_empty() && (missed * 50 > both || foreign * 4 > both)
}

pub(crate) fn rivalled(page: &PageInput, grid: &Rect) -> bool {
    page.regions.iter().flatten().any(|r| {
        r.table.is_some() && r.bbox.intersection_area(grid) > 0.5 * grid.area().min(r.bbox.area())
    })
}

// Short underlines can line up down a whole page of statements. A strip
// through two separate, wider tables cannot take their values away from
// their row labels. Neither table alone need cover half of the strip.
pub(crate) fn crosses_tables(page: &PageInput, strip: &Rect) -> bool {
    let mut first_bottom = f32::INFINITY;
    let mut last_top = f32::NEG_INFINITY;
    for region in page.regions.iter().flatten() {
        let r = &region.bbox;
        if region
            .table
            .as_ref()
            .is_some_and(|t| t.rows >= 2 && t.cols >= 2)
            && r.w >= 2.0 * strip.w
            && r.overlap_x(strip) >= 0.8 * strip.w
            && r.overlap_y(strip) > 0.5 * r.h
        {
            first_bottom = first_bottom.min(r.bottom());
            last_top = last_top.max(r.y);
            if first_bottom < last_top {
                return true;
            }
        }
    }
    false
}

pub(crate) fn finer(page: &PageInput, table: &TableNode) -> bool {
    page.regions.iter().flatten().any(|r| {
        r.table.as_ref().is_some_and(|t| t.rows > table.rows)
            && r.bbox.intersection_area(&table.bbox) > 0.8 * r.bbox.area().max(table.bbox.area())
    })
}

struct Row {
    bbox: Rect,
    size: f32,
    parts: Vec<Rect>,
}

fn rows(page: &PageInput, left: f32, right: f32) -> Vec<Row> {
    let layer = page.has_hidden_ocr_layer();
    let mut words: Vec<&Word> = page
        .words
        .iter()
        .filter(|w| {
            !w.rotated
                && w.bbox.finite()
                && page.readable(w, layer)
                && w.bbox.cx() >= left
                && w.bbox.cx() <= right
        })
        .collect();
    words.sort_by(|a, b| word_baseline(a).total_cmp(&word_baseline(b)));
    let mut lines: Vec<(f32, Vec<&Word>)> = Vec::new();
    for word in words {
        let baseline = word_baseline(word);
        match lines.last_mut() {
            Some((mean, line)) if baseline - *mean <= 0.3 * word_size(word) => {
                *mean += (baseline - *mean) / (line.len() + 1) as f32;
                line.push(word);
            }
            _ => lines.push((baseline, vec![word])),
        }
    }
    lines
        .into_iter()
        .map(|(_, mut line)| {
            line.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            let size = line.iter().map(|w| word_size(w)).fold(0.0, f32::max);
            let mut parts: Vec<Rect> = Vec::new();
            for word in &line {
                match parts.last_mut() {
                    Some(part) if word.bbox.x - part.right() < size => {
                        *part = part.union(&word.bbox);
                    }
                    _ => parts.push(word.bbox),
                }
            }
            Row {
                bbox: union_all(parts.iter().copied()),
                size,
                parts,
            }
        })
        .collect()
}

pub(crate) fn entitled(page: &PageInput, bbox: &Rect) -> bool {
    region_of(page, bbox).is_some_and(|(_, r)| {
        matches!(
            r.kind,
            RegionKind::Caption
                | RegionKind::Title
                | RegionKind::SectionHeader
                | RegionKind::PageHeader
        )
    })
}

pub fn table_extent(page: &PageInput, table: Rect, others: &[Rect]) -> Rect {
    let mut extent = table;
    for word in page.words.iter().filter(|w| w.bbox.finite() && !w.rotated) {
        let shared = word.bbox.intersection_area(&table);
        if shared > 0.3 * word.bbox.area() {
            extent = extent.union(&word.bbox);
        }
    }
    let rows = rows(page, extent.x - 2.0, extent.right() + 2.0);
    let free = |row: &Row| !others.iter().any(|o| o.intersection_area(&row.bbox) > 0.0);
    let inside = |row: &&Row| row.bbox.cy() >= extent.y && row.bbox.cy() <= extent.bottom();
    let mut top = rows.iter().find(inside);
    let values = top.map_or(extent.x, |row| {
        row.parts.get(1).map_or(row.parts[0].x, |part| part.x)
    });
    let mut start = values;
    let above: Vec<&Row> = rows.iter().filter(|r| r.bbox.cy() < extent.y).collect();
    for row in above.into_iter().rev() {
        if extent.y - row.bbox.bottom() > 1.2 * row.size || !free(row) {
            break;
        }
        let single = row.parts.len() == 1;
        let fitted = !single
            && top.is_some_and(|t| {
                row.parts
                    .iter()
                    .all(|part| t.parts.iter().filter(|p| p.overlap_x(part) > 0.0).count() == 1)
            });
        if !fitted && entitled(page, &row.bbox) {
            break;
        }
        let centred = (row.bbox.cx() - table.cx()).abs() < 0.03 * table.w;
        let spanning = row.parts[0].x >= start - row.size
            && top.is_some_and(|t| t.parts.len() > 1)
            && !centred;
        if single && !spanning {
            break;
        }
        if !single {
            start = start.min(row.parts[1].x);
        }
        extent = extent.union(&row.bbox);
        top = Some(row);
    }
    let floor = extent.bottom();
    for row in rows.iter().filter(|r| r.bbox.cy() > floor) {
        let near = row.bbox.y - extent.bottom() <= 1.2 * row.size;
        if !near || row.parts.len() < 2 || !free(row) || region_of(page, &row.bbox).is_some() {
            break;
        }
        extent = extent.union(&row.bbox);
    }
    extent
}
