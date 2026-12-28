//! A short grid of labels may govern unruled records immediately below it.
//! Accept only a complete match between physical leaf columns and body cells.
use super::{Ctx, TableCell, TableNode};
use crate::layout::lattice;

// A second header can look numeric. Do not demote a row of calendar
// years or a sequence of column numbers to the first record. A later
// unruled panel can start with a run of years on the same tracks.
fn labels(ctx: &Ctx, row: &[TableCell], first_record: bool) -> bool {
    let mut fields = row.iter().skip(1).map(|cell| {
        let joined: String;
        let text = if let [id] = cell.words.as_slice() {
            ctx.word(*id).text.trim()
        } else {
            joined = cell
                .words
                .iter()
                .map(|&id| ctx.word(id).text.trim())
                .collect();
            joined.as_str()
        };
        let field = text
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(text);
        field.parse::<u32>().ok()
    });
    let Some(Some(first)) = fields.next() else {
        return false;
    };
    let (mut years, mut ascending, mut descending) = ((1000..=2999).contains(&first), true, true);
    let mut prior = first;
    for value in fields {
        let Some(n) = value else { return false };
        years &= (1000..=2999).contains(&n);
        ascending &= prior.checked_add(1) == Some(n);
        descending &= n.checked_add(1) == Some(prior);
        prior = n;
    }
    // Small consecutive counts inside the body are legitimate records.
    if first_record {
        years || ascending || descending
    } else {
        years && (ascending || descending)
    }
}

pub(super) fn tracks(head: &TableNode) -> Option<(Vec<f32>, Vec<f32>)> {
    if !head.ruled
        || !(3..=60).contains(&head.cols)
        || !(1..=6).contains(&head.rows)
        || head.confidence < 0.6
    {
        return None;
    }
    let mut xs = vec![f32::INFINITY; head.cols as usize];
    let mut ys = vec![f32::INFINITY; head.rows as usize];
    for cell in &head.cells {
        *xs.get_mut(cell.col as usize)? = cell.rect.x;
        *ys.get_mut(cell.row as usize)? = cell.rect.y;
    }
    xs.push(head.bbox.right());
    ys.push(head.bbox.bottom());
    if xs
        .windows(2)
        .chain(ys.windows(2))
        .any(|w| !w[0].is_finite() || !w[1].is_finite() || w[1] <= w[0])
    {
        return None;
    }

    Some((xs, ys))
}

// Each column needs a value in every record. Keep dashes as printed.
fn records(ctx: &Ctx, body: &TableNode, xs: &[f32], painted: bool) -> Option<()> {
    let slack = if painted { 1.0 } else { 0.5 };
    let mut dense = 0;
    for (r, row) in body.cells.chunks_exact(body.cols as usize).enumerate() {
        let mut numbers = 0;
        for (j, cell) in row.iter().enumerate() {
            if cell.row as usize != r
                || cell.col as usize != j
                || cell.rowspan != 1
                || cell.colspan != 1
            {
                return None;
            }
            if cell.words.is_empty()
                || cell.rect.x < xs[j] - slack
                || cell.rect.right() > xs[j + 1] + slack
            {
                return None;
            }
            if j == 0 {
                continue;
            }
            // Do not coalesce multiple amounts into one record.
            if cell.words.len() > 1 {
                let lines = super::lines_from(ctx, &cell.words);
                if lines.len() != 1 || super::split_line(ctx, &lines[0], 1.0).len() != 1 {
                    return None;
                }
            }
            // A sign may precede an amount. A dash after a digit can
            // instead be a year range from another table's header.
            let mut digit = false;
            for ch in cell.words.iter().flat_map(|&id| ctx.word(id).text.chars()) {
                if ch.is_numeric() {
                    digit = true;
                } else if (digit && matches!(ch, '-' | '−' | '–' | '—'))
                    || !matches!(
                        ch,
                        ',' | '.' | '(' | ')' | '$' | '%' | '+' | '-' | '−' | '–' | '—' | ' '
                    )
                {
                    return None;
                }
            }
            if !digit
                && !matches!(cell.words.as_slice(), [id] if matches!(ctx.word(*id).text.trim(), "-" | "−" | "–" | "—"))
            {
                return None;
            }
            numbers += usize::from(digit);
        }
        // A painted grid can distinguish a sparse record with one
        // value and printed dashes from a section label or a missing row.
        dense += usize::from(numbers >= 2);
        if numbers == 0 || (!painted && numbers < 2) || labels(ctx, row, r == 0) {
            return None;
        }
    }
    (dense >= 2).then_some(())
}

fn header(ctx: &Ctx, head: &TableNode, body: &TableNode, painted: bool) -> Option<Vec<TableCell>> {
    let gap = body.bbox.y - head.bbox.bottom();
    if body.ruled
        || head.cols != body.cols
        || body.rows < 2
        || body.confidence < 0.6
        || !((if painted { -0.5 } else { 0.0 })..=2.0 * ctx.stats.body).contains(&gap)
        || body.cells.len() != body.rows as usize * body.cols as usize
    {
        return None;
    }
    let (xs, mut ys) = tracks(head)?;
    records(ctx, body, &xs, painted)?;
    let fills: Vec<_> = if painted {
        ctx.page
            .fills
            .iter()
            .filter(|r| r.y >= head.bbox.y - 1.0 && r.bottom() <= head.bbox.bottom() + 1.0)
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    // Spreadsheet generators may split a single vertical border into
    // segments at the height of a neighbouring table's headings.
    let flat = painted
        && xs
            .windows(2)
            .all(|x| lattice::painted(&fills, x[0], x[1], head.bbox.y, head.bbox.bottom()));
    if flat {
        ys = vec![head.bbox.y, head.bbox.bottom()];
    }
    // A spreadsheet can emit the same border in several pieces. Piece
    // endpoints do not split a title spanning several columns of values.
    let spans = lattice::drawn_headers(&ctx.page.rules, &xs, &ys, &fills)?;
    if !flat && !spans.iter().any(|s| s.colspan > 1) {
        return None;
    }
    let mut cells = Vec::with_capacity(spans.len() + body.cells.len());
    for span in spans {
        let mut words = Vec::new();
        for cell in &head.cells {
            if (flat || (cell.row >= span.row && cell.row < span.row + span.rowspan))
                && cell.col >= span.col
                && cell.col < span.col + span.colspan
            {
                // Never split a source cell or move it past a drawn divider.
                if (!flat && cell.row + cell.rowspan > span.row + span.rowspan)
                    || cell.col + cell.colspan > span.col + span.colspan
                {
                    return None;
                }
                words.extend_from_slice(&cell.words);
            }
        }
        let year = painted
            && matches!(words.as_slice(),[id] if ctx.word(*id).text.trim().parse::<u32>().is_ok_and(|n|(1000..=2999).contains(&n)));
        let blank = words.is_empty()
            && span.colspan == 1
            && span.row + span.rowspan < (ys.len() - 1) as u32
            && lattice::painted(
                &fills,
                span.rect.x,
                span.rect.right(),
                span.rect.y,
                span.rect.bottom(),
            );
        if !blank
            && !year
            && !words
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
        {
            return None;
        }
        // A missing divider alone is not evidence of a single title. Each
        // line must be centered in the group and read as one phrase.
        if span.colspan > 1 {
            let lines = super::lines_from(ctx, &words);
            if lines.iter().any(|line| {
                (line.bbox.cx() - span.rect.cx()).abs() > 0.2 * span.rect.w
                    || super::split_line(ctx, line, 1.0).len() != 1
            }) {
                return None;
            }
            words = lines.into_iter().flat_map(|line| line.words).collect();
        }
        cells.push(TableCell {
            row: span.row,
            col: span.col,
            rowspan: span.rowspan,
            colspan: span.colspan,
            header: true,
            rect: span.rect,
            words,
        });
    }
    if !cells.iter().any(|c| {
        c.col == 0
            && c.words
                .iter()
                .any(|&id| ctx.word(id).text.contains(char::is_alphabetic))
    }) {
        return None;
    }
    Some(cells)
}

pub(crate) fn join(ctx: &Ctx, head: &mut TableNode, body: &mut TableNode, painted: bool) -> bool {
    let Some(mut cells) = header(ctx, head, body, painted) else {
        return false;
    };
    let rows = cells.iter().map(|c| c.row + c.rowspan).max().unwrap_or(0);
    for mut cell in body.cells.drain(..) {
        cell.row += rows;
        cell.header = false;
        cells.push(cell);
    }
    head.cells = cells;
    head.rows = rows + body.rows;
    head.bbox = head.bbox.union(&body.bbox);
    head.confidence = head.confidence.min(body.confidence);
    head.ruled = false;
    true
}

// Some spreadsheets draw only the tiers of the header. Require the
// unruled body to stand on its own, with every value within the physically
// drawn leaf columns. Never extend a partial grid through an intervening line.
pub(super) fn attach_aligned(ctx: &Ctx, head: &mut TableNode, available: &[bool]) -> bool {
    use crate::layout::regions::{Node, segment};
    let Some((xs, ys)) = tracks(head) else {
        return false;
    };
    if !lattice::drawn_headers(&ctx.page.rules, &xs, &ys, &[])
        .is_some_and(|cells| cells.iter().any(|c| c.colspan > 1))
    {
        return false;
    }
    let bounds = head.bbox;
    let rules: Vec<_> = ctx
        .page
        .rules
        .iter()
        .copied()
        .filter(|r| {
            r.cy() > bounds.bottom() + 2.5 && r.h <= 1.5 && r.w >= 6.0 && r.overlap_x(&bounds) > 0.
        })
        .collect();
    // Do not read through a separator into another table on the same page.
    let stop = rules
        .iter()
        .filter(|r| r.overlap_x(&bounds) >= 0.8 * bounds.w)
        .map(|r| r.cy())
        .fold(f32::INFINITY, f32::min);
    let below: Vec<u32> = ctx
        .page
        .words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let x = w.bbox.cx();
            (available[i]
                && w.bbox.y >= bounds.bottom()
                && w.bbox.cy() < stop
                && x >= bounds.x
                && x <= bounds.right())
            .then_some(i as u32)
        })
        .collect();
    if below.len() < head.cols as usize * 2 {
        return false;
    }
    let Some(Node::Table(mut body)) = segment(ctx, &below, Vec::new(), &rules, None)
        .into_iter()
        .next()
    else {
        return false;
    };
    join(ctx, head, &mut body, false)
}

/// The header at the left can be painted as a single box even when
/// segmented vertical rules suggest a split. Require the same painted
/// bottom as a sibling leaf under a real multi-column header.
pub(in crate::layout) fn painted_stubs(ctx: &Ctx, table: &mut super::Element) {
    let fills = &ctx.page.fills;
    if table.evidence != crate::layout::Evidence::Ruling
        || table.rows < 3
        || fills.is_empty()
        || fills.len() > 4000
    {
        return;
    }
    let Some(group) = table
        .cells
        .iter()
        .find(|c| c.row == 0 && c.header && c.colspan > 1 && c.rowspan == 1 && !c.words.is_empty())
    else {
        return;
    };
    let head = group.col;
    let mut labels = table.cells.iter().filter(|c| {
        c.row == 1
            && c.header
            && c.col >= head
            && c.col < head + group.colspan
            && c.colspan == 1
            && c.rowspan == 1
            && c.text.contains(char::is_alphabetic)
    });
    let (Some(leaf), Some(_)) = (labels.next(), labels.next()) else {
        return;
    };
    let r = leaf.bbox;
    let Some(paint) = fills.iter().find(|f| {
        (f.x - r.x).abs() <= 1.0
            && (f.right() - r.right()).abs() <= 1.0
            && (f.y - r.y).abs() <= 1.0
            && f.bottom() > r.cy()
            && f.bottom() <= r.bottom() + 1.0
    }) else {
        return;
    };
    let mut joined = Vec::new();
    for (i, lower) in table.cells.iter().enumerate().filter(|(_, c)| {
        c.row == 1
            && c.col < head
            && c.header
            && c.words.is_empty()
            && c.rowspan == 1
            && c.colspan == 1
    }) {
        let Some((j, upper)) = table.cells.iter().enumerate().find(|(_, c)| {
            c.row == 0
                && c.col == lower.col
                && c.header
                && !c.words.is_empty()
                && c.rowspan == 1
                && c.colspan == 1
        }) else {
            continue;
        };
        let (a, b) = (upper.bbox, lower.bbox);
        if (b.y - r.y).abs() <= 1.0
            && (b.bottom() - r.bottom()).abs() <= 1.0
            && (a.x - b.x).abs() <= 1.0
            && (a.right() - b.right()).abs() <= 1.0
            && lattice::painted(fills, a.x, a.right(), a.y, paint.bottom())
            && !ctx.page.rules.iter().any(|line| {
                line.h <= 1.5
                    && line.cy() >= a.bottom() - 1.5
                    && line.cy() <= b.y + 1.5
                    && a.overlap_x(line) > 1.5
            })
        {
            joined.push((i, j));
        }
    }
    for &(i, j) in &joined {
        table.cells[j].bbox = table.cells[j].bbox.union(&table.cells[i].bbox);
        table.cells[j].rowspan = 2;
    }
    for (i, _) in joined.into_iter().rev() {
        table.cells.remove(i);
    }
}
