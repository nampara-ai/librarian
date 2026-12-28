//! Read-only second look at the interiors of printed numeric tables.
//! Cell boundaries come from the original raster. Word indices always
//! address the unchanged first reading. A proposal needs human review.
mod digits;
mod grid;
mod groups;
mod marks;
mod strips;
use anyhow::{Result, ensure};
pub use digits::touching::{
    TouchCheck, TouchConflict, TouchSpan, WindowPair, WindowSource, WindowStudy,
};
pub use digits::{GlyphMatch, Hold, PageMatch};
pub use groups::{GroupCheck, GroupPart};
use image::GrayImage;
use librarian_core::layout::{Origin, PageInput};
use serde::Serialize;
use std::collections::BTreeSet;

/// Pixel evidence that prevents a new reading. Never remove the mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Warning {
    RaisedDigit,
    FaintMark,
    UnaccountedMark,
}

#[derive(Debug, Serialize)]
pub struct Cell {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<Warning>,
    pub group: usize,
    pub row: usize,
    pub col: usize,
    /// Left, top, exclusive right, exclusive bottom in input pixels.
    pub rect: [u32; 4],
    pub ink: Option<[u32; 4]>,
    pub words: Vec<usize>,
    pub attempted: bool,
    pub readings: Vec<Reading>,
    pub proposal: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Reading {
    pub text: String,
    pub confidence: f32,
    pub covered: bool,
}

// Validate spelling without assigning a locale or converting units.
fn amount(text: &str) -> bool {
    let body = if let Some(body) = text.strip_prefix('(') {
        let Some(body) = body.strip_suffix(')') else {
            return false;
        };
        body
    } else {
        text.strip_prefix(['+', '-', '−']).unwrap_or(text)
    };
    let digits = if let Some(body) = body.strip_prefix(['$', '£', '€']) {
        body
    } else {
        body.strip_suffix('%').unwrap_or(body)
    };
    digits
        .split([',', '.'])
        .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
}

fn numeric(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || "-+−$£€%,.()".contains(c))
}

/// Return interior cells in reading order. The edge columns of an
/// open-sided table have no observed outer boundary and stay out.
pub fn locate(gray: &GrayImage, page: &PageInput) -> Result<Vec<Cell>> {
    ensure!(
        page.width.is_finite() && page.height.is_finite() && page.width > 0. && page.height > 0.,
        "Invalid page dimensions"
    );
    ensure!(
        page.words.len() <= 20_000
            && page
                .words
                .iter()
                .all(|w| w.origin == Origin::Ocr && w.bbox.finite()),
        "Expected a single upright OCR image"
    );
    ensure!(
        gray.width().max(gray.height()) <= 12000
            && u64::from(gray.width()) * u64::from(gray.height()) <= 40_000_000,
        "Image too large for ruled review"
    );
    let (sx, sy) = (
        gray.width() as f32 / page.width,
        gray.height() as f32 / page.height,
    );
    ensure!(
        (sx / sy - 1.).abs() <= 0.01,
        "Image and layout have different proportions"
    );
    let mut ids: Vec<usize> = page
        .words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| (w.excluded.is_none() && !w.rotated).then_some(i))
        .collect();
    let x = |i: usize| page.words[i].bbox.cx() * sx;
    let y = |i: usize| page.words[i].bbox.cy() * sy;
    ids.sort_by(|&i, &j| y(i).total_cmp(&y(j)));
    let mut cells = vec![];
    let mut claimed = BTreeSet::new();
    for (group, bands) in grid::locate(gray).into_iter().enumerate() {
        let mut anchors = BTreeSet::new();
        let mut cols = BTreeSet::new();
        let mut part = Vec::new();
        for b in bands {
            let [l, t, r, d] = b.rect.map(|a| a as f32);
            let at = ids.partition_point(|&i| y(i) < t);
            let mut words = ids[at..]
                .iter()
                .copied()
                .take_while(|&i| y(i) < d)
                .filter(|&i| x(i) >= l && x(i) < r)
                .collect::<Vec<_>>();
            words.sort_by(|&i, &j| x(i).total_cmp(&x(j)));
            if words.iter().any(|&i| numeric(&page.words[i].text)) {
                anchors.insert(b.row);
                cols.insert(b.col);
            }
            part.push(Cell {
                warning: None,
                group,
                row: b.row,
                col: b.col,
                rect: b.rect,
                ink: b.ink,
                words,
                attempted: false,
                readings: vec![],
                proposal: None,
            });
        }
        if anchors.len() >= 3 && cols.len() >= 2 && cells.len() + part.len() <= 5000 {
            // Two intersecting panels cannot claim the same observations.
            let mut ids = BTreeSet::new();
            if part
                .iter()
                .flat_map(|c| &c.words)
                .all(|&i| !claimed.contains(&i) && ids.insert(i))
            {
                claimed.extend(ids);
                cells.extend(part);
            }
        }
    }
    Ok(cells)
}

fn prior(c: &Cell, page: &PageInput) -> String {
    c.words
        .iter()
        .map(|&i| page.words[i].text.as_str())
        .collect()
}

// Check both the original (a possible training label) and a new
// agreement. A box can cover punctuation that the text omits entirely.
fn warning(gray: &GrayImage, c: &Cell, page: &PageInput) -> Option<Warning> {
    let ink = c.ink?;
    let bare = |s: &str| !s.is_empty() && s.bytes().all(|v| v.is_ascii_digit());
    let digits = matches!(&c.readings[..], [a, b] if a.text == b.text && bare(&a.text))
        || (!c.words.is_empty() && c.words.iter().all(|&i| bare(&page.words[i].text)));
    marks::inspect(gray, c.rect, ink, digits)
}

fn eligible(c: &Cell, page: &PageInput, gray: &GrayImage) -> bool {
    let Some([l, t, r, b]) = c.ink else {
        return false;
    };
    let [x, y, u, v] = c.rect;
    let h = b - t;
    if h < 6 || r - l > 12 * h || u - x > 18 * (v - y) || (v - y) > h * 3 {
        return false;
    }
    // A wide blank within one crop can mean a missing divider.
    // A recognizer may concatenate digits across that gap.
    let mut gap = 0;
    for x in l..r {
        if (t..b).any(|y| gray.get_pixel(x, y)[0] < 155) {
            gap = 0;
        } else {
            gap += 1;
            if gap >= h {
                return false;
            }
        }
    }
    let scale = gray.width() as f32 / page.width;
    if c.words.is_empty() {
        return true;
    }
    if c.words.len() > 6 {
        return false;
    }
    let text = prior(c, page);
    if text.chars().filter(|ch| ch.is_alphabetic()).count() > 2 {
        return false;
    }
    let left = page.words[c.words[0]].bbox.x * scale;
    let right = page.words[*c.words.last().unwrap()].bbox.right() * scale;
    !numeric(&text)
        || c.words.iter().any(|&i| page.words[i].confidence < 0.80)
        || left - l as f32 > 0.4 * h as f32
        || r as f32 - right > 0.4 * h as f32
}

// Two views of one crop can agree on a wrong decimal point. A new
// separator needs independent support from the original column. Keep
// its literal glyph and its position from the rightmost digit.
fn punctuation(s: &str) -> Vec<(usize, char)> {
    let mut digits = 0;
    let mut result = Vec::new();
    for ch in s.chars().rev() {
        if ch.is_ascii_digit() {
            digits += 1;
        } else if matches!(ch, '.' | ',') {
            result.push((digits, ch));
        }
    }
    result
}

fn supported(c: &Cell, text: &str, cells: &[Cell], page: &PageInput) -> bool {
    let pattern = punctuation(text);
    if pattern.is_empty() && text.bytes().filter(u8::is_ascii_digit).count() < 4 {
        return true;
    }
    let mut matches = 0;
    for other in cells
        .iter()
        .filter(|o| o.group == c.group && o.col == c.col && o.row != c.row)
    {
        let peer = prior(other, page);
        if !amount(&peer) || other.words.iter().any(|&i| page.words[i].confidence < 0.8) {
            continue;
        }
        let observed = punctuation(&peer);
        if observed.is_empty() && peer.bytes().filter(u8::is_ascii_digit).count() < 4 {
            continue;
        }
        if observed != pattern {
            return false;
        }
        // Preserve a contradictory pattern as a veto. A warned
        // amount cannot supply one of the three affirmative votes.
        matches += usize::from(other.warning.is_none());
    }
    matches >= 3
}

fn propose(c: &Cell, cells: &[Cell], page: &PageInput) -> Option<String> {
    let [a, b] = c.readings.as_slice() else {
        return None;
    };
    if c.warning.is_some()
        || a.text != b.text
        || !a.covered
        || !b.covered
        || a.confidence.min(b.confidence) < 0.65
        || !amount(&a.text)
    {
        return None;
    }
    let old = prior(c, page);
    if old == a.text {
        return None;
    }
    // Preserve mark positions as well as their order. A digit-only
    // proposal must never drop a sign already in the source.
    let shape = |s: &str| {
        s.chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect::<String>()
    };
    if old.is_empty() {
        if !supported(c, &a.text, cells, page) {
            return None;
        }
    } else if (old.chars().any(|c| !c.is_ascii_digit())
        || a.text.chars().any(|c| !c.is_ascii_digit()))
        && shape(&old) != shape(&a.text)
    {
        return None;
    }
    Some(a.text.clone())
}

/// Review at most 256 occupied cells per page, prioritizing omissions.
/// The two observations use the same engine and are correlated.
pub fn review(gray: &GrayImage, page: &PageInput, language: &str) -> Result<Vec<Cell>> {
    collect(gray, page, language, strips::Mode::Mixed)
}

fn collect(
    gray: &GrayImage,
    page: &PageInput,
    language: &str,
    mode: strips::Mode,
) -> Result<Vec<Cell>> {
    let mut cells = locate(gray, page)?;
    let mut queue: Vec<_> = cells
        .iter()
        .enumerate()
        .filter_map(|(i, c)| eligible(c, page, gray).then_some(i))
        .collect();
    queue.sort_by_key(|&i| !cells[i].words.is_empty());
    queue.truncate(256);
    for batch in queue.chunks(64) {
        strips::read(gray, &mut cells, batch, language, mode)?;
        for &i in batch {
            cells[i].attempted = true;
        }
    }
    // Finish all warnings before consulting any other row for support.
    for c in &mut cells {
        c.warning = warning(gray, c, page);
    }
    for i in queue {
        cells[i].proposal = propose(&cells[i], &cells, page);
    }
    Ok(cells)
}

/// Add independent, page-local visual evidence for withheld rereads.
/// The two paths share the same pixel warnings. No original words change.
/// Match indices address the returned cells. All matches need human review.
pub fn review_with_digits(
    gray: &GrayImage,
    page: &PageInput,
    language: &str,
) -> Result<(Vec<Cell>, Vec<PageMatch>)> {
    let cells = review(gray, page, language)?;
    let matches = digits::check(gray, page, &cells);
    Ok((cells, matches))
}

/// Check each printed group separately for an originally empty cell.
/// Returns the unchanged default review plus a separate, bounded audit.
/// Only the checks with text offer an additional reading for inspection.
pub fn review_with_groups(
    gray: &GrayImage,
    page: &PageInput,
    language: &str,
) -> Result<(Vec<Cell>, Vec<PageMatch>, Vec<GroupCheck>)> {
    let (cells, matches) = review_with_digits(gray, page, language)?;
    let checks = groups::review(gray, page, &cells, &matches, language)?;
    Ok((cells, matches, checks))
}

/// Flag conflicting digit evidence in ordinary proposals. The original
/// review stays intact. Uses the same OCR calls as review_with_digits.
pub fn review_with_touching(
    gray: &GrayImage,
    page: &PageInput,
    language: &str,
) -> Result<(Vec<Cell>, Vec<PageMatch>, Vec<TouchCheck>)> {
    let (cells, matches) = review_with_digits(gray, page, language)?;
    let checks = digits::touching::check(gray, page, &cells);
    Ok((cells, matches, checks))
}

/// Compare the two ways of reading ink in the same cells, including
/// cells without a proposal. Preserve all primary evidence for scoring.
pub fn review_window_study(
    gray: &GrayImage,
    page: &PageInput,
    language: &str,
) -> Result<(Vec<Cell>, Vec<PageMatch>, WindowStudy)> {
    let (cells, matches) = review_with_digits(gray, page, language)?;
    let study = digits::touching::study(gray, page, &cells);
    Ok((cells, matches, study))
}

/// Experimental comparison using separate thresholds for each crop.
/// The sheet layout, OCR budget and warning rules match the default review.
pub fn review_with_local_thresholds(
    gray: &GrayImage,
    page: &PageInput,
    language: &str,
) -> Result<(Vec<Cell>, Vec<PageMatch>)> {
    let cells = collect(gray, page, language, strips::Mode::Local)?;
    let matches = digits::check(gray, page, &cells);
    Ok((cells, matches))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;
    use librarian_core::layout::{Rect, Word};

    #[test]
    fn missing_amount_behind_a_broken_rule_needs_matching_printed_separators() {
        let mut gray = GrayImage::from_pixel(300, 240, Luma([255]));
        let mut page = PageInput {
            width: 300.,
            height: 240.,
            ..Default::default()
        };
        for x in [30, 90, 150, 210, 270] {
            for y in 0..240 {
                if x != 150 || !(80..160).contains(&y) {
                    gray.put_pixel(x, y, Luma([0]));
                }
            }
        }
        for row in 0..6 {
            for col in 0..4 {
                let (x, y) = (50 + col * 60, 14 + row * 36);
                for i in x..x + 20 {
                    for j in y..y + 12 {
                        gray.put_pixel(i, j, Luma([0]));
                    }
                }
                if (row, col) != (2, 1) {
                    page.words.push(Word {
                        bbox: Rect::new(x as f32, y as f32, 20., 12.),
                        text: "3,456".to_owned(),
                        confidence: 0.95,
                        origin: Origin::Ocr,
                        ..Default::default()
                    });
                }
            }
        }
        let mut cells = locate(&gray, &page).unwrap();
        assert_eq!(cells.len(), 24);
        let target = cells.iter().position(|c| (c.row, c.col) == (2, 1)).unwrap();
        assert!(cells[target].words.is_empty());
        assert_eq!(cells[target].ink, Some([110, 86, 130, 98]));
        assert_eq!(cells[target + 1].words, [9]);
        assert!(eligible(&cells[target], &page, &gray));
        let both = |s: &str| {
            (0..2)
                .map(|_| Reading {
                    text: s.to_owned(),
                    confidence: 0.95,
                    covered: true,
                })
                .collect::<Vec<_>>()
        };
        cells[target].readings = both("1.278");
        assert!(propose(&cells[target], &cells, &page).is_none());
        cells[target].readings = both("1,278");
        assert_eq!(
            propose(&cells[target], &cells, &page).as_deref(),
            Some("1,278")
        );
        let mut suspect = cells
            .iter()
            .enumerate()
            .filter(|(i, c)| *i != target && c.col == 1)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        while suspect.len() > 2 {
            cells[suspect.pop().unwrap()].warning = Some(Warning::RaisedDigit);
        }
        assert!(propose(&cells[target], &cells, &page).is_none());
        for c in &mut cells {
            c.warning = None;
        }
        for warning in [Warning::RaisedDigit, Warning::FaintMark] {
            cells[target].warning = Some(warning);
            assert!(propose(&cells[target], &cells, &page).is_none());
        }
        cells[target].warning = None;
        cells[target].readings[1].covered = false;
        assert!(propose(&cells[target], &cells, &page).is_none());
        cells[0].readings = both("34,56");
        assert!(propose(&cells[0], &cells, &page).is_none());

        // With no measured divider, keep the two sides apart even when
        // the original OCR still has numbers on each side of the gap.
        for y in 0..240 {
            gray.put_pixel(150, y, Luma([255]));
        }
        assert!(locate(&gray, &page).unwrap().is_empty());
    }
}
