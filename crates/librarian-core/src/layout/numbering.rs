use super::text::{Ctx, word_baseline, word_size};
use super::{Origin, PageInput};

#[derive(Clone, Copy)]
struct Mark {
    id: u32,
    value: f32,
    left: f32,
    right: f32,
    y: f32,
    size: f32,
}

#[derive(Clone)]
struct Ladder {
    rungs: Vec<Mark>,
    step: f32,
    pitch: f32,
}

pub(super) fn nearby<'a>(
    views: &'a [&'a PageInput],
    at: usize,
    radius: usize,
) -> &'a [&'a PageInput] {
    &views[at.saturating_sub(radius)..views.len().min(at + radius + 1)]
}

pub(super) fn line_numbers(ctx: &Ctx, available: &[bool], nearby: &[&PageInput]) -> Vec<u32> {
    let mut marks: Vec<Mark> = (0..available.len() as u32)
        .filter(|id| available[*id as usize])
        .filter_map(|id| {
            let word = ctx.word(id);
            let digits = word.text.len() <= 3 && word.text.bytes().all(|b| b.is_ascii_digit());
            let value = word.text.parse::<f32>().ok().filter(|_| digits)?;
            Some(Mark {
                id,
                value,
                left: word.bbox.x,
                right: word.bbox.right(),
                y: word_baseline(word),
                size: word_size(word),
            })
        })
        .collect();
    if marks.len() > 2000 {
        return Vec::new();
    }
    marks.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut found = Vec::new();
    while let Some(mut ladder) = tallest(&marks) {
        if ladder.clear(ctx, available, nearby) {
            let mut extended = ladder.clone();
            extended.extend(&marks);
            if extended.rungs.len() > ladder.rungs.len() && extended.clear(ctx, available, nearby) {
                ladder = extended;
            }
            found.extend(ladder.rungs.iter().map(|rung| rung.id));
        }
        // Also retire marks reached across a gap. Otherwise a second sequence
        // can claim the same words and make the page fail source accounting.
        marks.retain(|mark| !ladder.rungs.iter().any(|rung| rung.id == mark.id));
    }
    found
}

fn tallest(marks: &[Mark]) -> Option<Ladder> {
    let climbs = marks.iter().enumerate().flat_map(|(at, first)| {
        let near: Vec<Mark> = marks[at..]
            .iter()
            .filter(|mark| first.above(mark))
            .copied()
            .collect();
        [1.0, 5.0].map(|step| Ladder::climb(&near, step))
    });
    climbs.flatten().max_by_key(|ladder| ladder.rungs.len())
}

impl Mark {
    fn above(&self, other: &Mark) -> bool {
        other.left <= self.right + 0.8 * self.size && other.right >= self.left - 0.8 * self.size
    }
}

impl Ladder {
    fn climb(marks: &[Mark], step: f32) -> Option<Self> {
        let least = if step > 1.0 { 5 } else { 15 };
        if marks.len() < least || marks[0].value % step != 0.0 {
            return None;
        }
        let mut pitches: Vec<f32> = marks
            .windows(2)
            .filter(|pair| pair[1].value - pair[0].value == step)
            .map(|pair| pair[1].y - pair[0].y)
            .collect();
        if pitches.len() * 2 < marks.len() {
            return None;
        }
        let pitch = super::geom::median(&mut pitches);
        if pitch < 0.8 * marks[0].size {
            return None;
        }
        let mut rungs = vec![marks[0]];
        for mark in &marks[1..] {
            let before = rungs[rungs.len() - 1];
            let climbed = (mark.value - before.value) / step;
            let level = (mark.y - before.y) - climbed * pitch;
            if climbed >= 1.0 && climbed.fract() == 0.0 && level.abs() <= 0.25 * pitch {
                rungs.push(*mark);
            }
        }
        (rungs.len() >= least && rungs.len() * 5 >= marks.len() * 4).then_some(Self {
            rungs,
            step,
            pitch,
        })
    }

    fn extend(&mut self, marks: &[Mark]) {
        for direction in [-1.0, 1.0] {
            loop {
                let end = if direction < 0.0 {
                    self.rungs[0]
                } else {
                    self.rungs[self.rungs.len() - 1]
                };
                let next = marks.iter().find(|mark| {
                    let climbed = direction * (mark.y - end.y);
                    mark.value == end.value + direction * self.step
                        && end.above(mark)
                        && climbed > 0.5 * self.pitch
                        && climbed < 3.0 * self.pitch
                });
                match next {
                    Some(mark) if direction < 0.0 => self.rungs.insert(0, *mark),
                    Some(mark) => self.rungs.push(*mark),
                    None => break,
                }
            }
        }
    }

    // Short replies and capitalized speaker names can defeat the prose
    // check. A separate native number column may recur unchanged on the
    // surrounding leaves. Each neighbor must independently pass clear().
    fn repeated(&self, ctx: &Ctx, nearby: &[&PageInput]) -> bool {
        if nearby.len() < 3
            || self.step != 1.
            || self.rungs[0].value != 1.
            || self.rungs.len() > 128
        {
            return false;
        }
        let first = self.rungs[0];
        if first.right > ctx.page.width * 0.25
            || first.size < 3.
            || first.size > 48.
            || self.rungs.iter().enumerate().any(|(i, r)| {
                r.id != first.id + i as u32
                    || r.value != (i + 1) as f32
                    || (r.right - first.right).abs() > 0.15 * first.size
                    || (r.y - first.y - i as f32 * self.pitch).abs() > 0.2 * first.size
            })
        {
            return false;
        }
        if self.separate_column(ctx.page, ctx).is_none() {
            return false;
        }
        nearby
            .iter()
            .copied()
            .filter(|p| {
                let distance = p.number.abs_diff(ctx.page.number);
                if !(1..=2).contains(&distance)
                    || (p.width - ctx.page.width).abs() > 1.
                    || (p.height - ctx.page.height).abs() > 1.
                {
                    return false;
                }
                let Some(other) = self.separate_column(p, ctx) else {
                    return false;
                };
                let adjacent = Ctx {
                    page: p,
                    observed: None,
                    whole: &[],
                    fonts: ctx.fonts,
                    stats: ctx.stats,
                };
                other.clear(&adjacent, &vec![true; p.words.len()], &[])
            })
            .take(2)
            .count()
            == 2
    }

    fn separate_column(&self, page: &PageInput, ctx: &Ctx) -> Option<Self> {
        let first = self.rungs[0];
        let start = first.id as usize;
        let end = start + self.rungs.len();
        let column = page.words.get(start..end)?;
        let offset = word_baseline(&column[0]) - first.y;
        let first_line = column[0].line;
        if offset.abs() > 0.6 * self.pitch
            || page.words.len() > 4096
            || !page.rules.is_empty()
            || page.words.iter().enumerate().any(|(i, w)| {
                w.origin != Origin::Native
                    || w.rotated
                    || w.hidden
                    || w.excluded.is_some()
                    || !w.bbox.finite()
                    || (!(start..end).contains(&i)
                        && (w.bbox.x < first.right + first.size * 1.5
                            || (w.line >= first_line
                                && (w.line - first_line) < column.len() as u32)))
            })
        {
            return None;
        }
        let mut other = self.clone();
        for (i, (mark, w)) in other.rungs.iter_mut().zip(column).enumerate() {
            let original = ctx.word(mark.id);
            if w.text != original.text
                || w.font != ctx.word(first.id).font
                || first_line.checked_add(i as u32) != Some(w.line)
                || (word_size(w) - first.size).abs() > 0.1 * first.size
                || (w.bbox.right() - mark.right).abs() > 0.15 * first.size
                || (word_baseline(w) - mark.y - offset).abs() > 0.2 * first.size
            {
                return None;
            }
            mark.y = word_baseline(w);
            mark.left = w.bbox.x;
            mark.right = w.bbox.right();
            mark.size = word_size(w);
        }
        Some(other)
    }

    fn clear(&self, ctx: &Ctx, available: &[bool], nearby: &[&PageInput]) -> bool {
        let rungs = &self.rungs;
        let left = rungs.iter().map(|m| m.left).fold(f32::MAX, f32::min);
        let right = rungs.iter().map(|m| m.right).fold(f32::MIN, f32::max);
        let size = rungs[0].size;
        let (top, bottom) = (rungs[0].y - size, rungs[rungs.len() - 1].y + 0.5 * size);
        let mut beside: Vec<Vec<(f32, f32, u32)>> = vec![Vec::new(); rungs.len()];
        let mut crossing = 0;
        let mut between: Vec<f32> = Vec::new();
        for id in (0..available.len() as u32).filter(|id| available[*id as usize]) {
            let word = ctx.word(id);
            let y = word_baseline(word);
            if y < top || y > bottom || rungs.iter().any(|m| m.id == id) {
                continue;
            }
            if word.bbox.x < right && word.bbox.right() > left {
                crossing += 1;
            }
            if let Some(row) = rungs.iter().position(|m| (m.y - y).abs() <= 0.35 * m.size) {
                beside[row].push((word.bbox.x, word.bbox.right(), id));
            } else if word.bbox.x >= left - size {
                between.push(y);
            }
        }
        let mut broken = 0;
        for row in &mut beside {
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
            let gap = |pair: &[(f32, f32, u32)]| pair[1].0 - pair[0].1 > 2.0 * size;
            broken += usize::from(row.windows(2).any(gap));
        }
        let empty = beside.iter().filter(|row| row.is_empty()).count();
        let running = beside
            .iter()
            .filter_map(|row| ctx.word(row.first()?.2).text.chars().next())
            .filter(|c| c.is_lowercase())
            .count();
        let ruled =
            ctx.page.rules.iter().filter(|r| {
                r.h <= 1.5 && r.x < right && r.right() > left && r.y > top && r.y < bottom
            });
        between.sort_by(f32::total_cmp);
        between.dedup_by(|a, b| *a - *b <= 0.35 * size);
        let tabular = ctx.page.regions.iter().flatten().any(|r| {
            let inside = rungs.iter().filter(|m| {
                m.left >= r.bbox.x
                    && m.right <= r.bbox.right()
                    && r.bbox.y <= m.y
                    && m.y <= r.bbox.bottom()
            });
            r.tabular() && inside.count() * 2 > rungs.len()
        });
        !tabular
            && crossing * 10 <= rungs.len()
            && ruled.count() * 2 <= rungs.len()
            && if self.step > 1.0 {
                between.len() >= 2 * (rungs.len() - 1)
            } else {
                broken * 5 <= rungs.len() * 2
                    && (running * 5 > rungs.len() - empty
                        || (rungs[0].value <= 3.0 && empty * 4 >= rungs.len())
                        || self.repeated(ctx, nearby))
            }
    }
}
