//! Paragraph formation and role assignment inside one column of text.
use super::geom::{quantile, union_all};
use super::text::{
    Composed, Ctx, Join, Line, caption_like, compose, leader, lines_from, list_marker,
    section_number, sentence_end,
};
use super::{Rect, Role, Span};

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
    pub hyphens_removed: u32,
    pub hyphens_kept: u32,
}

struct Block {
    lines: Vec<Line>,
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

fn all_caps(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 4 && letters.iter().all(|c| c.is_uppercase())
}

/// Split a column of words into paragraphs and classify each.
pub(crate) fn flow_blocks(ctx: &Ctx, words: &[u32]) -> Vec<Draft> {
    let lines = lines_from(ctx, words);
    if lines.is_empty() {
        return Vec::new();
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
    let index = super::regions::index_entries(ctx, &lines);

    let mut blocks: Vec<Block> = Vec::new();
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
                        && step <= 1.2 * pitch * a.size.max(b.size)
                })
                .next()
                .unwrap();
            if !index && let Some(indents) = code_indents(ctx, run) {
                blocks.push(Block {
                    lines: lines.by_ref().take(indents.len()).collect(),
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
        let guided = blocks
            .last()
            .and_then(|block| super::guide::boundary(ctx.page, &block.last().bbox, &line.bbox));
        let starts_new = match blocks.last() {
            None => true,
            Some(_) if guided.is_some() => guided == Some(true),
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
                let indented = line.bbox.x > previous.bbox.x + 0.8 * size
                    && line.bbox.x < previous.bbox.x + 4.0 * size
                    && (sentence_end(&before) || previous.bbox.right() < right - 3.0 * size)
                    && list_marker(&block.first().text(ctx)).is_none();
                // Display type (titles) wraps centred or ragged; only spacing
                // and style separate its blocks.
                let display = line.size >= 1.15 * body && previous.size >= 1.15 * body;
                let (hanging, indented) = (hanging && !display, indented && !display);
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
                step > 1.2 * pitch * size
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
                    || hanging
                    || indented
                    || short_end
            }
        };
        if starts_new {
            blocks.push(Block {
                lines: vec![line],
                indents: Vec::new(),
                mono_prose,
            });
        } else if let Some(block) = blocks.last_mut() {
            block.lines.push(line);
        }
    }

    let entries = blocks
        .iter()
        .filter(|b| {
            b.lines.len() == 1 && (folio_line(ctx, b.first()) || leader(&b.first().text(ctx)))
        })
        .count();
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
        let ends_like_sentence = text.trim_end().ends_with(['.', ',', ';']);
        // Estimated OCR size alone cannot turn a complete sentence or the
        // lower-case continuation of a paragraph into a heading.
        let scan_heading = !refs.iter().all(|l| l.ocr_typography)
            || (!ends_like_sentence && !text.starts_with(char::is_lowercase) && !formula(&text));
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
            && (!ends_like_sentence || numbered)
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
        } else if mono && chars >= 2 {
            Role::Code
        } else if compact
            && scan_heading
            && text.chars().any(char::is_alphanumeric)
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
            && (2..=60).contains(&chars)
            && !current.text.contains('\n')
            && !current
                .text
                .trim_end()
                .ends_with(['.', ',', ';', ':', '"', '”', ')'])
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
    let insets = ctx.page.insets();
    for draft in &mut drafts {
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
        draft.role = super::guide::role(ctx.page, &draft.bbox, draft.role);
    }
    drafts
}

/// Text of a table cell or a figure: lines stay separate unless they wrap.
pub(crate) fn cell_text(ctx: &Ctx, words: &[u32]) -> Composed {
    let lines = lines_from(ctx, words);
    let refs: Vec<&Line> = lines.iter().collect();
    compose(ctx, &refs, Join::Flow)
}

pub(crate) fn figure_text(ctx: &Ctx, words: &[u32]) -> Composed {
    let lines = lines_from(ctx, words);
    let refs: Vec<&Line> = lines.iter().collect();
    compose(ctx, &refs, Join::Lines)
}
