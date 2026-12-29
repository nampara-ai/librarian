use super::{
    area,
    measure::{Ink, ink},
    reach, read,
};
use image::GrayImage;
use librarian_core::layout::{PageInput, ScriptRun, Word};

const LONGEST: usize = 3;
const LIFT: f32 = 0.15;
const SPECK: f32 = 0.06;
const SMALLEST: f32 = 0.24;
const TALLEST: f32 = 0.62;
const NARROWEST: f32 = 0.1;
const WIDEST: f32 = 0.62;
const NEAR: f32 = 2.0;

struct Blob {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

impl Blob {
    fn height(&self) -> f32 {
        (self.bottom - self.top) as f32
    }
}

fn blobs(ink: &Ink, size: f32) -> Vec<Blob> {
    let (cols, rows) = (ink.cols, ink.rows);
    let mut left: Vec<bool> = ink.soft.iter().map(|v| *v > 0.5).collect();
    let mut found: Vec<Blob> = Vec::new();
    for start in 0..left.len() {
        if !left[start] {
            continue;
        }
        left[start] = false;
        let mut open = vec![start];
        let (x, y) = (start % cols, start / cols);
        let mut blob = Blob {
            left: x,
            right: x + 1,
            top: y,
            bottom: y + 1,
        };
        while let Some(at) = open.pop() {
            let (x, y) = (at % cols, at / cols);
            blob.left = blob.left.min(x);
            blob.right = blob.right.max(x + 1);
            blob.top = blob.top.min(y);
            blob.bottom = blob.bottom.max(y + 1);
            for near in y.saturating_sub(1)..(y + 2).min(rows) {
                for beside in x.saturating_sub(1)..(x + 2).min(cols) {
                    let next = near * cols + beside;
                    if std::mem::take(&mut left[next]) {
                        open.push(next);
                    }
                }
            }
        }
        if blob.height().max((blob.right - blob.left) as f32) >= SPECK * size {
            found.push(blob);
        }
    }
    found.sort_by_key(|blob| blob.left);
    let mut out: Vec<Blob> = Vec::new();
    for blob in found {
        if let Some(last) = out.last_mut() {
            let shared = last.right.min(blob.right).saturating_sub(blob.left);
            if shared * 2 > (blob.right - blob.left).min(last.right - last.left) {
                last.right = last.right.max(blob.right);
                last.top = last.top.min(blob.top);
                last.bottom = last.bottom.max(blob.bottom);
                continue;
            }
        }
        out.push(blob);
    }
    out
}

fn small(c: char) -> Option<char> {
    let at = "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|raised| raised == c)?;
    char::from_digit(at as u32, 10)
}

struct Tail {
    start: usize,
    end: usize,
    count: usize,
    after: usize,
}

fn tail(text: &str) -> Option<Tail> {
    let body = text.trim_end_matches(['.', ',', ';', ':', ')', ']']);
    let after = text[body.len()..].chars().count();
    let digits = body.trim_end_matches(|c: char| c.is_ascii_digit() || small(c).is_some());
    let count = body[digits.len()..].chars().count();
    let signed = digits.trim_end_matches(['-', '−', '⁻']);
    let grouped = digits.strip_suffix([',', '.']).is_some_and(|head| {
        let number = head.trim_end_matches(|c: char| c.is_ascii_digit());
        let long = head.len() - number.len();
        long > 0 && (count == 3 || long < 4)
    });
    let opened = signed.is_empty() || signed.ends_with(['(', '[', '{', '–', '/', '$']);
    if (1..=LONGEST).contains(&count) && !opened && !grouped {
        return Some(Tail {
            start: signed.len(),
            end: body.len(),
            count,
            after,
        });
    }
    let number = ["st", "nd", "rd", "th"]
        .iter()
        .find_map(|ending| body.strip_suffix(ending))?;
    let plain = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
    plain.then_some(Tail {
        start: number.len(),
        end: body.len(),
        count: 2,
        after,
    })
}

fn lifted(found: &[Blob], base: f32, size: f32, count: usize) -> bool {
    let tall: Vec<&Blob> = found
        .iter()
        .filter(|blob| blob.height() >= SMALLEST * size)
        .collect();
    let (Some(first), Some(last)) = (tall.first(), tall.last()) else {
        return false;
    };
    let width = (last.right - first.left) as f32 / (count as f32 * size);
    tall.len() <= 2 * count
        && (NARROWEST..=WIDEST).contains(&width)
        && tall
            .iter()
            .all(|blob| blob.height() <= TALLEST * size && blob.bottom as f32 <= base - LIFT * size)
}

fn level(found: &[Blob], text: &str, size: f32) -> Option<(f32, f32)> {
    let full: Vec<&Blob> = found.iter().filter(|b| b.height() >= 0.3 * size).collect();
    let mut bottoms: Vec<usize> = full.iter().map(|blob| blob.bottom).collect();
    bottoms.sort_unstable();
    let base = *bottoms.get(bottoms.len() / 4)?;
    let top = full.iter().map(|blob| blob.top).min()?;
    Some((
        base as f32,
        base.saturating_sub(top) as f32 / reach(text).up,
    ))
}

fn leading(ink: &Ink, size: f32, text: &str, count: usize) -> bool {
    let found = blobs(ink, size);
    let rest = &found[count.min(found.len())..];
    let Some((base, size)) = level(rest, &text[count..], size) else {
        return false;
    };
    let from = found
        .iter()
        .position(|blob| blob.bottom as f32 > base - LIFT * size);
    from.is_some_and(|from| lifted(&found[..from], base, size, count))
}

fn front(text: &str) -> Option<usize> {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let count = text.len() - rest.len();
    let word = rest.starts_with(char::is_alphabetic) && rest.chars().count() >= 2;
    ((1..=LONGEST).contains(&count) && word).then_some(count)
}

fn attached(ink: &Ink, size: f32, text: &str, tail: &Tail) -> bool {
    let mut found = blobs(ink, size);
    let kept = found.len().saturating_sub(tail.after);
    found.truncate(kept);
    let head = &found[..found.len().saturating_sub(tail.count)];
    let Some((base, size)) = level(head, &text[..tail.start], size) else {
        return false;
    };
    let level = |blob: &Blob, base: f32| blob.bottom as f32 > base - LIFT * size;
    let from = found
        .iter()
        .rposition(|blob| level(blob, base))
        .map_or(0, |at| at + 1);
    from > 0 && lifted(&found[from..], base, size, tail.count)
}

pub fn mark(page: &mut PageInput, gray: &GrayImage, sx: f32, sy: f32) {
    let mut found: Vec<(usize, ScriptRun)> = Vec::new();
    for (index, word) in page.words.iter().enumerate() {
        if !read(word) || !word.scripts.is_empty() {
            continue;
        }
        let run = |start: usize, end: usize| ScriptRun {
            start: start as u32,
            end: end as u32,
            lowered: false,
            inner: None,
            behind: false,
        };
        let place = area(word, gray, sx, sy);
        if place[0] >= place[2] || place[1] >= place[3] {
            continue;
        }
        if let Some(tail) = tail(&word.text) {
            let size = (word.size * sy).max(1.0);
            if ink(gray, place).is_some_and(|ink| attached(&ink, size, &word.text, &tail)) {
                found.push((index, run(tail.start, tail.end)));
            }
        } else if let Some(count) = front(&word.text) {
            let size = (word.size * sy).max(1.0);
            if ink(gray, place).is_some_and(|ink| leading(&ink, size, &word.text, count)) {
                found.push((index, run(0, count)));
            }
        } else if let Some(other) = beside(page, index) {
            let size = (other.size * sy).max(1.0);
            let own = area(other, gray, sx, sy);
            let Some((base, size)) = Some(own)
                .filter(|own| own[0] < own[2] && own[1] < own[3])
                .and_then(|own| ink(gray, own))
                .and_then(|ink| level(&blobs(&ink, size), &other.text, size))
            else {
                continue;
            };
            let base = base + own[1] as f32 - place[1] as f32;
            let count = word.text.len();
            if ink(gray, place).is_some_and(|ink| lifted(&blobs(&ink, size), base, size, count)) {
                found.push((index, run(0, count)));
            }
        }
    }
    for (index, mut run) in found {
        let word = &mut page.words[index];
        let (start, end) = (run.start as usize, run.end as usize);
        let plain: String = word.text[start..end]
            .chars()
            .map(|c| small(c).unwrap_or(c))
            .collect();
        run.end = run.start + plain.len() as u32;
        word.text.replace_range(start..end, &plain);
        word.scripts.push(run);
    }
}

fn beside(page: &PageInput, index: usize) -> Option<&Word> {
    let word = &page.words[index];
    if word.text.len() > LONGEST || !word.text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    page.words
        .iter()
        .filter(|other| {
            read(other)
                && other.line == word.line
                && other.text.chars().filter(|c| c.is_alphabetic()).count() >= 2
        })
        .map(|other| {
            let gap = (other.bbox.x - word.bbox.right()).max(word.bbox.x - other.bbox.right());
            (gap, other)
        })
        .filter(|(gap, other)| *gap <= NEAR * other.size)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, other)| other)
}
