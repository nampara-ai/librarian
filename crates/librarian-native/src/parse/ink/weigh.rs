use super::measure::{Measure, SIZES};
use librarian_core::layout::{
    SCAN_FACE_FEATURES as FACE, scan_slant_score as italic, scan_weight_score as bold,
};

const LETTERS: usize = 3;
const NEAR: f32 = 0.09;
const GROUP: usize = 12;
const LEAST: usize = 20;
const SWITCH: f32 = 1.0;
const LEAN: f32 = 0.4;

pub struct Look {
    pub word: usize,
    pub size: f32,
    pub letters: usize,
    pub capitals: f32,
    pub digits: f32,
    pub dense: bool,
    pub width: f32,
    pub found: Measure,
}

struct Usual {
    sizes: [f32; SIZES + 1],
    spread: f32,
    slant: f32,
}

fn median(values: &mut [f32]) -> f32 {
    share(values, 0.5)
}

fn share(values: &mut [f32], at: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let at = ((values.len() - 1) as f32 * at).round() as usize;
    *values.select_nth_unstable_by(at, f32::total_cmp).1
}

fn logs(look: &Look) -> [f32; SIZES + 1] {
    std::array::from_fn(|k| {
        let value = look.found.sizes.get(k).copied();
        value.unwrap_or(look.width).max(0.002).ln()
    })
}

fn usual(looks: &[&Look]) -> Usual {
    let logs: Vec<_> = looks.iter().map(|look| logs(look)).collect();
    let column = |k: usize| logs.iter().map(|l| l[k]).collect::<Vec<f32>>();
    let mut stems = column(1);
    Usual {
        sizes: std::array::from_fn(|k| median(&mut column(k))),
        spread: share(&mut stems, 0.9) - share(&mut stems, 0.1),
        slant: median(&mut looks.iter().map(|l| l.found.slant).collect::<Vec<_>>()),
    }
}

pub fn traits(lines: &[Vec<Look>]) -> Vec<Vec<[f32; FACE]>> {
    let mut fit: Vec<&Look> = lines
        .iter()
        .flatten()
        .filter(|look| look.letters >= LETTERS)
        .collect();
    if fit.is_empty() {
        fit = lines.iter().flatten().collect();
    }
    let page = usual(&fit);
    let body = median(&mut fit.iter().map(|look| look.size.ln()).collect::<Vec<_>>());
    fit.sort_by(|a, b| a.size.total_cmp(&b.size));
    // The model uses the median of each size neighborhood. Similar
    // measurements often cover exactly the same words. Cache the two
    // endpoints. A scan with thousands of distinct sizes must not make
    // the cost of computing the medians quadratic.
    let group = |look: &Look| {
        let size = look.size.ln();
        let near = |limit: f32| fit.partition_point(|other| other.size.ln() < size + limit);
        (near(-NEAR), near(NEAR))
    };
    let mut known = std::collections::BTreeMap::new();
    let mut remaining = 750_000usize;
    for look in lines.iter().flatten() {
        let (low, high) = group(look);
        if high - low >= GROUP
            && let std::collections::btree_map::Entry::Vacant(entry) = known.entry((low, high))
        {
            let Some(left) = remaining.checked_sub(high - low) else {
                return Vec::new();
            };
            remaining = left;
            entry.insert(usual(&fit[low..high]));
        }
    }
    lines
        .iter()
        .map(|looks| {
            let base: Vec<([f32; SIZES + 1], [f32; SIZES + 1], f32)> = looks
                .iter()
                .map(|look| {
                    let near = known.get(&group(look)).unwrap_or(&page);
                    let own = logs(look);
                    (
                        std::array::from_fn(|k| own[k] - near.sizes[k]),
                        std::array::from_fn(|k| own[k] - page.sizes[k]),
                        look.found.slant / near.slant.max(0.01),
                    )
                })
                .collect();
            let whole = |of: &dyn Fn(usize) -> f32| {
                median(&mut (0..looks.len()).map(of).collect::<Vec<_>>())
            };
            let stem = whole(&|at| base[at].0[1]);
            let stroke = whole(&|at| base[at].0[0]);
            let lean = whole(&|at| looks[at].found.slant);
            looks
                .iter()
                .enumerate()
                .map(|(at, look)| {
                    let mut out = [0.0; FACE];
                    let (near, far, slant) = &base[at];
                    out[..7].copy_from_slice(near);
                    out[7..14].copy_from_slice(far);
                    out[14..21].copy_from_slice(&logs(look));
                    let beside = |step: isize, of: &dyn Fn(usize) -> f32, none: f32| {
                        at.checked_add_signed(step)
                            .filter(|&other| other < looks.len())
                            .map_or(none, of)
                    };
                    let rest = [
                        look.found.slant,
                        look.found.lean,
                        *slant,
                        look.found.upright,
                        look.found.contrast,
                        look.letters as f32,
                        look.capitals,
                        look.digits,
                        f32::from(u8::from(look.dense)),
                        look.size,
                        look.size.ln() - body,
                        page.spread,
                        stem,
                        stroke,
                        lean,
                        beside(-1, &|k| base[k].0[1], -9.0),
                        beside(1, &|k| base[k].0[1], -9.0),
                        beside(-1, &|k| looks[k].found.slant, -9.0),
                        beside(1, &|k| looks[k].found.slant, -9.0),
                    ];
                    out[21..].copy_from_slice(&rest);
                    out
                })
                .collect()
        })
        .collect()
}

fn trace(leads: &[f32]) -> Vec<bool> {
    let mut totals = [0.0f32; 2];
    let mut came: Vec<[usize; 2]> = Vec::with_capacity(leads.len());
    for lead in leads {
        let from: [usize; 2] = std::array::from_fn(|state| {
            if totals[1 - state] - SWITCH > totals[state] {
                1 - state
            } else {
                state
            }
        });
        totals = std::array::from_fn(|state| {
            let kept = totals[from[state]] - if from[state] == state { 0.0 } else { SWITCH };
            kept + if state == 1 {
                *lead + LEAN
            } else {
                -lead - LEAN
            } / 2.0
        });
        came.push(from);
    }
    let mut state = usize::from(totals[1] > totals[0]);
    let mut out = vec![false; leads.len()];
    for (at, from) in came.iter().enumerate().rev() {
        out[at] = state == 1;
        state = from[state];
    }
    out
}

pub fn faces(lines: &[Vec<Look>]) -> Vec<(usize, bool, bool)> {
    if lines.iter().map(Vec::len).sum::<usize>() < LEAST {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (looks, traits) in lines.iter().zip(traits(lines)) {
        let heavy = trace(&traits.iter().map(bold).collect::<Vec<_>>());
        let leaning = trace(&traits.iter().map(italic).collect::<Vec<_>>());
        for ((look, heavy), leaning) in looks.iter().zip(heavy).zip(leaning) {
            out.push((look.word, heavy, leaning));
        }
    }
    out
}
