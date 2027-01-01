//! Long descriptions alongside a short key and a repeated filing mark.
//! The model boundary may cut a paragraph in half. The two key lines,
//! marker alignment and a unique leading change must all agree.
use super::{Alignment, Break, Ctx, Line, TableCell, Word, lines_from, link, word_baseline};
use crate::layout::Origin;

fn readable(w: &Word) -> bool {
    matches!(w.origin, Origin::Native | Origin::Ocr)
        && !w.hidden
        && !w.rotated
        && !w.leftward
        && w.quarter_turns == 0
        && w.excluded.is_none()
        && w.bbox.finite()
        && w.size > 0.
}

struct Margins<'a> {
    key: &'a Word,
    mark: &'a Word,
    column: usize,
}

fn margins<'a>(ctx: &'a Ctx, row: &[TableCell]) -> Option<Margins<'a>> {
    let [id] = *row[0].words.as_slice() else {
        return None;
    };
    let key = ctx.word(id);
    if row[1].words.len() < 2
        || key.text.len() > 32
        || !key.text.contains(char::is_numeric)
        || !readable(key)
        || key.confidence < 0.85
    {
        return None;
    }
    let mut other = row
        .iter()
        .enumerate()
        .skip(2)
        .filter(|(_, c)| !c.words.is_empty());
    let (column, cell) = other.next()?;
    let [id] = *cell.words.as_slice() else {
        return None;
    };
    let mark = ctx.word(id);
    if other.next().is_some()
        || mark.text.chars().count() != 1
        || mark.text.contains(char::is_numeric)
        || mark.text.trim().is_empty()
        || mark.confidence < 0.85
        || !readable(mark)
        || row.iter().enumerate().any(|(j, c)| {
            c.header
                || c.colspan != 1
                || c.rowspan != 1
                || c.col as usize != j
                || (j != 1 && c.rect.w >= row[1].rect.w)
        })
    {
        return None;
    }
    Some(Margins { key, mark, column })
}

// Some forms align both marks with the top, others center them over the
// full height of the entry. A blank row or wrapped key cannot be a witness.
fn alignment(ctx: &Ctx, lines: &[Line], m: &Margins<'_>, em: f32) -> Option<bool> {
    let first = lines.first()?;
    let last = lines.last()?;
    let y = m.mark.bbox.cy();
    // A descender shifts the ink center even if the mark and the text
    // share a physical baseline. Prefer an explicit baseline for that
    // comparison. Centered marks still describe the whole paragraph.
    let explicit = m.mark.origin == Origin::Native
        && m.mark.baseline > 0.
        && m.key.baseline > 0.
        && first.words.iter().all(|&i| ctx.word(i).baseline > 0.);
    let top = if explicit {
        (m.mark.baseline - first.baseline).abs() <= 0.25 * em
            && (m.mark.baseline - m.key.baseline).abs() <= 0.25 * em
            && m.mark.bbox.overlap_y(&first.bbox) > 0.
    } else {
        (y - first.bbox.cy()).abs() <= 0.24 * em
    };
    let centered = (y - (first.bbox.cy() + last.bbox.cy()) / 2.).abs() <= 0.24 * em;
    (lines.len() >= 2
        && top != centered
        && (word_baseline(m.key) - first.baseline).abs() <= 0.25 * em
        && first.words.len() >= 2
        && first.bbox.w >= 0.55 * lines.iter().map(|l| l.bbox.w).fold(0., f32::max))
    .then_some(top)
}

pub(super) fn boundary(ctx: &Ctx, a: &[TableCell], b: &[TableCell]) -> Option<Break> {
    if a[0].row + 1 != b[0].row || a.len() != b.len() {
        return None;
    }
    let left = margins(ctx, a)?;
    let right = margins(ctx, b)?;
    let lane = &a[1];
    let em = left.key.size;
    if left.column != right.column
        || left.key.text == right.key.text
        || left.mark.text != right.mark.text
        || (left.key.bbox.cx() - right.key.bbox.cx()).abs() > 0.35 * em
        || (left.mark.bbox.cx() - right.mark.bbox.cx()).abs() > 0.35 * em
        || (left.key.size - right.key.size).abs() > 0.15 * em
        || a.iter().zip(b).any(|(up, down)| {
            (up.rect.x - down.rect.x).abs() > 1. || (up.rect.right() - down.rect.right()).abs() > 1.
        })
        || [left.mark, right.key, right.mark]
            .iter()
            .any(|w| w.origin != left.key.origin)
    {
        return None;
    }
    let ids: Vec<_> = lane.words.iter().chain(&b[1].words).copied().collect();
    if ids.iter().any(|&i| {
        let w = ctx.word(i);
        !readable(w) || w.origin != left.key.origin
    }) || link(ctx, &ids) != Some(None)
    {
        return None;
    }
    let lines = lines_from(ctx, &ids);
    let first = lines.first()?;
    if lines.iter().any(|l| {
        l.bold != first.bold
            || l.italic != first.italic
            || (first.bbox.x - l.bbox.x).abs() > 0.35 * em
            || (l.size - first.size).abs() > 0.2 * em
            || l.bbox.x < lane.rect.x - 0.2 * em
            || l.bbox.right() > lane.rect.right() + 0.2 * em
            || !l
                .words
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    }) {
        return None;
    }
    let mid = lines
        .iter()
        .position(|l| (l.baseline - word_baseline(right.key)).abs() <= 0.25 * em)?;
    let (upper, lower) = lines.split_at(mid);
    if alignment(ctx, upper, &left, em)? != alignment(ctx, lower, &right, em)? {
        return None;
    }
    let above = &upper[upper.len() - 1];
    let below = &lower[0];
    let gap = below.baseline - above.baseline;
    let pitch = (above.baseline - first.baseline) / (upper.len() - 1) as f32;
    if !(0.7 * em..=1.55 * em).contains(&pitch)
        || !(1.28 * pitch..=2.25 * pitch).contains(&gap)
        || above.bbox.bottom() >= below.bbox.y
        || upper
            .windows(2)
            .chain(lower.windows(2))
            .any(|w| (w[1].baseline - w[0].baseline - pitch).abs() > 0.18 * pitch)
    {
        return None;
    }
    Some(Break {
        column: 1,
        alignment: Alignment::Top,
        start: first.bbox.x,
        indent: first.bbox.x,
        em,
        y: (above.bbox.bottom() + below.bbox.y) / 2.,
    })
}
