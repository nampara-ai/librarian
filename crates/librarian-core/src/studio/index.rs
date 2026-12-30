//! Back-of-book indexes. Geometry determines ownership; text only informs
//! classification and joins. Never rewrite a locator or a printed hyphen.
mod leaders;
use crate::layout::PageInput;
pub(super) use leaders::titled;

#[derive(Debug)]
pub struct IndexEntry {
    pub words: Vec<u32>,
    pub depth: u8,
    pub divider: bool,
    /// Standalone edge text, not an index item or alphabetical divider.
    pub note: bool,
    pub running: bool,
}

#[derive(Clone)]
struct Row {
    words: Vec<u32>,
    text: String,
    x: f32,
    end: f32,
    y: f32,
}

impl Row {
    fn title(&self) -> bool {
        self.text.eq_ignore_ascii_case("index")
    }

    fn divider(&self) -> bool {
        self.title()
            || (self.text.chars().count() == 1 && self.text.starts_with(char::is_uppercase))
    }

    fn see(&self) -> bool {
        self.text
            .split_whitespace()
            .any(|s| s.eq_ignore_ascii_case("see"))
    }
}

fn quantile(mut v: Vec<f32>, fraction: f32) -> f32 {
    v.sort_unstable_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * fraction) as usize]
}

fn order(page: &PageInput, words: &mut [u32]) {
    let rect = |i: u32| page.words[i as usize].bbox;
    words.sort_by(|&a, &b| rect(a).x.total_cmp(&rect(b).x).then(a.cmp(&b)));
}

// Form horizontal bands locally. Source line IDs can span several columns.
fn rows(page: &PageInput, mut ids: Vec<u32>, h: f32) -> Vec<Row> {
    let rect = |i: u32| page.words[i as usize].bbox;
    ids.sort_by(|&a, &b| rect(a).cy().total_cmp(&rect(b).cy()));
    let mut out = Vec::new();
    let mut rest = ids.as_mut_slice();
    while let Some(&first) = rest.first() {
        let top = rect(first).cy();
        let n = rest.partition_point(|&i| rect(i).cy() - top <= 0.62 * h);
        let (band, tail) = rest.split_at_mut(n);
        rest = tail;
        order(page, band);
        let text = band
            .iter()
            .map(|&i| page.words[i as usize].text.trim())
            .collect::<Vec<_>>()
            .join(" ");
        out.push(Row {
            words: band.to_vec(),
            text,
            x: rect(band[0]).x,
            end: band
                .iter()
                .map(|&i| rect(i).right())
                .fold(f32::NEG_INFINITY, f32::max),
            y: top,
        });
    }
    out
}

// Find repeated left edges with a nearly clear strip immediately before
// them. Count crossings with two sorted endpoint lists, not a page bitmap.
fn gutters(page: &PageInput, mut ids: Vec<u32>, h: f32) -> Option<Vec<f32>> {
    let rect = |i: u32| page.words[i as usize].bbox;
    ids.sort_by(|&a, &b| rect(a).x.total_cmp(&rect(b).x));
    let mut ends: Vec<_> = ids.iter().map(|&i| rect(i).right()).collect();
    ends.sort_unstable_by(f32::total_cmp);
    let mut starts = vec![0];
    for (i, &id) in ids.iter().enumerate().skip(1) {
        let x = rect(id).x;
        let prev = *starts.last()?;
        if x - rect(ids[prev]).x < (9.0 * h).max(page.width * 0.14) {
            continue;
        }
        let clear = ends.partition_point(|&r| r <= x - 0.58 * h);
        let hits = ids[i..].partition_point(|&j| rect(j).x <= x + 0.55 * h);
        // Allow an isolated span at a repeated edge. The intact bands below
        // decide whether crossings can be separated from the body safely.
        let allowance = (hits / 12).max(usize::from(hits >= 6));
        if i.saturating_sub(clear) > allowance
            && (hits < 5
                || i.saturating_sub(clear) > hits / 4
                || ends.partition_point(|&r| r <= x - 0.25 * h) < i)
        {
            continue;
        }
        // Count lexical starts, not detached columns of right-aligned numbers.
        // Inspect a bounded sample even for coincident OCR boxes.
        let labels = ids[i..i + hits.min(32)]
            .iter()
            .filter(|&&j| page.words[j as usize].text.contains(char::is_alphabetic))
            .take(2)
            .count();
        let stride = x - rect(ids[prev]).x;
        let regular = if starts.len() >= 2 {
            let before = starts[starts.len() - 2];
            (stride - (rect(ids[prev]).x - rect(ids[before]).x)).abs() < 2.5 * h
        } else {
            (stride - page.width * 0.5).abs() < 2.5 * h && i >= 12
        };
        if labels >= 2 || (regular && labels == 1) {
            starts.push(i);
            if starts.len() > 6 {
                return None;
            }
        }
    }
    Some(starts.into_iter().skip(1).map(|i| rect(ids[i]).x).collect())
}

// Inspect intact page bands before assigning slots to columns. A word over
// the cut, or prose spaced continuously across it, has no safe column split.
fn spans(page: &PageInput, band: &Row, cuts: &[f32], h: f32) -> bool {
    let word = |i: u32| &page.words[i as usize];
    cuts.iter().any(|&x| {
        if band.x >= x || band.end <= x {
            return false;
        }
        let n = band.words.partition_point(|&i| word(i).bbox.x < x);
        let left = &band.words[..n];
        let end = left
            .iter()
            .map(|&i| word(i).bbox.right())
            .fold(f32::NEG_INFINITY, f32::max);
        if end > x {
            return true;
        }
        if n == 0 || n == band.words.len() {
            return true;
        }
        let gap = word(band.words[n]).bbox.x - end;
        // A completed locator can crowd a real gutter on dense pages.
        gap < 0.9 * h && locator(word(left[n - 1]).text.trim()).is_none()
    })
}

fn edge_entry(row: Row) -> IndexEntry {
    let divider = row.divider();
    IndexEntry {
        words: row.words,
        depth: 0,
        divider,
        note: !divider,
        running: false,
    }
}

// A numeric suffix can be a single page, a range, or a spaced list.
fn locator(s: &str) -> Option<&str> {
    let tail = s.trim_end_matches(['.', ',', ';', ')']);
    if !tail.ends_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let prefix = tail.trim_end_matches(|c: char| c.is_ascii_digit() || " ,;–—-".contains(c));
    let suffix = tail[prefix.len()..].trim_start_matches([' ', ',', ';']);
    (suffix
        .split(|c: char| !c.is_ascii_digit())
        .all(|n| n.len() <= 5))
    .then_some(suffix)
}

// A bare mention of “see” in prose is not an index cross-reference.
fn cross_reference(s: &str) -> bool {
    let mut words = s.split_whitespace();
    let mut prev = None::<&str>;
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("see") {
            let mut target = words.next();
            let also = target.is_some_and(|w| w.eq_ignore_ascii_case("also"));
            if also {
                target = words.next();
            }
            return (also
                || prev.is_none_or(|w| w.ends_with(['.', ',', ';', ':']))
                || word == "See")
                && target
                    .is_some_and(|w| w.chars().filter(|c| c.is_alphabetic()).nth(1).is_some());
        }
        prev = Some(word);
    }
    false
}

#[derive(Default)]
struct Evidence {
    lines: usize,
    refs: usize,
    lists: usize,
    see: usize,
    years: usize,
    long_lines: usize,
    aligned: usize,
    ordered: usize,
    pairs: usize,
    letters: usize,
    last_letter: Option<char>,
    repeats: usize,
    leaders: usize,
    tabular: usize,
}

impl Evidence {
    fn observe(&mut self, page: &PageInput, col: &[Row], left: f32, h: f32) -> bool {
        let mut last = None;
        let mut ends = Vec::new();
        let before = self.refs + self.see;
        for (i, row) in col.iter().enumerate() {
            let s = &row.text;
            if row.divider() {
                if !row.title() {
                    let letter = s.chars().next();
                    if self.last_letter == letter {
                        self.repeats += 1;
                    } else {
                        self.letters += 1;
                    }
                    self.last_letter = letter;
                }
                continue;
            }
            self.lines += 1;
            self.leaders +=
                usize::from(s.contains("...") || s.contains(". . .") || s.contains("___"));
            self.years += usize::from(
                s.split(|c: char| !c.is_ascii_digit())
                    .any(|n| n.len() == 4 && matches!(n.parse::<u16>(), Ok(1500..=2099))),
            );
            let tail = locator(s);
            let head = tail
                .and_then(|t| s.rsplit_once(t))
                .map_or(s.as_str(), |(head, _)| head);
            if !head.contains(char::is_alphabetic) {
                continue;
            }
            let see = cross_reference(head);
            self.see += usize::from(see);
            self.long_lines += usize::from(!see && head.split_whitespace().nth(7).is_some());
            // Compare main subjects, including unnumbered parents, not wrapped prose.
            let parent = col
                .get(i + 1)
                .is_some_and(|next| next.x > left + 0.6 * h && !next.divider());
            if row.x <= left + 0.6 * h && (tail.is_some() || see || parent) {
                let key: String = head
                    .chars()
                    .filter(|ch| ch.is_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .take(24)
                    .collect();
                if let Some(prev) = &last {
                    self.pairs += 1;
                    self.ordered += usize::from(prev < &key);
                }
                last = Some(key);
            }
            if let Some(tail) = tail {
                self.refs += 1;
                // A dash between a subject and a lone page is not a range.
                let list = tail
                    .trim_start_matches([' ', ',', ';', '-', '–', '—'])
                    .contains([',', ';', '-', '–', '—']);
                self.lists += usize::from(list);
                let gap = row.words.windows(2).any(|pair| {
                    let a = page.words[pair[0] as usize].bbox;
                    let b = page.words[pair[1] as usize].bbox;
                    b.x - a.right() > 2.0 * h
                });
                self.tabular += usize::from(gap || (!list && tail.contains(' ')));
                ends.push(row.end);
            }
        }
        if ends.len() >= 4 {
            let median = quantile(ends.clone(), 0.5);
            self.aligned += ends
                .iter()
                .filter(|&&x| (x - median).abs() < 0.65 * h)
                .count();
        }
        self.refs + self.see > before
    }

    fn accepts(&self, titled: bool, multi: bool) -> bool {
        let n = self.lines;
        let minimum = if titled { 2 } else { 5 };
        if self.refs < minimum
            || self.refs * 3 + self.see * 2 < n
            || self.leaders * 6 > n
            || self.repeats >= 2
            || self.years * 2 >= self.refs
            || (self.years >= 2 && self.long_lines * 5 >= n)
            || self.long_lines * 2 >= n
            || self.tabular * 2 >= self.refs
            || self.aligned * 4 >= self.refs * 3
        {
            return false;
        }
        let sorted = self.pairs >= 3 && self.ordered * 4 >= self.pairs * 3;
        let signals = self.lists + self.see + self.letters;
        (titled && (signals > 0 || sorted || n <= 4))
            || (sorted && (signals >= 2 || (multi && self.refs >= 10)))
            || (multi
                && signals >= 3
                && (self.see >= 2
                    || (self.ordered * 3 >= self.pairs * 2 && self.pairs >= 3)
                    || (self.lists * 3 >= self.refs && self.refs * 2 >= n)))
    }
}

// A digit run embedded in a damaged word counts for page detection, but
// does not establish a boundary at the end of a full line.
pub(super) fn separated_locator(text: &str) -> bool {
    let text = text.trim_end_matches(['.', ',', ';', ')']);
    locator(text)
        .and_then(|tail| text.strip_suffix(tail))
        .is_some_and(|head| !head.ends_with(char::is_alphanumeric))
}

// Only used next to a closing parenthesis. Require standard subtractive
// notation rather than accepting arbitrary words made of Roman letters.
fn roman_page(text: &str) -> bool {
    let page = text.trim_end_matches(['.', ',', ';']);
    if page.is_empty() || page.len() > 15 {
        return false;
    }
    let upper = page.to_ascii_uppercase();
    let mut rest = upper.as_str();
    for _ in 0..3 {
        rest = rest.strip_prefix('M').unwrap_or(rest);
    }
    for (nine, four, five, one) in [
        ("CM", "CD", 'D', 'C'),
        ("XC", "XL", 'L', 'X'),
        ("IX", "IV", 'V', 'I'),
    ] {
        if let Some(next) = rest.strip_prefix(nine).or_else(|| rest.strip_prefix(four)) {
            rest = next;
        } else {
            rest = rest.strip_prefix(five).unwrap_or(rest);
            for _ in 0..3 {
                rest = rest.strip_prefix(one).unwrap_or(rest);
            }
        }
    }
    rest.is_empty()
}

// The group must remain open across the break and close just before the
// locator. Neither a balanced topic nor a separate parenthesized child fits.
fn closes_group(previous: &str, current: &str) -> bool {
    let Some((body, tail)) = current.rsplit_once(')') else {
        return false;
    };
    let tail = tail.trim_matches([' ', ',', ';', '.']);
    if !tail.is_empty() && !roman_page(tail) && locator(tail) != Some(tail) {
        return false;
    }
    let mut depth = 0usize;
    for ch in previous.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth == 0 => return false,
            ')' => depth -= 1,
            _ => {}
        }
    }
    for ch in body.chars() {
        if depth == 0 {
            return false;
        }
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
    }
    depth == 1
}

fn append_column(
    out: &mut Vec<IndexEntry>,
    col: Vec<Row>,
    left: f32,
    h: f32,
    located: impl Fn(&Row) -> bool,
) {
    let right = quantile(col.iter().map(|r| r.end).collect(), 0.95);
    let indent = 0.6 * h;
    // Check the local column for the ordinary subentry indent. A deeper
    // hanging line can finish the reference above, but a first indent often
    // starts an independent subject and must stay separate.
    let middle = col
        .iter()
        .filter(|r| {
            let inset = (r.x - left) / h;
            (1.1..=2.65).contains(&inset) && located(r)
        })
        .take(3)
        .count()
        == 3;
    let mut prior: Option<(Row, bool)> = None;
    let mut awaiting_page = false;
    for mut row in col {
        let divider = row.divider();
        let indented = row.x > left + indent;
        let mut join = false;
        let mut group = false;
        if let Some((p, complete)) = &prior {
            let open = p.text.ends_with([',', ';', '-', '–', '—', '('])
                || p.text.split_whitespace().last().is_some_and(|w| {
                    w.eq_ignore_ascii_case("see") || (p.see() && w.eq_ignore_ascii_case("also"))
                });
            let full = p.end >= right - 1.6 * h && p.end - left > 7.0 * h;
            let numbers = !row.text.contains(char::is_alphabetic) && locator(&row.text).is_some();
            let page = numbers || (awaiting_page && roman_page(&row.text));
            group = indented && closes_group(&p.text, &row.text);
            // A hanging wrap can be deeper than the next subentry. Width
            // alone cannot carry an entry back out by a whole indent.
            let retreat = p.x - row.x >= indent;
            let hanging = middle
                && !*complete
                && !p.see()
                && (row.x - left) >= 2.85 * h
                && (row.x - p.x) >= 0.9 * h
                && (row.x - left) <= 5.5 * h
                && p.end - p.x >= 9.0 * h
                && p.end - left >= 0.53 * (right - left)
                && located(&row);
            join = !divider
                && !p.divider()
                && row.y - p.y <= 2.6 * h
                && (indented || page)
                && (open || page || group || hanging || (full && !retreat && !*complete));
        }
        awaiting_page = join && group && row.text.trim_end_matches([',', ';', '.']).ends_with(')');
        let complete = located(&row);
        if join {
            out.last_mut()
                .expect("previous row")
                .words
                .append(&mut row.words);
        } else {
            out.push(IndexEntry {
                words: std::mem::take(&mut row.words),
                depth: u8::from(indented && !divider),
                divider,
                note: false,
                running: false,
            });
        }
        prior = Some((row, complete));
    }
}

/// `hidden` marks the slots the parser kept out of the reading flow.
pub fn index_page(
    page: &PageInput,
    hidden: &[bool],
    title_nearby: bool,
) -> Option<Vec<IndexEntry>> {
    if page.words.len() > 100_000 || !page.width.is_finite() || !page.height.is_finite() {
        return None;
    }
    let mut ids = Vec::new();
    let mut heights = Vec::new();
    for (i, w) in page.words.iter().enumerate() {
        if w.excluded.is_some() || hidden[i] || w.rotated || w.text.trim().is_empty() {
            continue;
        }
        let b = w.bbox;
        if !b.x.is_finite()
            || !b.right().is_finite()
            || !b.cy().is_finite()
            || b.h <= 0.0
            || b.w < 0.0
        {
            return None;
        }
        ids.push(i as u32);
        heights.push(b.h);
    }
    if ids.is_empty() {
        return None;
    }
    let h = quantile(heights, 0.5);
    let mut bands = rows(page, ids, h);
    if title_nearby && let Some(entries) = leaders::project(page, &bands, h) {
        return Some(entries);
    }
    let furniture = |band: &Row, neighbor: &Row| {
        (band.y - neighbor.y).abs() > 2.5 * h
            && band.text.contains(|c: char| c.is_ascii_digit())
            && band
                .text
                .split_whitespace()
                .all(|s| s.eq_ignore_ascii_case("index") || s.chars().all(|c| c.is_ascii_digit()))
    };
    let last = bands.len() - 1;
    let mut first =
        usize::from(last > 0 && bands[0].y < page.height * 0.12 && furniture(&bands[0], &bands[1]));
    let mut end = bands.len()
        - usize::from(
            last > 0
                && bands[last].y > page.height * 0.88
                && furniture(&bands[last], &bands[last - 1]),
        );
    let running_first = first > 0;
    let running_last = end < bands.len();
    let titled = bands.get(first).is_some_and(Row::title);
    first += usize::from(titled);
    if first >= end {
        return None;
    }
    let body = bands[first..end]
        .iter()
        .flat_map(|r| r.words.iter().copied())
        .collect();
    let cuts = gutters(page, body, h)?;
    while first < end && spans(page, &bands[first], &cuts, h) {
        first += 1;
    }
    while first < end && spans(page, &bands[end - 1], &cuts, h) {
        end -= 1;
    }
    let footer = bands.split_off(end);
    let mut cols = vec![Vec::new(); cuts.len() + 1];
    for band in bands.drain(first..) {
        if spans(page, &band, &cuts, h) {
            return None;
        }
        for id in band.words {
            let x = page.words[id as usize].bbox.x;
            cols[cuts.partition_point(|&cut| cut <= x)].push(id);
        }
    }
    let mut evidence = Evidence::default();
    let mut out: Vec<_> = bands.into_iter().map(edge_entry).collect();
    let mut substantive = 0;
    let count = cols.len();
    for (i, ids) in cols.into_iter().enumerate() {
        if ids.is_empty() {
            return None;
        }
        let col = rows(page, ids, h);
        let left = quantile(col.iter().map(|r| r.x).collect(), 0.1);
        if evidence.observe(page, &col, left, h) {
            substantive += 1;
        } else if i + 1 != count || col.len() > 2 {
            // A margin of OCR bullets is not a column. Allow a short final spill.
            return None;
        }
        append_column(&mut out, col, left, h, |r| separated_locator(&r.text));
    }
    out.extend(footer.into_iter().map(edge_entry));
    if running_first {
        out.first_mut()?.running = true;
    }
    if running_last {
        out.last_mut()?.running = true;
    }
    evidence.accepts(titled, substantive > 1).then_some(out)
}
