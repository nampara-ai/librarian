//! Lines, document statistics and text composition.
use super::bidi::{self, Kind};
use super::geom::{median, quantile, union_all};
use super::labels;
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
    /// The width of the word space of each font, in type sizes.
    spaces: HashMap<u32, f32>,
    /// Lines that run over the pages, by page number.
    pub running: HashMap<u32, Vec<super::running::Line>>,
}

pub(crate) struct OpticalSource<'a> {
    pub words: &'a [Word],
    /// At index i, the fitter admitted both i and i+1 into the same run.
    pub joined: &'a [bool],
}

pub(crate) struct Ctx<'a> {
    pub page: &'a PageInput,
    /// Source slots before optical alignment, only on fitted pages.
    pub observed: Option<OpticalSource<'a>>,
    /// Sorted first slots of two-part readings supported by the scan layer.
    pub whole: &'a [u32],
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
        let top = a.y.max(b.y);
        let bottom = a.bottom().min(b.bottom());
        top < bottom
            && self.page.rules.iter().any(|r| {
                r.h > r.w && r.cx() > a.cx() && r.cx() < b.cx() && r.bottom() > top && r.y < bottom
            })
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

/// The line on which a word stands. The signs of TeX that grow with a formula hang from
/// their own baseline and have their middle at the height of a minus sign.
pub(crate) fn word_baseline(word: &Word) -> f32 {
    let (own, size) = (set_baseline(word), word_size(word));
    let sign = |c: char| "∑∏∐∫∬∭∮⋃⋂⋁⋀⨀⨁⨂⨄⨆√()[]{}|‖/\\⌊⌋⌈⌉⟨⟩".contains(c);
    let hangs = !word.rotated
        && own < word.bbox.cy()
        && word.bbox.h >= 0.9 * size
        && !word.text.is_empty()
        && word.text.chars().all(|c| sign(c) || brace_part(c));
    if hangs {
        word.bbox.cy() + 0.25 * size
    } else {
        own
    }
}

/// The parts of which TeX builds a high bracket.
fn brace_part(c: char) -> bool {
    matches!(c, '⎛'..='⎳' | '⏐')
}

/// The baseline on which a word is set in the file.
pub(crate) fn set_baseline(word: &Word) -> f32 {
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

/// Whether a line ends inside a term: with a slash or a dash directly after a
/// letter or digit, or with a hyphen after a digit. Lines from right to left are
/// left alone, because their numbers run the other way.
fn runs_on(left: &str, right: &str) -> bool {
    let leftward = |c: char| matches!(c, '\u{590}'..='\u{8ff}');
    let mut ends = left.chars().rev();
    let sign = ends.next();
    let Some(before) = ends.next().filter(|c| c.is_alphanumeric()) else {
        return false;
    };
    let inner = match sign {
        Some('/' | '–' | '—') => true,
        Some(sign) => hyphen_char(sign) && before.is_numeric(),
        None => false,
    };
    inner
        && right.starts_with(char::is_alphanumeric)
        && !left.contains(leftward)
        && !right.contains(leftward)
}

#[test]
fn a_term_goes_on_after_a_sign_at_the_line_end() {
    for (left, right) in [("4/22/", "2025"), ("1939–", "1945"), ("555-", "0142")] {
        assert!(runs_on(left, right), "{left} {right}");
    }
    for (left, right) in [
        ("/", "or"),
        ("and/", "(or"),
        ("–", "then"),
        ("ב21-", "בינואר"),
    ] {
        assert!(!runs_on(left, right), "{left} {right}");
    }
}

/// A word that ends with a hyphen directly after a letter. Some print shops set the
/// hyphen with the glyph of the minus. Behind a single letter that is a formula.
pub(crate) fn ends_with_break_hyphen(text: &str) -> bool {
    let mut chars = text.chars().rev();
    let sign = chars.next();
    let mut lower = chars.clone().take(2).filter(|c| c.is_lowercase());
    sign.is_some_and(hyphen_char) && chars.next().is_some_and(char::is_alphabetic)
        || sign == Some('\u{2212}') && lower.nth(1).is_some()
}

#[test]
fn a_minus_behind_a_word_is_its_hyphen() {
    for (text, hyphen) in [("ενδιαφέρο−", true), ("x−", false), ("10−", false)] {
        assert_eq!(ends_with_break_hyphen(text), hyphen, "{text}");
    }
}

/// Whether the words parted at line ends are compounds as far as the document tells: none
/// of them occurs in one piece, and at least half are found with their hyphen, or begin
/// like another word with a hyphen, as `mill-` and `l-` do in Maltese.
fn compounds(parted: &[(String, String)], vocab: &HashSet<String>) -> bool {
    let first = vocab.iter().filter_map(|word| word.split_once(hyphen_char));
    let first: HashSet<&str> = first.map(|(first, _)| first).collect();
    let whole = |(head, tail): &(String, String)| vocab.contains(&format!("{head}{tail}"));
    let known = |(head, tail): &&(String, String)| {
        vocab.contains(&format!("{head}-{tail}"))
            || first.contains(head.rsplit(hyphen_char).next().unwrap_or(head))
    };
    let kept = parted.iter().filter(known).count();
    kept > 0 && kept * 2 >= parted.len() && !parted.iter().any(whole)
}

#[test]
fn a_document_tells_whether_it_divides_words() {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<HashSet<_>>();
    let parted = |list: &[(&str, &str)]| {
        let pairs = list.iter().map(|(a, b)| (a.to_string(), b.to_string()));
        pairs.collect::<Vec<_>>()
    };
    let maltese = words(&["l-ewwel", "mill-qorti", "opposizzjoni"]);
    let ends = parted(&[("l", "istess"), ("mill", "appellant"), ("fil", "passagg")]);
    assert!(compounds(&ends, &maltese));
    let divided = parted(&[("l", "istess"), ("oppo", "sizzjoni")]);
    assert!(!compounds(&divided, &maltese));
    assert!(!compounds(
        &parted(&[("regulamenta", "riamente")]),
        &maltese
    ));
    assert!(!compounds(&[], &maltese));
}

impl DocStats {
    /// The word space of a font. In a typewriter face it is twice as wide as in others.
    pub fn space(&self, font: u32) -> f32 {
        self.spaces.get(&font).copied().unwrap_or(0.3)
    }

    pub fn measure<'a>(pages: impl Iterator<Item = &'a PageInput>) -> Self {
        // Character-weighted mode of half-point sizes.
        let mut ocr = false;
        let mut histogram: HashMap<i32, usize> = HashMap::new();
        let mut vocab = HashSet::new();
        let mut ratios = Vec::new();
        let (mut line_count, mut hyphen_ends) = (0usize, 0usize);
        let mut parted = Vec::new();
        let mut gaps: HashMap<u32, Vec<f32>> = HashMap::new();
        for page in pages {
            let mut previous: Option<(u32, f32, f32, Rect)> = None; // line, baseline, size, bbox
            let mut current: Option<(u32, f32, f32, Rect)> = None;
            let mut last_text: &str = "";
            let mut last: Option<&Word> = None;
            let hidden_layer = page.has_hidden_ocr_layer();
            for word in page
                .words
                .iter()
                .filter(|w| !w.rotated && page.readable(w, hidden_layer))
            {
                ocr |= word.origin == super::Origin::Ocr;
                let written =
                    |w: &Word| w.text.contains(|c: char| c.is_alphabetic() && !unspaced(c));
                if let Some(last) = last.replace(word)
                    && (last.line, last.font) == (word.line, word.font)
                    && written(last)
                    && written(word)
                {
                    let gap = (word.bbox.x - last.bbox.right()) / word_size(word);
                    if (0.1..1.0).contains(&gap) {
                        gaps.entry(word.font).or_default().push(gap);
                    }
                }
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
                                if word.text.starts_with(char::is_lowercase) {
                                    parted.push((core_token(last_text), core_token(&word.text)));
                                }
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
        let joined = compounds(&parted, &vocab);
        DocStats {
            body,
            pitch,
            vocab,
            english,
            ocr_english: ocr && evidence >= 16,
            running: HashMap::new(),
            // Hyphenated typesetting breaks a few percent of all lines; a ragged
            // document only ends a line on a hyphen when a compound lands there.
            hyphenating: line_count >= 20 && hyphen_ends * 50 >= line_count && !joined,
            spaces: gaps
                .into_iter()
                .filter(|(_, gaps)| gaps.len() >= 3)
                .map(|(font, mut gaps)| (font, median(&mut gaps)))
                .collect(),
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

/// Characters that fill a square each, with the signs set among them. Such a sign
/// can leave half of its square empty.
fn square(c: char) -> bool {
    wide(c) || matches!(c, '\u{3000}'..='\u{303f}' | '\u{ff01}'..='\u{ff60}')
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
        // The size of a word read from a picture is the height of its ink. Beside
        // words of the file, a logo or a label must not set the type of the line.
        let native = |id: &u32| ctx.word(*id).origin == super::Origin::Native;
        let mixed = words.iter().any(native);
        let typed = |id: &u32| !mixed || ctx.word(*id).origin != super::Origin::Ocr;
        let mut sizes = Vec::with_capacity(words.len());
        let mut baselines = Vec::with_capacity(words.len());
        let (mut chars, mut bold, mut italic, mut mono) = (0usize, 0usize, 0usize, 0usize);
        for &id in &words {
            let word = ctx.word(id);
            let count = word.text.chars().count();
            chars += count;
            if typed(&id) {
                sizes.push(word_size(word));
                baselines.push(word_baseline(word));
            }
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
            .filter(|id| typed(id))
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
            // The entry of a table can be as short as the mark behind it.
            let gap = (small.bbox.x - other.bbox.right()) / other.size.max(1.0);
            let behind = small.words.len() == 1 && (-0.1..=0.6).contains(&gap);
            let attached = small.size <= other.size * 0.85
                && small.bbox.overlap_y(&other.bbox) >= 0.5 * small.bbox.h.max(0.1)
                && small.bbox.x >= other.bbox.x - other.size
                && small.bbox.right() <= other.bbox.right() + 2.0 * other.size
                && (small.chars * 4 <= other.chars.max(1) || behind);
            let anchored = anchors.is_some_and(|(before, after)| {
                other.words.contains(&before) && other.words.contains(&after)
            });
            if anchored || (attached && anchors.is_none()) {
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

/// The rest of a telephone number behind its area code, such as ` 983-6800`, and not
/// a span of years.
fn telephone(rest: &str) -> bool {
    let rest = rest.trim_start();
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let after = rest[digits..].strip_prefix(['-', '\u{2010}', '\u{2011}', '\u{2013}']);
    let after = after.unwrap_or_default().bytes();
    let years = digits == 4 && (rest.starts_with("19") || rest.starts_with("20"));
    (3..=5).contains(&digits) && !years && after.take_while(u8::is_ascii_digit).count() == 4
}

/// A decimal digit of any script. Each script has its ten digits in a row.
fn decimal(c: char) -> bool {
    const ZEROS: [u32; 19] = [
        0x660, 0x6F0, 0x7C0, 0x966, 0x9E6, 0xA66, 0xAE6, 0xB66, 0xBE6, 0xC66, 0xCE6, 0xD66, 0xDE6,
        0xE50, 0xED0, 0xF20, 0x1040, 0x17E0, 0xFF10,
    ];
    let code = u32::from(c);
    c.is_ascii_digit() || ZEROS.iter().any(|zero| (*zero..zero + 10).contains(&code))
}

/// The end of a list marker in another script: a number such as `๑.` or `（２）`, a letter
/// before a closing bracket such as `β)`, or an encircled number. A letter with a full
/// stop is as often an abbreviation, as in `г. Москва`.
fn foreign_marker(text: &str) -> Option<usize> {
    let open = text.strip_prefix(['(', '（']).unwrap_or(text);
    let first = open.chars().next()?;
    if matches!(first, '\u{2460}'..='\u{2473}' | '\u{2776}'..='\u{2793}') {
        return (open.len() == text.len()).then_some(first.len_utf8());
    }
    let rest = open.trim_start_matches(decimal);
    let number = &open[..open.len() - rest.len()];
    let (rest, ends) = match number.chars().count() {
        0 if first.is_ascii() || !first.is_alphabetic() => return None,
        // Of the characters that fill a square, only some serve to count.
        0 if wide(first)
            && !matches!(first, 'ア'..='ン')
            && !"一二三四五六七八九十".contains(first) =>
        {
            return None;
        }
        0 => (&open[first.len_utf8()..], ")）"),
        1..=3 if number.is_ascii() => (rest, "）．"),
        1..=3 => (rest, ".)）．۔"),
        _ => return None,
    };
    let end = rest.chars().next().filter(|c| ends.contains(*c))?;
    Some(text.len() - rest.len() + end.len_utf8())
}

/// Length in bytes of a leading list marker and its following whitespace.
pub(crate) fn list_marker(text: &str) -> Option<usize> {
    let first = text.chars().next()?;
    // Symbol and dingbat fonts map their bullets into the private-use area.
    // The shapes and ornaments of Wingdings are bullets too.
    let symbol = matches!(first, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{10FFFD}'
        | '\u{2B08}'..='\u{2B4F}' | '\u{2B56}'..='\u{2BFF}' | '\u{1F650}'..='\u{1F67F}'
        | '\u{1F780}'..='\u{1F8FF}' | '⚫' | '◼' | '◾' | '⧫' | '⦁' | '✶');
    let marker_end = if symbol || "•◦▪▫‣⁃●○■□−‒–—-*·➢►▶▷✓✔✗✘❏❐❑❒❖◆◇➔➤☐☑☒⎯▸▹♦◉➙➜➣・".contains(first)
    {
        first.len_utf8()
    } else if let Some(end) = foreign_marker(text) {
        end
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
            Some(b')') if telephone(&text[i + 1..]) => return None,
            Some(b'.') | Some(b')') => i + 1,
            _ => return None,
        }
    };
    let rest = &text[marker_end..];
    let space = rest.len() - rest.trim_start().len();
    // "(10)The board" has no room for the space. Numbers as wide as a Chinese character
    // need none: `１．`, `（２）` and `①`. `２．５` is a number.
    let mark = &text[..marker_end];
    let digit = |c: char| ('０'..='９').contains(&c);
    let broad =
        ('①'..='⑳').contains(&first) || (mark.ends_with(['）', '．']) && mark.contains(digit));
    let mut next = rest.chars();
    let glued = if broad {
        next.next().is_some_and(|c| !c.is_numeric())
    } else {
        text.starts_with('(')
            && next.next().is_some_and(char::is_uppercase)
            && next.next().is_some_and(char::is_lowercase)
    };
    ((space > 0 || glued) && !rest.trim_start().is_empty()).then_some(marker_end + space)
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

/// Whether a line in small letters goes on with the sentence of the line above:
/// that one breaks off, and its next word had no room before `right`.
pub(crate) fn goes_on(ctx: &Ctx, upper: &[u32], lower: &[u32], right: f32) -> bool {
    let (Some(first), Some(last), Some(next)) = (upper.first(), upper.last(), lower.first()) else {
        return false;
    };
    let (first, last, next) = (ctx.word(*first), ctx.word(*last), ctx.word(*next));
    let size = word_size(last).max(1.0);
    let text = next.text.as_str();
    let small = text.starts_with(char::is_lowercase)
        && !text.ends_with(':')
        && !text.contains(['@', '/'])
        && list_marker(&format!("{text} ")).is_none();
    let open = last
        .text
        .ends_with(|c: char| c.is_alphanumeric() || ",)’”-–".contains(c))
        && !leader(&last.text);
    let aligned = (-4.0 * size..=0.5 * size).contains(&(next.bbox.x - first.bbox.x));
    upper.len() >= 5
        && (word_size(next) - size).abs() <= 0.05 * size
        && small
        && open
        && !sentence_end(&last.text)
        && aligned
        && last.bbox.right() + 0.25 * size + next.bbox.w > right
}

/// "Figure 3: ...", "Table 2.1 Results", "Source: ..." — a label, a number,
/// then a separator or a capitalised title. "Table 3 lists the pins" is prose.
pub(crate) fn caption_like(text: &str) -> bool {
    let trimmed = text.trim_start();
    if labels::source(trimmed) {
        return true;
    }
    let first = trimmed.split_whitespace().next().unwrap_or_default();
    let Some((_, glued)) = labels::label(first) else {
        // Hungarian puts the number first: "3. táblázat".
        let mut words = trimmed.split_whitespace();
        return words.next().is_some_and(labels::number)
            && words
                .next()
                .and_then(|word| labels::label(word))
                .is_some_and(|(_, rest)| rest.starts_with(['.', ':']));
    };
    if glued == ":" {
        return true;
    }
    let rest = &trimmed[first.len() - glued.len()..];
    let rest = rest.strip_prefix('.').unwrap_or(rest);
    let apart = rest.starts_with(char::is_whitespace);
    if !apart && first.is_ascii() {
        return false;
    }
    let rest = rest.trim_start();
    let number: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || ".-–".contains(*c))
        .collect();
    if number.is_empty() || number.chars().count() > 7 || !labels::number(&number) {
        return false;
    }
    let after = &rest[number.len()..];
    if number.ends_with('.') || after.is_empty() {
        return true;
    }
    match after.chars().next() {
        Some(':' | '|' | '—') => true,
        Some(c) if c.is_whitespace() => after.trim_start().chars().next().is_some_and(|c| {
            c.is_uppercase()
                || c.is_ascii_digit()
                || c.is_alphabetic() && !c.is_lowercase()
                || "\"“«„(:—–-".contains(c)
        }),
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
    /// Lines stay on separate lines (code, stacked cell items).
    Lines,
}

#[derive(Clone, PartialEq, Default)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    marks: super::Marks,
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
    let size = line.size.max(1.0);
    let rise = (line.baseline - word_baseline(word)) / size;
    // Browsers set marks at five sixths of the letter. A number in slightly smaller type
    // is one only where it follows its letter without a gap.
    let follows = || {
        let last = index.checked_sub(1).and_then(|at| line.words.get(at));
        let gap = last.map(|id| word.bbox.x - ctx.word(*id).bbox.right());
        gap.is_some_and(|gap| (-0.2 * size..=0.12 * size).contains(&gap))
    };
    let slight = word_size(word) <= 0.9 * size && rise.abs() >= 0.15;
    let mark = small(word) || (slight && word.text.chars().count() <= 3 && follows());
    if !mark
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
    let near = |other: &super::Word| {
        let gap = (word.bbox.x - other.bbox.right()).max(other.bbox.x - word.bbox.right());
        gap <= 0.45 * size
    };
    let beside = [index.wrapping_sub(1), index + 1]
        .into_iter()
        .filter_map(|at| line.words.get(at))
        .any(|id| near(ctx.word(*id)));
    if beside && (0.15..=0.75).contains(&rise) {
        Script::Raised
    } else if beside && (-0.5..=-0.06).contains(&rise) && mark_like(&word.text, true) {
        Script::Lowered
    } else {
        Script::Level
    }
}

/// Whether a lowered part of a word stands behind its letter, as the word
/// `room` behind `T`. Its length then says nothing against it.
fn index_of_a_letter(before: &str, part: &str) -> bool {
    let base = |c: char| c.is_alphanumeric() || matches!(c, ')' | ']' | '}' | '|');
    before.ends_with(base) && part.chars().nth(24).is_none()
}

/// Whether a word begins with the raised number of a note and goes on with the
/// note itself. The mass number of an isotope stands before one or two letters.
fn opens_a_note(text: &str, first: Script, end: usize) -> bool {
    let (mark, rest) = text.split_at(end);
    first == Script::Raised
        && !mark.contains(char::is_alphabetic)
        && rest.chars().take_while(|c| c.is_alphabetic()).count() > 2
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
        let part = &word.text[from..to];
        let index = run.lowered && index_of_a_letter(&word.text[..from], part);
        let script = if !index && !mark_like(part, run.lowered) {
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
        inner: None,
        behind: false,
    });
    assert!(segments(&word, Script::Level) == vec![(0..2, Script::Level), (2..4, Script::Raised)]);
}

#[test]
fn a_whole_word_can_be_the_index_of_a_letter() {
    let lowered = |text: &str, start| {
        let word = super::Word {
            text: text.into(),
            scripts: vec![super::ScriptRun {
                start,
                end: text.len() as u32,
                lowered: true,
                inner: None,
                behind: false,
            }],
            ..Default::default()
        };
        segments(&word, Script::Level).last().map(|part| part.1) == Some(Script::Lowered)
    };
    assert!(lowered("Troom", 1) && lowered("max(j=0,...,n", 3));
    assert!(!lowered("'ROOM", 1));
}

#[test]
fn a_raised_number_before_a_note_is_no_part_of_its_first_word() {
    assert!(opens_a_note("1Department", Script::Raised, 1));
    assert!(!opens_a_note("18F-FDG", Script::Raised, 2));
    assert!(!opens_a_note("1Department", Script::Level, 1));
}

/// First parts that English sets off with a hyphen before a word of its own.
const PREFIXES: [&str; 10] = [
    "anti", "co", "ex", "mid", "multi", "non", "post", "pre", "self", "semi",
];

/// Whether no program that divides words at line ends could have set the hyphen.
fn compound(left: &str, right: &str, english: bool) -> bool {
    let (head, tail) = (core_token(left), core_token(right));
    let last = head.rsplit(hyphen_char).next().unwrap_or(&head);
    // Capitals do not turn into small letters inside a word, as in `PCR-based`.
    let stem = left.trim_end_matches(hyphen_char);
    if stem.ends_with(char::is_uppercase) || last.chars().nth(1).is_none() {
        return true;
    }
    // Malay repeats words, also within a longer one.
    let ends = tail.char_indices().map(|(at, c)| at + c.len_utf8());
    let repeated = ends.skip(3).any(|end| last.ends_with(&tail[..end]));
    if repeated || (last == tail && tail.chars().nth(2).is_some()) {
        return true;
    }
    let next = tail.split(hyphen_char).next().unwrap_or(&tail);
    let inner = head.len() > last.len() && (last.len() < 3 || recognized(last));
    english && recognized(next) && (inner || PREFIXES.contains(&last))
}

#[test]
fn a_hyphen_that_no_program_sets_stays_at_the_line_end() {
    for (left, right) in [("PCR-", "based"), ("e-", "mail"), ("masing-", "masing")] {
        assert!(compound(left, right, false), "{left}{right}");
    }
    for (left, right) in [("agent-to-", "agent"), ("non-", "gas")] {
        assert!(compound(left, right, true), "{left}{right}");
    }
    for (left, right) in [("mass-pro-", "duced"), ("Hobo-", "ken"), ("enter-", "tain")] {
        assert!(!compound(left, right, true), "{left}{right}");
    }
}

/// Whether two parts of a word make up an address of the web or of electronic mail.
fn address(left: &str, right: &str) -> bool {
    let link = |text: &str| text.contains("://") || text.contains("www.");
    let mail = |text: &str| {
        let inside = text.trim_matches(|c: char| !c.is_alphanumeric());
        inside
            .split_once('@')
            .is_some_and(|(_, host)| host.contains('.'))
    };
    link(left) || mail(&format!("{left}{right}"))
}

#[test]
fn the_hyphen_of_an_address_is_kept() {
    assert!(address("sanna-", "mari.renfors@samk.fi"));
    assert!(address("office@plast-", "box.com,"));
    assert!(address("(https://csi-", "cop.eu/mooc)"));
    assert!(!address("regulamenta-", "riamente"));
    assert!(!address("work@", "home"));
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
    if address(left, right) {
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
    !stats.hyphenating || compound(left, right, stats.english)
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

fn one_ocr_word(ctx: &Ctx, first: u32, second: u32, join: Join) -> bool {
    let a = ctx.source_word(first);
    let b = ctx.source_word(second);
    if join == Join::Flow && ctx.stats.ocr_english && split_ocr_word(a, b) {
        return true;
    }
    if first.checked_add(1) != Some(second) || ctx.whole.binary_search(&first).is_err() {
        return false;
    }
    match join {
        Join::Flow => true,
        // A blank inside a cell may mark a field boundary. Only collapse
        // touching ink if the document also contains the intact word.
        Join::Cell => {
            (a.bbox.right() - b.bbox.x).abs() <= 0.01 * word_size(a).min(word_size(b))
                && ctx
                    .stats
                    .vocab
                    .contains(&format!("{}{}", a.text, b.text).to_ascii_lowercase())
        }
        Join::Lines => false,
    }
}

fn same_ocr_run(left: &Word, right: &Word) -> bool {
    left.line == right.line
        && left.font == right.font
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
pub(super) fn corroborated_boundaries(page: &PageInput) -> Vec<u32> {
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
        let Some([a, b]) = page
            .words
            .get(i..)
            .and_then(|words| words.first_chunk::<2>())
        else {
            continue;
        };
        if claims[i] == 1
            && claims[i + 1] == 0
            && old.hidden
            && matches!(old.origin, Origin::Native | Origin::OcrLayer)
            && !old.rotated
            && !old.leftward
            && old.quarter_turns == 0
            && old.scripts.is_empty()
            && old.superscript_start.is_none()
            && old.marks.is_empty()
            && old.text.strip_prefix(a.text.as_str()) == Some(b.text.as_str())
            && same_ocr_run(a, b)
            && supports_one_word(a, b, old.bbox)
        {
            boundaries.push(id);
        }
    }
    boundaries.sort_unstable();
    boundaries
}

fn supports_one_word(left: &Word, right: &Word, prior: Rect) -> bool {
    let (a, b) = (left.text.as_str(), right.text.as_str());
    if !(4..=24).contains(&(a.len() + b.len()))
        || a.len() < 2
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

/// Join lines into text with inline style spans and repaired line breaks.
pub(crate) fn compose(ctx: &Ctx, lines: &[&Line], join: Join) -> Composed {
    compose_indented(ctx, lines, join, &[])
}

pub(super) fn compose_indented(ctx: &Ctx, lines: &[&Line], join: Join, indents: &[u8]) -> Composed {
    let mut out = Composed::default();
    let mut run: Option<(Style, u32)> = None;
    let style_of = |id: u32| -> Style {
        let word = ctx.word(id);
        // A table often uses a different weight from the surrounding prose.
        // Page-wide OCR estimates can mark entire numeric columns as bold.
        // Keep that estimate on the word. Cell values retain native styling,
        // links and visible marks such as a strike through a deleted amount.
        let font = ctx
            .font(id)
            .filter(|_| join != Join::Cell || !word.ocr_typography());
        let link = ctx
            .page
            .links
            .iter()
            .find(|l| l.uri.is_some() && l.rect.contains_center(&word.bbox))
            .and_then(|l| l.uri.clone());
        Style {
            bold: font.is_some_and(|f| f.bold),
            italic: font.is_some_and(|f| f.italic),
            code: font.is_some_and(|f| f.mono),
            marks: word.marks,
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
                highlight: style.marks.highlight,
                link: style.link,
                change: None,
            });
        }
    };
    let mut previous: Option<u32> = None;
    for (line_index, line) in lines.iter().enumerate() {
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
            // Separator before this word.
            let mut separator = "";
            if let Some(before) = previous {
                let addressed = join != Join::Lines || word_index > 0;
                if addressed
                    && one_address(style.link.as_deref(), &ctx.word(before).text, &word.text)
                {
                    separator = "";
                } else if word_index > 0 {
                    let left = ctx.word(before);
                    let gap = word.bbox.x - left.bbox.right();
                    let stretched = gap < 0.6 * word_size(word)
                        && left.text.ends_with(square)
                        && word.text.starts_with(square);
                    let gap = gap.max(left.bbox.x - word.bbox.right());
                    let trailing = gap < 0.15 * word_size(word)
                        && word.text.starts_with([',', ';', '.', ')'])
                        && !word.text.contains(char::is_alphanumeric)
                        && !word.text.starts_with("..")
                        && left.text.ends_with(char::is_alphanumeric);
                    // A label and its colon are often separate PDF spans.
                    let label = word.text == ":"
                        && left.text.ends_with(char::is_alphabetic)
                        && ctx.font(before).is_some_and(|f| f.bold && !f.mono)
                        && gap < 0.4 * word_size(word);
                    separator = if (word_index == 1 && line.drop_cap)
                        || stretched
                        || trailing
                        || label
                        || cjk_ordinal(ctx, line, word_index)
                        || (join != Join::Lines
                            && (ctx.stats.ocr_english || !ctx.whole.is_empty())
                            && !line.mono
                            && !style.code
                            && style.link.is_none()
                            && style.script == Script::Level
                            && run.as_ref().is_some_and(|(active, _)| *active == style)
                            && one_ocr_word(ctx, before, id, join)
                            && !ctx.divided(left.bbox, word.bbox))
                    {
                        ""
                    } else {
                        " "
                    };
                } else if join == Join::Lines {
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
                    } else if !solid(&left.text, &word.text) && !runs_on(&left.text, &word.text) {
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
            out.text.push_str(&word.text[first.0]);
            for (range, script) in parts {
                let mut next = style_of(id);
                next.script = script;
                if run.as_ref().is_none_or(|(s, _)| *s != next) {
                    close(&mut run, out.text.len(), &mut out.spans);
                    if word_index == 0 && opens_a_note(&word.text, first.1, range.start) {
                        out.text.push(' ');
                    }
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
fn a_logo_beside_the_text_does_not_set_the_type_of_the_line() {
    use super::{Origin, Rect};
    let word = |text: &str, x: f32, size: f32, origin| Word {
        text: text.into(),
        bbox: Rect::new(x, 40.0 - size, 40.0, size),
        size,
        origin,
        ..Word::default()
    };
    let page = PageInput {
        words: vec![
            word("Upstage", 10.0, 14.0, Origin::Ocr),
            word("Traditional", 100.0, 9.0, Origin::Native),
        ],
        ..PageInput::default()
    };
    let stats = DocStats::measure(std::iter::once(&page));
    let ctx = Ctx {
        observed: None,
        whole: &[],
        page: &page,
        fonts: &[],
        stats: &stats,
    };
    assert_eq!(Line::build(&ctx, vec![0, 1]).size, 9.0);
    assert_eq!(Line::build(&ctx, vec![0]).size, 14.0);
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
