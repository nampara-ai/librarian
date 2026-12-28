//! Read a number from other printed examples on the same page.
//! Training consumes first-pass words only. Keep this evidence separate
//! from both the original transcription and the existing review proposals.
use super::{Cell, amount, prior, punctuation, supported};
use image::GrayImage;
use librarian_core::layout::PageInput;
use serde::Serialize;

/// Indices refer to the unchanged cell array. A match is for inspection.
#[derive(Debug, Serialize)]
pub struct PageMatch {
    pub cell: usize,
    /// Only a complete review match can carry text. A held item
    /// identifies positions in the two existing reads, never a value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<Hold>,
    pub glyphs: Vec<Option<GlyphMatch>>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    Column,
    Original,
    Confidence,
    Incomplete,
}

#[derive(Debug, Serialize)]
pub struct GlyphMatch {
    pub rect: [u32; 4],
    /// Each pair addresses a training cell and a character within its word.
    pub examples: [[usize; 2]; 2],
}

pub(super) mod touching;

const ALPHABET: &[u8] = b"0123456789.,";
const MAX_LEN: usize = 16;

fn plain(text: &str) -> bool {
    text.len() <= MAX_LEN && text.bytes().all(|b| ALPHABET.contains(&b)) && amount(text)
}

#[derive(Clone, Copy)]
struct Shape {
    bits: [u64; 4],
    height: u32,
    aspect: f32,
}

impl Shape {
    fn read(gray: &GrayImage, [x, y, r, b]: [u32; 4]) -> Self {
        let (width, height) = (r - x, b - y);
        let mut bits = [0u64; 4];
        for j in 0..16 {
            for i in 0..16 {
                let u = x + (2 * i + 1) * width / 32;
                let v = y + (2 * j + 1) * height / 32;
                if gray.get_pixel(u, v)[0] < 155 {
                    bits[(j / 4) as usize] |= 1 << (j % 4 * 16 + i);
                }
            }
        }
        Self {
            bits,
            height,
            aspect: width as f32 / height as f32,
        }
    }

    fn distance(self, other: Self) -> f32 {
        let height =
            self.height.abs_diff(other.height) as f32 / self.height.max(other.height) as f32;
        let aspect = (self.aspect - other.aspect).abs() / self.aspect.max(other.aspect);
        if height > 0.30 || aspect > 0.40 {
            return f32::INFINITY;
        }
        let diff: u32 = self
            .bits
            .iter()
            .zip(other.bits)
            .map(|(a, b)| (a ^ b).count_ones())
            .sum();
        diff as f32 / 256.0 + 0.15 * (height + aspect)
    }
}

struct Piece {
    rect: [u32; 4],
    shape: Shape,
}

// Project the original ink into columns. Only isolated specks can be
// discarded. A short horizontal run may be a sign and stays in the crop.
fn pieces(gray: &GrayImage, [l, t, r, b]: [u32; 4]) -> Option<Vec<Piece>> {
    let h = b - t;
    if !(10..=96).contains(&h) || l >= r || r - l > 12 * h {
        return None;
    }
    let mut cols = vec![(b, t, 0u32); (r - l) as usize];
    for y in t..b {
        let start = (y * gray.width() + l) as usize;
        for (col, &v) in cols
            .iter_mut()
            .zip(&gray.as_raw()[start..start + (r - l) as usize])
        {
            if v < 155 {
                col.0 = col.0.min(y);
                col.1 = col.1.max(y + 1);
                col.2 += 1;
            }
        }
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < cols.len() {
        if cols[i].2 == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < cols.len() && cols[i].2 != 0 {
            i += 1;
        }
        if i - start == 1 && cols[start].2 <= 2 && h >= 14 {
            // A low dot might be a decimal point, including at either
            // end of a tightly cropped amount. Apply this to examples too.
            if cols[start].0 >= t + h / 2 {
                return None;
            }
            continue;
        }
        let mut run = start;
        while run < i {
            let mut end = i;
            let height = |a: usize, z: usize| {
                let top = cols[a..z].iter().map(|c| c.0).min().unwrap();
                let bottom = cols[a..z].iter().map(|c| c.1).max().unwrap();
                (top, bottom)
            };
            let (top, bottom) = height(run, i);
            let size = (bottom - top) as usize;
            // For joined digits use a low-ink seam near one digit width.
            // The proposed OCR text never determines a cut or a label.
            if i - run > size && size >= 9 {
                let lo = run + size * 2 / 5;
                let hi = (run + size * 4 / 5).min(i - 1);
                let bridges = |j: usize| {
                    (top..bottom)
                        .filter(|&y| {
                            let at = (y * gray.width() + l) as usize + j;
                            gray.as_raw()[at - 1] < 155 && gray.as_raw()[at] < 155
                        })
                        .count()
                };
                end = (lo..=hi)
                    .min_by_key(|&j| 3 * bridges(j) + (5 * (j - run)).abs_diff(3 * size))?;
                if bridges(end) * 3 > size {
                    return None;
                }
            }
            let (y, d) = height(run, end);
            let rect = [l + run as u32, y, l + end as u32, d];
            if out.len() >= MAX_LEN {
                return None;
            }
            out.push(Piece {
                rect,
                shape: Shape::read(gray, rect),
            });
            run = end;
        }
    }
    let body = out.iter().map(|p| p.shape.height).max()?;
    if body < 9
        || out
            .windows(2)
            .any(|p| (p[1].rect[0] - p[0].rect[2]) * 4 > body * 3)
    {
        return None;
    }
    Some(out)
}

struct Sample {
    shape: Shape,
    example: [usize; 2],
}

type Bank = [Vec<Sample>; 12];

fn bank(gray: &GrayImage, page: &PageInput, cells: &[Cell]) -> Bank {
    collect_bank(gray, page, cells, |_, _| {})
}

// The optical study records the exact source boxes for alternative features.
// Ordinary review needs no copy of the training material.
fn collect_bank(
    gray: &GrayImage,
    page: &PageInput,
    cells: &[Cell],
    mut record: impl FnMut(usize, &[Piece]),
) -> Bank {
    let mut set: Bank = std::array::from_fn(|_| Vec::new());
    for (id, c) in cells.iter().enumerate() {
        if c.warning.is_some() {
            continue;
        }
        let [i] = c.words.as_slice() else {
            continue;
        };
        let word = &page.words[*i];
        if word.confidence < 0.85 || !plain(&word.text) {
            continue;
        }
        // Limit training to the word's horizontal extent with a small
        // margin. A full cell can include a rule or a distant annotation.
        let Some([l, t, r, b]) = c.ink else {
            continue;
        };
        let sx = gray.width() as f32 / page.width;
        let l = l.max(((word.bbox.x * sx) as u32).saturating_sub(2));
        let r = r.min(((word.bbox.right() * sx).ceil() as u32).saturating_add(2));
        let Some(parts) = pieces(gray, [l, t, r, b]) else {
            continue;
        };
        let height = parts.iter().map(|p| p.shape.height).max().unwrap();
        if parts.len() != word.text.len()
            || parts.iter().zip(word.text.bytes()).any(|(p, ch)| {
                if ch.is_ascii_digit() {
                    p.shape.height * 4 < height * 3
                } else {
                    p.shape.height * 5 > height * 3
                }
            })
        {
            continue;
        }
        record(id, &parts);
        for (k, (p, ch)) in parts.iter().zip(word.text.bytes()).enumerate() {
            let label = ALPHABET.iter().position(|&b| b == ch).unwrap();
            set[label].push(Sample {
                shape: p.shape,
                example: [id, k],
            });
        }
    }
    set
}

pub(super) fn different(a: &Cell, b: &Cell) -> bool {
    (a.group != b.group || a.row != b.row) && (a.rect[3] <= b.rect[1] || b.rect[3] <= a.rect[1])
}

// One good exemplar alone is insufficient. Look for the same reading
// on a second distinct row and compare against the closest competing class.
fn identify(set: &Bank, cells: &[Cell], target: &Cell, p: &Piece) -> Option<(u8, GlyphMatch)> {
    let mut best = f32::INFINITY;
    let mut rival = f32::INFINITY;
    let mut winner = None;
    let mut classes = 0;
    // Apply the cap after excluding the target row, so its characters
    // cannot displace competing evidence.
    let eligible = |s: &&Sample| different(target, &cells[s.example[0]]);
    for (label, samples) in set.iter().enumerate() {
        let mut distance = f32::INFINITY;
        let mut which = None;
        let mut pool = samples.iter().filter(eligible).take(128).peekable();
        if label < 10 && pool.peek().is_some() {
            classes += 1;
        }
        for s in pool {
            let d = p.shape.distance(s.shape);
            if d < distance {
                distance = d;
                which = Some(s);
            }
        }
        if distance < best {
            rival = best;
            best = distance;
            winner = Some((label, which?));
        } else {
            rival = rival.min(distance);
        }
    }
    let (label, first) = winner?;
    if classes < 8 || best > 0.23 || rival - best < 0.035 {
        return None;
    }
    let mut second = None;
    let mut limit = (rival - 0.01).min(0.27);
    for s in set[label].iter().filter(eligible).take(128) {
        let c = &cells[s.example[0]];
        if different(&cells[first.example[0]], c) {
            let d = p.shape.distance(s.shape);
            if d < limit {
                limit = d;
                second = Some(s);
            }
        }
    }
    Some((
        ALPHABET[label],
        GlyphMatch {
            rect: p.rect,
            examples: [first.example, second?.example],
        },
    ))
}

// Keep a confident conflicting page-local digit as a veto on the
// separate group check, even if the two crop readings agree.
pub(super) fn conflict_detector<'a>(
    gray: &'a GrayImage,
    page: &'a PageInput,
    cells: &'a [Cell],
) -> impl FnMut(&Cell, &str) -> bool + 'a {
    let mut set = None;
    move |cell, text| {
        let Some(parts) = cell.ink.and_then(|rect| pieces(gray, rect)) else {
            return false;
        };
        if parts.len() != text.len() {
            return false;
        }
        let set = set.get_or_insert_with(|| bank(gray, page, cells));
        parts.iter().zip(text.bytes()).any(|(part, ch)| {
            identify(set, cells, cell, part).is_some_and(|(label, _)| label != ch)
        })
    }
}

// A stray character straddling the measured boundary can itself be
// the rule. Require a continuous stroke extending beyond the cell.
// Never trim parentheses, signs or currency marks.
fn edge_rule(gray: &GrayImage, c: &Cell, page: &PageInput, text: &str, old: &str) -> bool {
    let [l, t, r, d] = c.rect;
    let rule = |s: &str| matches!(s, "|" | "{" | "}" | "[" | "]");
    let (mark, edge) = if old.strip_suffix(text).is_some_and(rule) {
        (&page.words[c.words[0]], l.saturating_sub(3))
    } else if old.strip_prefix(text).is_some_and(rule) {
        (&page.words[*c.words.last().unwrap()], r + 2)
    } else {
        return false;
    };
    let scale = gray.width() as f32 / page.width;
    if mark.bbox.x * scale > edge as f32 || mark.bbox.right() * scale < edge as f32 {
        return false;
    }
    let pad = (d - t) / 3;
    let top = t.saturating_sub(pad);
    let bottom = (d + pad).min(gray.height());
    (edge.saturating_sub(1)..(edge + 2).min(gray.width())).any(|x| {
        (top..bottom)
            .filter(|&y| gray.get_pixel(x, y)[0] < 155)
            .count()
            * 10
            >= 9 * (bottom - top) as usize
    })
}

fn hold(
    gray: &GrayImage,
    c: &Cell,
    page: &PageInput,
    cells: &[Cell],
    text: &str,
    old: &str,
) -> Option<Hold> {
    if old.is_empty() {
        return (!supported(c, text, cells, page)).then_some(Hold::Column);
    }
    if edge_rule(gray, c, page, text, old) {
        return None;
    }
    let marks = punctuation(old);
    if !plain(old) || marks != punctuation(text) || (!marks.is_empty() && old.len() != text.len()) {
        return Some(Hold::Original);
    }
    c.words
        .iter()
        .all(|&i| page.words[i].confidence >= 0.80)
        .then_some(Hold::Confidence)
}

pub(super) fn check(gray: &GrayImage, page: &PageInput, cells: &[Cell]) -> Vec<PageMatch> {
    let mut result = Vec::new();
    let mut set = None;
    for (id, c) in cells.iter().enumerate() {
        let [a, b] = c.readings.as_slice() else {
            continue;
        };
        let text = a.text.as_str();
        if c.warning.is_some()
            || c.proposal.is_some()
            || text != b.text
            || !plain(text)
            || a.confidence.max(b.confidence) < 0.65
        {
            continue;
        }
        let old = prior(c, page);
        if text == old
            || old.contains(['+', '-', '−', '–', '\u{2014}', '(', ')', '$', '£', '€', '%'])
        {
            continue;
        }
        let Some(parts) = c.ink.and_then(|rect| pieces(gray, rect)) else {
            continue;
        };
        if parts.len() != text.len() {
            continue;
        }
        let set = set.get_or_insert_with(|| bank(gray, page, cells));
        // Preserve alignment even if one digit has insufficient witnesses.
        // A conflicting visual classification discards the entire trace.
        let glyphs: Option<Vec<_>> = parts
            .iter()
            .zip(text.bytes())
            .map(|(p, expected)| match identify(set, cells, c, p) {
                Some((ch, paired)) if ch == expected => Some(Some(paired)),
                Some(_) => None,
                None => Some(None),
            })
            .collect();
        let Some(glyphs) = glyphs else {
            continue;
        };
        let supported_digits = glyphs
            .iter()
            .zip(text.bytes())
            .filter(|(s, ch)| s.is_some() && ch.is_ascii_digit())
            .count();
        let complete = glyphs.iter().all(Option::is_some);
        if !complete && (supported_digits < 2 || supported_digits * 2 < parts.len()) {
            continue;
        }
        let held = hold(gray, c, page, cells, text, &old)
            .or_else(|| (!complete).then_some(Hold::Incomplete));
        result.push(PageMatch {
            cell: id,
            text: held.is_none().then(|| text.to_owned()),
            held,
            glyphs,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::ruled::Reading;
    use image::Luma;
    use librarian_core::layout::{Origin, Rect, Word};

    #[test]
    fn a_faint_dot_at_either_crop_edge_can_change_the_scale() {
        let mut gray = GrayImage::from_pixel(16, 20, Luma([255]));
        for y in 0..20 {
            for x in 3..13 {
                gray.put_pixel(x, y, Luma([0]));
            }
        }
        let crop = [0, 0, 16, 20];
        assert_eq!(pieces(&gray, crop).unwrap().len(), 1);
        for x in [0, 15] {
            gray.put_pixel(x, 18, Luma([0]));
            assert!(pieces(&gray, crop).is_none());
            gray.put_pixel(x, 18, Luma([255]));
        }
    }

    #[test]
    fn two_rereads_cannot_supply_their_own_examples_or_erase_a_sign() {
        let mut gray = GrayImage::from_pixel(200, 120, Luma([255]));
        let mut page = PageInput {
            width: 200.,
            height: 120.,
            ..Default::default()
        };
        let mut cells = Vec::new();
        // Two reference rows of seven-segment numerals and a target zero.
        let masks = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
        for row in 0..3 {
            for (col, mask) in masks.into_iter().enumerate() {
                if row == 2 && col > 0 {
                    break;
                }
                let (x, y) = (col as u32 * 20 + 2, row as u32 * 40 + 3);
                let segments = [
                    (0, 0, 12, 2),
                    (10, 0, 12, 11),
                    (10, 10, 12, 21),
                    (0, 19, 12, 21),
                    (0, 10, 2, 21),
                    (0, 0, 2, 11),
                    (0, 9, 12, 11),
                ];
                for (bit, (u, v, r, b)) in segments.into_iter().enumerate() {
                    if mask & (1 << bit) != 0 {
                        for a in u..r {
                            for d in v..b {
                                gray.put_pixel(x + a, y + d, Luma([0]));
                            }
                        }
                    }
                }
                let mut cell = Cell {
                    warning: None,
                    group: 0,
                    row,
                    col,
                    rect: [x, y, x + 12, y + 21],
                    ink: Some([x, y, x + 12, y + 21]),
                    words: vec![],
                    attempted: row == 2,
                    readings: vec![],
                    proposal: None,
                };
                if row == 2 {
                    for _ in 0..2 {
                        cell.readings.push(Reading {
                            text: "0".into(),
                            confidence: 0.90,
                            covered: false,
                        });
                    }
                } else {
                    cell.words.push(page.words.len());
                    page.words.push(Word {
                        text: col.to_string(),
                        origin: Origin::Ocr,
                        confidence: 0.95,
                        bbox: Rect::new(x as f32, y as f32, 12., 21.),
                        ..Default::default()
                    });
                }
                cells.push(cell);
            }
        }
        assert_eq!(
            check(&gray, &page, &cells)[0].glyphs[0]
                .as_ref()
                .unwrap()
                .examples,
            [[0, 0], [10, 0]]
        );
        cells[20].warning = Some(super::super::Warning::RaisedDigit);
        assert!(check(&gray, &page, &cells).is_empty());
        cells[20].warning = None;
        cells[10].warning = Some(super::super::Warning::FaintMark);
        assert!(check(&gray, &page, &cells).is_empty());
        cells[10].warning = None;
        cells[10].row = 0;
        assert!(check(&gray, &page, &cells).is_empty());
        cells[10].row = 1;
        for reading in &mut cells[20].readings {
            reading.text = "8".into();
        }
        assert!(check(&gray, &page, &cells).is_empty());
        for reading in &mut cells[20].readings {
            reading.text = "0".into();
        }
        cells[20].words.push(page.words.len());
        page.words.push(Word {
            text: "-0".into(),
            origin: Origin::Ocr,
            confidence: 0.2,
            ..Default::default()
        });
        assert!(check(&gray, &page, &cells).is_empty());

        // Even complete glyph evidence cannot clear an original warning.
        for (old, expected) in [("0.0", Hold::Original), ("8", Hold::Confidence)] {
            let word = page.words.last_mut().unwrap();
            word.text = old.into();
            word.confidence = 0.99;
            let results = check(&gray, &page, &cells);
            let item = &results[0];
            assert!(item.text.is_none() && item.glyphs.iter().all(Option::is_some));
            assert_eq!(item.held, Some(expected));
        }
    }
}
