//! Paragraph formation and role assignment inside one column of text.
use super::counting::Counting;
use super::geom::{median, quantile, union_all};
use super::text::{
    Composed, Ctx, Join, Line, caption_like, compose, goes_on, leader, lines_from, list_marker,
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
    /// The line above ended although the first word had room there.
    pub apart: bool,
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

    /// Append the text that comes next in the same block.
    pub fn join(&mut self, next: Draft) {
        let shift = self.text.len() as u32 + 1;
        self.text = format!("{} {}", self.text, next.text);
        self.spans.extend(next.spans.into_iter().map(|span| Span {
            start: span.start + shift,
            end: span.end + shift,
            ..span
        }));
        self.bbox = self.bbox.union(&next.bbox);
        self.words.extend(next.words);
        self.lines += next.lines;
        self.bold &= next.bold;
        self.italic &= next.italic;
        self.hyphens_removed += next.hyphens_removed;
        self.hyphens_kept += next.hyphens_kept;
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
        self.apart = number.apart;
        self.hyphens_removed += number.hyphens_removed;
        self.hyphens_kept += number.hyphens_kept;
    }
}

struct Block {
    lines: Vec<Line>,
    stacked: bool,
    apart: bool,
    indents: Vec<u8>,
    mono_prose: bool,
}

/// Intersect the possible advances rather than treating tight ink as a cell.
/// Each pair spans the first token and one space, with some uncertainty at
/// both origins. Longer spans constrain the pitch more than short ones.
fn code_indents(ctx: &Ctx, lines: &[Line]) -> Option<Vec<u8>> {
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
            if word.font != first.font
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
                low = low.max(span / (n + 1.3));
                high = high.min(span / (n + 0.7));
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

/// The usual step from line to line in a column, in units of the type size.
struct Steps {
    /// Notes are often set closer than the text above them.
    sizes: Vec<(f32, f32)>,
    others: f32,
}

/// Two lines, one below the other.
struct Step {
    size: f32,
    /// In units of the size.
    step: f32,
    /// Both are long enough for lines of text.
    full: bool,
    /// The sentence of the upper line goes on in the lower one, whose first word had no
    /// place above.
    runs: bool,
}

fn alike(one: f32, other: f32) -> bool {
    (one - other).abs() <= 0.05 * one.max(1.0)
}

/// Ordinary leading is the smallest step that recurs. A few lines set closer do
/// not count beside many that share a wider step.
fn smallest(steps: &[Step], wanted: impl Fn(&Step) -> bool) -> Option<f32> {
    let steps = steps.iter().filter(|step| wanted(step));
    let mut steps: Vec<f32> = steps.map(|step| step.step).collect();
    steps.sort_by(f32::total_cmp);
    let runs = (0..steps.len()).map(|i| {
        let run = steps[i..].iter().take_while(|r| **r <= steps[i] * 1.06);
        &steps[i..i + run.count()]
    });
    let runs: Vec<&[f32]> = runs.collect();
    let most = runs.iter().map(|run| run.len()).max()?;
    let run = runs.into_iter().find(|run| run.len() >= 2.max(most / 4))?;
    Some(run.iter().sum::<f32>() / run.len() as f32)
}

impl Steps {
    fn of(ctx: &Ctx, lines: &[Line], usual: f32) -> Self {
        // The limits of a sum and the parts of a fraction are no lines of text.
        const FULL: usize = 8;
        let edge = lines.iter().map(|line| line.bbox.right());
        let edge = edge.fold(f32::MIN, f32::max);
        let steps = lines.windows(2).filter_map(|pair| {
            let (upper, lower) = (&pair[0], &pair[1]);
            let step = (lower.baseline - upper.baseline) / upper.size.max(1.0);
            let full = upper.chars.min(lower.chars) >= FULL;
            (alike(upper.size, lower.size) && (0.8..3.0).contains(&step)).then(|| Step {
                size: upper.size,
                step,
                full,
                runs: runs_on(ctx, upper, lower, edge),
            })
        });
        Self::among(&steps.collect::<Vec<_>>(), usual)
    }

    /// A column of one-line entries shows only paragraph steps, so the document's
    /// own leading caps it, except where sentences run on from line to line.
    fn among(steps: &[Step], usual: f32) -> Self {
        let capped = |found: Option<f32>| found.map(|step| step.min(usual * 1.05));
        let prose = |size: f32, found: f32| {
            let pairs = steps.iter().filter(|pair| {
                pair.full && alike(size, pair.size) && (pair.step - found).abs() <= 0.06 * found
            });
            let (all, runs) = pairs.fold((0, 0), |(all, runs), pair| {
                (all + 1, runs + usize::from(pair.runs))
            });
            runs >= 2 && runs * 3 >= all
        };
        let mut sizes: Vec<(f32, f32)> = Vec::new();
        for Step { size, .. } in steps {
            if sizes.iter().any(|(known, _)| alike(*known, *size)) {
                continue;
            }
            let own = |least: f32| {
                smallest(steps, |other| {
                    other.full && other.step >= least && alike(*size, other.size)
                })
            };
            // Lines of text closer than their own size would touch.
            let own = own(1.0).or_else(|| own(0.0));
            let own = own.filter(|own| prose(*size, *own)).or_else(|| capped(own));
            sizes.extend(own.map(|step| (*size, step)));
        }
        let any = smallest(steps, |step| step.full).or_else(|| smallest(steps, |_| true));
        Self {
            sizes,
            others: capped(any).unwrap_or(usual),
        }
    }

    fn pitch(&self, size: f32) -> f32 {
        let own = self.sizes.iter().find(|(known, _)| alike(*known, size));
        own.map_or(self.others, |(_, step)| *step)
    }
}

/// The sentence of a full line goes on below in the same type. Neither an inset, a
/// centred line nor type that changes within the lines parts it.
pub(super) fn runs_on(ctx: &Ctx, upper: &Line, lower: &Line, right: f32) -> bool {
    let (Some(last), Some(first)) = (upper.words.last(), lower.words.first()) else {
        return false;
    };
    let face = |id: u32| ctx.font(id).map_or((false, false), |f| (f.bold, f.italic));
    let same = face(*last) == face(*first) && !upper.mono && !lower.mono;
    let (last, first) = (ctx.word(*last), ctx.word(*first));
    let stem = first
        .text
        .trim_end_matches(|c: char| c.is_ascii_punctuation());
    same && alike(last.size, first.size)
        && stem.starts_with(char::is_lowercase)
        && stem.chars().all(char::is_alphabetic)
        && !sentence_end(&last.text)
        && upper.bbox.right() + 0.25 * upper.size + first.bbox.w > right
}

/// Whether a line that opens like a list item can go on with a sentence, as `1.
/// oktoobrist`, `(24) hours` or `v. Smith` do. The item that follows the one at the
/// head of the block is a new item.
fn within_a_sentence(line: &str, head: &str) -> bool {
    let parts = |text: &str| {
        let text = text.trim_start_matches('(');
        let end = text.find(['.', ')'])?;
        let next = text[end + 1..].trim_start().chars().next()?;
        Some((text[..end].to_owned(), next))
    };
    let Some((mark, next)) = parts(line) else {
        return false;
    };
    let above = list_marker(head).and_then(|_| parts(head));
    let above = above.map(|(mark, _)| mark).unwrap_or_default();
    if let Ok(number) = mark.parse::<u32>() {
        return next.is_lowercase() && above.parse::<u32>().ok().map(|n| n + 1) != Some(number);
    }
    let letter = |mark: &str| {
        let mut mark = mark.chars();
        mark.next().filter(|_| mark.next().is_none()).map(u32::from)
    };
    line.starts_with(char::is_lowercase)
        && letter(&mark).is_some_and(|own| {
            !matches!(mark.as_str(), "a" | "i") && letter(&above).map(|c| c + 1) != Some(own)
        })
}

/// A wrapped line ends because the next word did not fit. Where that word had ample
/// room, beside the longest line of the paragraph or the line that it opens, the
/// author ended the line. For a centred line, the longest line of the column with the
/// same axis shows the room. A word with a small letter tells nothing here, for verses
/// and forms break their lines inside a sentence.
fn ended_early(ctx: &Ctx, block: &Block, line: &Line, body: f32, column: &[Rect]) -> bool {
    const ROOM: f32 = 3.0;
    let (previous, first) = (block.last(), block.first());
    let Some(word) = line.words.first().map(|id| ctx.word(*id)) else {
        return false;
    };
    let size = previous.size.max(line.size).max(1.0);
    let opens = word.text.starts_with(|c: char| {
        c.is_alphanumeric() && !c.is_lowercase() || "([{«„“‘\"'¿¡–—-•".contains(c)
    });
    let aside = (previous.bbox.x - line.bbox.x).abs();
    let centred = (previous.bbox.cx() - line.bbox.cx()).abs() <= 0.5 * size && aside > size;
    let display = previous.size.min(line.size) >= 1.15 * body;
    let beside_cap = first.drop_cap && previous.bbox.cy() <= first.bbox.bottom();
    let ends = block.lines.iter().map(|l| l.bbox.right());
    let edge = ends.fold(line.bbox.right(), f32::max);
    let taken = (0.3 + ROOM) * size + word.bbox.w;
    let room = if centred {
        let axis = previous.bbox.cx();
        let level = column
            .iter()
            .filter(|l| (l.cx() - axis).abs() <= 0.4 * size);
        level.map(|l| l.w).fold(0.0, f32::max) - previous.bbox.w
    } else {
        edge - previous.bbox.right()
    };
    opens
        && (centred || aside <= 4.0 * size)
        && previous.chars >= 4
        && !(previous.mono || line.mono || display || beside_cap)
        && taken <= room
}

fn deliberate_breaks(ctx: &Ctx, lines: &[Line], steps: &Steps, body: f32, right: f32) -> Vec<bool> {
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
            && step <= 1.2 * steps.pitch(size) * size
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

/// Split a column of words into paragraphs and classify each.
pub(crate) fn flow_blocks(ctx: &Ctx, words: &[u32]) -> Vec<Draft> {
    flow_with_bookmarks(ctx, words, None)
}

pub(super) fn flow_with_bookmarks(
    ctx: &Ctx,
    words: &[u32],
    bookmarks: Option<&super::bookmarks::Bookmarks<'_>>,
) -> Vec<Draft> {
    let mut lines = lines_from(ctx, words);
    if lines.is_empty() {
        return Vec::new();
    }
    let index = super::regions::index_entries(ctx, &lines);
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
    let steps = Steps::of(ctx, &lines, ctx.stats.pitch);
    let flush = lines
        .iter()
        .filter(|l| l.bbox.right() >= right - 1.5)
        .count();
    let justified = lines.len() >= 4 && flush * 5 >= lines.len() * 3;
    let mut broken = deliberate_breaks(ctx, &lines, &steps, body, right).into_iter();
    let texts: Vec<String> = lines.iter().map(|line| line.text(ctx)).collect();
    let counting = Counting::of(texts.iter().map(String::as_str));

    let mut blocks: Vec<Block> = Vec::new();
    let column: Vec<Rect> = lines.iter().map(|line| line.bbox).collect();
    let mut lines = lines.into_iter();
    let mut ordinary = 0;
    let mut mono_prose = false;
    while !lines.as_slice().is_empty() {
        // Examine each run once. A rejected run goes through the original
        // paragraph rules in full, not a succession of shorter grid guesses.
        if ordinary == 0 {
            let run = lines
                .as_slice()
                .chunk_by(|a, b| {
                    let step = b.baseline - a.baseline;
                    a.mono
                        && b.mono
                        && a.bold == b.bold
                        && a.italic == b.italic
                        && (a.size - b.size).abs() <= 0.02 * a.size
                        && step >= 0.4 * a.size
                        && step <= 1.2 * steps.pitch(a.size) * a.size.max(b.size)
                })
                .next()
                .unwrap();
            if !index && let Some(indents) = code_indents(ctx, run) {
                broken.by_ref().take(indents.len()).for_each(drop);
                blocks.push(Block {
                    lines: lines.by_ref().take(indents.len()).collect(),
                    stacked: false,
                    apart: false,
                    indents,
                    mono_prose: false,
                });
                continue;
            }
            mono_prose = !index && mono_list(ctx, run, left);
            ordinary = run.len();
        }
        ordinary -= 1;
        let line = lines.next().unwrap();
        let hard = broken.next().unwrap_or(false);
        let guided = blocks
            .last()
            .and_then(|block| super::guide::boundary(ctx.page, &block.last().bbox, &line.bbox));
        let above = blocks.last().filter(|_| guided.is_none());
        let early = above.is_some_and(|block| ended_early(ctx, block, &line, body, &column));
        let entry = early && above.is_some_and(|block| !sentence_end(&block.last().text(ctx)));
        let starts_new = match blocks.last() {
            None => true,
            Some(_) if hard || line.drop_cap => true,
            Some(_) if guided.is_some() => guided == Some(true),
            Some(_) if early => true,
            Some(block) if !block.indents.is_empty() || block.mono_prose != mono_prose => true,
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
                let opening = first.text(ctx);
                let indented = line.bbox.x > previous.bbox.x + 0.8 * size
                    && line.bbox.x < previous.bbox.x + 4.0 * size
                    && (sentence_end(&before) || previous.bbox.right() < right - 3.0 * size)
                    && list_marker(&opening).is_none()
                    && !(block.lines.len() == 1 && counting.opens_clause(&opening));
                // The next clause begins, or the line under lines set further in.
                let closed = before.trim_end().ends_with([':', ';']) || sentence_end(&before);
                let clause = closed
                    && (counting.opens_clause(&text)
                        || block.lines.iter().rev().take(2).all(|other| {
                            block.lines.len() >= 2
                                && (other.bbox.x - previous.bbox.x).abs() <= 0.3 * size
                                && line.bbox.x <= other.bbox.x - 0.8 * size
                        }));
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
                // The line before was full: this first word did not fit there. A
                // phrase in bold or italics can fill that line and end here.
                let wrapped = line.words.first().is_some_and(|id| {
                    previous.bbox.right() + 0.25 * size + ctx.word(*id).bbox.w > right
                });
                let emphasized = |tail: bool, line: bool| tail && (!line || wrapped);
                let carried =
                    tail.0 == head.0 && open && (lower || emphasized(tail.0, previous.bold));
                let leaned = tail.1 == head.1 && open && emphasized(tail.1, previous.italic);
                // Emphasis can begin or end where a line ends. An address that begins
                // with a small letter stands on its own.
                let plain = text.split_whitespace().next().is_some_and(|word| {
                    let word = word.trim_end_matches(|c: char| c.is_ascii_punctuation());
                    word.chars().all(char::is_alphabetic)
                });
                let within = open && lower && wrapped && plain && previous.chars >= 20;
                // The initial of a name looks like the letter of a list item.
                let capital = |text: &str| {
                    let mut text = text.chars();
                    text.next().is_some_and(char::is_uppercase) && text.next() == Some('.')
                };
                let initial = capital(&text)
                    && open
                    && wrapped
                    && !before.trim_end().ends_with(':')
                    && !capital(&first.text(ctx));
                // The two words belong together: neither would stand alone at the end.
                let pair = line.words.get(1).map(|id| ctx.word(*id).bbox.right());
                let numbered = open
                    && !before.trim_end().ends_with([',', ';', ':', '-', '–', '—'])
                    && (-4.0 * size..=0.5 * size).contains(&(line.bbox.x - previous.bbox.x))
                    && pair.is_some_and(|end| {
                        previous.bbox.right() + 0.25 * size + end - line.bbox.x > right
                    })
                    && within_a_sentence(&text, &first.text(ctx));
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
                let runs_on = runs_on(ctx, previous, &line, right);
                let prose = previous.chars >= 20 && !before.ends_with([',', ';', ':']);
                let reach = if goes_on(ctx, &previous.words, &line.words, right) {
                    1.6
                } else if runs_on && prose {
                    1.5
                } else {
                    1.2
                };
                // "Roces (2012," and "6) attributes": the bracket was opened above.
                let closes = open
                    && wrapped
                    && text
                        .trim_start_matches(char::is_alphanumeric)
                        .starts_with(')')
                    && before.matches('(').count() > before.matches(')').count();
                // "within ten" on a full line and "(10) days" on the next one.
                let counted = initial
                    || closes
                    || (numbered && !counting.lists(&text))
                    || open
                        && wrapped
                        && previous.words.len() >= 5
                        && !before.trim_end().ends_with([':', ';'])
                        && !(before.trim_end().ends_with(',')
                            && text.starts_with(|c: char| c.is_ascii_digit()))
                        && (line.bbox.x - previous.bbox.x).abs() <= 0.5 * size
                        && !counting.lists(&text);
                (step > reach * steps.pitch(size) * size && !wrap)
                    || (index && previous.words.last().is_some_and(|id| {
                        super::regions::page_reference(&ctx.word(*id).text)
                    }))
                    || step < 0.4 * size
                    || (!scan_wrap && !caption_title && !runs_on
                        && (previous.size - line.size).abs() > 0.12 * size)
                    || (previous.bold != line.bold && !carried && !within)
                    // An italic lead that runs on into the sentence is emphasis,
                    // not a separate block.
                    || (previous.italic != line.italic
                        && !leaned
                        && (!open || !lower))
                    || previous.mono != line.mono
                    || (list_marker(&text).is_some() && !counted)
                    || text.starts_with(['†', '‡'])
                    || leader(&before)
                    || folio_line(ctx, previous)
                    || ((hanging || indented || clause) && !display && !beside_cap && !runs_on)
                    || short_end
            }
        };
        if starts_new {
            blocks.push(Block {
                lines: vec![line],
                stacked: hard || entry,
                apart: early,
                indents: Vec::new(),
                mono_prose,
            });
        } else if let Some(block) = blocks.last_mut() {
            block.lines.push(line);
        }
    }

    // Before composing text, keep source lines intact when the author
    // names every line as a separate destination. Never divide a partial match.
    if !index && let Some(titles) = bookmarks {
        let mut separated = Vec::with_capacity(blocks.len());
        for block in blocks {
            if !block.stacked
                && !block.mono_prose
                && block.indents.is_empty()
                && titles.separate(ctx, &block.lines)
            {
                let mut apart = block.apart;
                separated.extend(block.lines.into_iter().map(|line| Block {
                    lines: vec![line],
                    stacked: false,
                    apart: std::mem::take(&mut apart),
                    indents: Vec::new(),
                    mono_prose: false,
                }));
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
                (first.baseline - above.baseline)
                    / (steps.pitch(first.size.max(above.size))
                        * first.size.max(above.size).max(1.0))
            }
            None => f32::MAX,
        };
        let mono = refs.iter().filter(|l| l.mono).count() * 10 >= refs.len() * 6;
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
        let compact = refs.len() <= 3 && chars <= 200 && !leader(&text) && !caption && !entry;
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
        } else if mono && chars >= 2 && !text.chars().all(|c| c.is_numeric() || c.is_whitespace()) {
            Role::Code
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
            apart: block.apart,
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
        if !super::panes::ordered(ctx.page) {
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
    let mut lines = lines_from(ctx, words);
    // On a short label a raised “(1)” can be too long relative to
    // the text for the ordinary line grouper. It has its own baseline
    // but is printed immediately to the right of the final word.
    if let [mark, body] = lines.as_slice()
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
        && ctx.word(last).text.chars().any(char::is_alphabetic)
        && ctx
            .word(*id)
            .text
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .is_some_and(|s| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit()))
    {
        lines = vec![Line::build(ctx, words.to_vec())];
    }
    let refs: Vec<&Line> = lines.iter().collect();
    compose(ctx, &refs, Join::Cell)
}

pub(crate) fn figure_text(ctx: &Ctx, words: &[u32]) -> Composed {
    let lines = lines_from(ctx, words);
    let refs: Vec<&Line> = lines.iter().collect();
    compose(ctx, &refs, Join::Lines)
}

#[cfg(test)]
fn pairs(count: usize, size: f32, step: f32, full: bool, runs: bool) -> impl Iterator<Item = Step> {
    (0..count).map(move |_| Step {
        size,
        step,
        full,
        runs,
    })
}

#[test]
fn notes_and_limits_do_not_narrow_the_lines_of_the_text() {
    let lines = pairs(3, 11.0, 1.48, true, true)
        .chain(pairs(3, 11.0, 0.95, false, false))
        .chain(pairs(2, 11.0, 0.87, true, false))
        .chain(pairs(3, 8.0, 1.19, true, true));
    let steps = Steps::among(&lines.collect::<Vec<_>>(), 1.47);
    assert!((steps.pitch(11.0) - 1.48).abs() < 0.01);
    assert!((steps.pitch(8.0) - 1.19).abs() < 0.01);
}

#[test]
fn three_lines_set_closer_do_not_break_the_others() {
    let lines = pairs(24, 12.0, 1.33, true, true)
        .chain(pairs(1, 12.0, 1.07, true, false))
        .chain(pairs(2, 12.0, 1.0, true, false));
    let steps = Steps::among(&lines.collect::<Vec<_>>(), 1.33);
    assert!((steps.pitch(12.0) - 1.33).abs() < 0.01);
}

#[test]
fn widely_set_text_is_known_by_sentences_that_run_on() {
    let pitch = |runs: usize, entries: usize, step: f32| {
        let lines =
            pairs(runs, 9.0, step, true, true).chain(pairs(entries, 9.0, step, true, false));
        Steps::among(&lines.collect::<Vec<_>>(), 1.2).pitch(9.0)
    };
    assert!((pitch(9, 4, 1.53) - 1.53).abs() < 0.01);
    assert!((pitch(1, 4, 1.53) - 1.26).abs() < 0.01);
    // One-line entries set far apart prove nothing, sentences between them do.
    assert!((pitch(5, 9, 2.3) - 2.3).abs() < 0.01);
    assert!((pitch(0, 9, 2.3) - 1.26).abs() < 0.01);
}
