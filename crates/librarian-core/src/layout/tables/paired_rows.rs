//! A horizontal rule may enclose two or more complete records. In a
//! printed statement, the short row below a total often has its own
//! label and amounts even though the next rule comes after both.
use super::{Ctx, Element, Line, Rect, lines_from};
use crate::layout::{Cell, Origin, blocks::compose_cell, text::ends_with_break_hyphen};

// A printed placeholder can support the spacing of a lane but cannot
// establish a numeric column by itself.
pub(super) fn entry(ctx: &Ctx, line: &Line) -> Option<bool> {
    let mut digit = false;
    let mut decimal = false;
    let mut dash = false;
    for &id in &line.words {
        let s = ctx.word(id).text.trim();
        let before = digit;
        for ch in s.chars() {
            match ch {
                '0'..='9' if !before => digit = true,
                '-' | '−' | '–' | '—' if !digit && !dash => dash = true,
                '.' if !decimal => decimal = true,
                ',' if digit && !decimal => (),
                '(' | '+' | '$' | '€' | '£' | '¥' if !digit => (),
                ')' | '%' if digit => (),
                ' ' => (),
                _ => return None,
            }
        }
    }
    let placeholder = match line.words.as_slice() {
        [one] => matches!(ctx.word(*one).text.trim(), "-" | "−" | "—" | "–"),
        [dash, percent] if matches!(ctx.word(*percent).text.trim(), "%") => {
            matches!(ctx.word(*dash).text.trim(), "-" | "−" | "—" | "–")
        }
        [currency, one] => {
            matches!(ctx.word(*currency).text.trim(), "$" | "€" | "£" | "¥")
                && ctx.word(*one).text.trim() == "—"
        }
        _ => false,
    };
    (digit || placeholder).then_some(digit)
}

fn year(line: &Line, ctx: &Ctx) -> bool {
    matches!(line.words.as_slice(),[id] if line.bold && matches!(ctx.word(*id).text.parse::<u16>(),Ok(1800..=2199)))
}

fn caption(ctx: &Ctx, line: &Line) -> bool {
    line.words
        .last()
        .is_some_and(|&i| ctx.word(i).text.ends_with(':'))
}

fn stacked(ctx: &Ctx, cells: &[Cell], cols: u32, ruled: bool, annual: u32) -> Option<Vec<Cell>> {
    if cells.len() != cols as usize
        || cells[0].row == 0
        || cells[0].words.len() < 2
        || cells.iter().enumerate().any(|(i, c)| {
            c.header || c.col != i as u32 || c.colspan != 1 || c.rowspan != 1 || c.words.len() > 256
        })
        || cells[1..].iter().filter(|c| !c.words.is_empty()).count() < 2
    {
        return None;
    }
    if cells.iter().flat_map(|c| &c.words).any(|&i| {
        let w = ctx.word(i);
        w.origin != Origin::Native
            || w.rotated
            || w.hidden
            || w.leftward
            || w.baseline <= 0.
            || w.reread
    }) {
        return None;
    }
    let lanes: Vec<_> = cells.iter().map(|c| lines_from(ctx, &c.words)).collect();
    let (labels, fields) = lanes.split_first()?;
    let n = labels.len();
    if !(2..=10).contains(&n) {
        return None;
    }
    // Wrapped labels can cross a hyphen. Leave their text and the
    // document's hyphen counts alone.
    if labels[..n - 1].iter().any(|l| {
        l.words
            .last()
            .is_some_and(|&id| ends_with_break_hyphen(&ctx.word(id).text))
    }) {
        return None;
    }
    let m = fields.iter().find(|col| !col.is_empty())?.len();
    // In two ruled measure columns, one supplementary line can be
    // blank on the left and another blank on the right. Position both
    // by their actual baselines. Require a complete anchor at the top.
    let sparse = ruled
        && n >= 3
        && fields.len() == 2
        && !caption(ctx, &labels[0])
        && !year(&labels[0], ctx)
        && fields.iter().all(|col| col.len() >= 2 && col.len() < n);
    let m = if sparse { n } else { m };
    if !(1..=n).contains(&m) {
        return None;
    }
    match &labels[..n - m] {
        [] if m >= 2 => {}
        [l] if m >= 2 && (year(l, ctx) || caption(ctx, l)) => {}
        [a, b] if ruled && year(a, ctx) && caption(ctx, b) => {}
        _ => return None,
    }
    if labels[n - m..].iter().any(|l| {
        l.chars > 112
            || !l
                .words
                .iter()
                .any(|&i| ctx.word(i).text.chars().any(char::is_alphabetic))
    }) {
        return None;
    }
    let mut tops: Vec<_> = labels.iter().map(|l| l.bbox.y).collect();
    let mut bottoms: Vec<_> = labels.iter().map(|l| l.bbox.bottom()).collect();
    // The same adjacent physical columns must print amounts on at least two
    // different records. Unrelated values separated by blanks do not vote.
    let mut support = vec![0u32; m];
    let mut slots = vec![vec![None; n]; fields.len()];
    let mut overlap = tops
        .iter()
        .copied()
        .zip(bottoms.iter().copied())
        .collect::<Vec<_>>();
    let mut numeric = 0u32;
    for (c, col) in fields.iter().enumerate().filter(|(_, v)| !v.is_empty()) {
        if !sparse && col.len() != m {
            return None;
        }
        // A repeated classification such as “Class 2” must line up
        // but cannot vote for a numeric division.
        let category = ruled
            && col.iter().all(|l| {
                matches!(l.words.as_slice(),[name,id]
      if ctx.word(*name).text.chars().all(char::is_alphabetic) &&
         ctx.word(*name).text==ctx.word(col[0].words[0]).text &&
         ctx.word(*id).text.parse::<u16>().is_ok())
            });
        if !category {
            numeric |= 1 << c;
        }
        for (j, l) in col.iter().enumerate() {
            let i = if sparse {
                let mut candidates = labels.iter().enumerate().filter(|(_, v)| {
                    (l.baseline - v.baseline).abs() <= 0.36 * l.size.min(v.size).max(1.)
                });
                let (i, _) = candidates.next()?;
                if candidates.next().is_some() || category {
                    return None;
                }
                i
            } else {
                j + n - m
            };
            if slots[c][i].replace(j).is_some() {
                return None;
            }
            let label = &labels[i];
            if (l.baseline - label.baseline).abs() > 0.36 * l.size.min(label.size).max(1.) {
                return None;
            }
            overlap[i].0 = overlap[i].0.max(l.bbox.y);
            overlap[i].1 = overlap[i].1.min(l.bbox.bottom());
            if overlap[i].1 <= overlap[i].0 {
                return None;
            }
            if !category && entry(ctx, l)? {
                support[i - (n - m)] |= 1 << c;
            }
            tops[i] = tops[i].min(l.bbox.y);
            bottoms[i] = bottoms[i].max(l.bbox.bottom());
        }
    }
    if sparse && (support[0] != 3 || (1..n).any(|i| slots.iter().all(|s| s[i].is_none()))) {
        return None;
    }
    let mut seen = 0;
    let mut shared = 0;
    for bits in &support {
        let pairs = bits & (bits >> 1);
        shared |= seen & pairs;
        seen |= pairs;
    }
    // Two comparably placed annual values can be separated by a
    // deliberately blank rate column. Never compress the support mask.
    let paired = ruled
        && numeric.count_ones() == 2
        && (numeric & (numeric >> 1) != 0 || numeric & !annual == 0);
    let clear = paired
        && support.contains(&numeric)
        && (m == 1 || support.iter().filter(|&&bits| bits != 0).count() >= 2);
    if !clear && support.iter().any(|bits| bits & (bits >> 1) & shared == 0) {
        return None;
    }
    // A shared cut must fall in printed whitespace in *every* lane.
    let mut cuts = Vec::with_capacity(n - 1);
    for (&above, &below) in bottoms.iter().zip(&tops[1..]) {
        if above > below {
            return None;
        }
        cuts.push(above + 0.5 * (below - above));
    }
    let mut result = Vec::with_capacity(n * cells.len());
    for i in 0..n {
        for (j, (cell, col)) in cells.iter().zip(&lanes).enumerate() {
            let rect = cell.bbox;
            let top = if i == 0 {
                rect.y
            } else {
                rect.y.max(cuts[i - 1])
            };
            let bottom = if i + 1 == n {
                rect.bottom()
            } else {
                rect.bottom().min(cuts[i])
            };
            let source = if j == 0 {
                Some(&labels[i])
            } else {
                slots[j - 1][i].and_then(|r| col.get(r))
            };
            let bbox = if bottom > top && rect.w > 0. {
                Rect::from_edges(rect.x, top, rect.right(), bottom)
            } else if source.is_none() {
                Rect::default()
            } else {
                return None;
            };
            let words = source.map_or_else(Vec::new, |l| l.words.clone());
            result.push(Cell {
                legend_col: None,
                row: cell.row + i as u32,
                col: cell.col,
                rowspan: 1,
                colspan: 1,
                header: false,
                bbox,
                words,
                text: String::new(),
                spans: Vec::new(),
            });
        }
    }
    Some(result)
}

pub(in crate::layout) fn separate(ctx: &Ctx, t: &mut Element) {
    if !(3..=32).contains(&t.cols)
        || t.rows > 10_000
        || t.cells.len() > 50_000
        || !t.cells.windows(2).all(|p| p[0].row <= p[1].row)
    {
        return;
    }
    let mut annual = 0u32;
    let mut years = Vec::new();
    for c in t
        .cells
        .iter()
        .filter(|c| c.header && c.colspan == 1 && c.col > 0 && c.col < t.cols)
    {
        if let Ok(y @ 1800..=2199) = c.text.trim().parse::<u16>() {
            if years.contains(&y) {
                annual = 0;
                break;
            }
            years.push(y);
            annual |= 1 << (c.col - 1);
        }
    }
    let mut changes = Vec::new();
    let mut count = t.cells.len();
    let mut rows = t.rows;
    for row in t.cells.chunk_by(|a, b| a.row == b.row) {
        if let Some(parts) = stacked(
            ctx,
            row,
            t.cols,
            t.evidence == crate::layout::Evidence::Ruling,
            annual,
        ) {
            count += parts.len() - row.len();
            rows += (parts.len() / row.len()) as u32 - 1;
            if count > 50_000 || rows > 10_000 {
                return;
            }
            changes.push((row[0].row, parts));
        }
    }
    if changes.is_empty() {
        return;
    }
    let mut changed = changes.into_iter().peekable();
    let mut shifted = 0u32;
    let mut replaced = None;
    let mut out = Vec::with_capacity(count);
    for mut c in std::mem::take(&mut t.cells) {
        if Some(c.row) == replaced {
            continue;
        }
        if let Some((row, mut parts)) = changed.next_if(|(row, _)| *row == c.row) {
            for p in &mut parts {
                p.row += shifted;
                let composed = compose_cell(ctx, &mut p.words, false);
                p.text = composed.text;
                p.spans = composed.spans;
            }
            shifted += parts.len() as u32 / t.cols - 1;
            replaced = Some(row);
            out.append(&mut parts);
        } else {
            c.row += shifted;
            out.push(c);
        }
    }
    t.rows = rows;
    t.cells = out;
}
