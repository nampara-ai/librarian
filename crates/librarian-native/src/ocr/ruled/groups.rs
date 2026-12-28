//! Verify the position of printed commas across rows and reread the
//! intervening digit runs. A separator always comes from the original
//! agreement. This pass never supplies or moves punctuation.
use super::{Cell, PageMatch, Reading, digits, prior, strips};
use anyhow::Result;
use image::GrayImage;
use librarian_core::layout::PageInput;
use serde::Serialize;

type Rect = [u32; 4];

#[derive(Debug, Serialize)]
pub struct GroupPart {
    pub rect: Rect,
    pub readings: Vec<Reading>,
}

#[derive(Debug, Serialize)]
pub struct GroupCheck {
    pub cell: usize,
    pub peers: [usize; 3],
    pub commas: Vec<Rect>,
    pub parts: Vec<GroupPart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

fn grouped(s: &str) -> bool {
    s.len() <= 16
        && s.contains(',')
        && !s.starts_with('0')
        && s.split(',').enumerate().all(|(i, part)| {
            (if i == 0 {
                (1..=3).contains(&part.len())
            } else {
                part.len() == 3
            }) && part.bytes().all(|v| v.is_ascii_digit())
        })
}

struct Print {
    ink: Rect,
    commas: Vec<Rect>,
    runs: Vec<Rect>,
}

// Find punctuation without referring to OCR character counts. Joined
// digits are fine. A separate short component must be low on the line.
// Never bridge a wide gap or drop a stray component.
fn project(gray: &GrayImage, ink: Rect) -> Option<Print> {
    let [l, t, r, b] = ink;
    let h = b - t;
    if !(8..=128).contains(&h) || r - l > 12 * h {
        return None;
    }
    let mut out = Print {
        ink,
        commas: Vec::new(),
        runs: Vec::new(),
    };
    let mut x = l;
    let mut body: Option<Rect> = None;
    let mut right = l;
    while x < r {
        let start = x;
        let (mut top, mut bottom, mut count) = (b, t, 0);
        while x < r {
            let before = count;
            for y in t..b {
                if gray.get_pixel(x, y)[0] < 155 {
                    top = top.min(y);
                    bottom = bottom.max(y + 1);
                    count += 1;
                }
            }
            if count == before {
                break;
            }
            x += 1;
        }
        if count == 0 {
            x += 1;
            continue;
        }
        if (start - right) * 2 > h {
            return None;
        }
        right = x;
        if (bottom - top) * 2 < h {
            if count < 2
                || (top - t) * 2 < h
                || (b - bottom) * 4 > h
                || (x - start) * 2 > h
                || out.commas.len() >= 3
            {
                return None;
            }
            out.runs.push(body.take()?);
            out.commas.push([start, top, x, bottom]);
        } else {
            let span = body.get_or_insert([start, top, x, bottom]);
            span[1] = span[1].min(top);
            span[2] = x;
            span[3] = span[3].max(bottom);
        }
    }
    out.runs.push(body?);
    Some(out)
}

impl Print {
    fn fits(&self, text: &str) -> bool {
        if !grouped(text) || self.commas.len() != text.matches(',').count() {
            return false;
        }
        let h = self.ink[3] - self.ink[1];
        let Some([l, _, r, _]) = self.runs.last() else {
            return false;
        };
        // A period sitting on the baseline can be mistaken for a comma.
        // Require a tall mark descending below both neighboring digit runs.
        if self
            .commas
            .iter()
            .zip(self.runs.windows(2))
            .any(|(mark, sides)| {
                mark[3] <= sides[0][3].max(sides[1][3]) || mark[3] - mark[1] <= mark[2] - mark[0]
            })
        {
            return false;
        }
        let span = r - l;
        // Allow half a digit of variation in a fixed-pitch group.
        span >= h
            && span <= 3 * h
            && self
                .runs
                .iter()
                .zip(text.split(','))
                .all(|([x, y, u, v], digits)| {
                    (v - y) * 3 >= h * 2
                        && (3 * (u - x)).abs_diff(span * digits.len() as u32) * 2 <= span
                })
    }

    fn supports(&self, target: &Print) -> bool {
        let h = target.ink[3] - target.ink[1];
        self.commas.len() >= target.commas.len()
            && (self.ink[3] - self.ink[1]).abs_diff(h) * 3 <= h
            && self.ink[2].abs_diff(target.ink[2]) * 3 <= h
            && self
                .commas
                .iter()
                .rev()
                .zip(target.commas.iter().rev())
                .all(|(a, b)| (a[0] + a[2]).abs_diff(b[0] + b[2]) * 3 <= 2 * h)
    }
}

// A longer amount can support every right-aligned comma of a shorter
// one. Preserve a veto for decimal, signed, bare or malformed formats.
// Witnesses must be clean first-pass readings from three other rows.
fn witnesses(
    gray: &GrayImage,
    page: &PageInput,
    cells: &[Cell],
    c: &Cell,
    print: &Print,
) -> Option<[usize; 3]> {
    let mut found = Vec::new();
    for (id, peer) in cells.iter().enumerate() {
        if peer.group != c.group || peer.col != c.col || peer.row == c.row || peer.words.is_empty()
        {
            continue;
        }
        // Alphabetic headings may carry punctuation of their own.
        let value = prior(peer, page);
        if value.chars().any(char::is_alphabetic) && !value.chars().any(char::is_numeric) {
            continue;
        }
        // A separate, legible sign still counts when its digits were
        // unreadable. Check it before requiring a trustworthy whole word.
        if peer.words.iter().any(|&i| {
            let word = &page.words[i];
            word.confidence >= 0.8 && word.text.chars().any(|c| "+-−–\u{2014}().$£€%".contains(c))
        }) {
            return None;
        }
        if !peer.words.iter().all(|&i| page.words[i].confidence >= 0.8) {
            continue;
        }
        if !value.chars().any(char::is_numeric)
            || (value.len() < 4 && value.bytes().all(|v| v.is_ascii_digit()))
        {
            continue;
        }
        if !grouped(&value) {
            return None;
        }
        if found.len() == 3
            || peer.warning.is_some()
            || !digits::different(c, peer)
            || found.iter().any(|&i| !digits::different(peer, &cells[i]))
        {
            continue;
        }
        if let Some(p) = peer.ink.and_then(|ink| project(gray, ink))
            && p.fits(&value)
            && p.supports(print)
        {
            found.push(id);
        }
    }
    found.try_into().ok()
}

// Ownership uses word centers. A wide numeric word owned elsewhere
// can still cross the middle of this crop. Preserve that conflict.
fn crosses(gray: &GrayImage, page: &PageInput, [l, t, r, b]: Rect) -> bool {
    let sx = gray.width() as f32 / page.width;
    let sy = gray.height() as f32 / page.height;
    let mid = (t + b) as f32 * 0.5;
    page.words.iter().any(|word| {
        let rect = word.bbox;
        rect.x * sx < r as f32
            && rect.right() * sx > l as f32
            && rect.y * sy <= mid
            && (rect.y + rect.h) * sy >= mid
            && word
                .text
                .chars()
                .any(|ch| ch.is_numeric() || "+-−–\u{2014}(),.$£€%".contains(ch))
    })
}

fn confirmed(text: &str, parts: &[GroupPart]) -> bool {
    parts.len() == text.split(',').count()
        && parts.iter().zip(text.split(',')).all(|(part, digits)| {
            part.readings.len() == 2
                && part
                    .readings
                    .iter()
                    .all(|a| a.text == digits && a.covered && a.confidence >= 0.65)
        })
}

pub(super) fn review(
    gray: &GrayImage,
    page: &PageInput,
    cells: &[Cell],
    matches: &[PageMatch],
    language: &str,
) -> Result<Vec<GroupCheck>> {
    let mut checks = Vec::new();
    let mut crops = Vec::new();
    let mut conflicts = digits::conflict_detector(gray, page, cells);
    for (id, c) in cells.iter().enumerate() {
        let [a, b] = c.readings.as_slice() else {
            continue;
        };
        if !c.words.is_empty()
            || c.warning.is_some()
            || c.proposal.is_some()
            || a.text != b.text
            || !grouped(&a.text)
            || !(a.covered || b.covered)
            || !(a.confidence >= 0.65 && b.confidence >= 0.65)
            || matches.iter().any(|m| m.cell == id && m.text.is_some())
        {
            continue;
        }
        let Some(p) = c.ink.and_then(|ink| project(gray, ink)) else {
            continue;
        };
        if !p.fits(&a.text) || crops.len() + p.runs.len() > 64 || crosses(gray, page, p.ink) {
            continue;
        }
        let Some(peers) = witnesses(gray, page, cells, c, &p) else {
            continue;
        };
        if conflicts(c, &a.text) {
            continue;
        }
        crops.extend_from_slice(&p.runs);
        checks.push(GroupCheck {
            cell: id,
            peers,
            commas: p.commas,
            parts: p
                .runs
                .into_iter()
                .map(|rect| GroupPart {
                    rect,
                    readings: vec![],
                })
                .collect(),
            text: None,
        });
    }
    if !crops.is_empty() {
        let mut pairs =
            strips::read_boxes(gray, &crops, language, strips::Mode::Mixed)?.into_iter();
        for check in &mut checks {
            for part in &mut check.parts {
                part.readings = pairs.next().expect("one pair per crop");
            }
            let text = &cells[check.cell].readings[0].text;
            if confirmed(text, &check.parts) {
                check.text = Some(text.clone());
            }
        }
    }
    Ok(checks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn number(text: &str, offset: u32) -> (GrayImage, Rect) {
        let mut gray = GrayImage::from_pixel(120, 16, Luma([255]));
        let r = 110 - offset;
        let l = r + 1 - text.len() as u32 * 7;
        for (i, c) in text.bytes().enumerate() {
            let x = l + i as u32 * 7;
            let (y, width, bottom) = match c {
                b',' => (10, 3, 15),
                b'.' => (10, 3, 13),
                b'_' => (11, 3, 14),
                b'-' => (6, 5, 8),
                _ => (1, 6, 13),
            };
            for y in y..bottom {
                for u in x..x + width {
                    gray.put_pixel(u, y, Luma([0]));
                }
            }
        }
        let bottom = if text.contains(',') {
            15
        } else if text.contains('_') {
            14
        } else {
            13
        };
        (gray, [l, 1, r, bottom])
    }

    #[test]
    fn longer_numbers_support_only_the_shared_printed_places() {
        let read = |s, offset| {
            let (g, ink) = number(s, offset);
            project(&g, ink).unwrap()
        };
        let small = read("23,456", 0);
        let large = read("1,234,567", 0);
        assert!(small.fits("23,456") && large.fits("1,234,567"));
        assert!(large.supports(&small));
        assert!(!small.supports(&large));
        assert!(!read("1,234,567", 8).supports(&small));
        for bad in [
            "1,234",
            "123,456",
            "02,456",
            "23.456",
            "-3,456",
            "2,34",
            "23,456.00",
            "23456",
        ] {
            assert!(!small.fits(bad));
        }
        // Underscore here draws a square period one pixel below the baseline.
        for bad in ["-2,345", "23.456", "23_456", "23,,456", "2,34,567"] {
            let (g, ink) = number(bad, 0);
            assert!(!project(&g, ink).is_some_and(|p| p.fits("23,456")));
        }
    }

    #[test]
    fn require_independent_rows_and_preserve_late_vetoes() {
        use librarian_core::layout::{Origin, Rect as BoxRect, Word};
        let mut page = PageInput {
            width: 120.,
            height: 100.,
            ..Default::default()
        };
        let mut gray = GrayImage::from_pixel(120, 100, Luma([255]));
        let mut cells = Vec::new();
        for (row, text) in ["23,456", "1,234,567", "93,816", "7,812", "57"]
            .iter()
            .enumerate()
        {
            let (patch, [l, t, r, b]) = number(text, 0);
            let y = row as u32 * 20;
            image::imageops::replace(&mut gray, &patch, 0, y.into());
            let mut words = vec![];
            if row != 0 {
                words.push(page.words.len());
                page.words.push(Word {
                    text: text.to_string(),
                    origin: Origin::Ocr,
                    confidence: 0.9,
                    bbox: BoxRect::new(l as f32, (y + t) as f32, (r - l) as f32, (b - t) as f32),
                    ..Default::default()
                });
            }
            cells.push(Cell {
                warning: None,
                group: 0,
                row,
                col: 0,
                rect: [0, y, 120, y + 20],
                ink: Some([l, t + y, r, b + y]),
                words,
                attempted: false,
                readings: vec![],
                proposal: None,
            });
        }
        let ink = cells[0].ink.unwrap();
        let print = project(&gray, ink).unwrap();
        let check =
            |cells: &[Cell], page: &PageInput| witnesses(&gray, page, cells, &cells[0], &print);
        assert_eq!(check(&cells, &page), Some([1, 2, 3]));
        cells[2].warning = Some(super::super::Warning::RaisedDigit);
        assert_eq!(check(&cells, &page), None);
        cells[2].warning = None;
        page.words[3].text = "Units.".into();
        assert_eq!(check(&cells, &page), Some([1, 2, 3]));
        for veto in ["1,23", "3.21", "28)", "(2,456)", "1234"] {
            page.words[3].text = veto.into();
            assert_eq!(check(&cells, &page), None);
        }
        let mut sign = page.words[3].clone();
        sign.text = "−".into();
        page.words[3].text = "57".into();
        page.words[3].confidence = 0.79;
        assert_eq!(check(&cells, &page), Some([1, 2, 3]));
        cells[4].words.insert(0, page.words.len());
        page.words.push(sign);
        assert_eq!(check(&cells, &page), None);
        assert!(!crosses(&gray, &page, ink));
        page.words[3].bbox = BoxRect::new(10., 2., 90., 12.);
        assert!(crosses(&gray, &page, ink));
    }

    #[test]
    fn each_group_needs_two_complete_exact_reads_including_leading_zeros() {
        let part = |s: &str| GroupPart {
            rect: [0, 0, 1, 1],
            readings: (0..2)
                .map(|_| Reading {
                    text: s.to_owned(),
                    covered: true,
                    confidence: 0.90,
                })
                .collect(),
        };
        let mut parts = [part("15"), part("003")];
        assert!(confirmed("15,003", &parts));
        assert!(!confirmed("15,003", &parts[..1]));
        parts[1].readings[1].text = "3".into();
        assert!(!confirmed("15,003", &parts));
        parts[1] = part("003");
        parts[1].readings[0].covered = false;
        assert!(!confirmed("15,003", &parts));
        parts[1] = part("003");
        parts[1].readings[0].confidence = 0.64;
        assert!(!confirmed("15,003", &parts));
    }
}
