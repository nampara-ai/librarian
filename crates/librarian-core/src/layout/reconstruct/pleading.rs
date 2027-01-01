//! Some case captions set an isolated closing mark on every printed
//! line, including the blank ones. A model can turn the resulting gutter
//! and the short identifier beside it into a mostly empty grid.
use super::{Ctx, Element, HashSet, Origin, Role, TableNode, Tally, element, union_all};
use crate::layout::{
    OverlayKind, RegionKind,
    geom::median,
    text::{self, Join},
};

/// Keep the candidate's word ownership through column segmentation. Only
/// change its interpretation once the complete region is available.
pub(super) fn read(
    ctx: &Ctx,
    page: u32,
    table: &TableNode,
    tally: &mut Tally,
) -> Option<[Element; 2]> {
    // A geometric reader can give the gutter its own column, folding
    // blank lines into the neighboring cells. Require that entire lane
    // to consist solely of isolated marks before considering this path.
    let gutter = table.cols == 3;
    let marker = |id: u32| {
        matches!(
            ctx.word(id).text.as_str(),
            ")" | "）" | "]" | "}" | "〕" | "】"
        )
    };
    if !(gutter || table.modelled && table.cols == 2)
        || table.ruled
        || table.rows < 4
        || table.cells.len() != (table.cols as usize).checked_mul(table.rows as usize)?
        || ctx.page.regions.iter().flatten().any(|region| {
            let area = region.bbox.intersection_area(&table.bbox);
            (region.tabular() && region.spelled() && area > 0.5 * table.bbox.area())
                || (area > 0.0
                    && matches!(
                        region.kind,
                        RegionKind::Form
                            | RegionKind::KeyValueRegion
                            | RegionKind::CheckboxSelected
                            | RegionKind::CheckboxUnselected
                    ))
        })
        || ctx.page.overlays.as_ref().is_some_and(|overlay| {
            !overlay.complete
                || overlay.items.iter().any(|a| {
                    (a.kind.is_field() || a.kind == OverlayKind::Redaction)
                        && a.bbox
                            .is_none_or(|rect| rect.intersection_area(&table.bbox) > 0.0)
                })
        })
        || ctx.page.rules.iter().any(|r| {
            table.bbox.contains_center(r) && (r.w > 0.3 * table.bbox.w || r.h > 0.3 * table.bbox.h)
        })
    {
        return None;
    }
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut occupied = Vec::new();
    let mut seen = HashSet::new();
    let mut addresses = HashSet::new();
    for cell in &table.cells {
        if cell.rowspan != 1
            || cell.colspan != 1
            || cell.row >= table.rows
            || cell.col >= table.cols
            || (gutter && cell.col == 1 && cell.words.is_empty())
            || !addresses.insert((cell.row, cell.col))
        {
            return None;
        }
        for &id in &cell.words {
            let word = ctx.word(id);
            if word.rotated
                || word.leftward
                || word.excluded.is_some()
                || !seen.insert(id)
                || (gutter && ((cell.col == 1) != marker(id)))
            {
                return None;
            }
        }
        if cell.col < table.cols - 1 {
            left.extend_from_slice(&cell.words);
        } else if !cell.words.is_empty() {
            occupied.push(cell.row);
            right.extend_from_slice(&cell.words);
        }
    }
    // Require a small cluster high in the right lane, with prose
    // continuing on the left. Repeated pairs are possible records.
    occupied.sort_unstable();
    if occupied.is_empty()
        || occupied.len() * 2 >= table.rows as usize
        || (!gutter && occupied[0] != 0)
        || occupied.windows(2).any(|pair| pair[0] + 1 != pair[1])
        || !seen.iter().any(|&id| {
            let word = ctx.word(id);
            matches!(word.origin, Origin::Ocr | Origin::OcrLayer) || (gutter && word.hidden)
        })
    {
        return None;
    }
    let (mut markers, prose): (Vec<_>, Vec<_>) = left.iter().copied().partition(|&id| marker(id));
    if markers.len() < 5
        || prose.len() < 4
        || prose.iter().any(|&id| {
            ctx.word(id)
                .text
                .contains(['(', '（', '[', '{', '〔', '【'])
        })
        || prose
            .iter()
            .filter(|&&id| ctx.word(id).text.chars().any(char::is_alphabetic))
            .count()
            * 2
            <= prose.len()
    {
        return None;
    }
    markers.sort_by(|&a, &b| ctx.word(a).bbox.cy().total_cmp(&ctx.word(b).bbox.cy()));
    let first = ctx.word(markers[0]);
    let marks: Vec<_> = markers.iter().map(|&id| ctx.word(id).bbox).collect();
    let em = median(&mut marks.iter().map(|r| r.h).collect::<Vec<_>>());
    let mid = first.bbox.cx();
    if em < 1.0
        || markers.iter().any(|&id| ctx.word(id).text != first.text)
        || marks
            .iter()
            .any(|r| (r.cx() - mid).abs() > 0.4 * em || r.w > 0.9 * em)
        || marks
            .windows(2)
            .any(|p| !(0.65..=2.3).contains(&((p[1].cy() - p[0].cy()) / em)))
        || marks.last()?.cy() - marks[0].cy() < 0.7 * table.bbox.h
        || prose
            .iter()
            .any(|&id| ctx.word(id).bbox.right() > mid - 0.5 * em)
        || right.iter().any(|&id| ctx.word(id).bbox.x < mid + em)
    {
        return None;
    }
    let body = text::lines_from(ctx, &prose);
    let side = text::lines_from(ctx, &right);
    let (side_top, side_bottom) = (side.first()?.bbox, side.last()?.bbox);
    if body.len() < 3
        || body.len() >= marks.len()
        || (gutter
            && occupied[0] > 0
            && (body
                .iter()
                .take_while(|l| l.bbox.bottom() < side_top.y)
                .count()
                < 2
                || body
                    .iter()
                    .rev()
                    .take_while(|l| l.bbox.y > side_bottom.bottom())
                    .count()
                    < 2))
        || !body.iter().any(|l| l.bbox.w >= 0.5 * (mid - table.bbox.x))
        || !body
            .iter()
            .any(|l| l.bbox.x > table.bbox.x + 2.0 * em && l.bbox.right() < mid - 2.0 * em)
        || !(1..=3).contains(&side.len())
        || (gutter && side_top.cy() > table.bbox.cy())
        || side_bottom.bottom() + 2.0 * em >= body.last()?.bbox.bottom()
        || !right.iter().any(|&id| {
            ctx.word(id)
                .text
                .chars()
                .filter(|c| c.is_ascii_digit())
                .count()
                >= 2
        })
        || !right
            .iter()
            .any(|&id| ctx.word(id).text.chars().any(char::is_alphabetic))
    {
        return None;
    }
    // Assign prose to the same physical rows we checked. A second
    // baseline clustering could detach a mark or combine two blank rows.
    let mut rows = vec![Vec::new(); markers.len()];
    let mut next = 0;
    for line in body {
        let y = line.bbox.cy();
        let i = marks.partition_point(|r| r.cy() < y - 0.56 * em);
        if i < next
            || marks.get(i)?.cy() > y + 0.56 * em
            || marks.get(i + 1).is_some_and(|r| r.cy() <= y + 0.56 * em)
        {
            return None;
        }
        rows[i] = line.words;
        next = i + 1;
    }
    let left: Vec<_> = rows
        .into_iter()
        .zip(markers)
        .map(|(mut ids, mark)| {
            ids.push(mark);
            text::Line::build(ctx, ids)
        })
        .collect();
    if !left
        .iter()
        .chain(&side)
        .flat_map(|l| &l.words)
        .all(|id| seen.remove(id))
        || !seen.is_empty()
    {
        return None;
    }
    Some([left, side].map(|lines| {
        let mut out = element(
            page,
            Role::Paragraph,
            union_all(lines.iter().map(|l| l.bbox)),
        );
        let reading = text::compose(ctx, &lines.iter().collect::<Vec<_>>(), Join::Caption);
        out.text = reading.text;
        out.spans = reading.spans;
        out.words = lines.into_iter().flat_map(|l| l.words).collect();
        out.font_size = ctx.stats.body;
        out.confidence = table.confidence;
        tally.hyphens_removed += reading.hyphens_removed;
        tally.hyphens_kept += reading.hyphens_kept;
        out
    }))
}
