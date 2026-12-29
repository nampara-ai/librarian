//! A second opinion on a restored font: its glyphs are drawn as lines in an order
//! that spells nothing, and the text recognizer reads them back.
use super::{program::akin, sketch::Sketch};
use image::{Rgb, RgbImage};

const HEIGHT: usize = 48;
const MARGIN: f32 = 6.0;
const LONGEST: usize = 24;
const SHORTEST: usize = 4;
const MIXED: [char; 10] = ['3', '8', '0', '6', '9', '1', '4', '2', '7', '5'];

/// Reads lines of print, or nothing when no recognizer is installed.
pub type Reader<'a> = &'a mut dyn FnMut(&[RgbImage]) -> Option<Vec<Vec<char>>>;

fn draw(glyphs: &[&Sketch]) -> Option<RgbImage> {
    let cages: Vec<_> = glyphs.iter().map(|g| g.cage()).collect::<Option<_>>()?;
    let low = cages.iter().map(|c| c[1]).fold(0.0, f32::min);
    let high = cages.iter().map(|c| c[3]).fold(low + 0.5, f32::max);
    let scale = (HEIGHT as f32 - 2.0 * MARGIN) / (high - low);
    let base = HEIGHT as f32 - MARGIN + low * scale;
    let mut edges = Vec::new();
    let mut x = 10.0;
    for (glyph, cage) in glyphs.iter().zip(&cages) {
        let wide = cage[2] - cage[0];
        let advance = if glyph.advance > 0.5 * wide {
            glyph.advance
        } else {
            wide + 0.12
        };
        let left = x - cage[0].min(0.0) * scale;
        let place = |(a, b): (f32, f32)| (left + a * scale, base - b * scale);
        edges.extend(glyph.edges.iter().map(|(a, b)| (place(*a), place(*b))));
        x = (left + advance * scale).max(left + cage[2] * scale + 1.0);
    }
    let width = x as usize + 10;
    let cells = super::sketch::fill(edges.into_iter(), width, HEIGHT);
    Some(RgbImage::from_fn(width as u32, HEIGHT as u32, |x, y| {
        let dark = cells[y as usize * width + x as usize];
        Rgb([(255.0 * (1.0 - dark)) as u8; 3])
    }))
}

/// For each wanted character, the one that was read in its place.
fn matched(wanted: &[char], read: &[char]) -> Vec<Option<char>> {
    let wide = read.len() + 1;
    let mut cost = vec![0_u32; (wanted.len() + 1) * wide];
    let differ = |i: usize, j: usize| u32::from(wanted[i] != read[j]);
    for i in 0..=wanted.len() {
        for j in 0..=read.len() {
            cost[i * wide + j] = match (i, j) {
                (0, _) => j as u32,
                (_, 0) => i as u32,
                _ => (cost[(i - 1) * wide + j - 1] + differ(i - 1, j - 1))
                    .min(cost[(i - 1) * wide + j] + 1)
                    .min(cost[i * wide + j - 1] + 1),
            };
        }
    }
    let mut found = vec![None; wanted.len()];
    let (mut i, mut j) = (wanted.len(), read.len());
    while i > 0 && j > 0 {
        let here = cost[i * wide + j];
        if here == cost[(i - 1) * wide + j - 1] + differ(i - 1, j - 1) {
            (i, j) = (i - 1, j - 1);
            found[i] = Some(read[j]);
        } else if here == cost[(i - 1) * wide + j] + 1 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    found
}

fn bears(claim: char, read: &[Option<char>]) -> bool {
    if claim.is_ascii_digit() {
        return !read.is_empty() && read.iter().all(|c| *c == Some(claim));
    }
    let digits = read.iter().flatten().filter(|c| c.is_ascii_digit()).count();
    let round = akin('0', &claim.to_string()) || super::tall(claim);
    let same = |c: char| akin(c, &claim.to_string()) || (super::tall(c) && super::tall(claim));
    read.iter().flatten().any(|c| same(*c)) && (round || 2 * digits < read.len())
}

/// Whether the recognizer sees in each glyph the character it was given.
/// Nothing when there is no recognizer.
pub fn confirmed(glyphs: &[(char, &Sketch)], reader: Reader<'_>) -> Option<Vec<bool>> {
    let (mut digits, others): (Vec<usize>, Vec<usize>) =
        (0..glyphs.len()).partition(|at| glyphs[*at].0.is_ascii_digit());
    let mut orders: Vec<Vec<usize>> = Vec::new();
    digits.sort_by_key(|at| glyphs[*at].0);
    orders.push(digits.clone());
    digits.sort_by_key(|at| MIXED.iter().position(|c| *c == glyphs[*at].0));
    orders.push(digits);
    for salt in [40_503_u32, 30_011] {
        let mut mixed = others.clone();
        mixed.sort_by_key(|at| (*at as u32 + 1).wrapping_mul(salt) % 65_521);
        orders.extend(mixed.chunks(LONGEST).map(<[usize]>::to_vec));
    }
    orders.retain(|order| !order.is_empty());
    for order in &mut orders {
        if order.len() < SHORTEST {
            *order = order.repeat(3);
        }
    }
    let mut lines = Vec::new();
    for order in &orders {
        let line: Vec<&Sketch> = order.iter().map(|at| glyphs[*at].1).collect();
        lines.push(draw(&line)?);
    }
    let read = reader(&lines)?;
    let mut votes: Vec<Vec<Option<char>>> = vec![Vec::new(); glyphs.len()];
    for (order, read) in orders.iter().zip(read) {
        let wanted: Vec<char> = order.iter().map(|at| glyphs[*at].0).collect();
        let read: Vec<char> = read.into_iter().filter(|c| !c.is_whitespace()).collect();
        for (at, seen) in order.iter().zip(matched(&wanted, &read)) {
            votes[*at].push(seen);
        }
    }
    let votes = glyphs.iter().zip(&votes);
    Some(
        votes
            .map(|((claim, _), read)| bears(*claim, read))
            .collect(),
    )
}
