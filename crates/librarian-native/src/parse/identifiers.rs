//! Protect hidden numeric tokens when the second reading splits a printed
//! connector or mixes one confusable letter into a run of digits.
//! Retain both readings and the source slot. Never manufacture a spelling.
use image::{DynamicImage, GenericImageView};
use librarian_core::layout::{Exclusion, Origin, PageInput, Rect, Word};

// A grid edge may be a segment, so an area intersection misses it.
// Check the actual sampled window and the full printed token, including
// the gaps between hidden slots. A surrounding frame can be harmless.
pub(super) fn clear_sample(page: &PageInput, area: Rect, budget: &mut usize) -> Option<()> {
    if !area.finite()
        || area.w <= 0.
        || area.h <= 0.
        || page.omitted_printable_widgets.unwrap_or(0) > 0
    {
        return None;
    }
    let items = page
        .overlays
        .as_ref()
        .map_or(&[][..], |s| s.items.as_slice());
    for n in [
        page.rules.len(),
        page.frames.len(),
        page.links.len(),
        items.len(),
    ] {
        *budget = budget.checked_sub(n)?;
    }
    let touches = |r: Rect| {
        !r.finite()
            || r.w < 0.
            || r.h < 0.
            || (r.x <= area.right()
                && r.right() >= area.x
                && r.y <= area.bottom()
                && r.bottom() >= area.y)
    };
    if page.rules.iter().any(|r| touches(*r))
        || page.frames.iter().any(|r| {
            touches(*r)
                && !(r.x < area.x
                    && r.right() > area.right()
                    && r.y < area.y
                    && r.bottom() > area.bottom())
        })
        || page.links.iter().any(|l| touches(l.rect))
        || items.iter().any(|item| item.bbox.is_none_or(touches))
    {
        return None;
    }
    Some(())
}

struct Patch {
    rows: Vec<Vec<bool>>,
}

impl Patch {
    fn read(page: &PageInput, image: &DynamicImage, r: Rect, budget: &mut usize) -> Option<Self> {
        let sx = image.width() as f32 / page.width;
        let sy = image.height() as f32 / page.height;
        if !r.finite() || r.x < 0. || r.y < 0. || r.right() > page.width || r.bottom() > page.height
        {
            return None;
        }
        let [x, y, right, bottom] = [
            (r.x * sx).round() as u32,
            (r.y * sy).round() as u32,
            (r.right() * sx).round() as u32,
            (r.bottom() * sy).round() as u32,
        ];
        if !(4..=768).contains(&right.saturating_sub(x))
            || !(6..=128).contains(&bottom.saturating_sub(y))
            || right > image.width()
            || bottom > image.height()
        {
            return None;
        }
        *budget = budget.checked_sub(((right - x) * (bottom - y)) as usize)?;
        let sampled = Rect::from_edges(
            x as f32 / sx,
            y as f32 / sy,
            right as f32 / sx,
            bottom as f32 / sy,
        );
        clear_sample(page, r.union(&sampled), budget)?;
        let rows = (y..bottom)
            .map(|v| {
                (x..right)
                    .map(|u| {
                        let [r, g, b, a] = image.get_pixel(u, v).0;
                        a >= 224 && r.max(g).max(b) < 140
                    })
                    .collect()
            })
            .collect();
        Some(Self { rows })
    }

    // An underscore is a single low, thin stroke spanning the gap. Reject
    // leader dots, descenders, a strike through the line and blank gaps.
    fn underscore(&self) -> bool {
        let w = self.rows[0].len();
        let h = self.rows.len();
        let mut start = None;
        let mut end = 0;
        for (y, row) in self.rows.iter().enumerate() {
            let ink = row.iter().filter(|&&v| v).count();
            if ink * 5 >= w * 4 {
                if start.is_some() && end != y {
                    return false;
                }
                start.get_or_insert(y);
                end = y + 1;
            } else if ink * 4 > w {
                return false;
            }
        }
        start.is_some_and(|i| i * 4 >= h * 3 && (end - i) * 5 <= h && end < h)
    }

    // With a strong OCR vote, require another instance of the disputed
    // digit inside this same number. Segment by clear space, then compare
    // the two impressions, independent of their position in the line.
    fn repeats_one(&self, text: &str) -> bool {
        let w = self.rows[0].len();
        let used = |x: usize| self.rows.iter().any(|row| row[x]);
        let mut at = 0;
        let mut earlier = Vec::new();
        for (i, b) in text.bytes().enumerate() {
            while at < w && !used(at) {
                at += 1;
            }
            let left = at;
            while at < w && used(at) {
                at += 1;
            }
            if at - left < 3 {
                return false;
            }
            let Some(top) = self
                .rows
                .iter()
                .position(|row| row[left..at].contains(&true))
            else {
                return false;
            };
            let bottom = 1 + self
                .rows
                .iter()
                .rposition(|row| row[left..at].contains(&true))
                .unwrap_or(top);
            if (bottom - top) * 3 < self.rows.len() * 2 {
                return false;
            }
            if b != b'1' {
                continue;
            }
            // A detached dot can vanish between two rows in the reduced
            // template. Inspect the original ink for both numerals first.
            if self.rows[top..bottom]
                .iter()
                .any(|row| !row[left..at].contains(&true))
            {
                return false;
            }
            let mut glyph = [0u16; 12];
            for (j, g) in glyph.iter_mut().enumerate() {
                let row = &self.rows[top + (2 * j + 1) * (bottom - top) / 24];
                for k in 0..8 {
                    if row[left + (2 * k + 1) * (at - left) / 16] {
                        *g |= 1 << k;
                    }
                }
            }
            if i + 1 == text.len() {
                return !(at..w).any(used)
                    && earlier.iter().any(|p: &[u16; 12]| {
                        p.iter()
                            .zip(glyph)
                            .map(|(old, new)| (old ^ new).count_ones())
                            .sum::<u32>()
                            <= 17
                    });
            }
            earlier.push(glyph);
        }
        false
    }
}

pub(super) fn plain(word: &Word) -> bool {
    let r = word.bbox;
    !word.rotated
        && !word.leftward
        && word.quarter_turns == 0
        && word.scripts.is_empty()
        && word.superscript_start.is_none()
        && word.marks.is_empty()
        && r.finite()
        && r.w > 0.
        && r.h > 0.
}

fn fresh(word: &Word) -> bool {
    word.origin == Origin::Ocr
        && word.excluded.is_none()
        && !word.hidden
        && (0.0..=1.0).contains(&word.confidence)
        && plain(word)
}

fn choose(
    page: &PageInput,
    image: &DynamicImage,
    source: &Word,
    j: usize,
    claims: &[u8],
    budget: &mut usize,
) -> Option<usize> {
    let word = page.words.get(j)?;
    let s = source.text.as_str();
    let r = source.bbox;
    let b = word.bbox;
    if claims[j] != 1
        || !fresh(word)
        || !page.images.iter().any(|area| area.contains_center(&r))
        || (r.x - b.x).abs() > 0.4 * r.h
        || r.overlap_y(&b) < 0.65 * r.h.max(b.h)
    {
        return None;
    }
    if let Some(digits) = s.strip_suffix('1')
        && (1..=23).contains(&digits.len())
        && digits.bytes().all(|d| d.is_ascii_digit())
        && matches!(word.text.strip_prefix(digits), Some("l" | "i" | "I"))
        && (r.right() - b.right()).abs() <= 0.8 * r.h
        && r.overlap_x(&b) >= 0.8 * r.w.max(b.w)
    {
        if word.confidence < 0.7 && !word.text.ends_with('i') {
            return Some(1);
        }
        if digits.contains('1') {
            let a = Rect::new(
                r.x - r.h * 0.35,
                r.y - r.h * 0.06,
                r.w + r.h * 0.8,
                r.h * 1.1,
            );
            if Patch::read(page, image, a, budget)?.repeats_one(s) {
                return Some(1);
            }
        }
    }
    let (prefix, tail) = s.split_once('_')?;
    let next = page.words.get(j + 1)?;
    let c = next.bbox;
    let gap = c.x - b.right();
    if prefix.len() < 2
        || tail.len() < 2
        || !prefix.bytes().all(|v| v.is_ascii_alphanumeric())
        || !tail.bytes().all(|v| v.is_ascii_digit())
        || word.text != prefix
        || next.text != tail
        || claims[j + 1] != 0
        || !fresh(next)
        || word.line != next.line
        || b.overlap_y(&c) < 0.7 * b.h.max(c.h)
        || (r.right() - c.right()).abs() > 0.3 * r.h
        || !(0.3..=1.25).contains(&(gap / r.h))
    {
        return None;
    }
    let area = Rect::new(
        b.right() + 0.05 * r.h,
        r.y - 0.15 * r.h,
        gap - 0.1 * r.h,
        1.4 * r.h,
    );

    Patch::read(page, image, area, budget)?
        .underscore()
        .then_some(2)
}

// Called only for image-backed pages with complete coverage checks.
pub(super) fn protect(
    page: &mut PageInput,
    image: &DynamicImage,
    claims: &[u8],
    budget: &mut usize,
) {
    for (i, &count) in claims.iter().enumerate() {
        let source = &page.words[i];
        let Some(Exclusion::OcrConflict(j)) = source.excluded else {
            continue;
        };
        if count != 0
            || source.origin != Origin::Native
            || !source.hidden
            || !plain(source)
            || !(2..=128).contains(&source.text.len())
            || !source.text.bytes().any(|d| d.is_ascii_digit())
        {
            continue;
        }
        let j = j as usize;
        *budget = budget.saturating_sub(page.images.len());
        if *budget == 0 {
            break;
        }
        if let Some(n) = choose(page, image, source, j, claims, budget) {
            page.words[i].excluded = None;
            for w in &mut page.words[j..j + n] {
                w.excluded = Some(Exclusion::OcrConflict(i as u32));
            }
        }
    }
}
