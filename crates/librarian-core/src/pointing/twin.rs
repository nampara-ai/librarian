//! Copies of one form. The fixed print of a corrected copy is laid over a new
//! one, and what stands where a value stood is the value. No name is needed.
use super::{
    learn::Page,
    sheet::{Sheet, bottom, right},
    text, value,
};
use crate::layout::Rect;
use std::collections::BTreeMap;

/// Where a corrected document holds the value of a field.
pub struct Slot {
    /// The pointer of the field.
    pub path: String,
    pub sheet: usize,
    pub words: Vec<usize>,
}

/// A corrected document.
pub struct Taught {
    pub(super) page: Page,
    pub(super) slots: Vec<Slot>,
}

/// What stands in the place of a field on a new page.
pub(super) struct Seen {
    pub path: String,
    pub sheet: usize,
    pub words: Vec<usize>,
    pub sure: f32,
}

/// One page laid over another: x and y are scaled and moved each on its own.
struct Over {
    x: (f32, f32),
    y: (f32, f32),
    pairs: Vec<(usize, usize)>,
}

fn plain(s: &str) -> String {
    let all = s.chars().filter(|c| c.is_alphanumeric());
    all.flat_map(char::to_lowercase).collect()
}

fn middle(b: &Rect) -> (f32, f32) {
    (b.x + b.w / 2., b.y + b.h / 2.)
}

/// Words and pairs of words that stand once on a page.
fn once(sheet: &Sheet) -> BTreeMap<String, Option<usize>> {
    let mut out: BTreeMap<String, Option<usize>> = BTreeMap::new();
    let mut add = |key: String, w: usize| {
        out.entry(key).and_modify(|v| *v = None).or_insert(Some(w));
    };
    for (w, word) in sheet.words.iter().enumerate() {
        let own = plain(&word.text);
        if own.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            continue;
        }
        if own.len() >= 4 {
            add(own.clone(), w);
        }
        if let Some(next) = sheet.words.get(w + 1).filter(|n| n.segment == word.segment) {
            add(format!("{own} {}", plain(&next.text)), w);
        }
    }
    out
}

fn median(mut all: Vec<f32>) -> f32 {
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(0.)
}

/// The line through most of the points: a scale and a shift.
fn through(points: &[(f32, f32)]) -> Option<(f32, f32)> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let half = sorted.len() / 2;
    let slopes: Vec<f32> = (0..sorted.len() - half)
        .map(|i| (sorted[i], sorted[i + half]))
        .filter(|(a, b)| b.0 - a.0 > 20.)
        .map(|(a, b)| (b.1 - a.1) / (b.0 - a.0))
        .collect();
    if slopes.len() < 4 {
        return None;
    }
    let scale = median(slopes);
    let shift = median(points.iter().map(|p| p.1 - scale * p.0).collect());
    (0.4..2.5).contains(&scale).then_some((scale, shift))
}

fn over(old: &Sheet, new: &Sheet) -> Option<Over> {
    let (a, b) = (once(old), once(new));
    let pairs: Vec<(usize, usize)> = a
        .iter()
        .filter_map(|(key, w)| Some(((*w)?, (*b.get(key)?)?)))
        .collect();
    if pairs.len() < 12 {
        return None;
    }
    let point = |p: &(usize, usize)| (middle(&old.words[p.0].bbox), middle(&new.words[p.1].bbox));
    let mut kept = pairs.clone();
    let (mut x, mut y) = ((1., 0.), (1., 0.));
    for reach in [f32::MAX, 6., 2.5] {
        kept.retain(|p| {
            let (o, n) = point(p);
            let size = new.words[p.1].size.max(4.);
            (x.0 * o.0 + x.1 - n.0).abs() <= reach * size
                && (y.0 * o.1 + y.1 - n.1).abs() <= reach * size
        });
        if kept.len() < 10 {
            return None;
        }
        x = through(
            &kept
                .iter()
                .map(|p| (point(p).0.0, point(p).1.0))
                .collect::<Vec<_>>(),
        )?;
        y = through(
            &kept
                .iter()
                .map(|p| (point(p).0.1, point(p).1.1))
                .collect::<Vec<_>>(),
        )?;
    }
    // Two pages that share some words of their language are no copies of a form.
    let common = old.words.len().min(new.words.len());
    (kept.len() * 2 >= pairs.len() && kept.len() * 8 >= common).then_some(Over {
        x,
        y,
        pairs: kept,
    })
}

impl Over {
    /// Where a box of the old page is on the new one. The nearest print corrects
    /// for paper that was laid down askew.
    fn map(&self, old: &Sheet, new: &Sheet, b: &Rect) -> Rect {
        let (cx, cy) = middle(b);
        let mut near: Vec<(f32, f32, f32)> = self
            .pairs
            .iter()
            .map(|&(o, n)| {
                let ((ox, oy), (nx, ny)) = (middle(&old.words[o].bbox), middle(&new.words[n].bbox));
                (
                    (ox - cx).abs() / 4. + (oy - cy).abs(),
                    nx - (self.x.0 * ox + self.x.1),
                    ny - (self.y.0 * oy + self.y.1),
                )
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(7);
        let dy = median(near.iter().map(|n| n.2).collect());
        Rect {
            x: self.x.0 * b.x + self.x.1,
            y: self.y.0 * b.y + self.y.1 + dy,
            w: self.x.0 * b.w,
            h: self.y.0 * b.h,
        }
    }
}

/// The words of a new document in the places of the values of a corrected one.
pub(super) fn seen(taught: &Taught, sheets: &[Sheet]) -> Vec<Seen> {
    let mut out = Vec::new();
    for (at, new) in sheets.iter().enumerate() {
        let best = taught
            .page
            .sheets
            .iter()
            .enumerate()
            .filter_map(|(i, old)| Some((i, over(old, new)?)))
            .max_by_key(|(_, o)| o.pairs.len());
        let Some((i, laid)) = best else { continue };
        let old = &taught.page.sheets[i];
        let slots: Vec<&Slot> = taught.slots.iter().filter(|s| s.sheet == i).collect();
        let mut value = vec![false; old.words.len()];
        slots
            .iter()
            .flat_map(|s| &s.words)
            .for_each(|&w| value[w] = true);
        // Print that both pages have in one place is the form's own.
        let mut fixed_old = vec![false; old.words.len()];
        let mut fixed = vec![false; new.words.len()];
        for (o, word) in old.words.iter().enumerate().filter(|(o, _)| !value[*o]) {
            let own = plain(&word.text);
            if own.is_empty() {
                continue;
            }
            let there = laid.map(old, new, &word.bbox);
            let (cx, cy) = middle(&there);
            let twin = new.words.iter().enumerate().find(|(_, n)| {
                let (nx, ny) = middle(&n.bbox);
                let size = n.size.max(4.);
                (nx - cx).abs() < 2.5 * size
                    && (ny - cy).abs() < 0.9 * size
                    && text::nearly(&plain(&n.text), &own)
            });
            if let Some((n, _)) = twin {
                fixed_old[o] = true;
                fixed[n] = true;
            }
        }
        for slot in slots {
            let area = |words: &[usize], sheet: &Sheet| super::find::area(sheet, words);
            let Some(was) = area(&slot.words, old) else {
                continue;
            };
            let there = laid.map(old, new, &was);
            let size = new
                .words
                .iter()
                .map(|w| w.size)
                .fold(4., |a: f32, b| a.max(b));
            let size = size.min(there.h.max(4.) * 1.2);
            // From the print on its left to the print on its right.
            let (mut left, mut end) = (
                there.x - there.w.max(6. * size),
                right(&there) + there.w.max(12. * size),
            );
            let line = |b: &Rect| (middle(b).1 - middle(&was).1).abs() < 0.7 * was.h.max(4.);
            for (o, word) in old.words.iter().enumerate() {
                if slot.words.contains(&o) || !line(&word.bbox) || !(fixed_old[o] || value[o]) {
                    continue;
                }
                let b = laid.map(old, new, &word.bbox);
                if middle(&word.bbox).0 < was.x {
                    let edge = right(&b);
                    left = left.max(if value[o] {
                        (edge + there.x) / 2.
                    } else {
                        edge
                    });
                } else {
                    let edge = if value[o] {
                        (b.x + right(&there)) / 2.
                    } else {
                        b.x
                    };
                    end = end.min(edge);
                }
            }
            let inside = |b: &Rect| {
                let (cx, cy) = middle(b);
                cx > left
                    && cx < end
                    && cy > there.y - 0.45 * size
                    && cy < bottom(&there) + 0.45 * size
            };
            let mut runs: Vec<Vec<usize>> = Vec::new();
            for (w, word) in new.words.iter().enumerate() {
                let empty = plain(&word.text).is_empty() && value::ticked(&word.text).is_none();
                if fixed[w] || empty || !inside(&word.bbox) {
                    continue;
                }
                match runs.last_mut() {
                    Some(run)
                        if new.words[run[run.len() - 1]].segment == word.segment
                            && word.bbox.x - right(&new.words[run[run.len() - 1]].bbox)
                                < 2.5 * size =>
                    {
                        run.push(w);
                    }
                    _ => runs.push(vec![w]),
                }
            }
            let off = |run: &Vec<usize>| {
                let b = area(run, new).expect("a run holds words");
                let (l, r) = ((b.x - there.x).abs(), (right(&b) - right(&there)).abs());
                l.min(r).min((middle(&b).0 - middle(&there).0).abs())
            };
            let words = runs
                .into_iter()
                .filter(|r| off(r) < 10. * size)
                .min_by(|a, b| off(a).total_cmp(&off(b)))
                .unwrap_or_default();
            let share = laid.pairs.len() as f32 / 60.;
            out.push(Seen {
                path: slot.path.clone(),
                sheet: at,
                words,
                sure: (0.75 + 0.2 * share).min(0.92),
            });
        }
    }
    out
}
