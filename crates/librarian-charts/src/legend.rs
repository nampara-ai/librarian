//! Legends: small samples of a colour, a line or a marker with a name beside.
use crate::{
    marks::{Bar, Marks, apart},
    num,
    scene::{Frame, Ink},
    text::{Phrase, join},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sample {
    Box,
    Line,
    Spot,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub inks: Vec<Ink>,
    pub sample: Sample,
    pub hollow: bool,
    pub dashed: bool,
    pub width: f32,
    pub mark: Frame,
    pub frame: Frame,
    pub text: String,
    pub words: Vec<usize>,
    pub phrases: Vec<usize>,
    /// Entries of one legend share a number.
    pub block: usize,
    /// The name stands inside the sample.
    pub inner: bool,
}

/// Recover a single complete stroked rectangle. A separate outline can
/// disappear from the bar list during deduplication, so check the paths
/// themselves before attributing an outline to a fill.
pub fn border(
    scene: &crate::scene::Scene,
    frame: Frame,
    fill: Option<Ink>,
) -> Option<&crate::scene::Shape> {
    let mut paths = scene.shapes.iter().filter(|s| {
        s.runs.iter().any(|run| {
            let d = &run.dots;
            if !(4..=8).contains(&d.len()) {
                return false;
            }
            let Some(f) = Frame::around(d.iter().map(|p| (p.x, p.y))) else {
                return false;
            };
            let edge = 0.3 + s.width.max(0.) * 0.5;
            f.grow(edge).contains(&frame) && frame.grow(edge).contains(&f)
        })
    });
    let path = paths.next()?;
    let [run] = path.runs.as_slice() else {
        return None;
    };
    // Require at least one full visible pattern. An odd number of
    // elements repeats twice before the on/off phases line up again.
    let repeat = path.dash.iter().sum::<f32>() * if path.dash.len() % 2 == 1 { 2. } else { 1. };
    if Frame::around(run.dots.iter().map(|p| (p.x, p.y))) != Some(frame)
        || repeat > frame.w().max(frame.h())
        || paths.next().is_some()
        || path.traced
        || path.sheer
        || path.fill != fill
        || path.stroke.is_none()
        || path.width <= 0.
        || !path.width.is_finite()
        || !run.closed
        || path.clip.is_some_and(|c| !c.contains(&frame))
        || path.dash.len() > 8
        || path.dash.iter().any(|d| !d.is_finite() || *d <= 0.)
        || frame.w().min(frame.h()) <= path.width * 2.
    {
        return None;
    }
    let d = &run.dots;
    if d.len() > 5 || (d.len() == 5 && d[0] != d[4]) {
        return None;
    }
    // A bounding box alone also fits a diamond or an open rule.
    for i in 0..4 {
        let a = d[i];
        let b = d[(i + 1) % 4];
        if !a.node
            || ![frame.x0, frame.x1].contains(&a.x)
            || ![frame.y0, frame.y1].contains(&a.y)
            || (a.x == b.x) == (a.y == b.y)
            || a == d[(i + 2) % 4]
        {
            return None;
        }
    }
    Some(path)
}

/// A larger key may use a heavier pen. Compare the entire sequence
/// in units of stroke width, including the lengths of the gaps.
pub fn same_border(a: &crate::scene::Shape, b: &crate::scene::Shape) -> bool {
    a.stroke == b.stroke
        && a.dash.len() == b.dash.len()
        && a.dash
            .iter()
            .zip(&b.dash)
            .all(|(x, y)| (x / a.width - y / b.width).abs() <= 0.02)
}

struct Swatch {
    frame: Frame,
    inks: Vec<Ink>,
    sample: Sample,
    hollow: bool,
    dashed: bool,
    width: f32,
}

fn swatches(marks: &Marks) -> Vec<Swatch> {
    let mut out: Vec<Swatch> = Vec::new();
    let small = |f: &Frame| f.w() <= 60.0 && f.h() <= 22.0 && f.w() >= 1.5;
    // The last part of a stacked bar is no sample.
    let stacked = |b: &Bar| {
        marks.bars.iter().any(|o| {
            (o.frame.x1 - b.frame.x0).abs() < 0.4
                && (o.frame.y0 - b.frame.y0).abs() < 0.3
                && (o.frame.y1 - b.frame.y1).abs() < 0.3
                && o.ink != b.ink
                && !o.hollow
                && !b.hollow
        })
    };
    for b in &marks.bars {
        if small(&b.frame)
            && b.frame.h() >= 1.2
            && (b.hollow || !crate::marks::white(b.ink))
            && !stacked(b)
        {
            let line = b.frame.h() <= 3.0 && b.frame.w() >= 3.0 * b.frame.h();
            out.push(Swatch {
                frame: b.frame,
                inks: vec![b.ink],
                sample: if line { Sample::Line } else { Sample::Box },
                hollow: b.hollow,
                dashed: false,
                width: b.frame.h(),
            });
        }
    }
    // Two samples of one size side by side: the series has a second colour for
    // some of its bars. One such pair alone may be the end of a stacked bar.
    let square =
        |b: &&Bar| small(&b.frame) && b.frame.h() >= 1.2 && b.frame.w() < 2.5 * b.frame.h();
    let row = |a: &Bar, b: &Bar| {
        (a.frame.x1 - b.frame.x0).abs() < 0.4
            && (a.frame.y0 - b.frame.y0).abs() < 0.3
            && (a.frame.y1 - b.frame.y1).abs() < 0.3
            && a.ink != b.ink
            && !a.hollow
            && !b.hollow
    };
    let mut pairs: Vec<(&Bar, &Bar)> = Vec::new();
    for b in marks.bars.iter().filter(square) {
        let mut before = marks.bars.iter().filter(|a| row(a, b));
        let Some(a) = before.next() else { continue };
        let alone = !marks.bars.iter().any(|o| row(o, a) || row(b, o));
        if alone && (a.frame.w() - b.frame.w()).abs() < 0.3 {
            pairs.push((a, b));
        }
    }
    for (a, b) in &pairs {
        let like = |o: &Frame| {
            (o.w() - b.frame.w()).abs() < 0.3 && (o.h() - b.frame.h()).abs() < 0.3 && *o != b.frame
        };
        if pairs.iter().any(|(_, o)| like(&o.frame)) {
            out.push(Swatch {
                frame: a.frame.union(&b.frame),
                inks: vec![a.ink, b.ink],
                sample: Sample::Box,
                hollow: false,
                dashed: false,
                width: b.frame.h(),
            });
        }
    }
    // The side of a cell in a ruled table ends at other rules, or goes on as
    // another stroke.
    let ruled = |f: &Frame| {
        let goes = |o: &Frame| {
            o.h() > 3.0 * o.w()
                && (o.cx() - f.cx()).abs() < 0.4
                && ((o.y0 - f.y1).abs() < 1.0 || (o.y1 - f.y0).abs() < 1.0)
        };
        if marks.segs.iter().any(|o| goes(&o.frame)) {
            return true;
        }
        let ends = |o: &Frame| {
            o.h() <= 3.0
                && o.w() > 8.0
                && f.cx() > o.x0 - 1.0
                && f.cx() < o.x1 + 1.0
                && ((o.cy() - f.y0).abs() < 1.2 || (o.cy() - f.y1).abs() < 1.2)
        };
        marks.segs.iter().any(|o| ends(&o.frame)) || marks.bars.iter().any(|o| ends(&o.frame))
    };
    for s in &marks.segs {
        if small(&s.frame) && s.flat() && s.frame.w() >= 4.0 {
            out.push(Swatch {
                frame: s.frame,
                inks: vec![s.ink],
                sample: Sample::Line,
                hollow: false,
                dashed: s.dashed,
                width: s.width,
            });
        } else if s.frame.h() <= 22.0 && s.frame.h() >= 3.0 && !s.flat() && !ruled(&s.frame) {
            // A short upright stroke is the sample of a marker of that form.
            out.push(Swatch {
                frame: s.frame,
                inks: vec![s.ink],
                sample: Sample::Spot,
                hollow: false,
                dashed: s.dashed,
                width: s.width,
            });
        }
    }
    for t in &marks.traces {
        if small(&t.frame) && t.dots.len() <= 12 {
            out.push(Swatch {
                frame: t.frame,
                inks: vec![t.ink],
                sample: Sample::Line,
                hollow: false,
                dashed: !t.dash.is_empty(),
                width: t.width,
            });
        }
    }
    for s in &marks.spots {
        out.push(Swatch {
            frame: s.frame,
            inks: vec![s.ink],
            sample: Sample::Spot,
            hollow: s.hollow,
            dashed: false,
            width: 0.0,
        });
    }
    out
}

/// All legend entries of the page, in page coordinates.
pub fn find(marks: &Marks, phrases: &[Phrase]) -> Vec<Entry> {
    let mut samples = swatches(marks);
    samples.sort_by(|a, b| a.frame.x0.total_cmp(&b.frame.x0));
    let keys = keys(marks, phrases);
    samples.retain(|s| !keys.iter().any(|k| k.mark == s.frame));
    let mut out: Vec<Entry> = Vec::new();
    for (index, phrase) in phrases.iter().enumerate() {
        let named = keys.iter().any(|k| k.phrases.contains(&index));
        if !phrase.upright() || phrase.text.trim().is_empty() || named {
            continue;
        }
        let size = phrase.size;
        let f = &phrase.frame;
        // The samples just left of the text, on its line.
        let near: Vec<&Swatch> = samples
            .iter()
            .filter(|s| {
                let gap = f.x0 - s.frame.x1;
                (-0.6..=2.4 * size.max(5.0)).contains(&gap)
                    && (s.frame.cy() - phrase.mid).abs() <= 0.55 * size.max(5.0)
                    && s.frame.h() <= 2.6 * size.max(5.0)
            })
            .collect();
        let Some(close) = near.iter().max_by(|a, b| a.frame.x1.total_cmp(&b.frame.x1)) else {
            continue;
        };
        // A line sample with a marker in its middle consists of two shapes.
        let frame = close.frame;
        let mut mark = frame;
        let mut inks: Vec<Ink> = Vec::new();
        let mut parts: Vec<&&Swatch> = near
            .iter()
            .filter(|s| s.frame.grow(0.8).touches(&frame) || s.frame.touches(&mark))
            .collect();
        parts.sort_by_key(|s| match s.sample {
            Sample::Line => 0,
            Sample::Box => 1,
            Sample::Spot => 2,
        });
        for part in &parts {
            mark = mark.union(&part.frame);
            for ink in &part.inks {
                if !inks.contains(ink) {
                    inks.push(*ink);
                }
            }
        }
        // Another text between the sample and this one means that the sample
        // belongs there.
        let blocked = phrases.iter().enumerate().any(|(other, p)| {
            other != index
                && p.upright()
                && p.frame.x0 >= mark.x1 - 1.0
                && p.frame.x1 <= f.x0 + 0.5
                && (p.mid - phrase.mid).abs() < 0.5 * size
        });
        if blocked {
            continue;
        }
        let first = parts.first().copied().unwrap_or(close);
        out.push(Entry {
            inks,
            sample: first.sample,
            hollow: first.hollow,
            dashed: parts.iter().any(|p| p.dashed),
            width: first.width,
            mark,
            frame: mark.union(f),
            text: phrase.text.clone(),
            words: phrase.words.clone(),
            phrases: vec![index],
            block: 0,
            inner: false,
        });
    }
    out.extend(behind(&samples, phrases, &out));
    // A bar with its value beside it looks like a sample with a name. Samples
    // of one legend have one size, bars do not.
    let keep: Vec<bool> = out
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let number = num::read(&e.text).is_some();
            let twins = out
                .iter()
                .enumerate()
                .filter(|(j, o)| {
                    *j != i
                        && (o.mark.w() - e.mark.w()).abs() < (0.06 * e.mark.w()).max(0.6)
                        && (o.mark.h() - e.mark.h()).abs() < 0.6
                        && (o.mark.cy() - e.mark.cy()).abs() < 80.0
                })
                .count();
            let year = e
                .text
                .trim()
                .parse::<u32>()
                .is_ok_and(|y| (1700..=2110).contains(&y));
            let line = out.iter().any(|o| {
                o.inks != e.inks
                    && (o.mark.cy() - e.mark.cy()).abs() < 0.3
                    && (o.mark.h() - e.mark.h()).abs() < 0.3
                    && (o.mark.w() - e.mark.w()).abs() < 0.25 * e.mark.w()
            });
            // Among names a number is a name as well, such as "9M".
            let names = out
                .iter()
                .filter(|o| {
                    let (dx, dy) = (o.mark.x0 - e.mark.x0, o.mark.cy() - e.mark.cy());
                    num::read(&o.text).is_none()
                        && (o.mark.w() - e.mark.w()).abs() < 0.3
                        && (o.mark.h() - e.mark.h()).abs() < 0.3
                        && (dx.abs() < 0.5 && dy.abs() < 60.0 || dy.abs() < 0.5 && dx.abs() < 200.0)
                })
                .count();
            // Samples of one size in one column, each in its own colour.
            let column = out
                .iter()
                .filter(|o| {
                    o.inks != e.inks
                        && (o.mark.x0 - e.mark.x0).abs() < 0.3
                        && (o.mark.w() - e.mark.w()).abs() < 0.3
                        && (o.mark.h() - e.mark.h()).abs() < 0.3
                        && e.mark.w() < 2.5 * e.mark.h()
                        && (o.mark.cy() - e.mark.cy()).abs() < 80.0
                })
                .count();
            !number || year && (twins >= 1 || line) || names >= 2 || column >= 2
        })
        .collect();
    let mut keep = keep.into_iter();
    out.retain(|_| keep.next().unwrap_or(false));
    // A sample beside the middle of two lines has both as its name.
    let mut single: Vec<Entry> = Vec::new();
    for entry in out {
        let twin = single.iter().position(|e| {
            let (a, b) = (&phrases[e.phrases[0]], &phrases[entry.phrases[0]]);
            e.mark == entry.mark
                && (a.frame.x0 - b.frame.x0).abs() < 2.0
                && (a.mid - b.mid).abs() < 1.6 * a.size
        });
        match twin {
            Some(at) => {
                let first = &mut single[at];
                let above = phrases[first.phrases[0]].mid < phrases[entry.phrases[0]].mid;
                if above {
                    first.phrases.extend(entry.phrases);
                } else {
                    first.phrases.splice(0..0, entry.phrases);
                }
                first.words = first
                    .phrases
                    .iter()
                    .flat_map(|&p| phrases[p].words.clone())
                    .collect();
                first.text = join(first.phrases.iter().map(|&p| phrases[p].text.clone()));
                first.frame = first.frame.union(&entry.frame);
            }
            None => single.push(entry),
        }
    }
    let mut out = single;
    wrap(&mut out, phrases);
    out.extend(keys);
    blocks(&mut out);
    out
}

/// Legends with the names in front of the samples: a column of samples of one
/// width, each with a text that ends just before it.
fn behind(samples: &[Swatch], phrases: &[Phrase], known: &[Entry]) -> Vec<Entry> {
    let named = |index: usize| known.iter().any(|e| e.phrases.contains(&index));
    let mut found: Vec<Entry> = Vec::new();
    for (index, phrase) in phrases.iter().enumerate() {
        let wordy = phrase.text.chars().any(char::is_alphabetic);
        if !phrase.upright() || !wordy || named(index) {
            continue;
        }
        let size = phrase.size.max(5.0);
        let f = &phrase.frame;
        let mut parts: Vec<&Swatch> = samples
            .iter()
            .filter(|s| {
                (-0.6..=2.4 * size).contains(&(s.frame.x0 - f.x1))
                    && (s.frame.cy() - phrase.mid).abs() <= 0.55 * size
                    && s.frame.w() >= 1.2 * size
                    && s.frame.h() <= 2.0 * size
            })
            .collect();
        parts.sort_by(|a, b| b.frame.w().total_cmp(&a.frame.w()));
        let Some(sample) = parts.first() else {
            continue;
        };
        // The sample of another text that follows it.
        let mark = sample.frame;
        let taken = known.iter().any(|e| e.mark.grow(0.5).touches(&mark));
        if taken {
            continue;
        }
        found.push(Entry {
            inks: sample.inks.clone(),
            sample: sample.sample,
            hollow: sample.hollow,
            dashed: sample.dashed,
            width: sample.width,
            mark,
            frame: mark.union(f),
            text: phrase.text.clone(),
            words: phrase.words.clone(),
            phrases: vec![index],
            block: 0,
            inner: false,
        });
    }
    let kin = |a: &Entry, b: &Entry| {
        let (p, q) = (&phrases[a.phrases[0]], &phrases[b.phrases[0]]);
        let step = (p.mid - q.mid).abs();
        (a.mark.x0 - b.mark.x0).abs() < 0.6
            && (a.mark.w() - b.mark.w()).abs() < 0.6
            && (p.size - q.size).abs() < 0.3
            && (0.8 * p.size..3.0 * p.size).contains(&step)
    };
    let keep: Vec<bool> = found
        .iter()
        .map(|e| found.iter().any(|o| kin(e, o)))
        .collect();
    let mut keep = keep.into_iter();
    found.retain(|_| keep.next().unwrap_or(false));
    found
}

/// A row of touching samples that carry their names inside.
fn keys(marks: &Marks, phrases: &[Phrase]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let bars = &marks.bars;
    // The only text of a bar, which must be a name rather than a value.
    let label = |f: &Frame| {
        let mut inside = (0..phrases.len()).filter(|&i| {
            let p = &phrases[i];
            p.upright() && f.holds(p.frame.cx(), p.frame.cy())
        });
        let first = inside.next()?;
        inside.next().is_none().then_some(first)
    };
    let mut order: Vec<usize> = (0..bars.len())
        .filter(|&i| {
            let f = &bars[i].frame;
            !bars[i].hollow && (6.0..=34.0).contains(&f.h()) && f.w() >= 8.0
        })
        .collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&bars[a].frame, &bars[b].frame);
        a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0))
    });
    let mut start = 0;
    for at in 1..=order.len() {
        let joined = at < order.len() && {
            let (a, b) = (&bars[order[at - 1]].frame, &bars[order[at]].frame);
            (a.y0 - b.y0).abs() < 0.5
                && (a.y1 - b.y1).abs() < 0.5
                && (-0.5..=4.0).contains(&(b.x0 - a.x1))
        };
        if joined {
            continue;
        }
        let row = &order[start..at];
        start = at;
        if !(2..=12).contains(&row.len()) {
            continue;
        }
        let elsewhere = |i: usize| {
            bars.iter().enumerate().any(|(j, b)| {
                !row.contains(&j)
                    && b.ink == bars[i].ink
                    && (b.frame.y0 - bars[i].frame.y0).abs() > 1.0
            })
        };
        let named: Vec<(usize, usize)> = row
            .iter()
            .filter(|&&i| elsewhere(i))
            .filter_map(|&i| label(&bars[i].frame).map(|p| (i, p)))
            .collect();
        let mut inks: Vec<Ink> = named.iter().map(|(i, _)| bars[*i].ink).collect();
        inks.sort_unstable();
        inks.dedup();
        let words = named
            .iter()
            .filter(|(_, p)| {
                phrases[*p]
                    .text
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .count()
                    > 1
            })
            .count();
        // Values would fit the sizes; samples are all alike or as wide as
        // their names.
        let wide = |i: usize| bars[i].frame.w();
        let alike = named
            .windows(2)
            .all(|w| (wide(w[0].0) - wide(w[1].0)).abs() < 0.1 * wide(w[0].0));
        if named.len() < 2
            || named.len() + 1 < row.len()
            || inks.len() < named.len()
            || words == 0
            || words < named.len() && !alike
        {
            continue;
        }
        for (i, p) in named {
            out.push(Entry {
                inks: vec![bars[i].ink],
                sample: Sample::Box,
                hollow: false,
                dashed: false,
                width: bars[i].frame.h(),
                mark: bars[i].frame,
                frame: bars[i].frame,
                text: phrases[p].text.clone(),
                words: phrases[p].words.clone(),
                phrases: vec![p],
                block: 0,
                inner: true,
            });
        }
    }
    out
}

/// Adds the further lines of names that do not fit on one.
fn wrap(entries: &mut [Entry], phrases: &[Phrase]) {
    let taken: Vec<usize> = entries.iter().flat_map(|e| e.phrases.clone()).collect();
    let marks: Vec<Frame> = entries.iter().map(|e| e.mark).collect();
    let texts: Vec<Frame> = entries
        .iter()
        .map(|e| phrases[e.phrases[0]].frame)
        .collect();
    for (at, entry) in entries.iter_mut().enumerate() {
        let first = &phrases[entry.phrases[0]];
        let mut last = first;
        if entry.phrases.len() > 1 {
            continue;
        }
        loop {
            let next = phrases.iter().enumerate().find(|(i, p)| {
                !taken.contains(i)
                    && !entry.phrases.contains(i)
                    && p.upright()
                    && (p.size - first.size).abs() < 0.6
                    && p.ink == first.ink
                    && p.bold == first.bold
                    && ((p.frame.x0 - first.frame.x0).abs() < 0.35 * p.size
                        || (p.frame.cx() - first.frame.cx()).abs() < 0.2 * p.size)
                    && (0.75..1.45).contains(&((p.mid - last.mid) / p.size))
                    && num::read(&p.text).is_none()
                    // Lines under the lowest entry of a column may be a note.
                    && texts.iter().enumerate().all(|(o, t)| {
                        o == at || !t.grow(0.5).touches(&p.frame)
                    })
                    && marks
                        .iter()
                        .all(|m| (m.cy() - p.mid).abs() > 0.5 * p.size || m.x1 < p.frame.x0 - 40.0 || m.x0 > p.frame.x1)
            });
            let Some((index, phrase)) = next else { break };
            entry.phrases.push(index);
            entry.words.extend(&phrase.words);
            entry.frame = entry.frame.union(&phrase.frame);
            last = phrase;
            if entry.phrases.len() > 6 {
                break;
            }
        }
        if entry.phrases.len() > 1 {
            entry.text = join(entry.phrases.iter().map(|&p| phrases[p].text.clone()));
        }
    }
}

/// Entries near each other on a row or in a column form one legend.
fn blocks(entries: &mut [Entry]) {
    let n = entries.len();
    let mut of: Vec<usize> = (0..n).collect();
    let root = |of: &Vec<usize>, mut i: usize| {
        while of[i] != i {
            i = of[i];
        }
        i
    };
    let level = |a: &Entry, b: &Entry| {
        let tall = a.frame.h().max(b.frame.h()).max(6.0);
        (a.mark.cy() - b.mark.cy()).abs() < 0.4 * tall
    };
    // Two legends on one height are further apart than the samples of one.
    let next = |a: &Entry| {
        let right = entries
            .iter()
            .filter(|b| b.mark.x0 > a.mark.x0 + 1.0 && level(a, b));
        let gaps = right.map(|b| a.frame.gap(&b.frame).0);
        gaps.min_by(f32::total_cmp).filter(|g| *g < 140.0)
    };
    let steps: Vec<Option<f32>> = entries.iter().map(next).collect();
    let widest = |a: &Entry| {
        let own = entries.iter().zip(&steps).filter(|(b, _)| level(a, b));
        let mut gaps: Vec<f32> = own.filter_map(|(_, g)| *g).collect();
        gaps.sort_by(f32::total_cmp);
        match gaps.len() {
            0..3 => 140.0,
            n => (3.0 * gaps[(n - 1) / 2]).clamp(50.0, 140.0),
        }
    };
    let widest: Vec<f32> = entries.iter().map(widest).collect();
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&entries[i], &entries[j]);
            let (dx, dy) = a.frame.gap(&b.frame);
            let tall = a.frame.h().max(b.frame.h()).max(6.0);
            let row = level(a, b) && dx < widest[i];
            let column = (a.mark.x0 - b.mark.x0).abs() < 3.0 && dy < 2.6 * tall;
            if row || column {
                let (ra, rb) = (root(&of, i), root(&of, j));
                of[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    for (i, entry) in entries.iter_mut().enumerate() {
        entry.block = root(&of, i);
    }
}

impl Entry {
    /// How far the look of a series is from this sample; `None` when they
    /// cannot be the same.
    pub fn distance(&self, ink: Ink, sample: Sample, dashed: bool, width: f32) -> Option<u32> {
        let ink = self.inks.iter().map(|i| apart(*i, ink)).min()?;
        if ink > 60 {
            return None;
        }
        let mut far = ink * 4;
        if (self.sample == Sample::Line) != (sample == Sample::Line) {
            far += 30;
        }
        if sample == Sample::Line && self.sample == Sample::Line {
            if dashed != self.dashed {
                far += 60;
            }
            far += ((self.width - width).abs() * 8.0).min(20.0) as u32;
        }
        Some(far)
    }
}
