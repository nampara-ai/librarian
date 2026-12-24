//! Contents and illustration lists. Geometry orders references,
//! never the source words. A run has to earn its classification on every page.
use crate::layout::{DocumentInput, PageInput};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Entry {
    /// Zero-based offsets in this page's original word array.
    pub words: Vec<u32>,
    /// Zero at the outermost list level.
    pub depth: u8,
    /// The list title, not a destination listed in it.
    pub heading: bool,
    pub footer: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Contents,
    Illustrations,
}

pub(super) fn is_title(text: &str) -> bool {
    !text.contains(char::is_numeric) && title(text).is_some()
}

fn title(text: &str) -> Option<Kind> {
    let key: String = text
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let key = key.strip_suffix("continued").unwrap_or(&key);
    match key {
        "contents" | "tableofcontents" => Some(Kind::Contents),
        "figuresandtables"
        | "tablesandfigures"
        | "figurestables"
        | "tablesfigures"
        | "listoffigures"
        | "listoftables"
        | "listofillustrations"
        | "illustrations"
        | "listoffiguresandtables"
        | "listoftablesandfigures"
        | "listofplates" => Some(Kind::Illustrations),
        _ => None,
    }
}

// Roman front matter sorts before Arabic pagination. Reject arbitrary words
// made of Roman letters by consuming the canonical forms in place order.
fn folio(s: &str) -> Option<i32> {
    let s = s.trim_start_matches(['.', '·', '…', '‥', ' ']);
    if s.is_empty() || s.len() > 10 {
        return None;
    }
    if s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse().ok().filter(|&n| n > 0);
    }
    let lower = s.to_ascii_lowercase();
    let mut rest = lower.as_str();
    let mut value = 0;
    for (unit, one, five, ten) in [(10, "x", "l", "c"), (1, "i", "v", "x")] {
        if let Some(tail) = rest.strip_prefix(one) {
            if let Some(end) = tail.strip_prefix(ten) {
                value += 9 * unit;
                rest = end;
                continue;
            }
            if let Some(end) = tail.strip_prefix(five) {
                value += 4 * unit;
                rest = end;
                continue;
            }
        }
        if let Some(tail) = rest.strip_prefix(five) {
            value += 5 * unit;
            rest = tail;
        }
        for _ in 0..3 {
            if let Some(tail) = rest.strip_prefix(one) {
                value += unit;
                rest = tail;
            }
        }
    }
    (rest.is_empty() && value > 0).then_some(value - 100)
}

struct Row {
    words: Vec<u32>,
    x: f32,
    y: f32,
    text: String,
}

impl Row {
    fn text_for(page: &PageInput, words: &[u32]) -> String {
        let mut text = String::new();
        for &id in words {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(page.words[id as usize].text.trim());
        }
        text.make_ascii_lowercase();
        text
    }

    fn segment(page: &PageInput, words: &[u32], y: f32) -> Self {
        Self {
            words: words.to_vec(),
            x: page.words[words[0] as usize].bbox.x,
            y,
            text: Self::text_for(page, words),
        }
    }

    fn column_destination(&self) -> Option<i32> {
        let n = self.destination()?;
        let mut tokens = self.text.split_whitespace();
        let last = tokens.next_back()?;
        let label = self.text[..self.text.len() - last.len()].trim_end();
        if label.is_empty() && (last.contains("..") || last.contains('…')) {
            return last.chars().any(char::is_alphabetic).then_some(n);
        }
        if !label.chars().any(char::is_alphabetic)
            || ((self.division()
                || matches!(self.label(), "figure" | "table" | "plate" | "section"))
                && tokens.count() == 1)
        {
            return None;
        }
        Some(n)
    }

    fn destination(&self) -> Option<i32> {
        Self::terminal(&self.text)
    }

    fn terminal(text: &str) -> Option<i32> {
        let last = text.split_whitespace().next_back()?;
        let suffix = last.rsplit(['.', '…', '·']).next()?;
        if suffix != last && !last.contains("..") && !last.contains(['…', '·']) {
            return None;
        }
        folio(suffix)
    }

    fn label(&self) -> &str {
        self.text.split_whitespace().next().unwrap_or_default()
    }

    fn division(&self) -> bool {
        matches!(self.label(), "chapter" | "part" | "appendix" | "book")
    }

    fn footer(&self) -> bool {
        let text = self.text.trim();
        if folio(text).is_some() || title(text).is_some() {
            return true;
        }
        let mut parts = text.split_whitespace();
        let Some(first) = parts.next() else {
            return false;
        };
        let last = text.split_whitespace().next_back().unwrap_or_default();
        // Only tolerate OCR l for i beside a running title in the bottom margin.
        let margin_folio = |s: &str| {
            folio(s).is_some()
                || (s.len() <= 10 && s.contains('l') && folio(&s.replace('l', "i")).is_some())
        };
        (margin_folio(first) && title(&text[first.len()..]).is_some())
            || (margin_folio(last) && title(&text[..text.len() - last.len()]).is_some())
    }
}

fn rows(page: &PageInput, hidden: &[bool]) -> Option<(Vec<Row>, f32, Option<Row>)> {
    if !page.width.is_finite() || !page.height.is_finite() {
        return None;
    }
    let mut ids = Vec::new();
    let mut heights = Vec::new();
    for (i, word) in page.words.iter().enumerate() {
        if word.excluded.is_some() || hidden[i] || word.rotated || word.text.trim().is_empty() {
            continue;
        }
        let b = word.bbox;
        // Crop-edge fragments remain in the source array, not in line geometry.
        if b.w <= 0.0
            || b.h <= 0.0
            || !b.right().is_finite()
            || !b.bottom().is_finite()
            || !(0.0..page.width).contains(&b.cx())
            || !(0.0..page.height).contains(&b.cy())
        {
            continue;
        }
        ids.push(u32::try_from(i).ok()?);
        heights.push(b.h);
    }
    let mid = heights.len() / 2;
    if heights.is_empty() {
        return None;
    }
    let em = *heights.select_nth_unstable_by(mid, f32::total_cmp).1;
    let bbox = |i: u32| page.words[i as usize].bbox;
    ids.sort_by(|&a, &b| bbox(a).cy().total_cmp(&bbox(b).cy()));
    let mut lines: Vec<Row> = Vec::new();
    for id in ids {
        let b = bbox(id);
        if let Some(line) = lines.last_mut()
            && b.cy() - line.y <= em * 0.55
        {
            line.words.push(id);
            line.y += (b.cy() - line.y) / line.words.len() as f32;
        } else {
            lines.push(Row {
                words: vec![id],
                x: b.x,
                y: b.cy(),
                text: String::new(),
            });
        }
    }
    for line in &mut lines {
        line.words.sort_by(|&a, &b| bbox(a).x.total_cmp(&bbox(b).x));
        line.x = bbox(line.words[0]).x;
        line.text = Row::text_for(page, &line.words);
    }
    let footer = if let Some([prior, last]) = lines.last_chunk::<2>()
        && last.y > page.height * 0.82
        && last.footer()
        && (last.y - prior.y > em * 2.0
            || last.destination().is_none_or(|n| n < 0)
            || last.words.len() == 1)
    {
        lines.pop()
    } else {
        None
    };
    Some((lines, em, footer))
}

// A second locator alone is weak evidence (dates, chapter numbers). Require
// repeated complete pairs across a common gap, then check both reading streams.
// None rejects ambiguous pairs; Some(None) retains the single-column path.
fn order_columns(page: &PageInput, lines: &mut Vec<Row>, em: f32) -> Option<Option<usize>> {
    let bbox = |id: u32| page.words[id as usize].bbox;
    let mut pairs = 0;
    let mut end = 0.0_f32;
    let mut start = page.width;
    for row in lines.iter() {
        if row.destination().is_none() {
            continue;
        }
        // At most one candidate per baseline. Never rescan every prefix.
        let mut widest = None;
        for (i, pair) in row.words.windows(2).enumerate() {
            let a = bbox(pair[0]).right();
            let b = bbox(pair[1]).x;
            if b - a >= em
                && b - row.x >= page.width * 0.22
                && b <= page.width * 0.8
                && Row::terminal(&page.words[pair[0] as usize].text).is_some()
                && widest.is_none_or(|(_, left, right)| b - a > right - left)
            {
                widest = Some((i + 1, a, b));
            }
        }
        let Some((at, a, b)) = widest else { continue };
        let (left, right) = row.words.split_at(at);
        let left = Row::segment(page, left, row.y);
        let right = Row::segment(page, right, row.y);
        // Parallel division labels can establish a gutter, never pagination.
        // A single division label followed by its title cannot establish one.
        if (left.column_destination().is_some() && right.column_destination().is_some())
            || (left.division() && right.division())
        {
            pairs += 1;
            end = end.max(a);
            start = start.min(b);
        }
    }
    if pairs < 2 {
        return Some(None);
    }
    if start - end < em * 0.5 {
        return None;
    }
    // Leave room for a less indented right-hand heading on an unpaired line.
    let cut = start - ((start - end) * 0.5).min(em * 2.0);
    let mut columns = [Vec::new(), Vec::new()];
    for row in lines.iter() {
        let at = row.words.partition_point(|&id| bbox(id).x < cut);
        let (left, right) = row.words.split_at(at);
        if left.iter().any(|&id| bbox(id).right() > cut) {
            return None;
        }
        for (column, words) in columns.iter_mut().zip([left, right]) {
            if !words.is_empty() {
                column.push(Row::segment(page, words, row.y));
            }
        }
    }
    let [mut left, mut right] = columns;
    let mut last = None;
    for column in [&left, &right] {
        let mut first = None;
        for n in column.iter().filter_map(Row::column_destination) {
            if last.is_some_and(|p| n < p) {
                return None;
            }
            first.get_or_insert(n);
            last = Some(n);
        }
        if first? == last? {
            return None;
        }
    }
    // Compare indents in a shared frame, but never wrap across the boundary.
    let margin = |rows: &[Row]| rows.iter().map(|r| r.x).min_by(f32::total_cmp);
    let shift = margin(&right)? - margin(&left)?;
    for row in &mut right {
        row.x -= shift;
    }
    let boundary = left.len();
    left.append(&mut right);
    *lines = left;
    Some(Some(boundary))
}

struct Run {
    kind: Kind,
    last: i32,
    levels: Indents,
}

struct Indents {
    stops: Vec<f32>,
    division: Option<f32>,
    shift: f32,
}

// Use recurring starts, not the length of a label or a fixed tab width. A
// division can establish an outer level even when it occurs only once.
fn levels(rows: &[Row], em: f32, prior: Option<&Run>) -> Indents {
    let mut starts: Vec<_> = rows.iter().map(|r| (r.x, r.division())).collect();
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let old = prior.map(|p| &p.levels);
    // Measure jitter from the middle of a group, not its leftmost OCR box.
    // A known tab interval also gives a scale when glyph boxes are short.
    let pitch = old.and_then(|p| {
        p.stops
            .windows(2)
            .map(|w| w[1] - w[0])
            .min_by(f32::total_cmp)
    });
    let tolerance = pitch.map_or(em * 0.7, |gap| {
        (em * 0.7).max(gap.min(em * 3.0) / 3.0).min(gap * 0.45)
    });
    let mut stops = Vec::new();
    let mut division = None;
    let mut rest = starts.as_slice();
    while !rest.is_empty() {
        let mut count = 1;
        while count < rest.len() && rest[count].0 - rest[count / 2].0 <= tolerance {
            count += 1;
        }
        let group = &rest[..count];
        let center = group[count / 2].0;
        let is_division = group.iter().any(|&(_, division)| division);
        if is_division && division.is_none() {
            division = Some(center);
        }
        if count >= 2 || is_division {
            stops.push(center);
        }
        rest = &rest[count..];
    }
    let mut local = Indents {
        stops,
        division,
        shift: 0.0,
    };
    let Some(old) = old else { return local };
    if local.stops.is_empty() || old.stops.is_empty() {
        return local;
    }

    // Anchor on the densest band, not the leftmost box. A missing first
    // word can move a start by several tabs. Score translations by actual
    // rows so a split cluster cannot vote as two independent levels.
    let mut left = 0;
    let mut band = &starts[..0];
    for right in 0..starts.len() {
        while starts[right].0 - starts[left].0 > tolerance {
            left += 1;
        }
        if right + 1 - left > band.len() {
            band = &starts[left..=right];
        }
    }
    let anchor = band[band.len() / 2].0;
    let limit = (em * 5.0).max(pitch.unwrap_or_default().min(em * 4.0) * 2.0);
    let mut best = None;
    for &origin in &old.stops {
        let dx = anchor - origin;
        if dx.abs() > limit {
            continue;
        }
        let mut index = 0;
        let mut offsets = Vec::new();
        for &(x, is_division) in &starts {
            while index + 1 < old.stops.len()
                && (x - (old.stops[index + 1] + dx)).abs() < (x - (old.stops[index] + dx)).abs()
            {
                index += 1;
            }
            let p = old.stops[index];
            if (x - (p + dx)).abs() <= tolerance && (old.division != Some(p) || is_division) {
                offsets.push(x - p);
            }
        }
        let hits = offsets.len();
        if hits * 4 < starts.len() * 3 {
            continue;
        }
        let shift = *offsets.select_nth_unstable_by(hits / 2, f32::total_cmp).1;
        // A real outer division takes precedence over the body pattern if
        // the two margins changed independently. Keep the local layout then.
        if let Some((x, p)) = division.zip(old.division)
            && (x - p).abs() <= limit
            && (x - (p + shift)).abs() > tolerance
        {
            continue;
        }
        // Facing pages often reverse the previous translation. Use this to
        // break ties, not as a condition for accepting a lone body tab.
        let error = (shift + old.shift).abs();
        if best.is_none_or(|(n, e, _)| hits > n || (hits == n && error < e)) {
            best = Some((hits, error, shift));
        }
    }
    if let Some((_, _, shift)) = best {
        return Indents {
            stops: old.stops.iter().map(|p| p + shift).collect(),
            division: old.division.map(|p| p + shift),
            shift,
        };
    }
    if let Some((x, p)) = division.zip(old.division) {
        local.shift = x - p;
    }
    local
}

fn classify(page: &PageInput, hidden: &[bool], prior: Option<&Run>) -> Option<(Run, Vec<Entry>)> {
    // Avoid sorting full prose pages outside a run. Include split/letterspaced
    // titles: only the initial letter of a possible title is needed here.
    if prior.is_none()
        && !page.words.iter().any(|w| {
            w.bbox.y <= page.height * 0.4
                && w.text
                    .trim_start()
                    .starts_with(['C', 'c', 'T', 't', 'F', 'f', 'L', 'l', 'I', 'i'])
        })
    {
        return None;
    }
    let (mut lines, em, footer) = rows(page, hidden)?;
    let first = lines.first()?;
    let opening = if first.y <= page.height * 0.4 && !first.text.contains(char::is_numeric) {
        title(&first.text)
    } else {
        None
    };
    let mut entries = Vec::new();
    let kind = if let Some(kind) = opening {
        entries.push(Entry {
            words: lines.remove(0).words,
            depth: 0,
            heading: true,
            footer: false,
        });
        kind
    } else {
        prior?.kind
    };
    let prior = prior.filter(|p| p.kind == kind);
    let mut last = prior.map(|p| p.last);
    let mut count = 0;
    let mut years = 0;
    let mut advances = 0;
    let mut backwards = 0;
    let mut pending = false;
    let mut items: Vec<Row> = Vec::new();
    let boundary = order_columns(page, &mut lines, em)?;
    let line_count = lines.len();
    for (index, mut row) in lines.into_iter().enumerate() {
        if matches!(
            row.text.as_str(),
            "index" | "bibliography" | "references" | "subject index" | "works cited"
        ) {
            return None;
        }
        let wrap = pending
            && boundary != Some(index)
            && !row.division()
            && !matches!(row.label(), "figure" | "table" | "plate")
            && items.last().is_some_and(|prev| {
                row.y - prev.y < em * 2.2 && (row.x >= prev.x - em * 0.5 || row.words.len() == 1)
            });
        let destination = if boundary.is_some() && !wrap {
            row.column_destination()
        } else {
            row.destination()
        };
        if wrap {
            let item = items.last_mut()?;
            item.words.append(&mut row.words);
            item.text.push(' ');
            item.text.push_str(&row.text);
            item.y = row.y;
        } else {
            items.push(row);
        }
        pending = destination.is_none();
        let Some(n) = destination else { continue };
        let item = items.last()?;
        let label = item.text.trim_end_matches(char::is_numeric).trim_end();
        if !label.chars().any(char::is_alphabetic)
            || label.ends_with([',', ';'])
            || (item.text.split_whitespace().count() == 1
                && !item.text.contains("..")
                && !item.text.contains('…'))
        {
            continue;
        }
        if let Some(prev) = last {
            backwards += usize::from(n < prev);
            advances += usize::from(n > prev);
        }
        years += usize::from((1500..=2100).contains(&n));
        last = Some(n);
        count += 1;
    }
    // Locator density and forward movement distinguish a list from paragraphs,
    // an alphabetical index, and citations ending in publication years.
    if count < 2
        || count * 2 < line_count
        || advances == 0
        || backwards * 8 > count
        || years == count
    {
        return None;
    }
    let levels = levels(&items, em, prior);
    if levels.stops.is_empty() && count < 3 {
        return None;
    }
    for item in items {
        let depth = levels
            .stops
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (**a - item.x).abs().total_cmp(&(**b - item.x).abs()))
            .map_or(0, |(i, _)| u8::try_from(i).unwrap_or(u8::MAX));
        entries.push(Entry {
            words: item.words,
            depth,
            heading: false,
            footer: false,
        });
    }
    if let Some(f) = footer {
        entries.push(Entry {
            words: f.words,
            depth: 0,
            heading: false,
            footer: true,
        });
    }
    Some((
        Run {
            kind,
            last: last?,
            levels,
        },
        entries,
    ))
}

/// Only adjacent, independently supported pages extend an opening title.
/// `hidden` marks, per page, the slots the parser kept out of the reading flow.
pub fn collect(input: &DocumentInput, hidden: &[Vec<bool>]) -> BTreeMap<u32, Vec<Entry>> {
    let mut result = BTreeMap::new();
    let mut run = None;
    let mut previous: Option<u32> = None;
    for (page, hidden) in input.pages.iter().zip(hidden) {
        if previous.and_then(|n| n.checked_add(1)) != Some(page.number) {
            run = None;
        }
        previous = Some(page.number);
        if page.number == 0 {
            continue;
        }
        if let Some((next, entries)) = classify(page, hidden, run.as_ref()) {
            result.insert(page.number, entries);
            run = Some(next);
        } else {
            run = None;
        }
    }
    result
}
