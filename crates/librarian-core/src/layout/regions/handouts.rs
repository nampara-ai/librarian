//! Several landscape slides printed on one sheet. A wide uninterrupted
//! gutter normally indicates columns. Require both four-sided frames and
//! a matching native text sequence before reading across that gutter.
use super::{Ctx, Node, Rect};
use crate::layout::Origin;

const EPS: f32 = 0.75;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= EPS
}

fn frames(ctx: &Ctx) -> Option<Vec<Rect>> {
    let page = ctx.page;
    if !(16..=512).contains(&page.rules.len())
        || page
            .regions
            .iter()
            .flatten()
            .any(|r| r.tabular() || r.kind == crate::layout::RegionKind::KeyValueRegion)
    {
        return None;
    }
    // Use whole edges. Inner callouts and partial rulings are not panels.
    let edges: Vec<_> = page
        .rules
        .iter()
        .filter(|r| r.h <= 1.5 && (0.23..0.5).contains(&(r.w / page.width)))
        .collect();
    if !(8..=96).contains(&edges.len()) {
        return None;
    }
    let width = edges.iter().map(|r| r.w).max_by(f32::total_cmp)?;
    let edges: Vec<_> = edges.into_iter().filter(|r| near(r.w, width)).collect();
    if edges.len() > 24 {
        return None;
    }
    let mut boxes = Vec::new();
    for top in &edges {
        for bottom in &edges {
            let height = bottom.y - top.y;
            if !near(bottom.x, top.x)
                || !near(bottom.w, top.w)
                || !(1.1..=2.1).contains(&(top.w / height))
            {
                continue;
            }
            let side = |x| {
                page.rules.iter().any(|r| {
                    r.w <= 1.5 && near(r.x, x) && near(r.y, top.y) && near(r.bottom(), bottom.y)
                })
            };
            if side(top.x) && side(top.right()) {
                boxes.push(Rect::new(top.x, top.y, top.w, height));
                if boxes.len() > 12 {
                    return None;
                }
            }
        }
    }
    boxes.sort_by(|a, b| a.y.total_cmp(&b.y));
    let first = *boxes.first()?;
    let columns = boxes.iter().take_while(|b| near(first.y, b.y)).count();
    if !(2..=3).contains(&columns)
        || boxes.len() < columns * 2
        || !boxes.len().is_multiple_of(columns)
    {
        return None;
    }
    for row in boxes.chunks_exact_mut(columns) {
        row.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    let mut previous = None;
    for row in boxes.chunks_exact(columns) {
        // Each panel may differ by the edge tolerance. The left
        // column alone cannot establish clearance for the entire row.
        let top = row.iter().map(|b| b.y).min_by(f32::total_cmp)?;
        if previous.is_some_and(|y| top <= y + EPS)
            || row
                .windows(2)
                .any(|pair| pair[1].x <= pair[0].right() + EPS)
            || row.iter().zip(&boxes).any(|(b, anchor)| {
                !near(b.y, row[0].y) || !near(b.x, anchor.x) || !near(b.h, first.h)
            })
        {
            return None;
        }
        previous = row.iter().map(|b| b.bottom()).max_by(f32::total_cmp);
    }
    Some(boxes)
}

pub(in crate::layout) fn read(ctx: &Ctx, words: &[u32]) -> Option<Vec<Node>> {
    if words.len() != ctx.page.words.len() || ctx.observed.is_some() {
        return None;
    }
    let boxes = frames(ctx)?;
    let mut pending = words;
    let mut out = Vec::with_capacity(boxes.len());
    for frame in boxes {
        // A nested callout is common. Rulings that actually cross inside
        // a panel are independent evidence for ordinary table recovery.
        if ctx.page.rules.iter().any(|h| {
            h.h <= 1.5
                && h.w > 0.15 * frame.w
                && h.y > frame.y + EPS
                && h.y < frame.bottom() - EPS
                && ctx.page.rules.iter().any(|v| {
                    v.w <= 1.5
                        && v.h > 0.15 * frame.h
                        && v.x > frame.x + EPS
                        && v.x < frame.right() - EPS
                        && v.x > h.x + EPS
                        && v.x < h.right() - EPS
                        && h.y > v.y + EPS
                        && h.y < v.bottom() - EPS
                })
        }) {
            return None;
        }
        let n = pending
            .iter()
            .take_while(|&&id| {
                let word = ctx.word(id);
                let b = word.bbox;
                word.origin == Origin::Native
                    && !word.hidden
                    && !word.rotated
                    && !word.leftward
                    && b.x > frame.x
                    && b.y > frame.y
                    && b.right() < frame.right()
                    && b.bottom() < frame.bottom()
            })
            .count();
        if n < 3 {
            return None;
        }
        out.push(Node::Flow(pending[..n].to_vec()));
        pending = &pending[n..];
    }
    pending.is_empty().then_some(out)
}
