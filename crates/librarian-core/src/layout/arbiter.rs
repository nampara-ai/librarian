use super::geom::union_all;
use super::regions::Node;
use super::text::{Ctx, lines_from, word_size};
use super::{Rect, RegionKind};
use std::collections::BTreeMap;

const LOOSE: usize = 300;

struct Block {
    bbox: Rect,
    node: Node,
}

fn written(kind: RegionKind) -> bool {
    use RegionKind::*;
    matches!(
        kind,
        Caption
            | Footnote
            | ListItem
            | SectionHeader
            | Text
            | Title
            | Code
            | PageHeader
            | PageFooter
    )
}

fn boxes(ctx: &Ctx) -> Vec<Rect> {
    let mut found: Vec<&super::ModelRegion> = ctx
        .page
        .regions
        .iter()
        .flatten()
        .filter(|region| written(region.kind) && region.bbox.finite())
        .collect();
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Rect> = Vec::new();
    for region in found {
        let same = |other: &Rect| {
            other.intersection_area(&region.bbox) > 0.7 * other.area().max(region.bbox.area())
        };
        if !kept.iter().any(same) {
            kept.push(region.bbox);
        }
    }
    kept
}

fn owner(boxes: &[Rect], word: &Rect) -> Option<usize> {
    (0..boxes.len())
        .filter(|at| boxes[*at].contains_center(word))
        .min_by(|a, b| boxes[*a].area().total_cmp(&boxes[*b].area()))
}

struct Part {
    region: usize,
    bbox: Rect,
}

fn parts(ctx: &Ctx, words: &[u32], boxes: &[Rect], prose: &[bool]) -> Vec<Part> {
    let mut parts: BTreeMap<usize, (Rect, usize)> = BTreeMap::new();
    for id in words {
        let bbox = ctx.word(*id).bbox;
        if let Some(at) = owner(boxes, &bbox).filter(|at| prose[*at]) {
            let part = parts.entry(at).or_insert((bbox, 0));
            *part = (part.0.union(&bbox), part.1 + 1);
        }
    }
    parts
        .into_iter()
        .filter(|(_, (_, count))| *count >= 3)
        .map(|(region, (bbox, _))| Part { region, bbox })
        .collect()
}

fn apart(a: &Rect, b: &Rect) -> bool {
    a.right() <= b.x + 1.0 || b.right() <= a.x + 1.0
}

fn merged(flow: &[Part], size: f32) -> bool {
    flow.iter().enumerate().any(|(at, a)| {
        flow[at + 1..]
            .iter()
            .any(|b| apart(&a.bbox, &b.bbox) && a.bbox.overlap_y(&b.bbox) >= 0.5 * size)
    })
}

fn interrupted(flows: &[Vec<Part>], boxes: &[Rect]) -> bool {
    let visits: Vec<usize> = flows.iter().flatten().map(|part| part.region).collect();
    (0..boxes.len()).any(|region| {
        let first = visits.iter().position(|at| *at == region);
        let last = visits.iter().rposition(|at| *at == region);
        match (first, last) {
            (Some(first), Some(last)) => visits[first..last]
                .iter()
                .any(|at| *at != region && apart(&boxes[*at], &boxes[region])),
            _ => false,
        }
    })
}

fn precedes(blocks: &[Block], a: usize, b: usize) -> bool {
    let (one, two) = (&blocks[a].bbox, &blocks[b].bbox);
    let covers = |x: &Rect, y: &Rect| x.overlap_x(y) >= 0.5 * x.w.min(y.w);
    if covers(one, two) {
        return one.cy() < two.cy();
    }
    if one.cx() >= two.cx() {
        return false;
    }
    let (top, bottom) = (one.cy().min(two.cy()), one.cy().max(two.cy()));
    let width = one.union(two).w;
    !blocks.iter().enumerate().any(|(c, block)| {
        let bar = &block.bbox;
        c != a
            && c != b
            && bar.w >= 0.6 * width
            && covers(bar, one)
            && covers(bar, two)
            && bar.cy() > top
            && bar.cy() < bottom
    })
}

// A date and credit can be so far apart that each follows a different
// column. Move a broken footer only when the last printed line is fully
// accounted for, with a clear gap between it and everything above.
fn split_footer(ctx: &Ctx, nodes: &[Node]) -> Option<Vec<u32>> {
    let p = ctx.page;
    let regions = p.regions.as_ref()?;
    let mut marks = regions.iter().filter(|r| r.kind == RegionKind::PageFooter);
    let a = marks.next()?.bbox;
    let b = marks.next()?.bbox;
    let height = a.h.max(b.h);
    let top = a.y.min(b.y);
    if marks.next().is_some()
        || !a.finite()
        || !b.finite()
        || top < 0.9 * p.height
        || height > 0.04 * p.height
        || (a.cy() - b.cy()).abs() > 0.5 * a.h.min(b.h)
        || (a.cx() - b.cx()).abs() < 0.5 * p.width
        || a.x.max(b.x) <= a.right().min(b.right())
        || regions
            .iter()
            .any(|r| r.kind != RegionKind::PageFooter && r.bbox.bottom() > top)
        || p.images.iter().any(|r| r.bottom() > top)
    {
        return None;
    }
    let mut ids = Vec::new();
    let mut sides = [false; 2];
    for (i, w) in p.words.iter().enumerate() {
        if w.bbox.bottom() <= top - height {
            continue;
        }
        if w.origin != super::Origin::Native
            || w.hidden
            || w.reread
            || w.rotated
            || w.quarter_turns != 0
            || w.leftward
            || w.excluded.is_some()
            || ids.len() == 24
        {
            return None;
        }
        let side = [a, b].iter().position(|r| r.contains_center(&w.bbox))?;
        sides[side] = true;
        ids.push(i as u32);
    }
    if !sides[0] || !sides[1] {
        return None;
    }
    let mut lines = lines_from(ctx, &ids);
    if lines.len() != 1 {
        return None;
    }
    let mut seen = 0;
    let mut split = false;
    for node in nodes {
        let Node::Flow(words) = node else {
            if node.bbox(ctx).bottom() > top - height {
                return None;
            }
            split |= seen > 0;
            continue;
        };
        for id in words {
            if ids.contains(id) {
                seen += 1;
            } else {
                split |= seen > 0;
            }
        }
    }
    if !split || seen != ids.len() {
        return None;
    }
    Some(lines.pop()?.words)
}

pub(super) fn arrange(ctx: &Ctx, nodes: Vec<Node>) -> Vec<Node> {
    let mut nodes = columns(ctx, nodes);
    if let Some(footer) = split_footer(ctx, &nodes) {
        nodes.retain_mut(|node| {
            let Node::Flow(words) = node else {
                return true;
            };
            words.retain(|id| !footer.contains(id));
            !words.is_empty()
        });
        nodes.push(Node::Flow(footer));
    }
    nodes
}

fn columns(ctx: &Ctx, nodes: Vec<Node>) -> Vec<Node> {
    let boxes = boxes(ctx);
    let flows = || {
        nodes.iter().filter_map(|node| match node {
            Node::Flow(words) => Some(words),
            _ => None,
        })
    };
    let mut held = vec![Vec::new(); boxes.len()];
    let mut total = 0;
    let mut known = 0;
    for &id in flows().flatten() {
        total += 1;
        if let Some(at) = owner(&boxes, &ctx.word(id).bbox) {
            held[at].push(id);
            known += 1;
        }
    }
    if known * 5 < total * 4 || total - known > LOOSE {
        return nodes;
    }
    let mut prose: Vec<bool> = boxes
        .iter()
        .zip(&held)
        .map(|(b, ids)| ids.len() >= 12 && b.w >= 8. * ctx.stats.body)
        .collect();
    let torn = |prose: &[bool]| {
        let parted: Vec<_> = flows()
            .map(|words| parts(ctx, words, &boxes, prose))
            .collect();
        parted.iter().any(|flow| merged(flow, ctx.stats.body)) || interrupted(&parted, &boxes)
    };
    let compact = !torn(&prose);
    if compact {
        // OCR can return a complete East Asian line as a single word.
        // Count real, filled lines, never inflate ownership or coverage.
        let mut added = false;
        for (i, ids) in held.iter().enumerate() {
            if !(3..12).contains(&ids.len()) || boxes[i].w < 8. * ctx.stats.body {
                continue;
            }
            let chars = || ids.iter().flat_map(|id| ctx.word(*id).text.chars());
            if chars().filter(|&c| super::text::wide(c)).count() * 2 > chars().count()
                && super::tables::prose_like(&lines_from(ctx, ids), ctx.stats.body)
            {
                added = true;
                prose[i] = true;
            }
        }
        if !added
            || ctx.page.regions.iter().flatten().any(|r| {
                matches!(
                    r.kind,
                    RegionKind::Table
                        | RegionKind::Form
                        | RegionKind::KeyValueRegion
                        | RegionKind::DocumentIndex
                )
            })
            || !torn(&prose)
        {
            return nodes;
        }
    }
    let mut owned: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    let mut loose = Vec::new();
    let mut blocks = Vec::new();
    for node in nodes {
        match node {
            Node::Flow(words) => {
                for id in words {
                    match owner(&boxes, &ctx.word(id).bbox) {
                        Some(at) => owned.entry(at).or_default().push(id),
                        None => loose.push(id),
                    }
                }
            }
            node => blocks.push(Block {
                bbox: node.bbox(ctx),
                node,
            }),
        }
    }
    for line in lines_from(ctx, &loose) {
        let mut runs: Vec<Vec<u32>> = Vec::new();
        for id in line.words {
            let word = ctx.word(id);
            match runs.last_mut() {
                Some(run)
                    if word.bbox.x - ctx.word(run[run.len() - 1]).bbox.right()
                        < 2.0 * word_size(word) =>
                {
                    run.push(id);
                }
                _ => runs.push(vec![id]),
            }
        }
        blocks.extend(runs.into_iter().map(|run| flow(ctx, run)));
    }
    blocks.extend(owned.into_values().map(|words| flow(ctx, words)));
    if compact {
        return panels(ctx, blocks, &boxes, &prose);
    }
    ordered(blocks)
}

// A short heading centred over a pair of text columns need not span
// either column. Only break there when a distinct title occupies its
// own band and two columns begin below it, one on each side.
fn panels(ctx: &Ctx, blocks: Vec<Block>, boxes: &[Rect], prose: &[bool]) -> Vec<Node> {
    let mut cuts = Vec::new();
    for r in ctx
        .page
        .regions
        .iter()
        .flatten()
        .filter(|r| matches!(r.kind, RegionKind::SectionHeader | RegionKind::Title))
    {
        let mut crossing = blocks.iter().filter(|b| b.bbox.overlap_y(&r.bbox) > 0.);
        let Some(title) = crossing.next() else {
            continue;
        };
        if crossing.next().is_some()
            || !matches!(title.node, Node::Flow(_))
            || !r.bbox.contains_center(&title.bbox)
            || title.bbox.h > 1.5 * r.bbox.h
        {
            continue;
        }
        let start = title.bbox.bottom();
        let mid = title.bbox.cx();
        let near = || {
            boxes
                .iter()
                .zip(prose)
                .filter(|(b, p)| **p && b.y > start && b.y - start <= 6. * ctx.stats.body)
                .map(|(b, _)| b)
        };
        if near().any(|a| {
            a.right() < mid && near().any(|b| b.x > mid && a.overlap_y(b) > ctx.stats.body)
        }) {
            cuts.push(title.bbox.y);
            cuts.push(start);
        }
    }
    if cuts.is_empty() {
        return ordered(blocks);
    }
    cuts.sort_by(f32::total_cmp);
    cuts.dedup();
    let mut bands: Vec<Vec<Block>> = (0..=cuts.len()).map(|_| Vec::new()).collect();
    for block in blocks {
        bands[cuts.partition_point(|&v| v < block.bbox.cy())].push(block);
    }
    bands
        .into_iter()
        .flat_map(|band| panel_order(band, ctx.stats.body))
        .collect()
}

// When text wraps around a central plate, an image that shares an
// x-range with the last line on the left can interrupt that column.
// Complete both margins before interposing any gallery captions.
fn panel_order(blocks: Vec<Block>, em: f32) -> Vec<Node> {
    let boxes = blocks.iter().map(|b| b.bbox);
    let frame = union_all(boxes);
    let mid = frame.cx();
    let photos: Vec<_> = blocks
        .iter()
        .filter(|b| matches!(b.node, Node::Figure(..)))
        .map(|b| b.bbox)
        .collect();
    if photos.is_empty()
        || photos
            .iter()
            .any(|p| p.x < frame.x + 5. * em || p.right() > frame.right() - 5. * em)
    {
        return ordered(blocks);
    }
    let mut sides = [false; 2];
    let mut columns = Vec::new();
    for b in &blocks {
        let r = b.bbox;
        let col = match &b.node {
            Node::Flow(_) if r.right() < mid && r.x <= frame.x + 2.5 * em => 0,
            Node::Flow(_) if r.x > mid && r.right() >= frame.right() - 2.5 * em => 1,
            Node::Figure(..) => 2,
            Node::Flow(_)
                if r.h <= 2.5 * em
                    && photos.iter().any(|p| p.grow(2. * em).contains_center(&r)) =>
            {
                2
            }
            _ => return ordered(blocks),
        };
        if col < 2 && r.h >= 3. * em && photos.iter().any(|p| p.overlap_y(&r) >= em) {
            sides[col] = true
        }
        columns.push(col);
    }
    if !sides.into_iter().all(|s| s) {
        return ordered(blocks);
    }
    let mut groups: [Vec<_>; 3] = Default::default();
    for (b, c) in blocks.into_iter().zip(columns) {
        groups[c].push(b)
    }
    groups.into_iter().flat_map(ordered).collect()
}

fn flow(ctx: &Ctx, words: Vec<u32>) -> Block {
    Block {
        bbox: union_all(words.iter().map(|id| ctx.word(*id).bbox)),
        node: Node::Flow(words),
    }
}

fn ordered(blocks: Vec<Block>) -> Vec<Node> {
    let count = blocks.len();
    let mut before: Vec<Vec<usize>> = (0..count)
        .map(|b| {
            (0..count)
                .filter(|a| *a != b && precedes(&blocks, *a, b))
                .collect()
        })
        .collect();
    let mut left: Vec<usize> = (0..count).collect();
    left.sort_by(|a, b| {
        let (a, b) = (&blocks[*a].bbox, &blocks[*b].bbox);
        a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
    });
    let mut order = Vec::with_capacity(count);
    while !left.is_empty() {
        let next = left
            .iter()
            .position(|at| before[*at].is_empty())
            .unwrap_or(0);
        let at = left.remove(next);
        for waiting in &mut before {
            waiting.retain(|other| *other != at);
        }
        order.push(at);
    }
    let mut blocks: Vec<Option<Block>> = blocks.into_iter().map(Some).collect();
    order
        .into_iter()
        .filter_map(|at| blocks[at].take().map(|block| block.node))
        .collect()
}
