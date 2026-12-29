use super::blocks::{Draft, flow_blocks};
use super::text::{Ctx, Line, lines_from, word_size};
use super::{Rect, turns};

pub(super) fn blocks(ctx: &Ctx, words: &[u32]) -> Vec<Draft> {
    let mut drafts = Vec::new();
    for turn in 1..=3 {
        let ids: Vec<u32> = words
            .iter()
            .copied()
            .filter(|id| ctx.word(*id).quarter_turns == turn)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let view = turns::reading(ctx.page, turn);
        let upright = Ctx {
            observed: None,
            whole: &[],
            page: &view,
            fonts: ctx.fonts,
            stats: ctx.stats,
        };
        for group in groups(&upright, &ids) {
            for mut draft in flow_blocks(&upright, &group) {
                draft.bbox = turns::display(draft.bbox, &view, turn);
                drafts.push(draft);
            }
        }
    }
    drafts
}

fn groups(ctx: &Ctx, ids: &[u32]) -> Vec<Vec<u32>> {
    let mut groups: Vec<(Rect, Vec<u32>)> = Vec::new();
    for line in lines_from(ctx, ids) {
        for (bbox, words) in runs(ctx, &line) {
            let near = groups.iter_mut().rev().find(|(other, _)| {
                bbox.y - other.bottom() < line.size && bbox.overlap_x(other) > 0.0
            });
            match near {
                Some((other, members)) => {
                    *other = other.union(&bbox);
                    members.extend(words);
                }
                None => groups.push((bbox, words)),
            }
        }
    }
    groups
        .into_iter()
        .map(|(_, words)| words)
        .filter(|words| {
            words
                .iter()
                .flat_map(|id| ctx.word(*id).text.chars())
                .filter(|c| c.is_alphanumeric())
                .count()
                >= 3
        })
        .collect()
}

fn runs(ctx: &Ctx, line: &Line) -> Vec<(Rect, Vec<u32>)> {
    let mut runs: Vec<(Rect, Vec<u32>)> = Vec::new();
    for &id in &line.words {
        let word = ctx.word(id);
        match runs.last_mut() {
            Some((bbox, words)) if word.bbox.x - bbox.right() < 2.0 * word_size(word) => {
                *bbox = bbox.union(&word.bbox);
                words.push(id);
            }
            _ => runs.push((word.bbox, vec![id])),
        }
    }
    runs
}
