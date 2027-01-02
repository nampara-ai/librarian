//! Preserve a native reading stream when it is corroborated by the page.
//! Some dense printed indexes share a baseline grid down the whole sheet.
//! A whitespace cut can put them into table rows. Independently numbered
//! columns can also be split across a common gap between paragraphs.
use super::{
    Ctx, Node, Rect, lines_from, list_marker, median, reference_tail, union_all, word_baseline,
    word_size,
};
use crate::layout::Origin;

struct Column<'a> {
    words: &'a [u32],
    frame: Rect,
    steps: Vec<f32>,
    starts: Vec<f32>,
    pitch: f32,
    emphasis: f32,
    numbered: bool,
    references: bool,
}

fn measure<'a>(ctx: &Ctx, words: &'a [u32], em: f32) -> Option<Column<'a>> {
    if words.len() < 60
        || words.windows(2).any(|pair| {
            let a = ctx.word(pair[0]);
            let b = ctx.word(pair[1]);
            word_baseline(a) - word_baseline(b) > 0.25 * word_size(a)
        })
    {
        return None;
    }
    let lines = lines_from(ctx, words);
    let n = lines.len();
    if n < 20 {
        return None;
    }
    let frame = union_all(lines.iter().map(|line| line.bbox));
    if frame.w < 0.18 * ctx.page.width || frame.h < 0.45 * ctx.page.height {
        return None;
    }
    let mut prose = 0;
    let mut reference = 0;
    let mut number = 0;
    let mut divided = 0;
    let mut steps = Vec::new();
    let mut starts = Vec::new();
    let mut spacing = Vec::new();
    let mut emphasized = 0;
    for (i, line) in lines.iter().enumerate() {
        let text = line.text(ctx);
        emphasized += usize::from(line.bold || line.italic);
        if line.words.len() >= 3 && text.chars().filter(|c| c.is_alphabetic()).nth(5).is_some() {
            prose += 1;
        }
        if line
            .words
            .windows(2)
            .any(|pair| ctx.word(pair[1]).bbox.x - ctx.word(pair[0]).bbox.right() > 2.0 * em)
        {
            divided += 1;
        }
        if reference_tail(ctx, line) && line.words.len() > 1 {
            reference += 1;
        }
        if text.starts_with(|c: char| c.is_ascii_digit()) && list_marker(&text).is_some() {
            number += 1;
        }
        if i > 0 {
            spacing.push(line.baseline - lines[i - 1].baseline);
            let dx = line.bbox.x - lines[i - 1].bbox.x;
            if dx > 0.7 * em {
                steps.push(line.baseline);
            } else if dx < -0.7 * em {
                starts.push(line.baseline);
            }
        }
    }
    if prose * 2 < n || divided * 4 > n || steps.len() < 3 || starts.len() < 3 {
        return None;
    }
    Some(Column {
        words,
        frame,
        numbered: number >= 3,
        references: reference * 6 >= n && steps.len() * 5 >= n,
        steps,
        starts,
        pitch: median(&mut spacing),
        emphasis: emphasized as f32 / n as f32,
    })
}

fn independent(left: &Column<'_>, right: &Column<'_>, em: f32) -> bool {
    let (a, b) = (left.frame, right.frame);
    let gap = b.x - a.right();
    // Aligned entry starts with independent wraps inside each row are
    // consistent with a glossary. Check the changes of indent in both
    // directions, even when every printed baseline is shared.
    let separate = |x: &[f32], y: &[f32]| {
        x.iter()
            .filter(|&&v| {
                let i = y.partition_point(|&p| p < v - 0.3 * em);
                y.get(i).is_none_or(|&t| t > v + 0.3 * em)
            })
            .count()
            * 2
            >= x.len()
    };
    (0.4 * em..=5.0 * em).contains(&gap)
        && a.w.min(b.w) >= a.w.max(b.w) * 0.72
        && a.overlap_y(&b) >= 0.85 * a.h.max(b.h)
        && left.pitch.min(right.pitch) > 0.85 * left.pitch.max(right.pitch)
        && (left.emphasis - right.emphasis).abs() < 0.35
        && separate(&left.starts, &right.starts)
        && separate(&right.starts, &left.starts)
        && separate(&left.steps, &right.steps)
        && separate(&right.steps, &left.steps)
}

// A whitespace table is stronger evidence than a mid-column break.
// Require a single alphabetic sequence down and across the sheet, with
// independent main entries. A glossary sorted on just the left cannot
// supply that sequence. Keep labels headed by numbers ambiguous.
fn alphabetic_index(ctx: &Ctx, cols: &[Column<'_>], em: f32) -> bool {
    let mut previous = None;
    let mut prior: Vec<f32> = Vec::new();
    for c in cols {
        if !c.references {
            return false;
        }
        let mut heads = Vec::new();
        for line in lines_from(ctx, c.words) {
            if line.bbox.x > c.frame.x + 0.35 * em {
                continue;
            }
            let text = line.text(ctx);
            if !text.starts_with(char::is_alphabetic) {
                return false;
            }
            let key: String = text
                .chars()
                .filter(|ch| ch.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .take(48)
                .collect();
            if previous.as_ref().is_some_and(|p| *p >= key) {
                return false;
            }
            previous = Some(key);
            heads.push(line.baseline);
        }
        if heads.len() < 2 {
            return false;
        }
        let aligned = heads
            .iter()
            .filter(|&&h| prior.iter().any(|p| (*p - h).abs() < 0.35 * em))
            .count();
        if !prior.is_empty() && aligned * 2 >= prior.len().min(heads.len()) {
            return false;
        }
        prior = heads;
    }
    true
}

fn broken(ctx: &Ctx, cols: &[Column<'_>], nodes: &[Node], em: f32) -> bool {
    let mut table = false;
    let mut prior = 0;
    let mut bad = false;
    for node in nodes {
        match node {
            Node::Flow(ids) => {
                let mut here = None;
                for id in ids {
                    let Some(i) = cols
                        .iter()
                        .position(|c| c.words[0] <= *id && *id <= c.words[c.words.len() - 1])
                    else {
                        continue;
                    };
                    if i < prior || here.is_some_and(|j| j != i) {
                        bad = true;
                    }
                    here = Some(i);
                    prior = i;
                }
            }
            Node::Table(t)
                if !t.ruled && !t.modelled && t.cols as usize == cols.len() && !t.numeric(ctx) =>
            {
                // Never remove a table wholly contained in one column.
                if !cols
                    .iter()
                    .all(|c| t.bbox.overlap_x(&c.frame) > 0.6 * c.frame.w)
                {
                    return false;
                }
                if t.cells.iter().any(|cell| {
                    cell.colspan != 1
                        || cols.get(cell.col as usize).is_none_or(|c| {
                            cell.words
                                .iter()
                                .any(|id| c.words.binary_search(id).is_err())
                        })
                }) {
                    return false;
                }
                table = true;
                bad = true;
            }
            _ => return false,
        }
    }
    bad && (!table || alphabetic_index(ctx, cols, em))
}

// A wrapped entry can run at a deeper indent than a sibling or child.
// Infer that hanging offset separately in each column. Do not merge a
// printed entry across the gutter into a single oversized editing box.
fn index_entries(ctx: &Ctx, cols: &[Column<'_>], em: f32) -> Option<Vec<Node>> {
    let mut out = Vec::new();
    let mut prior_wrap: Option<f32> = None;
    for c in cols {
        let lines = lines_from(ctx, c.words);
        let mut offsets: Vec<_> = lines
            .windows(2)
            .map(|p| p[1].bbox.x - p[0].bbox.x)
            .filter(|dx| (1.4 * em..=3.5 * em).contains(dx))
            .collect();
        if offsets.len() < 4 {
            return None;
        }
        let step = median(&mut offsets);
        let near = |a: f32, b: f32| (a - b).abs() <= 0.32 * em;
        if offsets.iter().filter(|&&dx| near(dx, step)).count() * 4 < 3 * offsets.len() {
            return None;
        }
        let mut wrap = 0.;
        let mut last = None;
        for (i, l) in lines.into_iter().enumerate() {
            let x = l.bbox.x - c.frame.x;
            let y = l.baseline;
            if i == 0 && prior_wrap.is_some_and(|v| near(v, x)) {
                if let Some(Node::Reference(_, joins)) = out.last_mut() {
                    *joins = true;
                }
                wrap = x;
            } else if near(wrap, x)
                && last.is_some_and(|v: f32| y - v <= 1.5 * c.pitch)
                && let Some(Node::Reference(lines, _)) = out.last_mut()
            {
                lines.push(l);
                last = Some(y);
                continue;
            } else {
                wrap = x + step;
            }
            out.push(Node::Reference(vec![l], false));
            last = Some(y);
        }
        let Node::Reference(rows, _) = out.last()? else {
            return None;
        };
        let end = rows.last()?;
        let text = end.text(ctx);
        prior_wrap = (!reference_tail(ctx, end)
            && (text.ends_with(',') || text.matches('(').count() > text.matches(')').count()))
        .then_some(wrap);
    }
    Some(out)
}

// A tentative whitespace table can already own nearly the entire sheet
// by the time the remaining words are segmented. Recover the original
// order from source slots. Never borrow from pictures or drawn grids.
pub(super) fn stream<'a>(
    ctx: &Ctx,
    words: &'a [u32],
    atoms: &[Node],
) -> Option<std::borrow::Cow<'a, [u32]>> {
    use std::borrow::Cow;
    let page = ctx.page;
    if !(120..=6000).contains(&page.words.len())
        || page.width >= page.height
        || page.regions.is_some()
    {
        return None;
    }
    if atoms.is_empty() {
        return Some(Cow::Borrowed(words));
    }
    let mut ids = words.to_vec();
    for node in atoms {
        let Node::Table(t) = node else { return None };
        if t.ruled || t.modelled || !(2..=3).contains(&t.cols) {
            return None;
        }
        ids.extend(t.words());
    }
    ids.sort_unstable();
    if ids.windows(2).any(|p| p[0] == p[1]) {
        return None;
    }
    Some(Cow::Owned(ids))
}

pub(super) fn repair(ctx: &Ctx, words: &[u32], nodes: &[Node]) -> Option<Vec<Node>> {
    let page = ctx.page;
    if words.len() < 120 {
        return None;
    }
    let y = |id: u32| word_baseline(ctx.word(id));
    // A vertical reset starts a new column only when it also moves to
    // the right. A folio can precede the first column in the same stream.
    let mut cuts = words.windows(2).enumerate().filter_map(|(i, p)| {
        (y(p[0]) - y(p[1]) > 0.4 * page.height
            && ctx.word(p[1]).bbox.x > ctx.word(p[0]).bbox.right())
        .then_some(i + 1)
    });
    let first = cuts.next()?;
    let second = cuts.next();
    if cuts.next().is_some()
        || words.iter().any(|&id| {
            let w = ctx.word(id);
            w.origin != Origin::Native || w.rotated || w.leftward || w.hidden
        })
    {
        return None;
    }
    let mut sizes: Vec<_> = words.iter().map(|&id| word_size(ctx.word(id))).collect();
    let em = median(&mut sizes);
    let lo = y(words[first]) - 1.25 * em;
    let hi = y(words[first - 1]) + 1.25 * em;
    let inside = |&id: &u32| (lo..=hi).contains(&y(id));
    let begin = words.iter().position(inside)?;
    let end = words.iter().rposition(inside)? + 1;
    if begin >= first
        || end <= second.unwrap_or(first)
        || begin + words.len() - end > words.len() / 10
        || !words[begin..end].iter().all(inside)
    {
        return None;
    }
    let mut cols = Vec::new();
    let mut i = begin;
    for j in [Some(first), second, Some(end)].into_iter().flatten() {
        cols.push(measure(ctx, &words[i..j], em)?);
        i = j;
    }
    if !(cols.iter().all(|c| c.numbered) || cols.iter().all(|c| c.references))
        || !cols.windows(2).all(|p| independent(&p[0], &p[1], em))
        || !broken(ctx, &cols, nodes, em)
    {
        return None;
    }
    let body = union_all(cols.iter().map(|c| c.frame));
    if page.rules.iter().any(|r| {
        (r.w >= 10.0 * em || r.h >= 3.0 * em)
            && r.cy() > body.y
            && r.cy() < body.bottom()
            && r.right() > body.x
            && r.x < body.right()
    }) {
        return None;
    }
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for &id in words[..begin].iter().chain(&words[end..]) {
        if y(id) < lo {
            top.push(id)
        } else {
            bottom.push(id)
        }
    }
    let mut out = Vec::new();
    if !top.is_empty() {
        out.push(Node::Flow(top));
    }
    if nodes.iter().any(|n| matches!(n, Node::Table(_))) {
        out.extend(index_entries(ctx, &cols, em)?);
    } else {
        out.extend(cols.into_iter().map(|c| Node::Flow(c.words.to_vec())));
    }
    if !bottom.is_empty() {
        out.push(Node::Flow(bottom));
    }
    Some(out)
}
