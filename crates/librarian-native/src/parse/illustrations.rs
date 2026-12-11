//! Printed figure captions can govern screenshots which the geometric parser
//! also read as tables. Keep those original readings in the layout sidecar.
use super::*;
use librarian_core::layout::{Element, Evidence, RasterStatus, ReadingFigure, Role};

pub(super) fn reading_figures(
    page: &PageInput,
    elements: &[Element],
    body: f32,
    next: &mut u32,
) -> Vec<ReadingFigure> {
    let mut out = Vec::new();
    for caption in elements
        .iter()
        .filter(|e| e.origin == Origin::Native && e.role == Role::Caption)
    {
        let label = caption
            .text
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('.');
        if !label.eq_ignore_ascii_case("figure") && !label.eq_ignore_ascii_case("fig") {
            continue;
        }
        let top = caption.bbox.bottom();
        // Native running prose and the next heading or caption end this figure.
        let bottom = elements
            .iter()
            .filter(|e| {
                e.origin == Origin::Native
                    && e.bbox.y >= top
                    && (matches!(
                        e.role,
                        Role::Caption
                            | Role::Title
                            | Role::Heading
                            | Role::Footer
                            | Role::PageNumber
                    ) || (e.role == Role::Paragraph
                        && e.font_size >= body * 0.95
                        && e.text.split_whitespace().count() >= 8))
            })
            .map(|e| e.bbox.y)
            .fold(page.height, f32::min);
        let images: Vec<_> = page
            .raster_regions
            .iter()
            .filter(|r| {
                r.status == RasterStatus::Recognized
                    && r.bbox.area() < 0.6 * page.width * page.height
                    && r.bbox.y >= top
                    && r.bbox.bottom() <= bottom + 1.0
            })
            .map(|r| r.bbox)
            .collect();
        let in_band = |e: &Element| e.bbox.y >= top && e.bbox.bottom() <= bottom + 1.0;
        let tables: Vec<_> = elements
            .iter()
            .filter(|e| {
                e.role == Role::Table
                    && in_band(e)
                    && (images.is_empty()
                        || images.iter().any(|r| r.intersection_area(&e.bbox) > 0.0))
            })
            .collect();
        let vector = match tables.as_slice() {
            [table] if images.is_empty() && state_diagram(table, page, elements, body) => {
                Some(*table)
            }
            _ => None,
        };
        let Some(mut bounds) = images
            .iter()
            .copied()
            .reduce(|a, b| a.union(&b))
            .or_else(|| vector.map(|e| e.bbox))
        else {
            continue;
        };
        if bounds.y - top > 8.0 * body
            || bounds.overlap_x(&caption.bbox) <= 0.0
            || tables.is_empty()
            || (vector.is_none() && !tables.iter().all(|e| screenshot_table(e, page, &images)))
        {
            continue;
        }
        for e in &tables {
            bounds = bounds.union(&e.bbox);
        }
        let near = bounds.grow(8.0 * body);
        let members: Vec<_> = elements
            .iter()
            .filter(|e| {
                !e.role.furniture()
                    && !matches!(e.role, Role::Hidden | Role::Caption)
                    && in_band(e)
                    && near.intersection_area(&e.bbox) > 0.0
            })
            .collect();
        // Ambiguous neighbouring native data remains independently readable.
        if members
            .iter()
            .any(|e| e.role == Role::Table && !tables.iter().any(|t| t.order == e.order))
        {
            continue;
        }
        for e in &members {
            bounds = bounds.union(&e.bbox);
        }
        // Vector leaders, brackets and margin symbols may extend beyond every
        // word box and raster placement. Render the actual page including them.
        let vicinity = bounds.grow(4.0 * body);
        let vertical = bounds.grow(body);
        for shape in page.drawings.iter().chain(&page.rules).chain(&page.fills) {
            if shape.y >= top
                && shape.bottom() <= bottom
                && shape.y >= vertical.y
                && shape.bottom() <= vertical.bottom()
                && shape.x >= vicinity.x
                && shape.right() <= vicinity.right()
            {
                bounds = bounds.union(shape);
            }
        }
        let Some(rect) = super::pictures::clipped(bounds.grow(1.0), page.width, page.height) else {
            continue;
        };
        let mut picture = caption.clone();
        picture.id = format!("{}-illustration", caption.id);
        picture.order = *next;
        *next += 1;
        picture.role = Role::Picture;
        picture.text.clear();
        picture.words.clear();
        picture.spans.clear();
        picture.font_size = 0.;
        picture.bbox = rect;
        picture.bold = false;
        picture.continues = false;
        picture.tight = false;
        let mut parts = vec![picture];
        if let Some(table) = vector {
            // Keep the original explanations, including their list numbers and
            // exact source addresses. Only the grid and its axes become pixels.
            let source_orders = members
                .iter()
                .filter(|e| {
                    e.order == table.order
                        || (e.role == Role::Picture && table.bbox.contains_center(&e.bbox))
                        || (e.role == Role::Paragraph
                            && table.bbox.grow(2.0 * body).contains_center(&e.bbox)
                            && !e.text.is_empty()
                            && e.text
                                .split_whitespace()
                                .all(|word| table.cells.iter().any(|cell| cell.text == word)))
                })
                .map(|e| e.order)
                .collect();
            out.push(ReadingFigure {
                caption_order: caption.order,
                source_orders,
                parts,
            });
            continue;
        }
        let mut native: Vec<_> = members
            .iter()
            .flat_map(|e| e.words.iter().copied())
            .filter(|id| {
                let w = &page.words[*id as usize];
                w.origin == Origin::Native && !w.hidden && !w.rotated
            })
            .collect();
        native.sort_unstable();
        native.dedup();
        let mut labels: Vec<Vec<u32>> = Vec::new();
        for id in native {
            let w = &page.words[id as usize];
            let previous = labels
                .last()
                .and_then(|l| l.last())
                .map(|i| &page.words[*i as usize]);
            let wraps = previous.is_some_and(|p| {
                let size = p.size.max(w.size).max(1.);
                if (p.bbox.cy() - w.bbox.cy()).abs() < 0.5 * size {
                    (w.bbox.x - p.bbox.right()).abs() < 2. * size
                } else {
                    w.bbox.cy() > p.bbox.cy()
                        && w.bbox.cy() - p.bbox.cy() < 1.8 * size
                        && w.bbox.x <= p.bbox.right() + size
                }
            });
            if !wraps {
                labels.push(Vec::new());
            }
            labels.last_mut().unwrap().push(id);
        }
        for (i, words) in labels.into_iter().enumerate() {
            let mut label = caption.clone();
            label.id = format!("{}-label-{}", caption.id, i + 1);
            label.order = *next;
            *next += 1;
            label.bbox = words
                .iter()
                .map(|i| page.words[*i as usize].bbox)
                .reduce(|a, b| a.union(&b))
                .unwrap();
            label.text = words
                .iter()
                .map(|i| page.words[*i as usize].text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            label.role = Role::Paragraph;
            label.spans.clear();
            label.words = words;
            label.bold = false;
            label.continues = false;
            label.tight = false;
            parts.push(label);
        }
        parts[1..].sort_by(|a, b| {
            a.bbox
                .y
                .total_cmp(&b.bbox.y)
                .then(a.bbox.x.total_cmp(&b.bbox.x))
        });
        out.push(ReadingFigure {
            caption_order: caption.order,
            source_orders: members.iter().map(|e| e.order).collect(),
            parts,
        });
    }
    out
}

/// In a labelled figure, different fills can be the entire content of a
/// ruled grid. Shading shared by a whole row cannot establish that.
fn state_diagram(table: &Element, page: &PageInput, elements: &[Element], body: f32) -> bool {
    let grid = table.bbox;
    let attached = elements.iter().filter(|e| {
        e.origin == Origin::Native
            && matches!(e.role, Role::Paragraph | Role::ListItem)
            && !e.text.trim().is_empty()
    });
    if table.origin != Origin::Native
        || table.evidence != Evidence::Ruling
        || !attached.clone().any(|e| {
            grid.overlap_y(&e.bbox) > 0.
                && grid.overlap_x(&e.bbox) == 0.
                && grid.grow(8. * body).overlap_x(&e.bbox) > 0.
        })
    {
        return false;
    }
    let axis_labels: Vec<_> = attached
        .filter(|e| {
            (0.0..=2. * body).contains(&(grid.y - e.bbox.bottom())) && grid.overlap_x(&e.bbox) > 0.
        })
        .collect();
    let fills: Vec<_> = page
        .fills
        .iter()
        .filter(|f| f.area() > 0. && grid.intersection_area(f) >= 0.99 * f.area())
        .collect();
    let mut selective = false;
    for row in table.cells.chunk_by(|a, b| a.row == b.row) {
        if row.iter().all(|c| c.header)
            || axis_labels.iter().any(|e| {
                e.text
                    .split_whitespace()
                    .eq(row.iter().flat_map(|c| c.text.split_whitespace()))
            })
        {
            continue;
        }
        let mut filled = false;
        let mut empty = false;
        for cell in row.iter().filter(|c| c.col > 0) {
            if !cell.text.trim().is_empty() {
                return false;
            }
            // A long separator can leave a blank strip outside the printed
            // grid. Only peers bounded by actual vertical rules count.
            if ![cell.bbox.x, cell.bbox.right()].iter().all(|x| {
                page.rules.iter().any(|r| {
                    r.w <= 1.5
                        && (r.cx() - x).abs() <= 1.
                        && r.overlap_y(&cell.bbox) >= 0.5 * cell.bbox.h
                })
            }) {
                continue;
            }
            if fills
                .iter()
                .any(|f| f.intersection_area(&cell.bbox) >= 0.9 * cell.bbox.area())
            {
                filled = true;
            } else {
                empty = true;
            }
        }
        selective |= filled && empty;
    }
    selective
}

fn screenshot_table(e: &Element, page: &PageInput, images: &[Rect]) -> bool {
    if e.origin != Origin::Ocr {
        return false;
    }
    let ocr: Vec<_> = e
        .words
        .iter()
        .map(|id| &page.words[*id as usize])
        .filter(|w| w.origin == Origin::Ocr)
        .collect();
    if ocr.is_empty()
        || !ocr
            .iter()
            .all(|w| images.iter().any(|r| r.grow(1.).contains_center(&w.bbox)))
    {
        return false;
    }
    // A measured value in successive rows is a data series even if the
    // author captions it as a figure. Preserve those cells in the edition.
    let value = |s: &str| {
        let s = s.trim_start_matches([' ', '$', '€', '£', '+', '-', '−']);
        s.starts_with(char::is_numeric) && s.chars().filter(|c| c.is_alphabetic()).count() <= 3
    };
    let mut rows = e.cells.iter().filter(|c| value(&c.text)).map(|c| c.row);
    !rows.next().is_some_and(|first| rows.any(|r| r != first))
}
