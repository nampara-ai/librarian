//! Paragraph formation and role assignment inside one column of text.
use super::geom::{median, quantile, union_all};
use super::text::{
    Composed, Ctx, Join, Line, caption_like, compose, leader, lines_from, list_marker,
    section_number, sentence_end,
};
use super::{Origin, Rect, Role, Span};

pub(crate) struct Draft {
    pub role: Role,
    pub text: String,
    pub spans: Vec<Span>,
    pub bbox: Rect,
    pub size: f32,
    pub bold: bool,
    pub words: Vec<u32>,
    pub italic: bool,
    pub lines: usize,
    /// Distance from the previous block, in ordinary line steps.
    pub gap_above: f32,
    pub stacked: bool,
    /// A printed index locator closes the entry even across a column break.
    pub complete_entry: bool,
    pub hyphens_removed: u32,
    pub hyphens_kept: u32,
}

impl Draft {
    // Apply only when the layout reader also sees a section here.
    fn display_label(&self, body: f32) -> bool {
        if !self.bold || self.stacked || self.size < 0.95 * body || !(1..=3).contains(&self.lines) {
            return false;
        }
        let text = &self.text;
        let marked = || {
            self.spans
                .iter()
                .filter(|s| s.underline)
                .map(|s| (s.end - s.start) as usize)
                .sum::<usize>()
                * 10
                >= text.len() * 8
        };
        let plausible = match self.role {
            Role::Paragraph => {
                self.lines >= 2
                    && self.gap_above >= 1.3
                    && !text.starts_with(char::is_lowercase)
                    && !text.ends_with([':', ',', ';'])
                    && (!sentence_end(text) || marked())
            }
            Role::ListItem => {
                self.lines == 1 && text.starts_with(['■', '▪', '●', '◆', '•']) && all_caps(text)
            }
            _ => false,
        };
        plausible && !byline(text, &self.spans) && !identifier(text) && !leader(text)
    }

    fn follow(&mut self, number: Draft) {
        let shift = number.text.len() as u32 + 1;
        for span in &mut self.spans {
            span.start += shift;
            span.end += shift;
        }
        self.spans.splice(0..0, number.spans);
        self.text = format!("{} {}", number.text, self.text);
        self.bbox = self.bbox.union(&number.bbox);
        self.words.splice(0..0, number.words);
        self.lines += number.lines;
        self.gap_above = number.gap_above;
        self.stacked = number.stacked;
        self.hyphens_removed += number.hyphens_removed;
        self.hyphens_kept += number.hyphens_kept;
    }
}

struct Block {
    lines: Vec<Line>,
    stacked: bool,
    indents: Vec<u8>,
    mono_prose: bool,
}

/// A fixed pitch is also common in form labels, counters and callouts.
/// Keep the source lines intact. Only request a verbatim Markdown block
/// with evidence from syntax, a measured indent grid, or the page layout.
fn literal(ctx: &Ctx, block: &Block, text: &str) -> bool {
    !block.indents.is_empty()
        || super::typewriter::program_text(text)
        || ctx.page.regions.as_ref().is_some_and(|regions| {
            regions.iter().any(|region| {
                region.kind == super::RegionKind::Code
                    && block
                        .lines
                        .iter()
                        .all(|line| region.bbox.contains_center(&line.bbox))
            })
        })
}

/// Take the first group with fixed line spacing and size. Font changes
/// are allowed only when probing a detected code area.
fn mono_run(lines: &[Line], pitch: f32, mixed: bool) -> &[Line] {
    lines
        .chunk_by(|a, b| {
            let step = b.baseline - a.baseline;
            a.mono
                && b.mono
                && (mixed || (a.bold == b.bold && a.italic == b.italic))
                && (a.size - b.size).abs() <= 0.02 * a.size
                && step >= 0.4 * a.size
                && step <= 1.2 * pitch * a.size.max(b.size)
        })
        .next()
        .unwrap_or_default()
}

/// A syntax highlighter can change the font of individual keywords. Only
/// cross these boundaries in a marked code area, with one consistent
/// character pitch and a visible opener at each indentation increase.
fn highlighted_indents(ctx: &Ctx, lines: &[Line], pitch: f32) -> Option<Vec<u8>> {
    let [first, second, _, ..] = lines else {
        return None;
    };
    if !first.mono
        || !second.mono
        || second.bbox.x <= first.bbox.x + 0.4 * first.size
        || !ctx
            .word(*first.words.last()?)
            .text
            .ends_with([':', '{', '[', '('])
    {
        return None;
    }
    let region = ctx
        .page
        .regions
        .as_ref()?
        .iter()
        .find(|r| r.kind == super::RegionKind::Code && r.bbox.contains_center(&first.bbox))?;
    // Bound probes on malformed runs of successively deeper openers.
    let rows = mono_run(&lines[..lines.len().min(129)], pitch, true);
    if !(3..=128).contains(&rows.len()) {
        return None;
    }
    let face = ctx.word(*first.words.first()?).font;
    if !rows.iter().all(|l| region.bbox.contains_center(&l.bbox))
        || !rows
            .iter()
            .flat_map(|l| &l.words)
            .any(|&i| ctx.word(i).font != face)
    {
        return None;
    }
    code_indents(ctx, rows, true)
}

/// Intersect the possible advances rather than treating tight ink as a cell.
/// Each pair spans the first token and one space, with some uncertainty at
/// both origins. Longer spans constrain the pitch more than short ones.
fn code_indents(ctx: &Ctx, lines: &[Line], highlighted: bool) -> Option<Vec<u8>> {
    if lines.len() < 3 || !lines[0].mono {
        return None;
    }
    let first_id = *lines[0].words.first()?;
    let first = ctx.word(first_id);
    // Do not absorb an unrelated title just because the rows below it fit.
    let opening = ctx.word(*lines[0].words.last()?);
    if !opening.text.ends_with([':', '{', '[', '(']) && !first.text.ends_with(':') {
        return None;
    }
    let size = f64::from(first.size);
    if !size.is_finite() || size < 1.0 || !ctx.font(first_id)?.mono {
        return None;
    }
    let (mut low, mut high) = (0.45 * size, 0.8 * size);
    let mut supported = 0;
    let mut origin = f64::INFINITY;
    for line in lines {
        let text = line.text(ctx);
        if line.ocr_typography || leader(&text) || folio_line(ctx, line) || caption_like(&text) {
            return None;
        }
        origin = origin.min(f64::from(line.bbox.x));
        supported += usize::from(line.words.len() > 1);
        for (i, &id) in line.words.iter().enumerate() {
            let word = ctx.word(id);
            if (word.font != first.font && (!highlighted || !ctx.font(id)?.mono))
                || word.rotated
                || word.ocr_typography()
                || !word.size.is_finite()
                || (f64::from(word.size) - size).abs() > 0.02 * size
                || word.text.is_empty()
                || !word.text.bytes().all(|b| b.is_ascii_graphic())
                || !word.bbox.x.is_finite()
                || !word.bbox.w.is_finite()
                || word.bbox.w <= 0.0
            {
                return None;
            }
            // Ink can omit most of one cell across the two outer bearings.
            let n = word.text.len() as f64;
            let width = f64::from(word.bbox.w);
            low = low.max(width / (n + 0.2));
            high = high.min(width / (n - 0.95));
            if let Some(&next) = line.words.get(i + 1) {
                let span = f64::from(ctx.word(next).bbox.x) - f64::from(word.bbox.x);
                // Operators may have wider side bearings than names. Only
                // allow this for short punctuation inside highlighted code.
                let (lower, upper) = if highlighted
                    && word.text.len() <= 2
                    && word.text.bytes().all(|b| b.is_ascii_punctuation())
                {
                    (0.5, 1.5)
                } else {
                    (0.7, 1.3)
                };
                low = low.max(span / (n + upper));
                high = high.min(span / (n + lower));
            }
        }
    }
    if supported < 2 || low > high {
        return None;
    }

    let mut indents = Vec::with_capacity(lines.len());
    let mut previous = 0u8;
    let mut dash_level = None;
    for (i, line) in lines.iter().enumerate() {
        let offset = f64::from(line.bbox.x) - origin;
        let cells = offset / ((low + high) * 0.5);
        if !(0.0..=64.0).contains(&cells)
            || (cells - cells.round()).abs() > 0.3
            || (offset / low).round() != (offset / high).round()
        {
            return None;
        }
        let indent = cells.round() as u8;
        if indent.abs_diff(previous) > 8 {
            return None;
        }
        // Require a visible block opener on each increase. A heading over
        // ordinary hanging prose is not enough to establish nesting.
        if indent > previous {
            let parent = lines.get(i.checked_sub(1)?)?;
            let last = ctx.word(*parent.words.last()?);
            if !last.text.ends_with([':', '{', '[', '(']) {
                return None;
            }
            dash_level = (parent.words.len() == 1 && last.text.ends_with(':')).then_some(indent);
        }
        let text = line.text(ctx);
        if list_marker(&text).is_some() {
            if !text.starts_with("- ") || dash_level != Some(indent) {
                return None;
            }
        } else {
            dash_level = None;
        }
        indents.push(indent);
        previous = indent;
    }
    indents.iter().any(|&n| n > 0).then_some(indents)
}

/// Only override the literal reading for a whole flush-left native run.
/// Count connected words across items and optional framing prose together.
fn mono_list(ctx: &Ctx, run: &[Line], left: f32) -> bool {
    if run.len() < 3 || !run[0].mono {
        return false;
    }
    let mut previous = None;
    let mut items = 0;
    let mut closed = false;
    let mut pairs = 0;
    for line in run {
        let text = line.text(ctx);
        if line.ocr_typography
            || (line.bbox.x - left).abs() > 0.3 * line.size
            || leader(&text)
            || folio_line(ctx, line)
            || caption_like(&text)
            || line.words.iter().any(|&id| {
                let word = ctx.word(id);
                word.rotated || word.ocr_typography() || !ctx.font(id).is_some_and(|f| f.mono)
            })
            || line
                .words
                .windows(2)
                .any(|w| ctx.word(w[1]).bbox.x - ctx.word(w[0]).bbox.right() >= 1.5 * line.size)
        {
            return false;
        }
        let body = if let Some(end) = list_marker(&text) {
            let label = text[..end].trim_end();
            let digits = label.trim_start_matches('(').trim_end_matches(['.', ')']);
            let Ok(number) = digits.parse::<u32>() else {
                return false;
            };
            let style = (label.starts_with('('), label.ends_with(')'));
            if closed || previous.is_some_and(|expected| expected != (number, style)) {
                return false;
            }
            previous = Some((number + 1, style));
            items += 1;
            &text[end..]
        } else {
            closed = items > 0;
            text.as_str()
        };
        // Exclude numeric fields, citation brackets, operators, quoted literals
        // and docstring fences. Apostrophes and hyphens belong inside words.
        if !body.starts_with(char::is_alphabetic)
            || body.contains("''")
            || body.contains("--")
            || body
                .chars()
                .any(|c| !c.is_alphabetic() && !c.is_whitespace() && !".,:!?'-’".contains(c))
            || matches!(
                body.split_whitespace().next(),
                Some("def" | "class" | "import" | "return" | "yield" | "let" | "fn" | "print")
            )
        {
            return false;
        }
        let mut prior_word = false;
        for token in body.split_whitespace() {
            let word = token.trim_end_matches(['.', ',', ':', '!', '?']);
            if word.contains(['.', ',', ':', '!', '?']) || word.starts_with(['-', '\'']) {
                return false;
            }
            let natural = word.chars().any(char::is_lowercase);
            pairs += usize::from(prior_word && natural);
            prior_word = natural;
        }
    }
    items >= 3 && pairs >= 2
}

impl Block {
    fn first(&self) -> &Line {
        &self.lines[0]
    }
    fn last(&self) -> &Line {
        &self.lines[self.lines.len() - 1]
    }
}

/// A contents entry: text, a wide gap, then a page number at the line end.
fn formula(text: &str) -> bool {
    text.contains(['=', '→', '×', '÷', '≤', '≥', '≈', '±', '∑', '∫', '√'])
        || text
            .split_whitespace()
            .filter(|word| word.starts_with(|c: char| c.is_ascii_digit()))
            .count()
            >= 3
}

fn folio_line(ctx: &Ctx, line: &Line) -> bool {
    let [.., before, last] = line.words.as_slice() else {
        return false;
    };
    let (before, last) = (ctx.word(*before), ctx.word(*last));
    let text = last.text.trim_matches(|c: char| ".·…".contains(c));
    let number = !text.is_empty()
        && text.chars().count() <= 4
        && (text.chars().all(|c| c.is_ascii_digit()) || text.chars().all(|c| "ivxlc".contains(c)));
    number && last.bbox.x - before.bbox.right() >= 1.5 * line.size
}

fn deliberate_breaks(ctx: &Ctx, lines: &[Line], pitch: f32, body: f32, right: f32) -> Vec<bool> {
    let mut broken = vec![false; lines.len()];
    let mut start = 0;
    let runs = lines.chunk_by(|a, b| {
        let size = a.size.max(b.size).max(1.0);
        let step = b.baseline - a.baseline;
        !a.mono
            && !b.mono
            && a.bold == b.bold
            && (a.size - b.size).abs() <= 0.12 * size
            && size < 1.15 * body
            && step >= 0.4 * size
            && step <= 1.2 * pitch * size
    });
    for run in runs {
        let edge = run.iter().map(|l| l.bbox.right()).fold(f32::MIN, f32::max);
        let spare = |at: usize, limit: f32, slack: f32| {
            let (before, line) = (&run[at - 1], &run[at]);
            let first = line.words.first().map(|id| ctx.word(*id));
            let opens = first
                .and_then(|word| word.text.chars().next())
                .is_some_and(|c| !c.is_lowercase());
            let width = first.map_or(0.0, |word| word.bbox.w);
            let centred = (before.bbox.cx() - line.bbox.cx()).abs() <= 0.5 * line.size
                && (before.bbox.x - line.bbox.x).abs() > line.size;
            let end = if centred {
                before.bbox.cx() + 0.5 * before.bbox.w + 0.5 * width
            } else {
                before.bbox.right() + width
            };
            opens && end + (0.3 + slack) * line.size <= limit
        };
        let wraps = run.len() - 1;
        let near = (1..run.len()).filter(|&at| spare(at, edge, 1.0)).count();
        let wide: Vec<usize> = (1..run.len()).filter(|&at| spare(at, right, 3.0)).collect();
        if near > 0 && wide.len() * 10 >= wraps * 6 {
            for at in wide {
                broken[start + at] = true;
            }
        }
        start += run.len();
    }
    // A centered title stack, parallel field labels or a title over
    // multiple document IDs carry a deliberate break on every line.
    for (at, group) in lines.windows(3).enumerate() {
        let size = group[0].size.max(1.0);
        if group.iter().any(|l| {
            !l.bold
                || l.mono
                || l.ocr_typography
                || l.chars > 96
                || (l.size - size).abs() > 0.1 * size
        }) || group
            .windows(2)
            .any(|p| !(0.6..=1.8).contains(&((p[1].baseline - p[0].baseline) / size)))
        {
            continue;
        }
        let centered = group
            .iter()
            .all(|l| (l.bbox.cx() - group[0].bbox.cx()).abs() <= 0.6 * size)
            && group
                .iter()
                .any(|l| (l.bbox.w - group[0].bbox.w).abs() > size);
        let attached = group
            .iter()
            .all(|l| (l.bbox.x - group[0].bbox.x).abs() <= 0.6 * size);
        if !centered && !attached {
            continue;
        }
        let text = group.iter().map(|l| l.text(ctx)).collect::<Vec<_>>();
        let display = centered
            && size <= 1.15 * body
            && (text.iter().all(|s| all_caps(s))
                || text.iter().any(|s| s.contains(char::is_numeric)))
            && text
                .iter()
                .all(|s| s.starts_with(char::is_uppercase) && !sentence_end(s));
        let fields = attached
            && text.iter().all(|s| {
                s.split_once(':')
                    .is_some_and(|(key, _)| key.split_whitespace().count() <= 5 && all_caps(key))
            });
        let ids = attached
            && text[1..]
                .iter()
                .all(|s| identifier(s) && s.split_whitespace().count() == 1);
        if display || fields || ids {
            broken[at + 1..=at + 2].fill(true);
        }
    }
    // A centered, underlined subtitle can sit as close as a
    // wrapped continuation line, even below a plain title.
    for (at, pair) in lines.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let underlined = |line: &Line| line.words.iter().all(|&i| ctx.word(i).marks.underline);
        if b.bbox.x > a.bbox.x + b.size
            && b.bbox.right() < a.bbox.right() - b.size
            && underlined(b)
            && !underlined(a)
            && all_caps(&b.text(ctx))
            && a.text(ctx).split_whitespace().take(2).all(all_caps)
        {
            broken[at + 1] = true;
        }
    }
    // Bilingual titles often put the translation immediately below
    // the original, using the same size and weight for both scripts.
    for (at, pair) in lines.windows(2).enumerate() {
        if !pair.iter().all(|l| l.bold && !l.mono && l.size >= body) {
            continue;
        }
        let first = pair[0].text(ctx);
        let second = pair[1].text(ctx);
        if first.chars().filter(|&c| super::text::wide(c)).count() >= 2
            && second.starts_with(|c: char| c.is_ascii_uppercase())
            && !second.contains(super::text::wide)
        {
            broken[at + 1] = true;
        }
    }
    broken
}

fn field(text: &str) -> bool {
    text.split_once(':').is_some_and(|(label, _)| {
        label.split_whitespace().count() <= 4
            && label.chars().next().is_some_and(char::is_uppercase)
            && label.chars().filter(|c| c.is_alphabetic()).count() >= 2
    })
}

fn question(text: &str) -> bool {
    let greek = |c: char| matches!(c, '\u{0370}'..='\u{03ff}' | '\u{1f00}'..='\u{1fff}');
    let text = text.trim_end();
    text.ends_with(['?', '？', '؟', '\u{37e}']) || (text.ends_with(';') && text.contains(greek))
}

fn counts(text: &str) -> bool {
    let digits = text.len() <= 3 && text.chars().all(|c| c.is_ascii_digit());
    let roman = text.len() <= 6 && text.chars().all(|c| "IVXLC".contains(c));
    !text.is_empty() && (digits || roman)
}

fn division(text: &str) -> bool {
    let Some((label, number)) = text.trim().split_once(char::is_whitespace) else {
        return false;
    };
    let number = number.trim().trim_end_matches(['.', ':']);
    let letter = number.len() == 1 && number.chars().all(|c| c.is_ascii_uppercase());
    label.chars().count() >= 4
        && label.chars().all(char::is_alphabetic)
        && label.chars().next().is_some_and(char::is_uppercase)
        && (counts(number) || letter)
}

fn numbers(label: &Draft, title: &Draft) -> bool {
    let size = label.size.max(title.size);
    let aligned = (label.bbox.x - title.bbox.x).abs() <= size
        || (label.bbox.cx() - title.bbox.cx()).abs() <= size;
    label.role == Role::Heading
        && title.role == Role::Heading
        && counts(label.text.trim().trim_end_matches('.'))
        && title.text.chars().filter(|c| c.is_alphabetic()).count() >= 3
        && !section_number(&title.text)
        && aligned
        && (0.0..=2.0 * size).contains(&(title.bbox.y - label.bbox.bottom()))
}

fn byline(text: &str, spans: &[Span]) -> bool {
    let marks = text.chars().filter(|c| "*∗†‡§¶".contains(*c)).count();
    let raised = spans.iter().filter(|span| span.superscript).count();
    text.contains(',') && marks.max(raised) >= 2
}

fn identifier(text: &str) -> bool {
    let shown = text.chars().filter(|c| !c.is_whitespace()).count();
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let run = text
        .split(|c: char| !c.is_ascii_digit())
        .map(str::len)
        .max()
        .unwrap_or(0);
    run >= 5 && digits * 5 >= shown * 2
}

fn all_caps(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 4 && letters.iter().all(|c| c.is_uppercase())
}

/// A raised symbol may send the right half of a scanned expression to a
/// higher baseline. Require evidence from geometry, source order and both
/// delimiters. Never guess the symbol or change any source reading.
fn reversed_expression(ctx: &Ctx, upper: &Line, lower: &Line) -> bool {
    let em = upper.size.max(lower.size);
    let gap = upper.bbox.x - lower.bbox.right();
    if !upper.ocr_typography
        || !lower.ocr_typography
        || upper.words.len() < 2
        || lower.words.is_empty()
        || !(0.0..=0.85 * em).contains(&gap)
        || !(0.0..=0.45 * em).contains(&(lower.baseline - upper.baseline))
        || lower.bbox.overlap_y(&upper.bbox) < 0.5 * upper.bbox.h.min(lower.bbox.h)
        || upper.words.len() + lower.words.len() > 32
    {
        return false;
    }
    let first = ctx.word(lower.words[0]);
    let right = ctx.word(*upper.words.last().unwrap());
    let lifted = ctx.word(upper.words[0]);
    let flank = ctx.word(*lower.words.last().unwrap());
    let after = ctx.word(upper.words[1]);
    if !matches!(
        (first.text.chars().next(), right.text.chars().next_back()),
        (Some('['), Some(']')) | (Some('('), Some(')')) | (Some('{'), Some('}'))
    ) || lifted.text.chars().count() != 1
        || lifted.bbox.y >= flank.bbox.y.min(after.bbox.y)
        || lifted.bbox.bottom() >= flank.bbox.bottom().min(after.bbox.bottom())
        || (flank.bbox.bottom() - after.bbox.bottom()).abs() > 0.25 * em
    {
        return false;
    }
    let mut operator = false;
    let mut previous = None;
    for &slot in lower.words.iter().chain(&upper.words) {
        let w = ctx.word(slot);
        if w.line != first.line
            || w.origin != first.origin
            || w.hidden != first.hidden
            || w.rotated
            || w.leftward
            || w.quarter_turns != 0
            || w.excluded.is_some()
            || !w
                .text
                .chars()
                .all(|c| c.is_ascii_graphic() || "×÷−±√·≠≤≥".contains(c))
        {
            return false;
        }
        if let Some(prev) = previous {
            let distance = w.bbox.x - ctx.word(prev).bbox.right();
            if slot != prev + 1 || !(-0.1 * em..=0.85 * em).contains(&distance) {
                return false;
            }
        }
        operator |= w
            .text
            .contains(['+', '*', '=', '^', '×', '÷', '−', '±', '√', '≠', '≤', '≥']);
        previous = Some(slot);
    }
    operator
}

/// A dropped letter can widen its baseline cluster enough to interleave
/// adjacent rows. Rebuild only its band, keeping the original on any doubt.
fn drop_cap(ctx: &Ctx, lines: &[Line], at: usize) -> Option<(std::ops::Range<usize>, Vec<Line>)> {
    let id = *lines[at].words.first()?;
    let letter = ctx.word(id);
    let [b'A'..=b'Z'] = letter.text.as_bytes() else {
        return None;
    };
    let cap = letter.bbox;
    // The bottom row can share the capital's cluster or follow it.
    let end = (at + 1..lines.len())
        .take(2)
        .find(|&i| lines[i].bbox.cy() > cap.bottom())?;
    let below = &lines[end];
    let em = below.size;
    if cap.h < 1.6 * em || (below.bbox.x - cap.x).abs() > 0.5 * em {
        return None;
    }
    let start = lines[..at].partition_point(|l| l.baseline < cap.y);
    let native = |id| {
        let w = ctx.word(id);
        w.origin == Origin::Native
            && !w.hidden
            && w.excluded.is_none()
            && !w.rotated
            && !w.leftward
            && w.quarter_turns == 0
            && w.bbox.area() > 0.0
            && ctx.font(id).is_some_and(|f| !f.mono)
            && w.text.chars().all(|c| c.is_ascii() || !c.is_alphabetic())
    };
    let page = ctx.page;
    if lines[start..=end]
        .iter()
        .any(|l| l.drop_cap || !l.words.iter().all(|&i| native(i)))
        || page
            .images
            .iter()
            .chain(&page.drawings)
            .any(|r| r.contains_center(&cap))
    {
        return None;
    }
    let mut ids: Vec<_> = lines[start..end]
        .iter()
        .flat_map(|l| &l.words)
        .copied()
        .collect();
    ids.remove(ids.iter().position(|&slot| slot == id)?);
    let mut rows = lines_from(ctx, &ids);
    let first = rows.first()?;
    let tail = &ctx.word(*first.words.first()?).text;
    let margin = first.bbox.x;
    let gap = margin - cap.right();
    if rows.len() < 2
        || below.bbox.right() <= margin
        || margin - below.bbox.x < 0.8 * em
        || (first.bbox.y - cap.y).abs() > 0.5 * em
        || (rows.last()?.baseline - cap.bottom()).abs() > 0.5 * em
        || !(-0.25 * em..=1.5 * em).contains(&gap)
        || tail.len() < 2
        || !tail.bytes().all(|b| b.is_ascii_lowercase())
        || page
            .rules
            .iter()
            .any(|r| r.overlap_y(&cap) > 0.0 && (cap.right()..=margin).contains(&r.cx()))
    {
        return None;
    }
    // The inset must repeat down the letter, then disappear on the very
    // next ordinary line. A gutter or a side label supplies no such return.
    let mut spaces = Vec::new();
    let mut baseline = below.baseline;
    for row in rows.iter().rev() {
        if row.words.len() < 3
            || row.bbox.w < 8.0 * em
            || (row.size - em).abs() > 0.12 * em
            || row.bold != below.bold
            || (row.bbox.x - margin).abs() > 0.5 * em
            || row.bbox.overlap_y(&cap) < 0.5 * row.bbox.h
            || !(0.8 * em..=1.2 * ctx.stats.pitch * em).contains(&(baseline - row.baseline))
        {
            return None;
        }
        for pair in row.words.windows(2) {
            let space = ctx.word(pair[1]).bbox.x - ctx.word(pair[0]).bbox.right();
            if !(-0.25 * em..em).contains(&space) {
                return None;
            }
            spaces.push(space);
        }
        baseline = row.baseline;
    }
    // Measure any extra space beyond the inset shared by the wrapped rows.
    let space = median(&mut spaces);
    if space <= 0.0 || rows[1..].iter().all(|r| margin - r.bbox.x >= space) {
        return None;
    }
    // A typesetter can reserve a whole word space beside the letter.
    // When the spelling is absent elsewhere, require three wrapped rows,
    // adjacent fragments on one native line and a known spelling. A possible
    // one-letter word still needs another occurrence in the document.
    let ambiguous = matches!(letter.text.as_str(), "A" | "I" | "O");
    if gap >= space || ambiguous {
        let joined = format!("{}{tail}", letter.text.to_ascii_lowercase());
        let adjacent = first.words[0] == id + 1 && ctx.word(first.words[0]).line == letter.line;
        if !ctx.stats.vocab.contains(&joined)
            && (ambiguous
                || rows.len() < 3
                || !adjacent
                || gap > 0.5 * em
                || !crate::lexicon::listed(&joined))
        {
            return None;
        }
    }
    let first = &mut rows[0];
    first.words.insert(0, id);
    first.drop_cap = true;
    first.chars += 1;
    first.bbox = first.bbox.union(&cap);
    Some((start..end, rows))
}

// Two independent blocks in a scanned masthead can appear as one
// paragraph when both rows share a baseline. Require four separate OCR
// lines, with two matching starts and a clear gutter on both rows.
fn parallel_labels(ctx: &Ctx, block: &Block) -> Option<[Block; 2]> {
    let [top, lower] = block.lines.as_slice() else {
        return None;
    };
    let em = top.size.min(lower.size);
    if block.stacked
        || block.mono_prose
        || !block.indents.is_empty()
        || ctx.page.pdf_to_view.is_none()
        || !em.is_finite()
        || em <= 0.
        || lower.bbox.bottom() > 0.25 * ctx.page.height
        || !(0.65..=1.7).contains(&((lower.baseline - top.baseline) / em))
    {
        return None;
    }
    let halves = |line: &Line| {
        if !(4..=16).contains(&line.words.len())
            || line.words.iter().any(|&i| {
                let w = ctx.word(i);
                w.origin != Origin::Ocr
                    || w.rotated
                    || w.leftward
                    || w.hidden
                    || w.excluded.is_some()
                    || !w.text.chars().all(char::is_alphabetic)
            })
        {
            return None;
        }
        let mut runs = line
            .words
            .chunk_by(|&a, &b| ctx.word(a).line == ctx.word(b).line);
        let (left, right) = (runs.next()?, runs.next()?);
        if runs.next().is_some() || left.len() < 2 || right.len() < 2 {
            return None;
        }
        Some([
            Line::build(ctx, left.to_vec()),
            Line::build(ctx, right.to_vec()),
        ])
    };
    let [a, b] = halves(top)?;
    let [c, d] = halves(lower)?;
    let parts = [&a, &b, &c, &d];
    if parts.iter().enumerate().any(|(i, line)| {
        parts[..i]
            .iter()
            .any(|earlier| ctx.word(earlier.words[0]).line == ctx.word(line.words[0]).line)
            || line.bbox.w < 3. * em
            || line.size > 1.5 * em
    }) || (a.baseline - b.baseline)
        .abs()
        .max((c.baseline - d.baseline).abs())
        > 0.3 * em
        || (a.bbox.x - c.bbox.x).abs().max((b.bbox.x - d.bbox.x).abs()) > 0.35 * em
        || b.bbox.x.min(d.bbox.x) - a.bbox.right().max(c.bbox.right()) < em
    {
        return None;
    }
    Some([[a, c], [b, d]].map(|lines| Block {
        lines: Vec::from(lines),
        stacked: false,
        indents: Vec::new(),
        mono_prose: false,
    }))
}

// On a framed slide a short emphasized ending may be centred under
// the rest of a sentence. Join before composition so each printed
// word retains its style and source range.
fn centered_ending(ctx: &Ctx, a: &Line, b: &Line) -> bool {
    let em = a.size.max(1.0);
    if a.bold
        || !b.bold
        || a.mono
        || b.mono
        || a.drop_cap
        || a.words.len() < 3
        || b.bbox.w >= 0.85 * a.bbox.w
        || (a.bbox.cx() - b.bbox.cx()).abs() > 0.3 * em
        || (a.size - b.size).abs() > 0.06 * em
        || !(0.85..=1.4).contains(&((b.baseline - a.baseline) / em))
    {
        return false;
    }
    let before = a.text(ctx);
    let tail = b.text(ctx);
    tail.starts_with(char::is_lowercase)
        && sentence_end(&tail)
        && before.ends_with(char::is_alphabetic)
        && list_marker(&before).is_none()
        && list_marker(&tail).is_none()
        && !section_number(&before)
        && !caption_like(&before)
}

// A short, aligned address followed by a complete phone number. Preserve
// these rows as prose, without inferring a contact from a postal code alone.
fn contact_rows(ctx: &Ctx, lines: &[&Line]) -> bool {
    let [prefix @ .., street, place, phone] = lines else {
        return false;
    };
    if prefix.len() > 2
        || phone.words.len() > 3
        || lines.iter().any(|l| {
            l.words.is_empty()
                || l.words.len() > 12
                || l.mono
                || (l.bbox.x - street.bbox.x).abs() > 0.75 * street.size
                || l.words.iter().any(|&id| ctx.word(id).text.len() > 96)
        })
    {
        return false;
    }
    let pitch = phone.baseline - place.baseline;
    if !lines.windows(2).all(|pair| {
        let size = pair[0].size.max(pair[1].size);
        let gap = pair[1].baseline - pair[0].baseline;
        size > 0. && gap >= 0.65 * size && gap <= 2.1 * size && (gap - pitch).abs() <= 0.45 * size
    }) {
        return false;
    }
    use std::sync::LazyLock;
    static TEL: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^\([0-9]{3}\) ?[0-9]{3}-[0-9]{4}$").expect("phone row")
    });
    if !TEL.is_match(&phone.text(ctx)) {
        return false;
    }
    let street = street.text(ctx);
    let place = place.text(ctx);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    street.split_whitespace().next().is_some_and(digits)
        && street.chars().any(char::is_alphabetic)
        && place.chars().any(char::is_alphabetic)
        && place.split_whitespace().next_back().is_some_and(|postal| {
            let (zip, extra) = postal
                .split_once('-')
                .map_or((postal, None), |(z, e)| (z, Some(e)));
            zip.len() == 5 && digits(zip) && extra.is_none_or(|e| e.len() == 4 && digits(e))
        })
}

/// Split a column of words into paragraphs and classify each.
pub(crate) fn flow_blocks(ctx: &Ctx, words: &[u32]) -> Vec<Draft> {
    flow_with_bookmarks(ctx, words, None, false)
}

pub(super) fn flow_with_bookmarks(
    ctx: &Ctx,
    words: &[u32],
    bookmarks: Option<&super::bookmarks::Bookmarks<'_>>,
    framed: bool,
) -> Vec<Draft> {
    let mut lines = lines_from(ctx, words);
    if lines.is_empty() {
        return Vec::new();
    }
    let references = super::regions::hanging_index(ctx, &lines);
    let index = references || super::regions::index_entries(ctx, &lines);
    if ctx.page.pdf_to_view.is_some() && !index {
        // This repair belongs to the final text flow, after region, column
        // and table decisions. Never use it for preliminary layout probes.
        let mut i = 0;
        while i + 1 < lines.len() {
            if reversed_expression(ctx, &lines[i], &lines[i + 1]) {
                let mut ids = lines.remove(i + 1).words;
                ids.extend(&lines[i].words);
                lines[i] = Line::build(ctx, ids);
            }
            i += 1;
        }
        let mut at = lines.len();
        while at > 0 {
            at -= 1;
            if let Some((band, rows)) = drop_cap(ctx, &lines, at) {
                at = band.start;
                lines.splice(band, rows);
            }
        }
    }
    let body = ctx.stats.body;
    let left = lines.iter().map(|l| l.bbox.x).fold(f32::MAX, f32::min);
    let right = lines
        .iter()
        .map(|l| l.bbox.right())
        .fold(f32::MIN, f32::max);
    // Typical pitch of this column, in points per unit of font size.
    let mut ratios: Vec<f32> = lines
        .windows(2)
        .filter(|w| (w[0].size - w[1].size).abs() <= 0.05 * w[0].size.max(1.0))
        .map(|w| (w[1].baseline - w[0].baseline) / w[0].size.max(1.0))
        .filter(|r| (0.8..3.0).contains(r))
        .collect();
    // Ordinary leading is the smallest step that recurs. A column of one-line
    // entries shows only paragraph steps, so the document's own leading caps it.
    ratios.sort_by(f32::total_cmp);
    let need = 2.max(ratios.len() / 12);
    let local = (0..ratios.len()).find_map(|i| {
        let run = ratios[i..]
            .iter()
            .take_while(|r| **r <= ratios[i] * 1.06)
            .count();
        (run >= need).then(|| ratios[i..i + run].iter().sum::<f32>() / run as f32)
    });
    let pitch = local.unwrap_or(ctx.stats.pitch).min(ctx.stats.pitch * 1.05);
    let flush = lines
        .iter()
        .filter(|l| l.bbox.right() >= right - 1.5)
        .count();
    let justified = lines.len() >= 4 && flush * 5 >= lines.len() * 3;
    let mut broken = deliberate_breaks(ctx, &lines, pitch, body, right).into_iter();

    let mut blocks: Vec<Block> = Vec::new();
    let mut lines = lines.into_iter();
    let mut ordinary = 0;
    let mut mono_prose = false;
    while !lines.as_slice().is_empty() {
        // A highlighted opener can follow a same-style notebook prompt.
        // Probe only at openers, even while handling an ordinary run.
        let rest = lines.as_slice();
        let mut grid = if index {
            None
        } else {
            highlighted_indents(ctx, rest, pitch)
        };
        // Examine each ordinary run once, including rejected grid guesses.
        if ordinary == 0 && grid.is_none() {
            let run = mono_run(rest, pitch, false);
            if !index {
                grid = code_indents(ctx, run, false);
                mono_prose = grid.is_none() && mono_list(ctx, run, left);
            }
            ordinary = run.len();
        }
        if let Some(indents) = grid {
            broken.by_ref().take(indents.len()).for_each(drop);
            blocks.push(Block {
                lines: lines.by_ref().take(indents.len()).collect(),
                stacked: false,
                indents,
                mono_prose: false,
            });
            ordinary = 0;
            continue;
        }
        ordinary -= 1;
        let line = lines.next().unwrap();
        let hard = broken.next().unwrap_or(false);
        let guided = blocks
            .last()
            .and_then(|block| super::guide::boundary(ctx.page, &block.last().bbox, &line.bbox));
        let starts_new = match blocks.last() {
            None => true,
            // A named symbol in an index may be set in monospace, its
            // description in italics, and the folio on its own line.
            Some(block) if references => {
                let previous = block.last();
                let section = |l: &Line| {
                    l.chars == 1
                        && l.size >= 1.12 * body
                        && l.text(ctx).chars().all(char::is_alphabetic)
                };
                super::regions::reference_tail(ctx, previous)
                    || section(previous)
                    || section(&line)
                    || (line.bbox.x + line.size < previous.bbox.x
                        && !super::regions::reference_tail(ctx, &line))
                    || line.baseline - previous.baseline > 1.7 * previous.size
            }
            Some(block) if hard || line.drop_cap || !block.indents.is_empty() => true,
            Some(_) if guided.is_some() => guided == Some(true),
            Some(block) if block.mono_prose != mono_prose => true,
            Some(block)
                if framed
                    && !index
                    && !mono_prose
                    && block.lines.len() == 1
                    && centered_ending(ctx, block.last(), &line) =>
            {
                false
            }
            Some(block) if mono_prose && list_marker(&block.last().text(ctx)).is_some() => true,
            Some(block) => {
                let previous = block.last();
                let first = block.first();
                let size = previous.size.max(line.size).max(1.0);
                let step = line.baseline - previous.baseline;
                let text = line.text(ctx);
                let before = previous.text(ctx);
                // A searchable scan scales the invisible font to each word
                // box. Even lines of the same printed sentence vary in size.
                let scan_wrap = previous.ocr_typography
                    && line.ocr_typography
                    && previous.bbox.right() >= right - 3.0 * size
                    && !sentence_end(&before);
                let caption_title = caption_like(&before)
                    && before.split_whitespace().count() == 2
                    && caption_like(&format!("{before} {text}"))
                    && (line.bbox.x - previous.bbox.x).abs() <= size;
                let hanging = block.lines.len() >= 2
                    && previous.bbox.x >= first.bbox.x + 0.8 * size
                    && line.bbox.x <= first.bbox.x + 0.3 * size;
                let indented = line.bbox.x > previous.bbox.x + 0.8 * size
                    && line.bbox.x < previous.bbox.x + 4.0 * size
                    && (sentence_end(&before) || previous.bbox.right() < right - 3.0 * size)
                    && list_marker(&block.first().text(ctx)).is_none();
                // Display type (titles) wraps centred or ragged; only spacing
                // and style separate its blocks.
                let display = line.size >= 1.15 * body && previous.size >= 1.15 * body;
                // A drop capital insets several lines. Its last wrapped
                // line returns to the body margin without a paragraph break.
                let beside_cap = first.drop_cap && previous.bbox.cy() <= first.bbox.bottom();
                let short_end = justified
                    && !display
                    && previous.bbox.right() < right - (3.0 * size).max(0.12 * (right - left))
                    && sentence_end(&before)
                    && text.chars().next().is_some_and(|c| !c.is_lowercase());
                let face = |id: Option<&u32>| {
                    id.and_then(|id| ctx.font(*id))
                        .map_or((false, false), |font| (font.bold, font.italic))
                };
                let (tail, head) = (face(previous.words.last()), face(line.words.first()));
                let lower = text.chars().next().is_some_and(char::is_lowercase);
                let open = !sentence_end(&before);
                let carried = tail.0 == head.0 && open && (lower || (tail.0 && !previous.bold));
                let leaned = tail.1 == head.1 && open && tail.1 && !previous.italic;
                // Widely led display text can wrap a final phrase on a
                // short follow-up line. Require an open, aligned run.
                let wrap = display
                    && ctx.page.regions.is_none()
                    && lower
                    && open
                    && !line.ocr_typography
                    && !previous.ocr_typography
                    && step <= 2.0 * size
                    && (line.bbox.x - previous.bbox.x).abs() < 0.5 * size
                    && line.bbox.w < 0.5 * previous.bbox.w
                    && block.lines.len() == 1
                    && !line.mono
                    && line
                        .words
                        .first()
                        .zip(previous.words.last())
                        .is_some_and(|(a, b)| ctx.word(*a).font == ctx.word(*b).font);
                (step > 1.2 * pitch * size && !wrap)
                    || (index && previous.words.last().is_some_and(|id| {
                        super::regions::page_reference(&ctx.word(*id).text)
                    }))
                    || step < 0.4 * size
                    || (!scan_wrap && !caption_title
                        && (previous.size - line.size).abs() > 0.12 * size)
                    || (previous.bold != line.bold && !carried)
                    // An italic lead that runs on into the sentence is emphasis,
                    // not a separate block.
                    || (previous.italic != line.italic
                        && !leaned
                        && (!open || !lower))
                    || previous.mono != line.mono
                    || list_marker(&text).is_some()
                    || text.starts_with(['†', '‡'])
                    || leader(&before)
                    || folio_line(ctx, previous)
                    || ((hanging || indented) && !display && !beside_cap)
                    || short_end
            }
        };
        if starts_new {
            blocks.push(Block {
                lines: vec![line],
                stacked: hard,
                indents: Vec::new(),
                mono_prose,
            });
        } else if let Some(block) = blocks.last_mut() {
            block.lines.push(line);
        }
    }

    // Before composing text, keep source lines intact when the author
    // names every line as a separate destination. Never divide a partial match.
    if !index
        && (bookmarks.is_some()
            || blocks
                .iter()
                .any(|b| b.lines.len() == 2 && b.first().bbox.y < 0.25 * ctx.page.height))
    {
        let mut separated = Vec::with_capacity(blocks.len());
        for block in blocks {
            if !block.stacked
                && !block.mono_prose
                && block.indents.is_empty()
                && bookmarks.is_some_and(|titles| titles.separate(ctx, &block.lines))
            {
                separated.extend(block.lines.into_iter().map(|line| Block {
                    lines: vec![line],
                    stacked: false,
                    indents: Vec::new(),
                    mono_prose: false,
                }));
            } else if let Some(labels) = parallel_labels(ctx, &block) {
                separated.extend(labels);
            } else {
                separated.push(block);
            }
        }
        blocks = separated;
    }

    let listed: Vec<bool> = blocks
        .iter()
        .map(|b| b.lines.len() == 1 && (folio_line(ctx, b.first()) || leader(&b.first().text(ctx))))
        .collect();
    let entries = listed.iter().filter(|entry| **entry).count();
    let contents = entries >= 4 && entries * 5 >= blocks.len() * 2;
    let page_height = ctx.page.height.max(1.0);
    let mut drafts: Vec<Draft> = Vec::with_capacity(blocks.len());
    let mut caps: Vec<bool> = Vec::with_capacity(blocks.len());
    for (block_index, block) in blocks.iter().enumerate() {
        let refs: Vec<&Line> = block.lines.iter().collect();
        let gap_above = match block_index.checked_sub(1) {
            Some(before) => {
                let (above, first) = (blocks[before].last(), block.first());
                (first.baseline - above.baseline) / (pitch * first.size.max(above.size).max(1.0))
            }
            None => f32::MAX,
        };
        let mono = !references && refs.iter().filter(|l| l.mono).count() * 10 >= refs.len() * 6;
        let Composed {
            text,
            spans,
            hyphens_removed,
            hyphens_kept,
        } = super::text::compose_indented(
            ctx,
            &refs,
            if mono { Join::Lines } else { Join::Flow },
            &block.indents,
            !mono && !references && !block.stacked && contact_rows(ctx, &refs),
        );
        let mut sizes: Vec<f32> = refs.iter().map(|l| l.size).collect();
        let size = quantile(&mut sizes, 0.5);
        let bold = refs.iter().all(|l| l.bold);
        let bbox = union_all(refs.iter().map(|l| l.bbox));
        let chars = text.chars().count();
        let ratio = size / body.max(1.0);
        let numbered = section_number(&text);
        let marker = list_marker(&text).is_some();
        let upper = all_caps(&text);
        let in_margin = bbox.cy() < 0.07 * page_height || bbox.cy() > 0.93 * page_height;
        let asks = question(&text);
        let ends_like_sentence = !asks && text.trim_end().ends_with(['.', ',', ';']);
        // Estimated OCR size alone cannot turn a complete sentence or the
        // lower-case continuation of a paragraph into a heading.
        let scan_heading = !refs.iter().all(|l| l.ocr_typography)
            || (!ends_like_sentence && !text.starts_with(char::is_lowercase) && !formula(&text));
        let opens_contents = contents
            && refs.len() == 1
            && listed.iter().position(|entry| *entry) == Some(block_index + 1)
            && bbox.x <= blocks[block_index + 1].first().bbox.cx()
            && (1..=6).contains(&text.split_whitespace().count())
            && text.chars().filter(|c| c.is_alphabetic()).count() >= 4
            && !ends_like_sentence;
        let entry = contents && (ratio < 1.5 || folio_line(ctx, block.last()));
        // A stand-alone exhibit identifier in the top margin of a text
        // sheet is often a filing label. Keep it in the body. Give mixed
        // layouts and full-page scans the normal caption path.
        let filing_label = refs.len() == 1
            && bbox.cy() < 0.14 * page_height
            && ctx.page.images.is_empty()
            && ctx.page.rules.is_empty()
            && ctx.page.drawings.is_empty()
            && text.split_whitespace().count() == 2
            && text
                .split_whitespace()
                .next()
                .is_some_and(|word| word.eq_ignore_ascii_case("exhibit"));
        let caption = !filing_label && caption_like(&text);
        // Retain the opening title. A later sentence with a centred
        // ending uses the slide's type scale, not the page body size.
        let frame_prose =
            framed && block_index > 0 && refs.len() == 2 && centered_ending(ctx, refs[0], refs[1]);
        let compact =
            !frame_prose && refs.len() <= 3 && chars <= 200 && !leader(&text) && !caption && !entry;
        let larger = ratio >= 1.15 && !(marker && !numbered && ratio < 1.3);
        let bold_title = bold
            && ratio >= 0.95
            && chars <= 120
            && refs.len() <= 2
            && (!ends_like_sentence || numbered || upper)
            && (!marker || numbered);
        // "3.2 Method" on its own line with space above is a heading even in
        // the body face.
        // A bare "1." is how list items start, so the number must be
        // multi-level ("3.2") or undotted ("3 Method").
        let label = text.split_whitespace().next().unwrap_or("");
        let isolated = refs.len() == 1
            && gap_above >= 1.3
            && chars <= 80
            && !ends_like_sentence
            && (!label.ends_with(['.', ')']) || label.trim_end_matches('.').contains('.'));
        let numbered_title = numbered
            && ratio >= 0.95
            && (bold || ratio >= 1.08 || upper || isolated)
            && chars <= 120
            && refs.len() <= 2;
        // Small type low on the page that opens with a reference mark is a
        // note, even though an asterisk can also be a bullet.
        let note = ratio <= 0.88
            && bbox.y > 0.6 * page_height
            && text.chars().next().is_some_and(|c| "*†‡".contains(c));
        let role = if block.mono_prose {
            if marker {
                Role::ListItem
            } else {
                Role::Paragraph
            }
        } else if opens_contents {
            Role::Heading
        } else if mono && chars >= 2 {
            if literal(ctx, block, &text) {
                Role::Code
            } else {
                Role::Paragraph
            }
        } else if compact
            && scan_heading
            && text.chars().any(char::is_alphanumeric)
            && !byline(&text, &spans)
            && !identifier(&text)
            && ((!in_margin && (larger || bold_title || numbered_title))
                || (in_margin && ratio >= 1.3))
        {
            Role::Heading
        } else if note {
            Role::Footnote
        } else if marker {
            Role::ListItem
        } else if chars <= 600 && caption {
            Role::Caption
        } else if ratio <= 0.88
            && bbox.y > 0.6 * page_height
            && text
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit() || "*†‡§".contains(c))
        {
            Role::Footnote
        } else {
            Role::Paragraph
        };
        caps.push(
            upper
                && !in_margin
                && refs.len() <= 2
                && chars <= 80
                && !marker
                && !entry
                && !leader(&text)
                && !text.chars().any(|c| c.is_ascii_digit()),
        );
        drafts.push(Draft {
            role,
            text,
            spans,
            bbox,
            size,
            bold,
            words: refs.iter().flat_map(|l| l.words.iter().copied()).collect(),
            italic: refs.iter().all(|l| l.italic),
            lines: refs.len(),
            gap_above,
            stacked: block.stacked,
            complete_entry: references && super::regions::reference_tail(ctx, block.last()),
            hyphens_removed,
            hyphens_kept,
        });
    }
    // A short bold label set at or below body size that introduces regular
    // text of the same size is a heading ("New entries" above a small list).
    for index in 0..drafts.len().saturating_sub(1) {
        let (current, next) = (&drafts[index], &drafts[index + 1]);
        let chars = current.text.chars().count();
        // Bold labels need no extra space; an italic line does, or it is just
        // an emphasised line of the paragraph.
        let asks = current.bold && question(&current.text);
        let titled = asks || (current.bold && all_caps(&current.text));
        let most = if asks { 240 } else { 60 };
        let letters = current.text.chars().filter(|c| c.is_alphabetic()).count();
        let wordy = letters >= 8
            && letters * 10 >= chars * 7
            && current.text.chars().next().is_some_and(char::is_uppercase);
        let distinct = (current.bold && !next.bold)
            || (current.italic
                && !next.italic
                && current.lines == 1
                && current.gap_above >= 1.25
                && wordy);
        if current.role == Role::Paragraph
            && distinct
            && current.size >= 0.7 * body
            && next.size <= current.size + 0.25
            && matches!(next.role, Role::Paragraph | Role::ListItem)
            && (2..=most).contains(&chars)
            && !current.text.contains('\n')
            && (titled
                || !current
                    .text
                    .trim_end()
                    .ends_with(['.', ',', ';', ':', '"', '”', ')']))
            && !leader(&current.text)
            && current.text.chars().any(char::is_alphabetic)
        {
            drafts[index].role = Role::Heading;
        }
    }
    // A short all-capitals line that introduces body text is a heading.
    for index in 0..drafts.len().saturating_sub(1) {
        if caps[index]
            && drafts[index].role == Role::Paragraph
            && drafts[index].size >= 0.95 * body
            && matches!(drafts[index + 1].role, Role::Paragraph | Role::ListItem)
            && !caps[index + 1]
            && drafts[index + 1].text.chars().count() >= 60
        {
            drafts[index].role = Role::Heading;
        }
    }
    let height = ctx.page.height.max(1.0);
    for index in 0..drafts.len().saturating_sub(1) {
        let (label, next) = (&drafts[index], &drafts[index + 1]);
        let margin = label.bbox.cy() < 0.07 * height || label.bbox.cy() > 0.93 * height;
        if label.role == Role::Paragraph
            && next.role == Role::Heading
            && label.lines == 1
            && label.size >= if label.bold { 0.7 } else { 0.95 } * body
            && !margin
            && division(&label.text)
            && next.bbox.y - label.bbox.bottom() <= 6.0 * label.size
        {
            drafts[index].role = Role::Heading;
        }
    }
    let mut index = 0;
    while index + 1 < drafts.len() {
        if numbers(&drafts[index], &drafts[index + 1]) {
            let number = drafts.remove(index);
            drafts[index].follow(number);
        }
        index += 1;
    }
    let clause = |draft: &Draft| {
        let short = draft.lines == 1 || (draft.lines == 2 && all_caps(&draft.text));
        draft.bold && short && section_number(&draft.text)
    };
    let clauses: Vec<bool> = (0..drafts.len())
        .map(|at| clause(&drafts[at]) && drafts.get(at + 1).is_none_or(|next| !clause(next)))
        .collect();
    let insets = ctx.page.insets();
    for (draft, clause) in drafts.iter_mut().zip(clauses) {
        let pictured = draft.role == Role::Heading
            && insets
                .iter()
                .any(|inset| inset.contains_center(&draft.bbox))
            && draft
                .words
                .iter()
                .all(|&id| ctx.page.words[id as usize].origin == super::Origin::Ocr);
        if pictured {
            draft.role = Role::Paragraph;
        }
        let heading = !pictured && ctx.page.regions.is_some() && draft.display_label(body);
        draft.role = super::guide::role(
            ctx.page,
            &draft.bbox,
            draft.role,
            &draft.text,
            clause,
            heading,
        );
    }
    for at in 1..drafts.len() {
        if drafts[at].stacked && field(&drafts[at - 1].text) && field(&drafts[at].text) {
            for draft in &mut drafts[at - 1..=at] {
                if draft.role == Role::Heading {
                    draft.role = Role::Paragraph;
                }
            }
        }
    }
    drafts
}

/// Text of a table cell or a figure: lines stay separate unless they wrap.
pub(crate) fn cell_text(ctx: &Ctx, words: &[u32]) -> Composed {
    cell_layout(ctx, words, false).0
}

/// A source cell and its text must follow the same sequence. Keep the
/// actual line order, including bidirectional runs and raised marks.
pub(crate) fn compose_cell(ctx: &Ctx, words: &mut Vec<u32>, row_key: bool) -> Composed {
    let (value, lines) = cell_layout(ctx, words, row_key);
    words.clear();
    words.extend(lines.into_iter().flat_map(|line| line.words));
    value
}

fn cell_layout(ctx: &Ctx, words: &[u32], row_key: bool) -> (Composed, Vec<Line>) {
    let mut lines = lines_from(ctx, words);
    // The last line of a wrapped heading can also end with a raised note.
    // Rebuild only that line so earlier lines keep their own baselines.
    if let [prior @ .., mark, body] = lines.as_slice()
        && let [id] = mark.words.as_slice()
        && let Some(&last) = body.words.last()
        && mark.size <= body.size * 0.8
        && (0.0..=0.6 * body.size).contains(&(mark.bbox.x - body.bbox.right()))
        && (0.22 * body.size..=0.6 * body.size).contains(&(body.baseline - mark.baseline))
        && mark.bbox.overlap_y(&body.bbox) >= 0.5 * mark.bbox.h.max(0.1)
        && [*id, last].iter().all(|&i| {
            let w = ctx.word(i);
            w.origin == super::Origin::Native && !w.leftward && !w.rotated && !w.hidden && !w.reread
        })
        && {
            let suffix = ctx.word(*id);
            let label = ctx.word(last);
            let digits =
                |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
            let parenthetic = suffix
                .text
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .is_some_and(digits);
            let gap = mark.bbox.x - body.bbox.right();
            let same_run = label.line == suffix.line
                && !label.ocr_typography()
                && !suffix.ocr_typography()
                && gap <= 0.45 * body.size
                && !ctx.divided(label.bbox, suffix.bbox);
            // A wrap must end above both runs. A short raised note can
            // be painted as a separate PDF run on the last line.
            let attached =
                super::raised_mark(label, suffix) && !ctx.divided(label.bbox, suffix.bbox);
            let isolated = prior.last().is_none_or(|line| {
                line.bbox.bottom() < mark.bbox.y && (same_run || (attached && parenthetic))
            });
            let numeric = row_key
                && prior.is_empty()
                && body.words.len() == 1
                && attached
                && gap <= 0.25 * body.size
                && last.checked_add(1) == Some(*id)
                && label.text.starts_with(|c: char| c.is_ascii_digit())
                && label.text.ends_with(|c: char| c.is_ascii_digit())
                && label
                    .text
                    .bytes()
                    .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','));
            numeric
                || (isolated
                    && label.text.chars().any(char::is_alphabetic)
                    && (parenthetic || (same_run && digits(&suffix.text))))
        }
    {
        let mut ids = body.words.clone();
        ids.push(*id);
        let joined = Line::build(ctx, ids);
        // A suffix cannot change the base size or move earlier words.
        if joined.size == body.size && joined.baseline == body.baseline {
            let end = prior.len();
            lines.truncate(end);
            lines.push(joined);
        }
    }
    let refs: Vec<&Line> = lines.iter().collect();
    (compose(ctx, &refs, Join::Cell), lines)
}

pub(crate) fn figure_text(ctx: &Ctx, words: &[u32]) -> Composed {
    let lines = lines_from(ctx, words);
    let refs: Vec<&Line> = lines.iter().collect();
    compose(ctx, &refs, Join::Lines)
}
