//! Lines, document statistics and text composition.
use super::bidi::{self, Kind};
use super::geom::{median, quantile, union_all};
use super::{Font, PageInput, Rect, Span, Word};
use crate::lexicon::recognized;
use std::collections::{HashMap, HashSet};

/// Statistics measured on the document itself. Most thresholds in the layout
/// engine are expressed relative to these; a few are fixed lengths in points.
/// None refers to a particular document.
pub(crate) struct DocStats {
    /// Size most of the text is set in.
    pub body: f32,
    /// Typical baseline-to-baseline distance as a multiple of font size.
    pub pitch: f32,
    /// Whole tokens that occur in the document, lowercased.
    pub vocab: HashSet<String>,
    /// The typesetter breaks words at line ends (justified, hyphenated text).
    pub hyphenating: bool,
    pub english: bool,
    ocr_english: bool,
}

pub(crate) struct OpticalSource<'a> {
    pub words: &'a [Word],
    /// At index i, the fitter admitted both i and i+1 into the same run.
    pub joined: &'a [bool],
    /// Isolated final stop and the left neighbour in the same observation.
    pub stops: &'a std::collections::BTreeMap<u32, u32>,
}

/// A witness cannot donate one source word to two adjacent readings.
pub(crate) struct Boundary {
    first: u32,
    exclusive: bool,
}

pub(crate) struct Ctx<'a> {
    pub page: &'a PageInput,
    /// Source slots before optical alignment, only on fitted pages.
    pub observed: Option<OpticalSource<'a>>,
    /// Sorted observations, including disputed boundaries.
    pub whole: &'a [Boundary],
    pub fonts: &'a [Font],
    pub stats: &'a DocStats,
}

impl Ctx<'_> {
    pub fn word(&self, id: u32) -> &Word {
        &self.page.words[id as usize]
    }
    fn source_word(&self, id: u32) -> &Word {
        self.observed
            .as_ref()
            .map_or_else(|| self.word(id), |source| &source.words[id as usize])
    }
    /// Equal baselines on opposite sides of a divider are independent.
    pub fn fitted_pair(&self, left: u32, right: u32) -> bool {
        left.checked_add(1) == Some(right)
            && self
                .observed
                .as_ref()
                .is_some_and(|source| source.joined[left as usize])
    }
    pub fn divided(&self, a: Rect, b: Rect) -> bool {
        divider(self.page, a, b)
    }
    pub fn font(&self, id: u32) -> Option<&Font> {
        let word = self.word(id);
        // OCR overlay fonts position searchable text over a scan. Their style
        // (commonly Courier) says nothing about the type on the printed page.
        let face = word.ink_font.filter(|_| word.hidden).unwrap_or(word.font);
        let font = self.fonts.get(face as usize)?;
        (!word.ocr_typography() || font.name.starts_with("ocr-")).then_some(font)
    }
}

pub(crate) fn word_size(word: &Word) -> f32 {
    if word.size.is_finite() && word.size >= 1.0 {
        word.size
    } else {
        word.bbox.h.max(1.0)
    }
}

pub(crate) fn word_baseline(word: &Word) -> f32 {
    if word.baseline > 0.0 && word.baseline.is_finite() {
        word.baseline
    } else {
        word.bbox.bottom()
    }
}

fn core_token(text: &str) -> String {
    text.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

fn hyphen_char(c: char) -> bool {
    matches!(c, '-' | '\u{ad}' | '\u{2010}' | '\u{2011}')
}

fn unspaced(c: char) -> bool {
    matches!(u32::from(c),
        0x0E00..=0x0EFF
        | 0x1000..=0x109F
        | 0x1780..=0x17FF
        | 0x3000..=0x30FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF01..=0xFF9F
        | 0x20000..=0x3FFFF)
}

// A switch to a Latin font can put a CJK ordinal into three PDF
// words. Rejoin only if both physical gaps support a single label.
fn cjk_ordinal(ctx: &Ctx, line: &Line, at: usize) -> bool {
    let start = if ctx.word(line.words[at - 1]).text.ends_with('第') {
        at - 1
    } else if at >= 2 && ctx.word(line.words[at]).text.starts_with(wide) {
        at - 2
    } else {
        return false;
    };
    let Some([a, number, c]) = line.words.get(start..start + 3) else {
        return false;
    };
    let (prefix, digits, suffix) = (ctx.word(*a), ctx.word(*number), ctx.word(*c));
    let near = |a: &Word, b: &Word| {
        let gap = (b.bbox.x - a.bbox.right()).max(a.bbox.x - b.bbox.right());
        gap < 0.45 * word_size(b)
    };
    prefix.text.ends_with('第')
        && suffix.text.starts_with(wide)
        && !digits.text.is_empty()
        && digits.text.bytes().all(|b| b.is_ascii_digit())
        && near(prefix, digits)
        && near(digits, suffix)
}

fn one_address(uri: Option<&str>, left: &str, right: &str) -> bool {
    let edge = |c: char| !c.is_alphanumeric() && !matches!(c, '/' | '-' | '_' | '.' | '%' | '#');
    let left = left.trim_start_matches(edge);
    let right = right.trim_end_matches(|c: char| !c.is_alphanumeric());
    let addressed = left.contains(['/', '.', '@', '-']) || right.contains(['/', '.', '@']);
    !left.is_empty()
        && !right.is_empty()
        && addressed
        && uri.is_some_and(|uri| uri.contains(&format!("{left}{right}")))
}

pub(crate) fn solid(left: &str, right: &str) -> bool {
    match (left.chars().next_back(), right.chars().next()) {
        (Some(a), Some(b)) => unspaced(a) && unspaced(b),
        _ => false,
    }
}

/// A word that ends with a hyphen directly after a letter.
pub(crate) fn ends_with_break_hyphen(text: &str) -> bool {
    let mut chars = text.chars().rev();
    chars.next().is_some_and(hyphen_char) && chars.next().is_some_and(char::is_alphabetic)
}

impl DocStats {
    pub fn measure<'a>(pages: impl Iterator<Item = &'a PageInput>) -> Self {
        // Character-weighted mode of half-point sizes.
        let mut ocr = false;
        let mut histogram: HashMap<i32, usize> = HashMap::new();
        let mut vocab = HashSet::new();
        let mut ratios = Vec::new();
        let (mut line_count, mut hyphen_ends) = (0usize, 0usize);
        for page in pages {
            let mut previous: Option<(u32, f32, f32, Rect)> = None; // line, baseline, size, bbox
            let mut current: Option<(u32, f32, f32, Rect)> = None;
            let mut last_text: &str = "";
            let hidden_layer = page.has_hidden_ocr_layer();
            for word in page
                .words
                .iter()
                .filter(|w| !w.rotated && page.readable(w, hidden_layer))
            {
                ocr |= word.origin == super::Origin::Ocr;
                *histogram
                    .entry((word_size(word) * 2.0).round() as i32)
                    .or_default() += word.text.chars().count();
                let token = core_token(&word.text);
                if !token.is_empty() {
                    vocab.insert(token);
                }
                match current.as_mut() {
                    Some((line, _, _, bbox)) if *line == word.line => {
                        *bbox = bbox.union(&word.bbox);
                    }
                    _ => {
                        if let Some(done) = current.take() {
                            line_count += 1;
                            if ends_with_break_hyphen(last_text) {
                                hyphen_ends += 1;
                            }
                            if let Some(before) = previous {
                                let size = before.2.max(done.2);
                                if (before.2 - done.2).abs() < 0.5
                                    && before.3.overlap_x(&done.3) > 0.0
                                    && size > 0.0
                                {
                                    let ratio = (done.1 - before.1) / size;
                                    if (0.8..3.0).contains(&ratio) {
                                        ratios.push(ratio);
                                    }
                                }
                            }
                            previous = Some(done);
                        }
                        current =
                            Some((word.line, word_baseline(word), word_size(word), word.bbox));
                    }
                }
                last_text = &word.text;
            }
        }
        let body = histogram
            .into_iter()
            .max_by_key(|(size, count)| (*count, -size))
            .map(|(size, _)| size as f32 / 2.0)
            .unwrap_or(10.0);
        // Paragraph breaks can outnumber line breaks in reference material, so
        // ordinary pitch is the lower cluster rather than the median.
        let pitch = if ratios.is_empty() {
            1.2
        } else {
            quantile(&mut ratios, 0.25)
        };
        let evidence = if hyphen_ends > 0 || ocr {
            english_evidence(&vocab)
        } else {
            0
        };
        let english = hyphen_ends > 0 && evidence > 0;
        DocStats {
            body,
            pitch,
            vocab,
            english,
            ocr_english: ocr && evidence >= 16,
            // Hyphenated typesetting breaks a few percent of all lines; a ragged
            // document only ends a line on a hyphen when a compound lands there.
            hyphenating: line_count >= 20 && hyphen_ends * 50 >= line_count,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Line {
    /// Word indices, left to right.
    pub words: Vec<u32>,
    pub bbox: Rect,
    pub baseline: f32,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
    pub ocr_typography: bool,
    pub chars: usize,
    pub tokens: usize,
    /// The opening letter and its continuation share a token.
    pub drop_cap: bool,
}

pub(super) fn wide(c: char) -> bool {
    matches!(u32::from(c), 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
}

impl Line {
    pub fn build(ctx: &Ctx, mut words: Vec<u32>) -> Line {
        words.sort_by(|a, b| {
            ctx.word(*a)
                .bbox
                .x
                .total_cmp(&ctx.word(*b).bbox.x)
                .then(a.cmp(b))
        });
        let kinds: Vec<Kind> = words
            .iter()
            .map(|id| bidi::word_kind(&ctx.word(*id).text))
            .collect();
        if kinds.iter().any(|kind| kind.right_to_left()) {
            let leftward = words.iter().any(|id| ctx.word(*id).leftward)
                || bidi::mostly_right_to_left(kinds.iter().copied());
            words = bidi::logical(&kinds, |_| true, leftward)
                .into_iter()
                .map(|step| words[step.at])
                .collect();
        }
        let bbox = union_all(words.iter().map(|id| ctx.word(*id).bbox));
        let mut sizes = Vec::with_capacity(words.len());
        let mut baselines = Vec::with_capacity(words.len());
        let (mut chars, mut bold, mut italic, mut mono) = (0usize, 0usize, 0usize, 0usize);
        for &id in &words {
            let word = ctx.word(id);
            let count = word.text.chars().count();
            chars += count;
            sizes.push(word_size(word));
            baselines.push(word_baseline(word));
            if let Some(font) = ctx.font(id) {
                bold += count * font.bold as usize;
                italic += count * font.italic as usize;
                mono += count * font.mono as usize;
            }
        }
        // The dominant size carries the baseline; superscripts do not move it.
        let size = quantile(&mut sizes, 0.6);
        let mut main: Vec<f32> = words
            .iter()
            .map(|id| ctx.word(*id))
            .filter(|w| word_size(w) >= size * 0.85)
            .map(word_baseline)
            .collect();
        let baseline = if main.is_empty() {
            median(&mut baselines)
        } else {
            median(&mut main)
        };
        let wide = words
            .iter()
            .flat_map(|id| ctx.word(*id).text.chars())
            .filter(|c| wide(*c))
            .count();
        let most = |n: usize| n * 10 >= chars.max(1) * 6;
        let ocr_typography = words.iter().all(|id| ctx.word(*id).ocr_typography());
        Line {
            bbox,
            baseline,
            size,
            // A line that merely opens with a bold run-in phrase is not bold.
            bold: bold * 10 >= chars.max(1) * 9,
            italic: italic * 10 >= chars.max(1) * 9,
            mono: most(mono),
            ocr_typography,
            chars: chars + wide,
            tokens: words.len() + wide / 2,
            drop_cap: false,
            words,
        }
    }

    pub fn text(&self, ctx: &Ctx) -> String {
        let mut text = String::new();
        for (i, &id) in self.words.iter().enumerate() {
            if !text.is_empty() && (i != 1 || !self.drop_cap) {
                text.push(' ');
            }
            text.push_str(&ctx.word(id).text);
        }
        text
    }
}

// A hidden search layer can put a small raised character entirely above
// its printed row. Require both adjacent source slots on the same line,
// close in the same reading direction and on a common baseline. These
// anchors determine placement only, never the character's transcription.
impl PageInput {
    pub(crate) fn raised_scan_mark(&self, id: u32) -> Option<(u32, u32)> {
        let word = self.words.get(id as usize)?;
        if !(word.hidden || word.origin == super::Origin::OcrLayer)
            || word.text.is_empty()
            || word.text.chars().take(4).count() > 3
            || word.text.contains(char::is_alphabetic)
        {
            return None;
        }
        let (before, after) = (id.checked_sub(1)?, id.checked_add(1)?);
        let left = self.words.get(before as usize)?;
        let right = self.words.get(after as usize)?;
        if [left, word, right].iter().any(|w| {
            w.line != word.line
                || w.excluded.is_some()
                || w.rotated
                || w.quarter_turns != 0
                || !(w.hidden || w.origin == super::Origin::OcrLayer)
        }) || !left.text.contains(char::is_alphabetic)
            || !right.text.contains(char::is_alphabetic)
        {
            return None;
        }
        let size = word_size(left).min(word_size(right));
        let base = word_baseline(left);
        let rise = (base - word_baseline(word)) / size;
        let (l, r) = if left.bbox.x < right.bbox.x {
            (left, right)
        } else {
            (right, left)
        };
        let gap = |a: &Word, b: &Word| (b.bbox.x - a.bbox.right()) / size;
        ((0.22..=0.8).contains(&rise)
            && (base - word_baseline(right)).abs() <= 0.16 * size
            && word_size(word) <= size * 0.85
            && word.bbox.h <= 0.8 * left.bbox.h.max(right.bbox.h)
            && (-0.1..=0.8).contains(&gap(l, word))
            && (-0.1..=0.8).contains(&gap(word, r)))
        .then_some((before, after))
    }
}

// A tilted OCR line may be tall enough to contain part of another
// line. A fitted baseline cannot justify stacking ink at the same x.
fn stacked(ctx: &Ctx, ids: &[u32]) -> bool {
    if ctx.observed.is_none() || ids.len() < 2 {
        return false;
    }
    let first = ctx.word(ids[0]).line;
    let (mut multiple, mut fitted) = (false, false);
    let (mut top, mut bottom) = (f32::NEG_INFINITY, f32::INFINITY);
    for &i in ids {
        let w = ctx.word(i);
        if w.origin != super::Origin::Ocr {
            return false;
        }
        multiple |= w.line != first;
        fitted |= w.baseline != ctx.source_word(i).baseline;
        top = top.max(w.bbox.y);
        bottom = bottom.min(w.bbox.bottom());
    }
    if !multiple || !fitted || top < bottom {
        return false;
    }
    let mut ordered = ids.to_vec();
    ordered.sort_unstable_by(|a, b| ctx.word(*a).bbox.x.total_cmp(&ctx.word(*b).bbox.x));
    let mut active: Vec<&Word> = Vec::new();
    for i in ordered {
        let w = ctx.word(i);
        active.retain(|a| a.bbox.right() > w.bbox.x);
        // Dense overlapping layers are ambiguous. Keep their source lines
        // separate instead of comparing every box with every other one.
        if active.len() >= 32
            || active
                .iter()
                .any(|a| a.line != w.line && a.bbox.overlap_y(&w.bbox) <= 0.0)
        {
            return true;
        }
        active.push(w);
    }
    false
}

// An OCR observation can contain letter boxes with very different
// heights. Two runs may overlap as a whole even though at the same
// horizontal positions there are two separate rows of ink. A superscript
// or an isolated mark cannot establish that pattern on its own.
fn separate_runs(ctx: &Ctx, small: &Line, body: &Line) -> bool {
    if small.words.len() < 2 || body.words.len() < 2 {
        return false;
    }
    let eligible = |w: &Word| {
        w.origin == super::Origin::Ocr
            && !w.rotated
            && w.quarter_turns == 0
            && !w.leftward
            && w.superscript_start.is_none()
            && w.scripts.is_empty()
            && w.bbox.w > 0.
            && w.bbox.h > 0.
    };
    let first = ctx.source_word(small.words[0]).line;
    if !small.words.iter().all(|&i| {
        let w = ctx.source_word(i);
        eligible(w) && w.line == first
    }) {
        return false;
    }
    // Line::build may apply bidi reordering. Walk only monotone runs
    // here to keep the number of box comparisons linear.
    let monotone = |l: &Line| {
        l.words
            .windows(2)
            .all(|pair| ctx.source_word(pair[0]).bbox.x <= ctx.source_word(pair[1]).bbox.x)
    };
    if !monotone(small) || !monotone(body) {
        return false;
    }
    let mut witness = None;
    let (mut i, mut j) = (0, 0);
    while i < small.words.len() && j < body.words.len() {
        let a = ctx.source_word(small.words[i]);
        let b = ctx.source_word(body.words[j]);
        let (x, y) = (a.scan_bounds(), b.scan_bounds());
        if b.line != first
            && eligible(b)
            && x.overlap_x(&y) >= 0.5 * x.w.min(y.w)
            && x.overlap_y(&y) == 0.
            && a.text
                .chars()
                .filter(|c| c.is_alphanumeric())
                .nth(1)
                .is_some()
            && b.text
                .chars()
                .filter(|c| c.is_alphanumeric())
                .nth(1)
                .is_some()
        {
            let direction = (b.line, x.cy() < y.cy());
            if witness == Some(direction) {
                return true;
            }
            witness = Some(direction);
            i += 1;
            j += 1;
        } else if x.right() <= y.right() {
            i += 1;
        } else {
            j += 1;
        }
    }
    false
}

/// Group words of one column flow into text lines, top to bottom.
pub(crate) fn lines_from(ctx: &Ctx, words: &[u32]) -> Vec<Line> {
    let mut ids: Vec<u32> = words.to_vec();
    ids.sort_by(|a, b| {
        word_baseline(ctx.word(*a))
            .total_cmp(&word_baseline(ctx.word(*b)))
            .then(a.cmp(b))
    });
    // Baseline clusters.
    let mut groups: Vec<(f32, f32, Vec<u32>)> = Vec::new(); // mean baseline, max size, ids
    for id in ids {
        let word = ctx.word(id);
        let (baseline, size) = (word_baseline(word), word_size(word));
        match groups.last_mut() {
            Some((mean, max_size, members))
                if baseline - *mean <= 0.22 * size.max(*max_size).max(1.0) =>
            {
                *mean = (*mean * members.len() as f32 + baseline) / (members.len() as f32 + 1.0);
                *max_size = max_size.max(size);
                members.push(id);
            }
            _ => groups.push((baseline, size, vec![id])),
        }
    }
    let mut lines = Vec::with_capacity(groups.len());
    for (_, _, mut members) in groups {
        if stacked(ctx, &members) {
            members.sort_unstable_by_key(|&i| (ctx.word(i).line, i));
            for row in members.chunk_by(|a, b| ctx.word(*a).line == ctx.word(*b).line) {
                lines.push(Line::build(ctx, row.to_vec()));
            }
        } else {
            lines.push(Line::build(ctx, members));
        }
    }
    // Superscripts and subscripts sit on their own baseline. Fold a small-type
    // line into the neighbouring line whose band contains it.
    let mut index = 0;
    while index < lines.len() {
        let small = &lines[index];
        let anchors = match small.words.as_slice() {
            [id] => ctx.page.raised_scan_mark(*id),
            _ => None,
        };
        let mut target = None;
        for neighbour in [index.wrapping_sub(1), index + 1] {
            let Some(other) = lines.get(neighbour) else {
                continue;
            };
            let attached = small.size <= other.size * 0.85
                && small.bbox.overlap_y(&other.bbox) >= 0.5 * small.bbox.h.max(0.1)
                && small.bbox.x >= other.bbox.x - other.size
                && small.bbox.right() <= other.bbox.right() + 2.0 * other.size
                && small.chars * 4 <= other.chars.max(1);
            let anchored = anchors.is_some_and(|(before, after)| {
                other.words.contains(&before) && other.words.contains(&after)
            });
            if anchored || (attached && anchors.is_none() && !separate_runs(ctx, small, other)) {
                target = Some(neighbour);
                break;
            }
        }
        match target {
            Some(neighbour) => {
                let small = lines.remove(index);
                let neighbour = if neighbour > index {
                    neighbour - 1
                } else {
                    neighbour
                };
                let mut merged = lines[neighbour].words.clone();
                merged.extend_from_slice(&small.words);
                if stacked(ctx, &merged) {
                    lines.insert(index, small);
                    index += 1;
                    continue;
                }
                lines[neighbour] = Line::build(ctx, merged);
                index = index.saturating_sub(1);
            }
            None => index += 1,
        }
    }
    lines.sort_by(|a, b| {
        a.baseline
            .total_cmp(&b.baseline)
            .then(a.bbox.x.total_cmp(&b.bbox.x))
    });
    lines
}

/// Length in bytes of a leading list marker and its following whitespace.
pub(crate) fn list_marker(text: &str) -> Option<usize> {
    let first = text.chars().next()?;
    // Symbol and dingbat fonts map their bullets into the private-use area.
    let symbol = matches!(first, '\u{E000}'..='\u{F8FF}');
    let marker_end = if symbol || "•◦▪▫‣⁃●○■□–—-*·➢►▶✓✔❖◆◇➤☐☑☒".contains(first)
    {
        first.len_utf8()
    } else {
        let bytes = text.as_bytes();
        let mut i = 0;
        if bytes.first() == Some(&b'(') {
            i += 1;
        }
        let digits = bytes[i..].iter().take_while(|b| b.is_ascii_digit()).count();
        let romans = bytes[i..]
            .iter()
            .take_while(|b| b"ivxIVX".contains(b))
            .count();
        if (1..=3).contains(&digits) {
            i += digits;
        } else if (1..=4).contains(&romans)
            && bytes
                .get(i + romans)
                .is_some_and(|b| *b == b'.' || *b == b')')
        {
            i += romans;
        } else if bytes.get(i).is_some_and(u8::is_ascii_alphabetic)
            && bytes.get(i + 1).is_some_and(|b| *b == b'.' || *b == b')')
        {
            i += 1;
        } else {
            return None;
        }
        match bytes.get(i) {
            Some(b'.') | Some(b')') => i + 1,
            _ => return None,
        }
    };
    let rest = &text[marker_end..];
    // An area code followed by the complete exchange and line number
    // is a telephone number, even at the start of a line.
    if marker_end == 5
        && text.starts_with('(')
        && text.as_bytes()[1..4].iter().all(u8::is_ascii_digit)
        && text.as_bytes()[4] == b')'
        && let Some(local) = rest.split_whitespace().next()
        && local.len() == 8
        && local.bytes().enumerate().all(|(i, b)| {
            if i == 3 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return None;
    }
    let space = rest.len() - rest.trim_start().len();
    (space > 0 && !rest.trim_start().is_empty()).then_some(marker_end + space)
}

// The calendar conventions used by printed dates and column labels.
pub(super) fn month_day_year(month: &str, d: &str, year: &str) -> bool {
    let month = month.trim_end_matches('.');
    if !(3..=9).contains(&month.len()) || !month.is_ascii() {
        return false;
    }
    let Some(index) = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ]
    .iter()
    .position(|m| m.eq_ignore_ascii_case(month) || m[..3].eq_ignore_ascii_case(month)) else {
        return false;
    };
    if year.len() != 4 || !matches!(year.parse::<u16>(), Ok(1800..=2199)) {
        return false;
    }
    let bound = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][index];
    let d = d.strip_suffix(',').unwrap_or(d);
    !d.is_empty()
        && d.len() <= 2
        && d.bytes().all(|c| c.is_ascii_digit())
        && d.parse::<u8>().is_ok_and(|v| (1..=bound).contains(&v))
}

/// Section numbering such as `3`, `3.1`, `A.2`, `IV.` followed by a title.
pub(crate) fn section_number(text: &str) -> bool {
    let Some((head, rest)) = text.split_once(char::is_whitespace) else {
        return false;
    };
    let head = head.trim_end_matches(['.', ')', ':']);
    if head.is_empty() || head.len() > 8 {
        return false;
    }
    let parts: Vec<&str> = head.split('.').collect();
    let numeric = |p: &str| {
        !p.is_empty()
            && p.len() <= 3
            && p.chars().all(|c| c.is_ascii_digit())
            && !(p.len() > 1 && p.starts_with('0'))
            && p != "0"
    };
    let letter = |p: &str| p.len() == 1 && p.chars().all(|c| c.is_ascii_uppercase());
    let roman = |p: &str| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| "IVXLC".contains(c));
    let shaped = parts
        .iter()
        .enumerate()
        .all(|(index, part)| numeric(part) || (index == 0 && (letter(part) || roman(part))));
    shaped
        && rest
            .trim_start()
            .chars()
            .next()
            // Scripts without letter case count as capitalised.
            .is_some_and(|c| c.is_ascii_digit() || (c.is_alphabetic() && !c.is_lowercase()))
}

/// Table-of-contents style dot leaders ("Introduction ........ 7").
pub(crate) fn leader(text: &str) -> bool {
    text.contains("....") || text.contains(". . . .") || text.contains("····")
}

pub(crate) fn terminal(text: &str) -> bool {
    text.trim_end()
        .chars()
        .last()
        .is_some_and(|c| ".!?:;\"”’)…]。！？：；」』）".contains(c))
}

pub(crate) fn sentence_end(text: &str) -> bool {
    let trimmed = text.trim_end_matches(['"', '”', '’', ')', ']', '」', '』', '）', ' ']);
    trimmed.ends_with(['.', '!', '?', '…', '。', '！', '？'])
}

/// "Figure 3: ...", "Table 2.1 Results", "Source: ..." — a label, a number,
/// then a separator or a capitalised title. "Table 3 lists the pins" is prose.
pub(crate) fn caption_like(text: &str) -> bool {
    let trimmed = text.trim_start();
    let lower = trimmed.to_lowercase();
    if ["source:", "sources:", "table:", "figure:"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return true;
    }
    let labels = [
        "figure",
        "fig.",
        "fig",
        "table",
        "chart",
        "exhibit",
        "image",
        "plate",
        "scheme",
        "listing",
        "algorithm",
    ];
    let Some(label) = labels.iter().find(|l| lower.starts_with(**l)) else {
        return false;
    };
    let rest = &trimmed[label.len()..];
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let rest = rest.trim_start();
    let number: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || ".-–".contains(*c))
        .collect();
    if number.is_empty()
        || number.chars().count() > 7
        || !number.chars().any(|c| c.is_ascii_digit())
    {
        return false;
    }
    let after = &rest[number.len()..];
    if number.ends_with('.') || after.is_empty() {
        return true;
    }
    match after.chars().next() {
        Some(':' | '|' | '—') => true,
        Some(c) if c.is_whitespace() => after
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| c.is_uppercase() || c.is_ascii_digit() || "\"“(:—–-".contains(c)),
        _ => false,
    }
}

#[derive(Default)]
pub(crate) struct Composed {
    pub text: String,
    pub spans: Vec<Span>,
    pub hyphens_removed: u32,
    pub hyphens_kept: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Join {
    /// Flowing prose: lines join with a space, broken words are repaired.
    Flow,
    /// Flowing cell value with source typography and explicit marks.
    Cell,
    /// A printed caption keeps each row and the cell reader's source evidence.
    Caption,
    /// Lines stay on separate lines (code, stacked cell items).
    Lines,
}

#[derive(Clone, PartialEq, Default)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    marks: super::Marks,
    overprint: bool,
    script: Script,
    link: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Script {
    #[default]
    Level,
    Raised,
    Lowered,
}

impl Style {
    fn plain(&self) -> bool {
        *self == Self::default()
    }
}

fn mark_like(text: &str, lowered: bool) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let longest = if lowered { 6 } else { 24 };
    text.chars().count() <= longest && letters <= 3
}

fn shifted(ctx: &Ctx, line: &Line, index: usize) -> Script {
    let word = ctx.word(line.words[index]);
    let small = |w: &super::Word| word_size(w) <= 0.82 * line.size;
    if !small(word)
        || word.ocr_typography()
        || word.rotated
        || !mark_like(&word.text, false)
        || line
            .words
            .iter()
            .filter(|id| !small(ctx.word(**id)))
            .count()
            * 2
            < line.words.len()
    {
        return Script::Level;
    }
    let size = line.size.max(1.0);
    let near = |other: &super::Word| {
        let gap = (word.bbox.x - other.bbox.right()).max(other.bbox.x - word.bbox.right());
        gap <= 0.45 * size
    };
    let beside = [index.wrapping_sub(1), index + 1]
        .into_iter()
        .filter_map(|at| line.words.get(at))
        .any(|id| near(ctx.word(*id)));
    let rise = (line.baseline - word_baseline(word)) / size;
    if beside && (0.15..=0.75).contains(&rise) {
        Script::Raised
    } else if beside && (-0.5..=-0.06).contains(&rise) && mark_like(&word.text, true) {
        Script::Lowered
    } else {
        Script::Level
    }
}

fn segments(word: &super::Word, whole: Script) -> Vec<(std::ops::Range<usize>, Script)> {
    let end = word.text.len();
    if whole != Script::Level || word.scripts.is_empty() {
        return vec![(0..end, whole)];
    }
    let mut parts = Vec::new();
    let mut at = 0;
    for run in &word.scripts {
        let (from, to) = (run.start as usize, run.end as usize);
        if from < at || to > end || from >= to || word.text.get(from..to).is_none() {
            return vec![(0..end, Script::Level)];
        }
        if from > at {
            parts.push((at..from, Script::Level));
        }
        // Preserve the measured script, including raised ordinal suffixes.
        // A plain ordinal has no script run and stays on the baseline.
        let script = if !mark_like(&word.text[from..to], run.lowered) {
            Script::Level
        } else if run.lowered {
            Script::Lowered
        } else {
            Script::Raised
        };
        parts.push((from..to, script));
        at = to;
    }
    if at < end {
        parts.push((at..end, Script::Level));
    }
    parts
}

#[test]
fn ordinal_spelling_does_not_override_the_printed_baseline() {
    let mut word = super::Word {
        text: "21st".into(),
        ..Default::default()
    };
    assert!(segments(&word, Script::Level) == vec![(0..4, Script::Level)]);
    word.scripts.push(super::ScriptRun {
        start: 2,
        end: 4,
        lowered: false,
    });
    assert!(segments(&word, Script::Level) == vec![(0..2, Script::Level), (2..4, Script::Raised)]);
}

/// What to do with a hyphen at the end of a line: `true` keeps it as part of
/// a compound, `false` removes it as a typesetter's word break.
pub(crate) fn keep_hyphen(stats: &DocStats, left: &str, soft: bool, right: &str) -> bool {
    if left.ends_with('\u{2011}') {
        return true;
    }
    if soft || left.ends_with('\u{ad}') {
        return false; // The file itself marks a soft hyphen.
    }
    let next = right.chars().next().unwrap_or(' ');
    if !next.is_alphabetic() || next.is_uppercase() || bidi::kind(next) == Kind::Arabic {
        return true;
    }
    let head = core_token(left.trim_end_matches(hyphen_char));
    let tail = core_token(right);
    if head.is_empty() || tail.is_empty() {
        return true;
    }
    if stats.vocab.contains(&format!("{head}{tail}")) {
        return false;
    }
    if stats.vocab.contains(&format!("{head}-{tail}")) {
        return true;
    }
    if stats.english {
        if recognized(&format!("{head}{tail}")) {
            return false;
        }
        let named = left
            .chars()
            .find(|c| c.is_alphabetic())
            .is_some_and(char::is_uppercase);
        let least = if named { 4 } else { 3 };
        if head.len().min(tail.len()) >= least && recognized(&head) && recognized(&tail) {
            return true;
        }
    }
    !stats.hyphenating
}

// PDF text can carry a discretionary hyphen. For a scanned word the
// same flag says only that the reader saw a dash at the end of its line.
// In particular a reference with a numeric continuation is not a broken
// dictionary word. Keep the evidence flag for later review and editing.
fn keep_at_wrap(stats: &DocStats, left: &Word, right: &str) -> bool {
    if left.origin != super::Origin::Ocr || !left.hyphen || !left.text.ends_with('-') {
        return keep_hyphen(stats, &left.text, left.hyphen, right);
    }
    if right.starts_with(char::is_numeric)
        || (right.starts_with(char::is_uppercase) && right.contains(char::is_lowercase))
    {
        return true;
    }
    let head = core_token(&left.text);
    let tail = core_token(right);
    if head.is_empty() || tail.is_empty() || stats.vocab.contains(&format!("{head}{tail}")) {
        return false;
    }
    // Both sides of a multipart compound can already have internal
    // hyphens. Ignore a leading or trailing dash on either fragment.
    (head.contains('-') && tail.contains('-')) || stats.vocab.contains(&format!("{head}-{tail}"))
}

fn english_evidence(vocab: &HashSet<String>) -> usize {
    let (mut known, mut words) = (0usize, 0usize);
    for word in vocab {
        if word.chars().nth(1).is_some() && word.chars().all(char::is_alphabetic) {
            words += 1;
            known += usize::from(recognized(word));
        }
    }
    if known * 2 >= words { words } else { 0 }
}

// A stray lower-case letter in running prose can look like an
// initial. Require two ordinary, materially wider spaces on the same
// original line. A leading list label has no left neighbor.
fn smaller_internal_gap(ctx: &Ctx, first: u32, second: u32, size: f32) -> bool {
    if first.checked_add(1) != Some(second)
        || first == 0
        || second as usize + 1 >= ctx.page.words.len()
    {
        return false;
    }
    let (before, a, b, after) = (
        ctx.source_word(first - 1),
        ctx.source_word(first),
        ctx.source_word(second),
        ctx.source_word(second + 1),
    );
    let plain = |w: &Word| w.text.len() >= 2 && w.text.bytes().all(|c| c.is_ascii_lowercase());
    if !a.text.bytes().all(|c| c.is_ascii_lowercase())
        || !plain(before)
        || !plain(after)
        || !same_ocr_run(before, a)
        || !same_ocr_run(b, after)
        || !split_ocr_word(a, b)
        || ctx.divided(before.bbox, a.bbox)
        || ctx.divided(b.bbox, after.bbox)
    {
        return false;
    }
    let gap = b.bbox.x - a.bbox.right();
    (0.0..=0.25 * size).contains(&gap)
        && [
            a.bbox.x - before.bbox.right(),
            after.bbox.x - b.bbox.right(),
        ]
        .into_iter()
        .all(|space| (0.2 * size..=0.6 * size).contains(&space) && 1.5 * gap <= space)
}

// Keep an OCR caption's original letters. A second instance of the whole
// name, including both neighbors, can establish which blanks were spurious.
// Restrict the search to short runs on the same unmasked sheet.
fn caption_joins(ctx: &Ctx, line: &Line) -> Vec<bool> {
    let words = &line.words;
    let page = ctx.page;
    if !(4..=64).contains(&words.len())
        || page.words.len() > 4096
        || !page.covered_text.is_empty()
        || page.overlays.as_ref().is_some_and(|s| {
            !s.complete
                || s.items
                    .iter()
                    .any(|a| a.kind == super::OverlayKind::Redaction)
        })
        || !words.iter().any(|&id| ctx.word(id).hidden)
        || !page.has_hidden_ocr_layer()
    {
        return Vec::new();
    }
    let mut together = vec![false; words.len()];
    let plain = |w: &Word| {
        w.excluded.is_none()
            && !w.rotated
            && !w.leftward
            && w.quarter_turns == 0
            && w.marks.is_empty()
            && w.scripts.is_empty()
            && w.superscript_start.is_none()
            && w.contrasting_ink != Some(true)
    };
    for start in 1..words.len() - 2 {
        let first = ctx.word(words[start]);
        if together[start] || !first.hidden || !plain(first) {
            continue;
        }
        let before = ctx.word(words[start - 1]);
        let size = word_size(first);
        let cap =
            |s: &str| (1..=30).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_uppercase());
        if !plain(before)
            || !cap(&before.text)
            || !cap(&first.text)
            || first.bbox.x - before.bbox.right() < 0.24 * size
        {
            continue;
        }
        let mut token = first.text.clone();
        for end in start + 1..(start + 4).min(words.len() - 1) {
            let left = ctx.word(words[end - 1]);
            let next = ctx.word(words[end]);
            let after = ctx.word(words[end + 1]);
            if !plain(next)
                || !next.hidden
                || !cap(&next.text)
                || next.font != first.font
                || next.line != first.line
                || (next.baseline - first.baseline).abs() > 0.12 * size
                || !(-0.04 * size..=0.22 * size).contains(&(next.bbox.x - left.bbox.right()))
                || ctx.divided(left.bbox, next.bbox)
            {
                break;
            }
            token.push_str(&next.text);
            if token.len() < 6
                || !plain(after)
                || !cap(&after.text)
                || after.bbox.x - next.bbox.right() < 0.24 * size
                || !ctx.stats.vocab.contains(&token.to_ascii_lowercase())
            {
                continue;
            }
            if page.words.windows(3).any(|run| {
                run[1].text.eq_ignore_ascii_case(&token)
                    && run[0].text.eq_ignore_ascii_case(&before.text)
                    && run[2].text.eq_ignore_ascii_case(&after.text)
                    && (run[1].bbox.cy() - first.bbox.cy()).abs() > size
                    && run
                        .iter()
                        .all(|w| plain(w) && w.line == run[1].line && page.readable(w, true))
                    && run.windows(2).all(|p| p[0].bbox.right() <= p[1].bbox.x)
            }) {
                together[start + 1..=end].fill(true);
                break;
            }
        }
    }
    together
}

fn divider(page: &PageInput, a: Rect, b: Rect) -> bool {
    let top = a.y.max(b.y);
    let bottom = a.bottom().min(b.bottom());
    top < bottom
        && page.rules.iter().any(|r| {
            r.h > r.w && r.cx() > a.cx() && r.cx() < b.cx() && r.bottom() > top && r.y < bottom
        })
}

fn obstructed(page: &PageInput, span: Rect) -> bool {
    page.links
        .iter()
        .any(|link| link.rect.intersection_area(&span) > 0.)
        || page.overlays.as_ref().is_some_and(|s| {
            !s.complete
                || s.items.iter().any(|x| {
                    (x.kind.is_field() || x.kind == super::OverlayKind::Redaction)
                        && x.bbox.is_none_or(|r| r.intersection_area(&span) > 0.)
                })
        })
}

// Two adjacent OCR words can be pieces of a single printed number. They
// stay separate in the source. Neither can establish a column edge.
pub(super) fn split_group(page: &PageInput, first: u32, second: u32) -> bool {
    if first.checked_add(1) != Some(second) || page.words.len() > 4096 {
        return false;
    }
    let left = &page.words[first as usize];
    let right = &page.words[second as usize];
    let a = left.bbox;
    let b = right.bbox;
    let h = a.h.min(b.h);
    let Some(rest) = right.text.strip_prefix(',') else {
        return false;
    };
    let span = a.union(&b);
    adjacent_ocr(left, right)
        && left.font == right.font
        && left.confidence >= 0.85
        && right.confidence >= 0.85
        && h >= 0.75 * a.h.max(b.h)
        && (a.cy() - b.cy()).abs() <= 0.25 * h
        && (0.0..=0.5 * h).contains(&(b.x - a.right()))
        && (1..=3).contains(&left.text.len())
        && left.text.bytes().all(|c| c.is_ascii_digit())
        && rest
            .split(',')
            .all(|g| g.len() == 3 && g.bytes().all(|c| c.is_ascii_digit()))
        && !divider(page, a, b)
        && !obstructed(page, span)
        && page.covered_text.is_empty()
        && !page.words.iter().enumerate().any(|(i, other)| {
            i != first as usize
                && i != second as usize
                && other.bbox.intersection_area(&span) > 0.
                && !(other.origin == super::Origin::Native
                    && other.excluded == Some(super::Exclusion::Undecodable)
                    && !other.hidden
                    && !other.rotated
                    && other.bbox.contains_center(&a)
                    && other.bbox.contains_center(&b))
        })
}

fn one_ocr_word(ctx: &Ctx, first: u32, second: u32, join: Join) -> bool {
    let a = ctx.source_word(first);
    let b = ctx.source_word(second);
    let observed = ctx
        .whole
        .binary_search_by_key(&first, |v| v.first)
        .ok()
        .map(|i| &ctx.whole[i]);
    if observed.is_some_and(|v| !v.exclusive) {
        return false;
    }
    let attested = observed.is_some() && first.checked_add(1) == Some(second);
    if !(attested || (join == Join::Flow && ctx.stats.ocr_english && split_ocr_word(a, b))) {
        return false;
    }
    let span = a.bbox.union(&b.bbox);
    if obstructed(ctx.page, span) {
        return false;
    }
    if a.text.len() == 1 {
        // Avoid joining a list label or a person's initial to a real
        // word across an ordinary space. The vocabulary contains only
        // readable source words, never the hidden conflict witness.
        let tail = b.text.trim_end_matches(['.', ',', ';', ':', '!', '?']);
        let size = word_size(a).min(word_size(b));
        let prose = join == Join::Flow && ctx.stats.ocr_english;
        let gap = b.bbox.x - a.bbox.right();
        let seen = ctx
            .stats
            .vocab
            .contains(&format!("{}{tail}", a.text).to_ascii_lowercase());
        let min_height = if prose && seen && gap <= 0.25 * size && split_ocr_word(a, b) {
            0.4
        } else {
            0.45
        };
        if !(min_height * size..=1.05 * size).contains(&a.bbox.h)
            || a.bbox.h > 1.2 * b.bbox.h
            || (gap > 0.10 * size
                && recognized(tail)
                && !seen
                && !(prose && smaller_internal_gap(ctx, first, second, size)))
        {
            return false;
        }
    }
    match join {
        Join::Flow => true,
        // A blank inside a cell may mark a field boundary. Only collapse
        // touching ink if the document also contains the intact word.
        Join::Cell | Join::Caption => {
            a.text.len() >= 2
                && (a.bbox.right() - b.bbox.x).abs() <= 0.01 * word_size(a).min(word_size(b))
                && ctx
                    .stats
                    .vocab
                    .contains(&format!("{}{}", a.text, b.text).to_ascii_lowercase())
        }
        Join::Lines => false,
    }
}

fn same_ocr_run(left: &Word, right: &Word) -> bool {
    adjacent_ocr(left, right) && left.font == right.font
}

fn adjacent_ocr(left: &Word, right: &Word) -> bool {
    left.line == right.line
        && left.ink_font == right.ink_font
        && [left, right].iter().all(|w| {
            w.origin == super::Origin::Ocr
                && w.excluded.is_none()
                && !w.rotated
                && !w.hidden
                && !w.leftward
                && w.quarter_turns == 0
                && w.scripts.is_empty()
                && w.superscript_start.is_none()
                && w.marks.is_empty()
        })
}

// The two OCR passes sometimes agree on every character but disagree about
// a space. Only adjacent, visible OCR slots can supply text. The older
// transcript is a spacing witness, never a source of missing letters.
pub(super) fn corroborated_boundaries(page: &PageInput) -> Vec<Boundary> {
    use super::{Exclusion, Origin, OverlayKind};
    if !page
        .words
        .iter()
        .any(|w| matches!(w.excluded, Some(Exclusion::OcrConflict(_))))
        || !page.has_hidden_ocr_layer()
        || !page.covered_text.is_empty()
        || page.overlays.as_ref().is_some_and(|s| {
            !s.complete || s.items.iter().any(|a| a.kind == OverlayKind::Redaction)
        })
        || page
            .words
            .iter()
            .any(|w| matches!(w.excluded, Some(Exclusion::Covered | Exclusion::Filled)))
    {
        return Vec::new();
    }

    // Multiple PDF words can point to one observation. Keep the blank if
    // either slot has another claimant. Ignore out-of-range references.
    let mut claims = vec![0u8; page.words.len()];
    for w in &page.words {
        if let Some(Exclusion::OcrConflict(id)) = w.excluded
            && let Some(n) = claims.get_mut(id as usize)
        {
            *n = n.saturating_add(1);
        }
    }
    let mut boundaries = Vec::new();
    for old in &page.words {
        let Some(Exclusion::OcrConflict(id)) = old.excluded else {
            continue;
        };
        let i = id as usize;
        if i >= claims.len()
            || !old.hidden
            || !matches!(old.origin, Origin::Native | Origin::OcrLayer)
            || old.rotated
            || old.leftward
            || old.quarter_turns != 0
            || !old.scripts.is_empty()
            || old.superscript_start.is_some()
            || !old.marks.is_empty()
        {
            continue;
        }
        // The conflict can point to either fragment. In particular
        // the first letter can be its own box with an unreliable weight.
        for start in [Some(i), i.checked_sub(1)].into_iter().flatten() {
            let Some([a, b]) = page
                .words
                .get(start..)
                .and_then(|words| words.first_chunk::<2>())
            else {
                continue;
            };
            if old.text.strip_prefix(a.text.as_str()) != Some(b.text.as_str())
                || !adjacent_ocr(a, b)
                || (a.font != b.font && a.text.len() != 1)
                || !supports_one_word(a, b, old.bbox)
            {
                continue;
            }
            boundaries.push(Boundary {
                first: start as u32,
                exclusive: claims[start].saturating_add(claims[start + 1]) == 1,
            });
        }
    }
    boundaries.sort_unstable_by_key(|v| v.first);
    for i in 1..boundaries.len() {
        if boundaries[i].first.abs_diff(boundaries[i - 1].first) <= 1 {
            boundaries[i - 1].exclusive = false;
            boundaries[i].exclusive = false;
        }
    }
    boundaries
}

fn supports_one_word(left: &Word, right: &Word, prior: Rect) -> bool {
    let (a, b) = (left.text.as_str(), right.text.as_str());
    if !(4..=24).contains(&(a.len() + b.len()))
        || a.is_empty()
        || b.is_empty()
        || !a.as_bytes()[0].is_ascii_alphabetic()
        || !(a.as_bytes()[1..]
            .iter()
            .chain(b.as_bytes())
            .all(u8::is_ascii_lowercase)
            || a.bytes().chain(b.bytes()).all(|c| c.is_ascii_uppercase()))
    {
        return false;
    }

    let size = word_size(left).min(word_size(right));
    let gap = (right.bbox.x - left.bbox.right()) / size;
    let both = left.bbox.union(&right.bbox);
    if !(-0.05..=0.30).contains(&gap)
        || ![left.baseline, right.baseline]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
        || (left.baseline - right.baseline).abs() > 0.12 * size
        || (word_size(left) - word_size(right)).abs() > 0.10 * size
        || ![prior, left.bbox, right.bbox]
            .iter()
            .all(|r| r.finite() && r.w > 0.0 && r.h > 0.0)
        || prior.overlap_y(&both) < 0.65 * both.h.max(prior.h)
        || (prior.x - both.x)
            .abs()
            .max((prior.right() - both.right()).abs())
            > 0.45 * size
    {
        return false;
    }

    let (head, tail) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    if a.len() == 1 {
        return !matches!(head.as_str(), "a" | "i")
            && b.bytes().all(|c| c.is_ascii_lowercase())
            && crate::lexicon::listed(&format!("{head}{tail}"));
    }
    if (tail.len() == 1 && gap.abs() > 0.01)
        || matches!(tail.as_str(), "a" | "i")
        || recognized(&head) && recognized(&tail)
    {
        return false;
    }
    // Require a lexical witness across a visible gap. Touching boxes can
    // also support longer fragments of a word outside the English list.
    recognized(&format!("{head}{tail}"))
        || (gap.abs() <= 0.01
            && a.len().min(b.len()) >= 3
            && !recognized(&head)
            && !recognized(&tail))
}

// A nasal sign in Devanagari belongs to its preceding syllable. A
// recognizer can put the dot alone in a new box, even though ordinary
// spaces do not separate it from its base. Omit only the synthetic
// separator in running prose. Both source slots still own their glyphs.
fn nasal_sign(left: &Word, right: &Word) -> bool {
    let reliable = left.confidence >= 0.9 && right.confidence >= 0.9;
    let mut rest = right.text.chars();
    if !matches!(rest.next(), Some('\u{901}' | '\u{902}'))
        || !rest.all(|c| matches!(c, '।' | '॥' | ',' | '.' | ';' | ':' | '?' | '!'))
        || !same_ocr_run(left, right)
        || !reliable
        || !left.text.ends_with(
            |c| matches!(c, '\u{905}'..='\u{939}' | '\u{93e}'..='\u{94c}' | '\u{958}'..='\u{95f}'),
        )
    {
        return false;
    }
    let em = word_size(left).min(word_size(right));
    let gap = right.bbox.x - left.bbox.right();
    (-0.1..=0.25).contains(&(gap / em))
        && (word_size(left) - word_size(right)).abs() <= 0.15 * em
        && (word_baseline(left) - word_baseline(right)).abs() <= 0.25 * em
}

// The recognizer can emit a false blank inside a single word. Leave the
// source boxes intact. Compose only adjacent fragments of ordinary prose.
fn split_ocr_word(left: &Word, right: &Word) -> bool {
    if !same_ocr_run(left, right) {
        return false;
    }
    let a = left.text.as_str();
    let b = right.text.trim_end_matches(['.', ',', ';', ':', '!', '?']);
    if a.is_empty()
        || b.is_empty()
        || !(4..=18).contains(&(a.len() + b.len()))
        || !a.as_bytes()[0].is_ascii_alphabetic()
        || !a.as_bytes()[1..].iter().all(u8::is_ascii_lowercase)
        || !b.bytes().all(|c| c.is_ascii_lowercase())
        || matches!(a, "a" | "A" | "I" | "i")
        || matches!(b, "a" | "i")
    {
        return false;
    }
    let size = word_size(left).min(word_size(right));
    let gap = (right.bbox.x - left.bbox.right()) / size;
    let stray = a.len() == 1 || b.len() == 1;
    if !(-0.10..=if stray { 0.42 } else { 0.25 }).contains(&gap)
        || (word_size(left) - word_size(right)).abs() > 0.15 * size
        || (word_baseline(left) - word_baseline(right)).abs() > 0.25 * size
    {
        return false;
    }
    let mut joined = a.to_ascii_lowercase();
    if !stray && (a.len() < 3 || recognized(&joined)) && (b.len() < 3 || recognized(b)) {
        return false;
    }
    joined.push_str(b);
    // A whole dictionary entry is stronger evidence than a generated stem.
    crate::lexicon::listed(&joined)
}

// The scan reader estimates weight independently for each line. At
// a removed hyphen the two observations describe one word. If they
// disagree, keep the optical readings on their original slots but do
// not introduce emphasis halfway through the reconstructed word.
fn disputed_weight(ctx: &Ctx, lines: &[&Line]) -> HashSet<u32> {
    let mut plain = HashSet::new();
    let mut pieces = Vec::new();
    for pair in lines.windows(2) {
        let Some((&left, &right)) = pair[0].words.last().zip(pair[1].words.first()) else {
            continue;
        };
        let (a, b) = (ctx.word(left), ctx.word(right));
        if !a.ocr_typography()
            || !b.ocr_typography()
            || !ends_with_break_hyphen(&a.text)
            || !a.text.chars().rev().nth(1).is_some_and(char::is_alphabetic)
            || !b.text.starts_with(char::is_lowercase)
            || keep_at_wrap(ctx.stats, a, &b.text)
        {
            continue;
        }
        // A narrow column can wrap one long word more than once.
        if pieces.last() != Some(&left) {
            pieces.clear();
            pieces.push(left);
        }
        pieces.push(right);
        let bold = |id| ctx.font(id).is_some_and(|f| f.bold);
        if plain.contains(&left) {
            plain.insert(right);
        } else if bold(left) != bold(right) {
            plain.extend(pieces.iter().copied());
        }
    }
    plain
}

/// Join lines into text with inline style spans and repaired line breaks.
pub(crate) fn compose(ctx: &Ctx, lines: &[&Line], join: Join) -> Composed {
    compose_indented(ctx, lines, join, &[], false)
}

pub(super) fn compose_indented(
    ctx: &Ctx,
    lines: &[&Line],
    join: Join,
    indents: &[u8],
    preserve_rows: bool,
) -> Composed {
    let mut out = Composed::default();
    let plain = if join == Join::Flow && lines.len() > 1 {
        disputed_weight(ctx, lines)
    } else {
        HashSet::new()
    };
    let mut run: Option<(Style, u32)> = None;
    let style_of = |id: u32| -> Style {
        let word = ctx.word(id);
        // Tables and captions can differ from the surrounding prose.
        // Page-wide OCR estimates can mark whole columns or names as bold.
        // Keep that estimate on the word. Cell values retain native styling,
        // links and visible marks such as a strike through a deleted amount.
        let font = ctx
            .font(id)
            .filter(|_| !matches!(join, Join::Cell | Join::Caption) || !word.ocr_typography());
        let link = ctx
            .page
            .links
            .iter()
            .find(|l| l.uri.is_some() && l.rect.contains_center(&word.bbox))
            .and_then(|l| l.uri.clone());
        Style {
            bold: font.is_some_and(|f| f.bold) && !plain.contains(&id),
            italic: font.is_some_and(|f| f.italic),
            code: font.is_some_and(|f| f.mono),
            marks: super::Marks {
                // A partial deletion must never fall back to a deletion
                // of the whole word, even when its extent cannot be used.
                strikeout: word.marks.strikeout
                    && !matches!(
                        word.marks.strike_shape,
                        Some(super::StrikeShape::Prefix { .. })
                    ),
                strike_shape: None,
                ..word.marks
            },
            overprint: false,
            script: Script::Level,
            link,
        }
    };
    let close = |run: &mut Option<(Style, u32)>, end: usize, spans: &mut Vec<Span>| {
        if let Some((style, start)) = run.take()
            && !style.plain()
            && end as u32 > start
        {
            spans.push(Span {
                start,
                end: end as u32,
                bold: style.bold,
                italic: style.italic,
                code: style.code,
                superscript: style.script == Script::Raised,
                subscript: style.script == Script::Lowered,
                underline: style.marks.underline,
                strikeout: style.marks.strikeout,
                overprint: style.overprint,
                highlight: style.marks.highlight,
                link: style.link,
            });
        }
    };
    let mut previous: Option<u32> = None;
    for (line_index, line) in lines.iter().enumerate() {
        let joined = if join == Join::Caption {
            caption_joins(ctx, line)
        } else {
            Vec::new()
        };
        for (word_index, &id) in line.words.iter().enumerate() {
            let word = ctx.word(id);
            let mut style = style_of(id);
            let mut parts = segments(word, shifted(ctx, line, word_index)).into_iter();
            let first = parts.next().unwrap_or((0..word.text.len(), Script::Level));
            style.script = first.1;
            if let Some((active, _)) = &run
                && style.script == Script::Level
                && !word.text.contains(char::is_alphanumeric)
                && active.script == Script::Level
                && active.marks == style.marks
                && active.link == style.link
                && !style.code
                && !active.code
                && line
                    .words
                    .get(word_index + 1)
                    .is_none_or(|next| style_of(*next) == *active)
            {
                style = active.clone();
            }
            // A single OCR glyph is a weak sample of the type weight.
            // Follow the rest of this independently confirmed word in prose.
            // Keep the original boxes, font observations and source indices.
            if join == Join::Flow
                && word.text.len() == 1
                && !line.mono
                && !style.code
                && style.link.is_none()
                && style.script == Script::Level
                && !ctx.whole.is_empty()
                && let Some(&next) = line.words.get(word_index + 1)
                && id.checked_add(1) == Some(next)
                && style.bold != style_of(next).bold
                && one_ocr_word(ctx, id, next, join)
                && !ctx.divided(word.bbox, ctx.word(next).bbox)
                && shifted(ctx, line, word_index + 1) == Script::Level
            {
                let rest = style_of(next);
                // Demand another word in this run at the same weight.
                // An enlarged initial can carry emphasis of its own.
                if line.words.get(word_index + 2).is_some_and(|&after| {
                    let word = ctx.word(after);
                    word.text.chars().any(char::is_alphabetic)
                        && word.ocr_typography()
                        && !ctx.divided(ctx.word(next).bbox, word.bbox)
                        && style_of(after) == rest
                }) && rest.link.is_none()
                    && !rest.code
                    && rest.italic == style.italic
                    && rest.marks == style.marks
                {
                    style.bold = rest.bold;
                }
            }
            let detail = word.marks.strike_shape.filter(|shape| {
                word.marks.strikeout
                    && (word.origin == super::Origin::Native
                        || (word.origin == super::Origin::Ocr
                            && matches!(shape, super::StrikeShape::Prefix { .. })))
                    && word.scripts.is_empty()
                    && word.superscript_start.is_none()
                    && !word.hidden
                    && word.excluded.is_none()
                    && !word.rotated
                    && word.quarter_turns == 0
                    && match *shape {
                        super::StrikeShape::Prefix { end } => {
                            end > 0
                                && usize::from(end) < word.text.len()
                                && word.text.is_char_boundary(usize::from(end))
                                && first.0 == (0..word.text.len())
                        }
                        super::StrikeShape::Overprint { .. } => {
                            first.0 == (0..word.text.len())
                                && super::overprint::overprinted(&word.text)
                                && !style.code
                                && style.link.is_none()
                                && style.script == Script::Level
                                && !line.mono
                        }
                    }
            });
            if matches!(detail, Some(super::StrikeShape::Prefix { .. })) {
                style.marks.strikeout = true;
            }
            style.overprint = matches!(detail, Some(super::StrikeShape::Overprint { .. }));
            let from_prior = matches!(detail,Some(super::StrikeShape::Overprint{continuation_of:Some(link),..}) if previous==Some(link)&&link.checked_add(1)==Some(id));
            // Separator before this word.
            let mut separator = "";
            if let Some(before) = previous {
                let separate = preserve_rows || matches!(join, Join::Lines | Join::Caption);
                let addressed = !separate || word_index > 0;
                if addressed
                    && one_address(style.link.as_deref(), &ctx.word(before).text, &word.text)
                {
                    separator = "";
                } else if word_index > 0 {
                    let left = ctx.word(before);
                    let gap = word.bbox.x - left.bbox.right();
                    let stretched = gap < 0.6 * word_size(word)
                        && left.text.ends_with(wide)
                        && word.text.starts_with(wide);
                    let gap = gap.max(left.bbox.x - word.bbox.right());
                    let attached_stop = join == Join::Flow
                        && word.text == "."
                        && !line.mono
                        && !style.code
                        && style.link.is_none()
                        && style.script == Script::Level
                        && ctx
                            .observed
                            .as_ref()
                            .is_some_and(|s| s.stops.get(&id) == Some(&before))
                        && run.as_ref().is_some_and(|(s, _)| {
                            !s.code && s.link.is_none() && s.script == Script::Level
                        });
                    let suffix = if run.as_ref().is_some_and(|(s, _)| s.overprint) {
                        left.text.trim_end_matches('–')
                    } else {
                        &left.text
                    };
                    let caption_stop = join == Join::Caption
                        && left.hidden
                        && word.hidden
                        && left.line == word.line
                        && matches!(word.text.as_str(), "." | ".," | ",")
                        && left.text.bytes().all(|c| c.is_ascii_uppercase())
                        && (left.baseline - word.baseline).abs() <= 0.1 * word_size(left)
                        && gap < 0.30 * word_size(left);
                    let trailing = (attached_stop || caption_stop || gap < 0.15 * word_size(word))
                        && word.text.starts_with([',', ';', '.', ')'])
                        && !word.text.contains(char::is_alphanumeric)
                        && !word.text.starts_with("..")
                        && suffix.ends_with(char::is_alphanumeric);
                    // A label and its colon are often separate PDF spans.
                    let label = word.text == ":"
                        && suffix.ends_with(char::is_alphabetic)
                        && ctx.font(before).is_some_and(|f| f.bold && !f.mono)
                        && gap < 0.4 * word_size(word);
                    separator = if from_prior
                        || (word_index == 1 && line.drop_cap)
                        || stretched
                        || trailing
                        || label
                        || cjk_ordinal(ctx, line, word_index)
                        || (join != Join::Lines
                            && !line.mono
                            && !style.code
                            && style.link.is_none()
                            && style.script == Script::Level
                            && run.as_ref().is_some_and(|(active, _)| *active == style)
                            && (joined.get(word_index) == Some(&true)
                                || (join == Join::Flow && nasal_sign(left, word))
                                || ((ctx.stats.ocr_english || !ctx.whole.is_empty())
                                    && one_ocr_word(ctx, before, id, join)))
                            && !ctx.divided(left.bbox, word.bbox))
                    {
                        ""
                    } else {
                        " "
                    };
                } else if separate {
                    separator = "\n";
                } else {
                    let left = ctx.word(before);
                    if ends_with_break_hyphen(&left.text) {
                        if keep_at_wrap(ctx.stats, left, &word.text) {
                            out.hyphens_kept += 1;
                        } else {
                            let cut = out
                                .text
                                .char_indices()
                                .next_back()
                                .map_or(0, |(index, _)| index);
                            out.text.truncate(cut);
                            out.hyphens_removed += 1;
                        }
                    } else if !solid(&left.text, &word.text) {
                        separator = " ";
                    }
                }
            }
            let same = run.as_ref().is_some_and(|(s, _)| *s == style);
            if !same || separator == "\n" {
                close(&mut run, out.text.len(), &mut out.spans);
            }
            out.text.push_str(separator);
            if word_index == 0
                && let Some(&spaces) = indents.get(line_index)
            {
                out.text
                    .extend(std::iter::repeat_n(' ', usize::from(spaces)));
            }
            if run.is_none() {
                run = Some((style, out.text.len() as u32));
            }
            match detail {
                Some(super::StrikeShape::Overprint { space_before, .. }) => {
                    for (byte, c) in word.text.char_indices() {
                        if space_before.is_some_and(|at| usize::from(at) == byte) {
                            out.text.push(' ');
                        }
                        out.text.push(c);
                    }
                }
                Some(super::StrikeShape::Prefix { end })
                    if end > 0
                        && usize::from(end) < word.text.len()
                        && word.text.is_char_boundary(usize::from(end)) =>
                {
                    let (left, right) = word.text.split_at(usize::from(end));
                    out.text.push_str(left);
                    close(&mut run, out.text.len(), &mut out.spans);
                    let mut tail = style_of(id);
                    tail.script = first.1;
                    run = Some((tail, out.text.len() as u32));
                    out.text.push_str(right);
                }
                _ => out.text.push_str(&word.text[first.0]),
            }
            for (range, script) in parts {
                let mut next = style_of(id);
                next.script = script;
                if run.as_ref().is_none_or(|(s, _)| *s != next) {
                    close(&mut run, out.text.len(), &mut out.spans);
                    run = Some((next, out.text.len() as u32));
                }
                out.text.push_str(&word.text[range]);
            }
            // Split only the style run. The source word and its bytes stay intact.
            if let Some(offset) = word.superscript_start.filter(|_| word.scripts.is_empty())
                && offset > 0
                && word.origin == super::Origin::Native
                && !word.hidden
                && word.excluded.is_none()
                && !word.rotated
                && word.quarter_turns == 0
                && join != Join::Lines
                && !line.mono
                && let Some((style, _)) = &run
                && !style.code
                && style.link.is_none()
                && let Some(digits) = word.text.get(offset as usize..)
                && !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && !ctx
                    .page
                    .links
                    .iter()
                    .any(|l| l.rect.contains_center(&word.bbox))
                && let Ok(end) = u32::try_from(out.text.len())
            {
                let start = end - digits.len() as u32;
                let suffix = Span {
                    start,
                    end,
                    bold: style.bold,
                    italic: style.italic,
                    code: false,
                    superscript: true,
                    link: None,
                    ..Span::default()
                };
                close(&mut run, start as usize, &mut out.spans);
                out.spans.push(suffix);
            }
            previous = Some(id);
        }
    }
    close(&mut run, out.text.len(), &mut out.spans);
    // A removed hyphen may have shortened the text under an open span.
    let len = out.text.len() as u32;
    for span in &mut out.spans {
        span.end = span.end.min(len);
        span.start = span.start.min(span.end);
    }
    out.spans.retain(|s| {
        s.end > s.start
            && out.text.is_char_boundary(s.start as usize)
            && out.text.is_char_boundary(s.end as usize)
    });
    out
}

pub(crate) fn non_space_chars(text: &str) -> u64 {
    text.chars().filter(|c| !c.is_whitespace()).count() as u64
}

#[test]
fn false_ocr_blanks_preserve_provenance_and_style_boundaries() {
    use super::{Origin, Rect};
    let sample = |a: &str, b: &str, join: Join, edit: fn(&mut Word)| {
        let mut left = Word {
            text: a.to_string(),
            size: 10.0,
            bbox: Rect::new(10., 10., 15., 10.),
            origin: Origin::Ocr,
            ..Word::default()
        };
        let right = Word {
            text: b.to_string(),
            bbox: Rect::new(27., 10., 18., 10.),
            ..left.clone()
        };
        edit(&mut left);
        let page = PageInput {
            words: vec![left, right],
            ..PageInput::default()
        };
        let mut stats = DocStats::measure(std::iter::once(&page));
        stats.ocr_english = true;
        let ctx = Ctx {
            observed: None,
            whole: &[],
            page: &page,
            fonts: &[],
            stats: &stats,
        };
        let line = Line::build(&ctx, vec![0, 1]);
        let result = compose(&ctx, &[&line], join);
        assert_eq!(page.words[0].text, a);
        assert_eq!(page.words[1].text, b);
        result.text
    };
    let unchanged: fn(&mut Word) = |_| {};
    assert_eq!(
        sample("distri", "bution,", Join::Flow, unchanged),
        "distribution,"
    );
    assert_eq!(sample("F", "ollowing", Join::Flow, unchanged), "Following");
    for (a, b) in [
        ("a", "new"),
        ("no", "es"),
        ("in", "to"),
        ("T", "Smith"),
        ("12", "345"),
        ("x", "200"),
        ("I", "sland"),
    ] {
        assert_eq!(sample(a, b, Join::Flow, unchanged), format!("{a} {b}"));
    }
    for edit in [
        (|w: &mut Word| w.font = 1) as fn(&mut Word),
        |w| w.line = 1,
        |w| w.origin = Origin::Native,
        |w| w.marks.underline = true,
        |w| w.bbox.x = 1.,
    ] {
        assert_eq!(
            sample("distri", "bution", Join::Flow, edit),
            "distri bution"
        );
    }
    for mode in [Join::Cell, Join::Lines] {
        assert_eq!(sample("distri", "bution", mode, unchanged), "distri bution");
    }
}
