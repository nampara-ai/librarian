use super::text::{Ctx, word_baseline, word_size};

#[derive(Clone, Copy)]
struct Mark {
    id: u32,
    value: f32,
    left: f32,
    right: f32,
    y: f32,
    size: f32,
}

struct Ladder {
    rungs: Vec<Mark>,
    step: f32,
    pitch: f32,
}

pub(super) fn line_numbers(ctx: &Ctx, available: &[bool]) -> Vec<u32> {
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
        marks.retain(|mark| !ladder.rungs.iter().any(|rung| rung.id == mark.id));
        if ladder.clear(ctx, available) {
            ladder.extend(&marks);
            found.extend(ladder.rungs.iter().map(|rung| rung.id));
        }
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

    fn clear(&self, ctx: &Ctx, available: &[bool]) -> bool {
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
                        || (rungs[0].value <= 3.0 && empty * 4 >= rungs.len()))
            }
    }
}
