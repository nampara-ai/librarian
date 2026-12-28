//! Challenge ordinary proposals using touching digit runs. Window placement
//! uses only pixels and widths of first-pass examples from other rows.
use super::{Bank, Cell, GlyphMatch, Piece, Shape, bank, different, identify, pieces, plain};
use image::GrayImage;
use librarian_core::layout::PageInput;
use serde::Serialize;

type Rect = [u32; 4];

/// One uninterrupted run of occupied columns. A wide run can contain
/// several glyphs. Its pitch is the median printed width in other rows.
#[derive(Debug, Serialize)]
pub struct TouchSpan {
    pub rect: Rect,
    pub slots: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<u32>,
}

/// A contradictory pair of votes must have a comparable example of
/// the proposed digit. The index pair selects an original cell and byte.
#[derive(Debug, Serialize)]
pub struct TouchConflict {
    pub position: usize,
    pub proposed_example: [usize; 2],
}

/// Positions index the unchanged ASCII proposal, including punctuation.
/// A missing vote is an abstention. No check supplies replacement text.
#[derive(Debug, Serialize)]
pub struct TouchCheck {
    pub cell: usize,
    pub prior_count_matches: bool,
    pub spans: Vec<TouchSpan>,
    pub glyphs: Vec<Option<GlyphMatch>>,
    pub conflicts: Vec<TouchConflict>,
}

fn pitch(set: &Bank, cells: &[Cell], target: &Cell, h: u32) -> Option<u32> {
    let mut widths = Vec::new();
    let mut classes = 0;
    for samples in &set[..10] {
        let before = widths.len();
        for sample in samples
            .iter()
            .filter(|s| different(target, &cells[s.example[0]]))
            .take(128)
        {
            let shape = sample.shape;
            if shape.height.abs_diff(h) * 5 <= h {
                widths.push((shape.aspect * shape.height as f32).round() as u32);
            }
        }
        classes += usize::from(widths.len() > before);
    }
    if classes < 8 {
        return None;
    }
    let mid = widths.len() / 2;
    Some(*widths.select_nth_unstable(mid).1)
}

fn length(width: u32, pitch: u32) -> Option<u32> {
    if pitch == 0 {
        return None;
    }
    let slots = (width + pitch / 2) / pitch;
    ((2..=4).contains(&slots) && width.abs_diff(slots * pitch) * 3 <= pitch).then_some(slots)
}

fn tight(gray: &GrayImage, [l, t, r, b]: Rect) -> Option<Rect> {
    let ink = |y: &u32| (l..r).any(|x| gray.get_pixel(x, *y)[0] < 155);
    Some([l, (t..b).find(ink)?, r, (t..b).rfind(ink)? + 1])
}

// A run that lacks a safe vertical cut can still have a stable width.
// Never request a particular number of slots from the OCR answer.
fn windows(
    gray: &GrayImage,
    ink: Rect,
    estimate: impl Fn(u32) -> Option<u32>,
) -> Option<(Vec<TouchSpan>, Vec<Piece>)> {
    let [l, t, r, b] = ink;
    let h = b - t;
    if !(10..=96).contains(&h) || r - l > 12 * h {
        return None;
    }
    let mut spans = Vec::new();
    let mut parts = Vec::new();
    let mut x = l;
    let mut last = l;
    while x < r {
        let start = x;
        while x < r && (t..b).any(|y| gray.get_pixel(x, y)[0] < 155) {
            x += 1;
        }
        if start == x {
            x += 1;
            continue;
        }
        if (start - last) * 4 > 3 * h {
            return None;
        }
        last = x;
        let rect = tight(gray, [start, t, x, b])?;
        let height = rect[3] - rect[1];
        let width = x - start;
        let (slots, pitch) = if width > height && height >= 9 {
            let p = estimate(height)?;
            (length(width, p)?, Some(p))
        } else {
            (1, None)
        };
        if parts.len() + slots as usize > super::MAX_LEN {
            return None;
        }
        let edge = |j| start + (width * j + slots / 2) / slots;
        for j in 0..slots {
            let rect = tight(gray, [edge(j), t, edge(j + 1), b])?;
            parts.push(Piece {
                rect,
                shape: Shape::read(gray, rect),
            });
        }
        spans.push(TouchSpan { rect, slots, pitch });
    }
    (parts.len() > spans.len()).then_some((spans, parts))
}

fn inspect(
    gray: &GrayImage,
    set: &Bank,
    cells: &[Cell],
    cell: usize,
    text: &str,
) -> Option<TouchCheck> {
    let c = &cells[cell];
    let ink = c.ink?;
    let (spans, parts) = windows(gray, ink, |h| pitch(set, cells, c, h))?;
    let height = parts.iter().map(|p| p.shape.height).max()?;
    if parts.len() != text.len() || height < 9 {
        return None;
    }
    let mut conflicts = Vec::new();
    let mut glyphs = Vec::new();
    for (k, (piece, ch)) in parts.iter().zip(text.bytes()).enumerate() {
        let h = piece.shape.height;
        if !ch.is_ascii_digit() {
            if h * 3 > height * 2 {
                return None;
            }
            glyphs.push(None);
            continue;
        }
        if 4 * h < 3 * height {
            return None;
        }
        let vote = identify(set, cells, c, piece).filter(|(label, _)| label.is_ascii_digit());
        if let Some((label, evidence)) = vote {
            if ch != label {
                let reference = set[usize::from(ch - b'0')]
                    .iter()
                    .filter(|s| different(c, &cells[s.example[0]]))
                    .take(128)
                    .map(|s| (piece.shape.distance(s.shape), s.example))
                    .filter(|(d, _)| d.is_finite())
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                let Some((_, proposed_example)) = reference else {
                    glyphs.push(None);
                    continue;
                };
                conflicts.push(TouchConflict {
                    position: k,
                    proposed_example,
                });
            }
            glyphs.push(Some(evidence));
        } else {
            glyphs.push(None);
        }
    }
    let prior_count_matches = pieces(gray, ink).is_some_and(|p| p.len() == text.len());
    Some(TouchCheck {
        cell,
        prior_count_matches,
        spans,
        glyphs,
        conflicts,
    })
}

pub(crate) fn check(gray: &GrayImage, page: &PageInput, cells: &[Cell]) -> Vec<TouchCheck> {
    let mut set = None;
    cells
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let text = c.proposal.as_deref()?;
            if c.warning.is_some() || !plain(text) {
                return None;
            }
            let set = set.get_or_insert_with(|| bank(gray, page, cells));
            inspect(gray, set, cells, i, text)
        })
        .collect()
}

/// Independent optical evidence for a cell containing a wide run. Both
/// arrays point into original words. Neither arm consults the proposal.
#[derive(Debug, Serialize)]
pub struct WindowPair {
    pub cell: usize,
    pub spans: Vec<TouchSpan>,
    pub cuts: Option<Vec<Option<GlyphMatch>>>,
    pub windows: Vec<Option<GlyphMatch>>,
}

/// Original single-word cell and the exact box for each ASCII position.
#[derive(Debug, Serialize)]
pub struct WindowSource {
    pub cell: usize,
    pub rects: Vec<Rect>,
}

/// Bound the expensive matching step and account for every skipped pair.
#[derive(Debug, Serialize)]
pub struct WindowStudy {
    pub sources: Vec<WindowSource>,
    pub pairs: Vec<WindowPair>,
    pub skipped: usize,
}

pub(crate) fn study(gray: &GrayImage, page: &PageInput, cells: &[Cell]) -> WindowStudy {
    let mut sources = Vec::new();
    let set = super::collect_bank(gray, page, cells, |cell, parts| {
        sources.push(WindowSource {
            cell,
            rects: parts.iter().map(|p| p.rect).collect(),
        });
    });
    let mut pairs = Vec::new();
    let mut skipped = 0;
    for (cell, c) in cells.iter().enumerate() {
        if c.warning.is_some() {
            continue;
        }
        let Some(ink) = c.ink else { continue };
        let Some((spans, parts)) = windows(gray, ink, |h| pitch(&set, cells, c, h)) else {
            continue;
        };
        if parts.iter().all(|p| p.shape.height < 9) {
            continue;
        }
        if pairs.len() >= 1024 {
            skipped += 1;
            continue;
        }
        let votes = |items: &[Piece]| {
            items
                .iter()
                .map(|p| identify(&set, cells, c, p).map(|(_, hit)| hit))
                .collect()
        };
        let cuts = pieces(gray, ink).map(|p| votes(&p));
        pairs.push(WindowPair {
            cell,
            spans,
            cuts,
            windows: votes(&parts),
        });
    }
    WindowStudy {
        sources,
        pairs,
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;
    use librarian_core::layout::{Origin, Rect as BoxRect, Word};

    fn row(i: usize, words: Vec<usize>, width: u32) -> Cell {
        let y = i as u32 * 12;
        Cell {
            warning: None,
            group: 0,
            row: i,
            col: 0,
            rect: [0, y, 18, y + 12],
            ink: Some([1, y + 1, 1 + width, y + 11]),
            words,
            attempted: false,
            readings: vec![],
            proposal: None,
        }
    }

    // Eight distinct test patterns. Every vertical seam crosses ink.
    fn stamp(g: &mut GrayImage, x: u32, y: u32, pattern: u32) {
        for v in 0..10 {
            if v == pattern + 1 {
                continue;
            }
            for u in 0..7 {
                g.put_pixel(x + u, y + v, Luma([0]));
            }
        }
    }

    #[test]
    fn connected_pair_can_dispute_one_digit_without_replacing_it() {
        let mut gray = GrayImage::from_pixel(18, 204, Luma([255]));
        let mut page = PageInput {
            width: 18.,
            height: 204.,
            ..Default::default()
        };
        let mut cells = Vec::new();
        for i in 0..16 {
            let y = i as u32 * 12 + 1;
            stamp(&mut gray, 1, y, i as u32 % 8);
            page.words.push(Word {
                text: (i % 8).to_string(),
                confidence: 0.98,
                origin: Origin::Ocr,
                bbox: BoxRect::new(1., y as f32, 7., 10.),
                ..Default::default()
            });
            cells.push(row(i, vec![i], 7));
        }
        stamp(&mut gray, 1, 193, 2);
        stamp(&mut gray, 8, 193, 7);
        let mut target = row(16, vec![], 14);
        target.attempted = true;
        target.proposal = Some("37".into());
        cells.push(target);
        let evidence = study(&gray, &page, &cells);
        assert_eq!(evidence.skipped, 0);
        assert_eq!(evidence.sources.len(), 16);
        assert_eq!(evidence.sources[2].rects, [[1, 25, 8, 35]]);
        assert_eq!(evidence.pairs.len(), 1);
        let pair = &evidence.pairs[0];
        assert_eq!(pair.cell, 16);
        assert!(pair.cuts.is_none());
        assert_eq!(
            pair.windows[0].as_ref().unwrap().examples,
            [[2, 0], [10, 0]]
        );
        let checks = check(&gray, &page, &cells);
        assert_eq!(checks.len(), 1);
        let c = &checks[0];
        assert!(!c.prior_count_matches);
        assert_eq!(c.conflicts.len(), 1);
        assert_eq!(c.conflicts[0].position, 0);
        assert_eq!(c.conflicts[0].proposed_example, [3, 0]);
        assert_eq!(c.spans[0].slots, 2);
        assert_eq!(c.glyphs[0].as_ref().unwrap().examples, [[2, 0], [10, 0]]);
        assert_eq!(c.glyphs[1].as_ref().unwrap().rect, [8, 193, 15, 203]);
        assert_eq!(cells[16].proposal.as_deref(), Some("37"));
        // Identical pixels, different hypothesis. Votes stay put.
        cells[16].proposal = Some("97".into());
        let unseen = check(&gray, &page, &cells);
        assert!(unseen[0].conflicts.is_empty() && unseen[0].glyphs[0].is_none());
        cells[16].proposal = Some("27".into());
        assert!(check(&gray, &page, &cells)[0].conflicts.is_empty());
        cells[16].proposal = Some("37".into());
        cells[10].row = 16;
        let withheld = check(&gray, &page, &cells);
        assert!(withheld[0].glyphs[0].is_none());
        assert!(withheld[0].conflicts.is_empty());
        cells[10].row = 10;
        cells[10].warning = Some(crate::ocr::ruled::Warning::RaisedDigit);
        assert!(check(&gray, &page, &cells)[0].conflicts.is_empty());
        for value in ["3", "337", "(37)", "-37", "3.7", "3,7"] {
            cells[16].proposal = Some(value.into());
            assert!(check(&gray, &page, &cells).is_empty());
        }
    }

    #[test]
    fn ambiguous_width_missing_calibration_and_stray_marks_abstain() {
        assert_eq!(length(20, 8), None);
        assert_eq!(length(21, 7), Some(3));
        assert_eq!(length(35, 7), None);
        let mut g = GrayImage::from_pixel(30, 12, Luma([255]));
        stamp(&mut g, 1, 1, 4);
        stamp(&mut g, 8, 1, 5);
        assert!(windows(&g, [1, 1, 15, 11], |_| None).is_none());
        assert!(windows(&g, [1, 1, 15, 11], |_| Some(6)).is_some());
        g.put_pixel(26, 9, Luma([0]));
        assert!(windows(&g, [1, 1, 27, 11], |_| Some(7)).is_none());
    }
}
