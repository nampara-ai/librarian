//! The regions of a page, their kinds and their reading order, found by the
//! page layout model.
use super::MIN_SCORE;
use anyhow::{Context, Result, ensure};
use image::{RgbImage, imageops::FilterType};
use librarian_core::layout::{ModelRegion, Rect, RegionKind, Rival};
use ort::{session::Session, value::Tensor};

const SIDE: u32 = 800;
/// Places that the model looks at, and the kinds it knows.
const QUERIES: usize = 300;
const CLASSES: usize = 25;
/// The middle of a place, and its four corners as distances from there.
const FIELDS: usize = 10;
/// Below this a second reading of a place says nothing.
const FAINT: f32 = 0.02;

fn kind(class: usize) -> Option<RegionKind> {
    use RegionKind::*;
    Some(match class {
        0 | 22 | 23 => Text,
        1 => Code,
        2 => Aside,
        3 => Chart,
        4 => DocumentIndex,
        5 => Formula,
        6 => Title,
        7 => Caption,
        8 => PageFooter,
        9 | 13 | 14 => Picture,
        10 | 24 => Footnote,
        11 => FormulaNumber,
        12 => PageHeader,
        16 => PageNumber,
        17 => SectionHeader,
        19 => Reference,
        20 => Seal,
        21 => Table,
        // Formulas inside a line and the frame around a whole bibliography
        // repeat what the regions around or inside them say.
        _ => return None,
    })
}

struct Found {
    region: ModelRegion,
    query: usize,
}

pub(super) fn find(
    model: &mut Session,
    page: &RgbImage,
    width: f32,
    height: f32,
) -> Result<Vec<ModelRegion>> {
    let side = SIDE as usize;
    let resized = image::imageops::resize(page, SIDE, SIDE, FilterType::CatmullRom);
    let mut pixels = vec![0f32; 3 * side * side];
    for (i, pixel) in resized.pixels().enumerate() {
        for c in 0..3 {
            pixels[c * side * side + i] = f32::from(pixel[c]) / 255.0;
        }
    }
    let input = Tensor::from_array(([1, 3, side, side], pixels))?;
    let options = crate::inference::run_options()?;
    let output = model.run_with_options(ort::inputs!["pixel_values" => input], &options)?;
    let read = |name: &str, width: usize| -> Result<&[f32]> {
        let value = output
            .get(name)
            .context("The layout model lacks an output")?;
        let (_, values) = value.try_extract_tensor::<f32>()?;
        ensure!(
            values.len() == QUERIES * width,
            "Unexpected layout model output"
        );
        Ok(values)
    };
    let odds = read("logits", CLASSES)?;
    let places = read("pred_boxes", FIELDS)?;
    let ahead = read("relative_order_logits", QUERIES)?;
    let next = read("successor_order_logits", QUERIES)?;
    let mut found: Vec<Found> = Vec::new();
    let rows = odds.chunks_exact(CLASSES).zip(places.chunks_exact(FIELDS));
    for (query, (odds, place)) in rows.enumerate() {
        let corners =
            |axis: usize| (0..4).map(move |k| place[axis] + place[2 * k + axis + 2] - 0.5);
        let least = |axis: usize| corners(axis).fold(f32::INFINITY, f32::min).max(0.0);
        let most = |axis: usize| corners(axis).fold(f32::NEG_INFINITY, f32::max).min(1.0);
        let bbox = Rect::from_edges(
            least(0) * width,
            least(1) * height,
            most(0) * width,
            most(1) * height,
        );
        if !(bbox.finite() && bbox.w > 0.0 && bbox.h > 0.0) {
            continue;
        }
        for (class, odds) in odds.iter().enumerate() {
            let score = 1.0 / (1.0 + (-odds).exp());
            if let Some(kind) = kind(class).filter(|_| score >= FAINT) {
                found.push(Found {
                    region: ModelRegion {
                        kind,
                        bbox,
                        score,
                        order: None,
                        also: Vec::new(),
                        table: None,
                    },
                    query,
                });
            }
        }
    }
    found.sort_by(|a, b| b.region.score.total_cmp(&a.region.score));
    let mut kept: Vec<Found> = Vec::new();
    for one in found {
        let (kind, score) = (one.region.kind, one.region.score);
        // The surest reading of a place names it. The others remain as doubts.
        match kept.iter_mut().find(|k| repeats(&k.region, &one.region)) {
            Some(known) => {
                let region = &mut known.region;
                if region.kind != kind && region.also.iter().all(|r| r.kind != kind) {
                    region.also.push(Rival { kind, score });
                }
            }
            None if score >= MIN_SCORE => kept.push(one),
            None => {}
        }
    }
    let among = |matrix: &[f32]| -> Vec<Vec<f32>> {
        kept.iter()
            .map(|a| {
                kept.iter()
                    .map(|b| matrix[a.query * QUERIES + b.query])
                    .collect()
            })
            .collect()
    };
    let ranks = succession(&among(next), &among(ahead));
    let mut regions: Vec<ModelRegion> = kept
        .into_iter()
        .zip(ranks)
        .map(|(one, rank)| ModelRegion {
            order: Some(rank as u32),
            ..one.region
        })
        .collect();
    regions.sort_by_key(|region| region.order);
    Ok(regions)
}

/// Whether a surer region already says what this one says.
fn repeats(kept: &ModelRegion, other: &ModelRegion) -> bool {
    let shared = kept.bbox.intersection_area(&other.bbox);
    shared > 0.7 * (kept.bbox.area() + other.bbox.area() - shared)
}

/// Ranks in reading order. `next` holds how strongly the region of a column
/// directly follows that of a row, `ahead` how strongly it comes anywhere
/// after it. Confident direct links are followed first; what they leave open is
/// settled by the general order.
fn succession(next: &[Vec<f32>], ahead: &[Vec<f32>]) -> Vec<usize> {
    let count = next.len();
    let before: Vec<Vec<f32>> = ahead
        .iter()
        .enumerate()
        .map(|(a, row)| {
            row.iter()
                .enumerate()
                .map(|(b, v)| {
                    if a == b {
                        0.0
                    } else {
                        1.0 / (1.0 + (-v).exp())
                    }
                })
                .collect()
        })
        .collect();
    let mut links: Vec<(usize, usize, f32)> = (0..count)
        .flat_map(|a| (0..count).map(move |b| (a, b)))
        .filter(|&(a, b)| a != b && next[a][b] > 0.0)
        .map(|(a, b)| (a, b, next[a][b]))
        .collect();
    // Admitting the surest links first leaves out the weakest of every cycle.
    links.sort_by(|x, y| y.2.total_cmp(&x.2).then((x.0, x.1).cmp(&(y.0, y.1))));
    let mut follows: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut group: Vec<usize> = (0..count).collect();
    for (a, b, _) in links {
        let mut open = vec![b];
        let mut seen = vec![false; count];
        let mut circular = false;
        while let Some(at) = open.pop() {
            circular |= at == a;
            if !std::mem::replace(&mut seen[at], true) {
                open.extend(&follows[at]);
            }
        }
        if circular {
            continue;
        }
        follows[a].push(b);
        let (from, to) = (group[b], group[a]);
        group
            .iter_mut()
            .filter(|g| **g == from)
            .for_each(|g| *g = to);
    }
    let earlier: Vec<f32> = (0..count)
        .map(|b| before.iter().map(|row| row[b]).sum())
        .collect();
    let mut groups: Vec<(f32, Vec<usize>)> = (0..count)
        .filter_map(|g| {
            let held: Vec<usize> = (0..count).filter(|&at| group[at] == g).collect();
            let mean = held.iter().map(|&at| earlier[at]).sum::<f32>() / held.len() as f32;
            (!held.is_empty()).then_some((mean, held))
        })
        .collect();
    groups.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut waiting = vec![0usize; count];
    follows.iter().flatten().for_each(|&b| waiting[b] += 1);
    let mut ranks = vec![0; count];
    let mut rank = 0;
    for (_, held) in groups {
        let mut ready: Vec<usize> = held.into_iter().filter(|&at| waiting[at] == 0).collect();
        while !ready.is_empty() {
            let lead = |a: usize| ready.iter().map(|&b| before[a][b]).sum::<f32>();
            let first = (0..ready.len())
                .max_by(|&a, &b| lead(ready[a]).total_cmp(&lead(ready[b])).then(b.cmp(&a)))
                .unwrap_or(0);
            let at = ready.swap_remove(first);
            ranks[at] = rank;
            rank += 1;
            for &b in &follows[at] {
                waiting[b] -= 1;
                if waiting[b] == 0 {
                    ready.push(b);
                }
            }
        }
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::succession;

    #[test]
    fn direct_links_lead_and_the_general_order_settles_the_rest() {
        let none = vec![vec![-5.0f32; 4]; 4];
        let wanted = [1usize, 3, 0, 2];
        let ahead: Vec<Vec<f32>> = (0..4)
            .map(|a| {
                (0..4)
                    .map(|b| if wanted[a] < wanted[b] { 4.0 } else { -4.0 })
                    .collect()
            })
            .collect();
        assert_eq!(succession(&none, &ahead), wanted);
        // The chain 2, 0, 1, 3 overrules the general order, and the weakest
        // link, which would close it into a cycle, is left out.
        let mut next = none;
        next[2][0] = 3.0;
        next[0][1] = 3.0;
        next[1][3] = 2.0;
        next[3][2] = 1.0;
        assert_eq!(succession(&next, &ahead), [1, 2, 0, 3]);
    }
}
